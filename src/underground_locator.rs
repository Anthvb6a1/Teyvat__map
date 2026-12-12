use crate::config::{cache_root, underground_overlays_cache_dir};
use crate::data::{underground_overlay_cache_path, UndergroundData, UndergroundFloor};
use crate::locator::{ExtractedMinimap, TeyvatMinimapLocator, UndergroundFloorHit};
use lru::LruCache;
use opencv::{
    core::{KeyPoint, Mat, Ptr, Scalar, Size, Vector, CV_32F, CV_32FC1, CV_8UC1},
    features2d::{Feature2DTrait, SIFT},
    flann, imgproc,
    prelude::*,
};
use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

const UG_INDEX_MAGIC: &[u8; 8] = b"UGIDX002";
const UG_BG_RGB: [f32; 3] = [35.0, 42.0, 52.0];
const UG_BG_LUMA: f64 = 41.0;
const UG_BUCKET_CELL_PX: i32 = 64;
const UG_BUCKET_MAX_PER_CELL: usize = 24;

struct UndergroundFlannIndex {
    // Drop flann before descriptors because OpenCV FLANN can hold a reference to the training Mat.
    flann: flann::Index,
    descriptors: Mat,
    pts_local: Vec<[f32; 2]>,
    floor_indices: Vec<u32>,
    sizes: Vec<f32>,
    angles: Vec<f32>,
}

pub struct UndergroundLocator {
    floors: Vec<UndergroundFloor>,
    floor_idx_by_id: HashMap<i64, usize>,
    overlay_paths: HashMap<i64, PathBuf>,
    gray_cache: LruCache<i64, Mat>,
    index: Option<UndergroundFlannIndex>,
    sift: Ptr<SIFT>,
}

impl UndergroundLocator {
    pub fn new(ug: &UndergroundData) -> Option<Self> {
        if ug.floors.is_empty() {
            return None;
        }
        let sift = match SIFT::create(1000, 3, 0.015, 10.0, 1.6, false) {
            Ok(s) => s,
            Err(e) => {
                crate::log_error!("ug_locator", "SIFT::create thất bại: {e}");
                return None;
            }
        };
        let floors = ug.floors.clone();
        let mut floor_idx_by_id = HashMap::with_capacity(floors.len());
        for (i, fl) in floors.iter().enumerate() {
            floor_idx_by_id.insert(fl.floor_id, i);
        }

        let overlay_paths = resolve_overlay_paths(&floors);
        if overlay_paths.is_empty() {
            crate::log_warn!(
                "ug_locator",
                "Có {} tầng ngầm nhưng chưa có file PNG nào trong cache",
                floors.len()
            );
            return None;
        }

        let index = match load_or_build_index(&floors, &overlay_paths) {
            Ok(idx) => Some(idx),
            Err(e) => {
                crate::log_error!("ug_locator", "load_or_build_index thất bại: {e}");
                None
            }
        };

        Some(Self {
            floors,
            floor_idx_by_id,
            overlay_paths,
            gray_cache: LruCache::new(NonZeroUsize::new(12).unwrap()),
            index,
            sift,
        })
    }

    pub fn floor_count(&self) -> usize {
        self.floors.len()
    }

    pub fn clear_gray_cache(&mut self) {
        self.gray_cache.clear();
    }

    fn ensure_floor_gray(&mut self, floor_id: i64) -> Result<&Mat, String> {
        if !self.gray_cache.contains(&floor_id) {
            let idx = *self
                .floor_idx_by_id
                .get(&floor_id)
                .ok_or_else(|| format!("Không tìm thấy floor_id={floor_id}"))?;
            let fl = &self.floors[idx];
            let path = self
                .overlay_paths
                .get(&floor_id)
                .ok_or_else(|| format!("Chưa có cache overlay PNG cho floor_id={floor_id}"))?;
            let (gray, _mask) = load_floor_gray_and_mask(fl, path)?;
            self.gray_cache.put(floor_id, gray);
        }
        self.gray_cache
            .get(&floor_id)
            .ok_or_else(|| format!("Lỗi cache floor_id={floor_id}"))
    }

    fn prepare_scaled_templates(
        ex: &ExtractedMinimap,
        scales_z0: &[f64],
    ) -> Result<Vec<(f64, i32, i32, Mat, Mat)>, String> {
        let mut out = Vec::with_capacity(scales_z0.len());
        for &sc in scales_z0 {
            if !(0.25..=2.20).contains(&sc) {
                continue;
            }
            let nw = ((ex.crop_gray.cols() as f64 * sc).round() as i32).max(16);
            let nh = ((ex.crop_gray.rows() as f64 * sc).round() as i32).max(16);

            let mut tq = Mat::default();
            imgproc::resize(
                &ex.crop_gray,
                &mut tq,
                Size::new(nw, nh),
                0.0,
                0.0,
                imgproc::INTER_AREA,
            )
            .map_err(|e| format!("ug tpl resize q: {e}"))?;

            let mut tm = Mat::default();
            imgproc::resize(
                &ex.mask_u8,
                &mut tm,
                Size::new(nw, nh),
                0.0,
                0.0,
                imgproc::INTER_NEAREST,
            )
            .map_err(|e| format!("ug tpl resize m: {e}"))?;

            out.push((sc, nw, nh, tq, tm));
        }
        Ok(out)
    }

    fn floor_hit(&self, floor_idx: usize) -> UndergroundFloorHit {
        let fl = &self.floors[floor_idx];
        UndergroundFloorHit {
            floor_id: fl.floor_id,
            depth: fl.depth,
            floor_name: fl.floor_name.clone(),
        }
    }

    fn extract_padded_patch(
        floor_gray: &Mat,
        px: i32,
        py: i32,
        nw: i32,
        nh: i32,
        rad: i32,
    ) -> Result<Option<(Mat, i32, i32)>, String> {
        let mw = floor_gray.cols();
        let mh = floor_gray.rows();
        if px < -(rad + nw) || px >= mw + rad + nw || py < -(rad + nh) || py >= mh + rad + nh {
            return Ok(None);
        }
        let x0 = px - nw / 2 - rad;
        let y0 = py - nh / 2 - rad;
        let pw = nw + 2 * rad;
        let ph = nh + 2 * rad;
        if pw < nw || ph < nh {
            return Ok(None);
        }

        let mut patch =
            Mat::new_rows_cols_with_default(ph, pw, CV_8UC1, Scalar::all(UG_BG_LUMA))
                .map_err(|e| format!("ug patch alloc: {e}"))?;

        let sx0 = x0.max(0);
        let sy0 = y0.max(0);
        let sx1 = (x0 + pw).min(mw);
        let sy1 = (y0 + ph).min(mh);
        if sx1 > sx0 && sy1 > sy0 {
            let cw = (sx1 - sx0) as usize;
            let dx0 = (sx0 - x0) as usize;
            let dy0 = (sy0 - y0) as usize;
            for r in 0..(sy1 - sy0) {
                let src_row = floor_gray
                    .at_row::<u8>(sy0 + r)
                    .map_err(|e| format!("ug src at_row: {e}"))?;
                let dst_row = patch
                    .at_row_mut::<u8>(dy0 as i32 + r)
                    .map_err(|e| format!("ug dst at_row_mut: {e}"))?;
                dst_row[dx0..dx0 + cw].copy_from_slice(&src_row[sx0 as usize..sx1 as usize]);
            }
        }
        Ok(Some((patch, x0, y0)))
    }

    pub fn locate_local_on_floor(
        &mut self,
        ex: &ExtractedMinimap,
        floor_id: i64,
        pred_map_xy: (f64, f64),
        scales_z0: &[f64],
        search_radius_z0: i32,
        min_score: f64,
    ) -> Result<Option<(f64, f64, f64, f64, UndergroundFloorHit)>, String> {
        let prepared = Self::prepare_scaled_templates(ex, scales_z0)?;
        self.locate_local_on_floor_prepared(
            floor_id,
            pred_map_xy,
            &prepared,
            search_radius_z0,
            min_score,
        )
    }

    fn locate_local_on_floor_prepared(
        &mut self,
        floor_id: i64,
        pred_map_xy: (f64, f64),
        prepared: &[(f64, i32, i32, Mat, Mat)],
        search_radius_z0: i32,
        min_score: f64,
    ) -> Result<Option<(f64, f64, f64, f64, UndergroundFloorHit)>, String> {
        let Some(&floor_idx) = self.floor_idx_by_id.get(&floor_id) else {
            return Ok(None);
        };
        let fl_lx = self.floors[floor_idx].l_x;
        let fl_ly = self.floors[floor_idx].l_y;
        let hit = self.floor_hit(floor_idx);
        let Ok(floor_gray) = self.ensure_floor_gray(floor_id) else {
            return Ok(None);
        };

        let px = (pred_map_xy.0 - fl_lx).round() as i32;
        let py = (pred_map_xy.1 - fl_ly).round() as i32;

        let mut best: Option<(f64, f64, f64, f64, f64)> = None;
        for &(sc, nw, nh, ref tq, ref tm) in prepared {
            let Some((patch, x0, y0)) =
                Self::extract_padded_patch(floor_gray, px, py, nw, nh, search_radius_z0)?
            else {
                continue;
            };

            let mut res = Mat::default();
            imgproc::match_template(&patch, tq, &mut res, imgproc::TM_CCOEFF_NORMED, tm)
                .map_err(|e| format!("ug local match_template: {e}"))?;

            if let Some((bval, sval, sub_x, sub_y, _, _)) =
                TeyvatMinimapLocator::scan_template_peak(&res, 8)?
            {
                let map_x = fl_lx + x0 as f64 + sub_x + nw as f64 * 0.5;
                let map_y = fl_ly + y0 as f64 + sub_y + nh as f64 * 0.5;
                let replace = match best {
                    None => true,
                    Some((cur, _, _, _, _)) => bval > cur,
                };
                if replace {
                    best = Some((bval, sval, map_x, map_y, sc));
                }
                if bval >= 0.88 {
                    break;
                }
            }
        }

        let Some((best_val, second_val, map_x, map_y, best_sc)) = best else {
            return Ok(None);
        };
        if best_val < min_score || (best_val < 0.72 && (best_val - second_val) < 0.06) {
            return Ok(None);
        }

        Ok(Some((map_x, map_y, best_sc, best_val, hit)))
    }

    pub fn locate_local_nearby(
        &mut self,
        ex: &ExtractedMinimap,
        pred_map_xy: (f64, f64),
        exclude_floor_id: Option<i64>,
        search_radius_z0: i32,
        min_score: f64,
    ) -> Result<Option<(f64, f64, f64, f64, UndergroundFloorHit)>, String> {
        let pad = search_radius_z0 as f64 + 120.0;
        let candidate_ids: Vec<i64> = self
            .floors
            .iter()
            .filter(|fl| {
                Some(fl.floor_id) != exclude_floor_id
                    && self.overlay_paths.contains_key(&fl.floor_id)
                    && pred_map_xy.0 >= fl.l_x - pad
                    && pred_map_xy.0 <= fl.r_x + pad
                    && pred_map_xy.1 >= fl.l_y - pad
                    && pred_map_xy.1 <= fl.r_y + pad
            })
            .map(|fl| fl.floor_id)
            .collect();

        if candidate_ids.is_empty() {
            return Ok(None);
        }

        let prepared = Self::prepare_scaled_templates(ex, &[0.833, 0.556, 1.10, 1.666])?;
        let mut best: Option<(f64, f64, f64, f64, UndergroundFloorHit)> = None;
        let mut second_score = -1.0f64;

        for fid in candidate_ids {
            if let Some((mx, my, sc, score, hit)) = self.locate_local_on_floor_prepared(
                fid,
                pred_map_xy,
                &prepared,
                search_radius_z0,
                min_score.min(0.45),
            )? {
                match &best {
                    None => best = Some((mx, my, sc, score, hit)),
                    Some((_, _, _, cur_score, _)) => {
                        if score > *cur_score {
                            second_score = second_score.max(*cur_score);
                            best = Some((mx, my, sc, score, hit));
                        } else {
                            second_score = second_score.max(score);
                        }
                    }
                }
            }
        }

        let Some((mx, my, sc, best_score, hit)) = best else {
            return Ok(None);
        };
        if best_score < min_score || (best_score < 0.72 && (best_score - second_score) < 0.08) {
            return Ok(None);
        }
        Ok(Some((mx, my, sc, best_score, hit)))
    }

    fn verify_floor_ncc(
        &mut self,
        ex: &ExtractedMinimap,
        floor_id: i64,
        pred_map_xy: (f64, f64),
        scale_z0: f64,
    ) -> Result<Option<(f64, f64, f64)>, String> {
        if !(0.25..=2.20).contains(&scale_z0) {
            return Ok(None);
        }
        let Some(&floor_idx) = self.floor_idx_by_id.get(&floor_id) else {
            return Ok(None);
        };
        let fl_lx = self.floors[floor_idx].l_x;
        let fl_ly = self.floors[floor_idx].l_y;
        let Ok(floor_gray) = self.ensure_floor_gray(floor_id) else {
            return Ok(None);
        };

        let nw = ((ex.crop_gray.cols() as f64 * scale_z0).round() as i32).max(16);
        let nh = ((ex.crop_gray.rows() as f64 * scale_z0).round() as i32).max(16);
        let px = (pred_map_xy.0 - fl_lx).round() as i32;
        let py = (pred_map_xy.1 - fl_ly).round() as i32;

        let Some((patch, x0, y0)) = Self::extract_padded_patch(floor_gray, px, py, nw, nh, 12)?
        else {
            return Ok(None);
        };

        let mut tq = Mat::default();
        imgproc::resize(
            &ex.crop_gray,
            &mut tq,
            Size::new(nw, nh),
            0.0,
            0.0,
            imgproc::INTER_AREA,
        )
        .map_err(|e| format!("ug verify resize q: {e}"))?;
        let mut tm = Mat::default();
        imgproc::resize(
            &ex.mask_u8,
            &mut tm,
            Size::new(nw, nh),
            0.0,
            0.0,
            imgproc::INTER_NEAREST,
        )
        .map_err(|e| format!("ug verify resize m: {e}"))?;

        let mut res = Mat::default();
        imgproc::match_template(&patch, &tq, &mut res, imgproc::TM_CCOEFF_NORMED, &tm)
            .map_err(|e| format!("ug verify match_template: {e}"))?;
        let Some((bval, _, sub_x, sub_y, _, _)) =
            TeyvatMinimapLocator::scan_template_peak(&res, 4)?
        else {
            return Ok(None);
        };
        let map_x = fl_lx + x0 as f64 + sub_x + nw as f64 * 0.5;
        let map_y = fl_ly + y0 as f64 + sub_y + nh as f64 * 0.5;
        Ok(Some((bval, map_x, map_y)))
    }

    pub fn locate_global(
        &mut self,
        ex: &ExtractedMinimap,
        checks: i32,
    ) -> Result<Option<(f64, f64, f64, f64, usize, usize, f64, UndergroundFloorHit)>, String> {
        if !ex.has_cyan_arrow || self.index.is_none() {
            return Ok(None);
        }

        let mut kp_q = Vector::<KeyPoint>::new();
        let mut des_q = Mat::default();
        self.sift
            .detect_and_compute(&ex.crop_gray, &ex.mask_u8, &mut kp_q, &mut des_q, false)
            .map_err(|e| format!("UG SIFT detectAndCompute: {e}"))?;
        if des_q.empty() || kp_q.len() < 4 {
            return Ok(None);
        }
        if des_q.typ() != CV_32F {
            let mut tmp = Mat::default();
            des_q
                .convert_to(&mut tmp, CV_32F, 1.0, 0.0)
                .map_err(|e| format!("UG convert_to f32: {e}"))?;
            des_q = tmp;
        }

        let rf = ex.crop_gray.cols() as f64 * 0.5;
        let nq = kp_q.len();

        // Scope the mutable borrow on self.index so we can call self.verify_floor_ncc afterwards.
        let mut floor_candidates: Vec<(u32, Vec<[f32; 2]>, Vec<[f32; 2]>, (usize, f64, f64, f64, f64, f64))> =
            Vec::new();
        {
            let idx = self.index.as_mut().unwrap();
            let mut indices = Mat::default();
            let mut dists = Mat::default();
            let search_params = flann::SearchParams::new(checks, 0.0, true, false)
                .map_err(|e| format!("UG SearchParams error: {e}"))?;
            idx.flann
                .knn_search(&des_q, &mut indices, &mut dists, 3, &search_params)
                .map_err(|e| format!("UG FLANN knn_search error: {e}"))?;

            let mut m_floor: Vec<u32> = Vec::new();
            let mut q_pts: Vec<[f32; 2]> = Vec::new();
            let mut m_pts: Vec<[f32; 2]> = Vec::new();
            let mut pred_centers: Vec<[f32; 2]> = Vec::new();

            for i in 0..nq {
                let kp = kp_q.get(i).map_err(|e| format!("ug kp get: {e}"))?;
                let qx = kp.pt().x;
                let qy = kp.pt().y;
                let q_angle = kp.angle();
                let q_size = kp.size().max(1e-3);

                let row = i as i32;
                let d0 = *dists.at_2d::<f32>(row, 0).unwrap_or(&1e9);
                let d1 = *dists.at_2d::<f32>(row, 1).unwrap_or(&1e9);
                let d2 = *dists.at_2d::<f32>(row, 2).unwrap_or(&1e9);

                for (k, ratio_thr, d_cur, d_next) in [
                    (0i32, 0.84f32 * 0.84f32, d0, d1),
                    (1i32, 0.88f32 * 0.88f32, d1, d2),
                ] {
                    if d_cur >= ratio_thr * d_next {
                        continue;
                    }
                    let mi_raw = *indices.at_2d::<i32>(row, k).unwrap_or(&-1);
                    if mi_raw < 0 || (mi_raw as usize) >= idx.pts_local.len() {
                        continue;
                    }
                    let mi = mi_raw as usize;
                    let da =
                        ((idx.angles[mi] - q_angle + 180.0).rem_euclid(360.0) - 180.0).abs();
                    let sc = idx.sizes[mi] / q_size;
                    if da >= 22.0 || !(0.25..=2.50).contains(&sc) {
                        continue;
                    }
                    let mpt = idx.pts_local[mi];
                    let sc_vote = if (0.60..=1.15).contains(&sc) {
                        0.833
                    } else if (1.35..=2.05).contains(&sc) {
                        1.666
                    } else {
                        sc
                    };
                    let px = mpt[0] - sc_vote * (qx - rf as f32);
                    let py = mpt[1] - sc_vote * (qy - rf as f32);
                    m_floor.push(idx.floor_indices[mi]);
                    q_pts.push([qx, qy]);
                    m_pts.push(mpt);
                    pred_centers.push([px, py]);
                }
            }

            if pred_centers.is_empty() {
                return Ok(None);
            }

            let cell_size = 64.0f32;
            let mut cluster_candidates: Vec<(usize, u32, f32, f32)> = Vec::new();
            for shift in [0.0f32, cell_size * 0.5] {
                let mut bins: HashMap<(u32, i32, i32), (usize, f64, f64)> = HashMap::new();
                for i in 0..pred_centers.len() {
                    let fidx = m_floor[i];
                    let [px, py] = pred_centers[i];
                    let gx = ((px + shift) / cell_size).floor() as i32;
                    let gy = ((py + shift) / cell_size).floor() as i32;
                    let entry = bins.entry((fidx, gx, gy)).or_insert((0, 0.0, 0.0));
                    entry.0 += 1;
                    entry.1 += px as f64;
                    entry.2 += py as f64;
                }
                let mut sorted: Vec<(usize, u32, f32, f32)> = bins
                    .into_iter()
                    .filter(|(_, (cnt, _, _))| *cnt >= 2)
                    .map(|((fidx, _, _), (cnt, sx, sy))| {
                        (cnt, fidx, (sx / cnt as f64) as f32, (sy / cnt as f64) as f32)
                    })
                    .collect();
                sorted.sort_by(|a, b| b.0.cmp(&a.0));
                sorted.truncate(8);
                cluster_candidates.extend(sorted);
            }
            cluster_candidates.sort_by(|a, b| b.0.cmp(&a.0));

            let mut dedup_centers: Vec<(usize, u32, f32, f32)> = Vec::new();
            for (cnt, fidx, mx, my) in cluster_candidates {
                let dup = dedup_centers.iter().any(|&(_, df, dx, dy)| {
                    df == fidx && (mx - dx).powi(2) + (my - dy).powi(2) <= 100.0 * 100.0
                });
                if !dup {
                    dedup_centers.push((cnt, fidx, mx, my));
                    if dedup_centers.len() >= 8 {
                        break;
                    }
                }
            }

            for &(_, fidx, cx_cand, cy_cand) in &dedup_centers {
                let mut sub_q = Vec::new();
                let mut sub_m = Vec::new();
                for i in 0..pred_centers.len() {
                    if m_floor[i] != fidx {
                        continue;
                    }
                    let d_pred2 = (pred_centers[i][0] - cx_cand).powi(2)
                        + (pred_centers[i][1] - cy_cand).powi(2);
                    let d_map2 =
                        (m_pts[i][0] - cx_cand).powi(2) + (m_pts[i][1] - cy_cand).powi(2);
                    if d_pred2 <= 160.0 * 160.0 || d_map2 <= 260.0 * 260.0 {
                        sub_q.push(q_pts[i]);
                        sub_m.push(m_pts[i]);
                    }
                }
                if sub_q.len() < 4 {
                    continue;
                }
                if let Some(fit) =
                    TeyvatMinimapLocator::fit_affine_candidate(&sub_q, &sub_m, rf, 4.5, 0.25, 2.50)
                {
                    if fit.0 >= 5 {
                        floor_candidates.push((fidx, sub_q, sub_m, fit));
                    }
                }
            }
        }

        if floor_candidates.is_empty() {
            return Ok(None);
        }

        // Verify each candidate with template NCC on its floor and rank by NCC + inliers.
        let mut best_rank = f64::NEG_INFINITY;
        let mut best_out: Option<(f64, f64, f64, f64, usize, usize, f64, UndergroundFloorHit)> =
            None;

        for (fidx, sub_q, _sub_m, fit) in floor_candidates {
            let fl = &self.floors[fidx as usize];
            let floor_id = fl.floor_id;
            let ransac_mx = fl.l_x + fit.2;
            let ransac_my = fl.l_y + fit.3;
            let scale_z0 = fit.4;
            let inliers = fit.0;

            let Some((ncc, tpl_mx, tpl_my)) =
                self.verify_floor_ncc(ex, floor_id, (ransac_mx, ransac_my), scale_z0)?
            else {
                continue;
            };

            let accepted = (inliers >= 6 && ncc >= 0.52) || (inliers >= 12 && ncc >= 0.44);
            if !accepted {
                continue;
            }

            let rank = ncc + 0.004 * (inliers.min(60) as f64);
            if rank > best_rank {
                best_rank = rank;
                let (final_mx, final_my) = if ncc >= 0.60 {
                    (tpl_mx, tpl_my)
                } else {
                    (ransac_mx, ransac_my)
                };
                best_out = Some((
                    final_mx,
                    final_my,
                    scale_z0,
                    fit.5,
                    inliers,
                    sub_q.len(),
                    -fit.1,
                    self.floor_hit(fidx as usize),
                ));
            }
        }

        Ok(best_out)
    }
}

fn resolve_overlay_paths(floors: &[UndergroundFloor]) -> HashMap<i64, PathBuf> {
    let mut out = HashMap::new();
    let dir = underground_overlays_cache_dir();

    // Index fallback `{floor_id}_*.png` once if needed
    let mut by_prefix: Option<HashMap<i64, PathBuf>> = None;

    for fl in floors {
        let exact = underground_overlay_cache_path(fl.floor_id, &fl.overlay_url);
        if exact.is_file() {
            out.insert(fl.floor_id, exact);
            continue;
        }
        let map = by_prefix.get_or_insert_with(|| {
            let mut m = HashMap::new();
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for ent in entries.flatten() {
                    let p = ent.path();
                    if p.extension().and_then(|s| s.to_str()) != Some("png") {
                        continue;
                    }
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        if let Some((fid_s, _)) = stem.split_once('_') {
                            if let Ok(fid) = fid_s.parse::<i64>() {
                                m.entry(fid).or_insert(p);
                            }
                        }
                    }
                }
            }
            m
        });
        if let Some(p) = map.get(&fl.floor_id) {
            out.insert(fl.floor_id, p.clone());
        }
    }
    out
}

fn load_floor_gray_and_mask(fl: &UndergroundFloor, path: &Path) -> Result<(Mat, Mat), String> {
    let img = image::open(path)
        .map_err(|e| format!("Không mở được overlay {}: {e}", path.display()))?
        .to_rgba8();
    let src_w = img.width() as i32;
    let src_h = img.height() as i32;
    if src_w <= 0 || src_h <= 0 {
        return Err("Overlay PNG rỗng.".to_string());
    }
    let mw = (fl.r_x - fl.l_x).round().max(16.0) as i32;
    let mh = (fl.r_y - fl.l_y).round().max(16.0) as i32;

    let raw = img.as_raw();
    let mut gray = Mat::new_rows_cols_with_default(src_h, src_w, CV_8UC1, Scalar::all(0.0))
        .map_err(|e| format!("ug gray alloc: {e}"))?;
    let mut mask = Mat::new_rows_cols_with_default(src_h, src_w, CV_8UC1, Scalar::all(0.0))
        .map_err(|e| format!("ug mask alloc: {e}"))?;

    let g_bytes = gray
        .data_bytes_mut()
        .map_err(|e| format!("ug gray bytes: {e}"))?;
    let m_bytes = mask
        .data_bytes_mut()
        .map_err(|e| format!("ug mask bytes: {e}"))?;

    let npx = (src_w * src_h) as usize;
    for i in 0..npx {
        let p = &raw[i * 4..i * 4 + 4];
        let a = p[3] as f32 / 255.0;
        let r = p[0] as f32 * a + UG_BG_RGB[0] * (1.0 - a);
        let g = p[1] as f32 * a + UG_BG_RGB[1] * (1.0 - a);
        let b = p[2] as f32 * a + UG_BG_RGB[2] * (1.0 - a);
        let luma = (0.299 * r + 0.587 * g + 0.114 * b).round().clamp(0.0, 255.0) as u8;
        g_bytes[i] = luma;
        m_bytes[i] = if p[3] > 20 { 255 } else { 0 };
    }

    if src_w != mw || src_h != mh {
        let mut gray_rz = Mat::default();
        imgproc::resize(
            &gray,
            &mut gray_rz,
            Size::new(mw, mh),
            0.0,
            0.0,
            imgproc::INTER_AREA,
        )
        .map_err(|e| format!("ug gray resize: {e}"))?;

        let mut mask_rz = Mat::default();
        imgproc::resize(
            &mask,
            &mut mask_rz,
            Size::new(mw, mh),
            0.0,
            0.0,
            imgproc::INTER_NEAREST,
        )
        .map_err(|e| format!("ug mask resize: {e}"))?;
        Ok((gray_rz, mask_rz))
    } else {
        Ok((gray, mask))
    }
}

fn compute_underground_fingerprint(
    floors: &[UndergroundFloor],
    overlay_paths: &HashMap<i64, PathBuf>,
) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, v: u64| {
        for b in v.to_le_bytes() {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    for (idx, fl) in floors.iter().enumerate() {
        let Some(path) = overlay_paths.get(&fl.floor_id) else {
            continue;
        };
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let mw = (fl.r_x - fl.l_x).round().max(16.0) as u64;
        let mh = (fl.r_y - fl.l_y).round().max(16.0) as u64;
        mix(&mut hash, idx as u64);
        mix(&mut hash, fl.floor_id as u64);
        mix(&mut hash, len);
        mix(&mut hash, mw);
        mix(&mut hash, mh);
    }
    hash
}

fn bucket_floor_keypoints(
    kps: &Vector<KeyPoint>,
    cell_size: i32,
    max_per_cell: usize,
) -> Vec<usize> {
    let cell_size = cell_size.max(1);
    let mut buckets: HashMap<(i32, i32), Vec<(f32, usize)>> = HashMap::new();
    for i in 0..kps.len() {
        let Ok(kp) = kps.get(i) else {
            continue;
        };
        let cx = (kp.pt().x.max(0.0) as i32) / cell_size;
        let cy = (kp.pt().y.max(0.0) as i32) / cell_size;
        buckets
            .entry((cx, cy))
            .or_default()
            .push((kp.response(), i));
    }
    let mut keep = Vec::new();
    for mut entries in buckets.into_values() {
        entries.sort_by(|a, b| b.0.total_cmp(&a.0));
        entries.truncate(max_per_cell);
        for (_, idx) in entries {
            keep.push(idx);
        }
    }
    keep.sort_unstable();
    keep
}

fn load_or_build_index(
    floors: &[UndergroundFloor],
    overlay_paths: &HashMap<i64, PathBuf>,
) -> Result<UndergroundFlannIndex, String> {
    let idx_dir = cache_root().join("underground_index");
    let meta_path = idx_dir.join("ug_meta_v1.bin");
    let flann_path = idx_dir.join("ug_flann_rs.index");
    let fingerprint = compute_underground_fingerprint(floors, overlay_paths);

    if meta_path.is_file() && flann_path.is_file() {
        match load_cached_index(&meta_path, &flann_path, fingerprint) {
            Ok(loaded) => return Ok(loaded),
            Err(e) => {
                crate::log_warn!(
                    "ug_locator",
                    "Không nạp được cache underground_index ({e}), tiến hành rebuild"
                );
            }
        }
    }

    let mut sift_build = SIFT::create(0, 3, 0.015, 10.0, 1.6, false)
        .map_err(|e| format!("UG build SIFT::create thất bại: {e}"))?;

    let mut pts_local: Vec<[f32; 2]> = Vec::new();
    let mut floor_indices: Vec<u32> = Vec::new();
    let mut sizes: Vec<f32> = Vec::new();
    let mut angles: Vec<f32> = Vec::new();
    let mut desc_flat: Vec<f32> = Vec::new();

    for (idx, fl) in floors.iter().enumerate() {
        let Some(path) = overlay_paths.get(&fl.floor_id) else {
            continue;
        };
        let Ok((gray, mask)) = load_floor_gray_and_mask(fl, path) else {
            continue;
        };
        let mut kps = Vector::<KeyPoint>::new();
        let mut des = Mat::default();
        if sift_build
            .detect_and_compute(&gray, &mask, &mut kps, &mut des, false)
            .is_err()
        {
            continue;
        }
        if des.empty() || kps.len() < 4 {
            continue;
        }
        if des.typ() != CV_32F {
            let mut tmp = Mat::default();
            if des.convert_to(&mut tmp, CV_32F, 1.0, 0.0).is_err() {
                continue;
            }
            des = tmp;
        }
        let keep = bucket_floor_keypoints(&kps, UG_BUCKET_CELL_PX, UG_BUCKET_MAX_PER_CELL);
        for i in keep {
            let Ok(kp) = kps.get(i) else {
                continue;
            };
            let row = i as i32;
            let Ok(row_slice) = des.at_row::<f32>(row) else {
                continue;
            };
            if row_slice.len() < 128 {
                continue;
            }
            pts_local.push([kp.pt().x, kp.pt().y]);
            floor_indices.push(idx as u32);
            sizes.push(kp.size());
            angles.push(kp.angle());
            desc_flat.extend_from_slice(&row_slice[..128]);
        }
    }

    let n_kp = pts_local.len();
    if n_kp < 4 {
        return Err("Không đủ đặc trưng SIFT từ bản đồ ngầm.".to_string());
    }

    let mut descriptors =
        Mat::new_rows_cols_with_default(n_kp as i32, 128, CV_32FC1, Scalar::all(0.0))
            .map_err(|e| format!("UG descriptors alloc: {e}"))?;
    {
        let dst = descriptors
            .data_bytes_mut()
            .map_err(|e| format!("UG descriptors bytes_mut: {e}"))?;
        for (dst_chunk, &val) in dst.chunks_exact_mut(4).zip(desc_flat.iter()) {
            dst_chunk.copy_from_slice(&val.to_le_bytes());
        }
    }

    let kd = flann::KDTreeIndexParams::new(4)
        .map_err(|e| format!("UG KDTreeIndexParams error: {e}"))?;
    let params: flann::IndexParams = kd.into();
    let flann_idx = flann::Index::new(
        &descriptors,
        &params,
        flann::flann_distance_t::FLANN_DIST_EUCLIDEAN,
    )
    .map_err(|e| format!("UG FLANN Index::new error: {e}"))?;

    let _ = std::fs::create_dir_all(&idx_dir);
    if let Err(e) = save_cached_index(
        &meta_path,
        &flann_path,
        fingerprint,
        &pts_local,
        &floor_indices,
        &sizes,
        &angles,
        &desc_flat,
        &flann_idx,
    ) {
        crate::log_warn!("ug_locator", "Không lưu được cache underground_index: {e}");
    }

    Ok(UndergroundFlannIndex {
        flann: flann_idx,
        descriptors,
        pts_local,
        floor_indices,
        sizes,
        angles,
    })
}

fn load_cached_index(
    meta_path: &Path,
    flann_path: &Path,
    expected_fingerprint: u64,
) -> Result<UndergroundFlannIndex, String> {
    let f = std::fs::File::open(meta_path).map_err(|e| format!("open ug_meta: {e}"))?;
    let mut r = BufReader::new(f);

    let mut magic = [0u8; 8];
    r.read_exact(&mut magic)
        .map_err(|e| format!("read magic: {e}"))?;
    if &magic != UG_INDEX_MAGIC {
        return Err("ug_meta magic mismatch".to_string());
    }
    let mut u64_buf = [0u8; 8];
    r.read_exact(&mut u64_buf)
        .map_err(|e| format!("read fp: {e}"))?;
    let fp = u64::from_le_bytes(u64_buf);
    if fp != expected_fingerprint {
        return Err("ug_meta fingerprint changed".to_string());
    }

    let mut u32_buf = [0u8; 4];
    r.read_exact(&mut u32_buf)
        .map_err(|e| format!("read n_kp: {e}"))?;
    let n_kp = u32::from_le_bytes(u32_buf) as usize;
    if n_kp < 4 {
        return Err("ug_meta empty".to_string());
    }

    let read_f32_vec = |rdr: &mut BufReader<std::fs::File>, count: usize| -> Result<Vec<f32>, String> {
        let mut raw = vec![0u8; count * 4];
        rdr.read_exact(&mut raw)
            .map_err(|e| format!("read f32 vec: {e}"))?;
        let mut out = Vec::with_capacity(count);
        for c in raw.chunks_exact(4) {
            out.push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
        }
        Ok(out)
    };

    let pts_flat = read_f32_vec(&mut r, n_kp * 2)?;
    let mut pts_local = Vec::with_capacity(n_kp);
    for c in pts_flat.chunks_exact(2) {
        pts_local.push([c[0], c[1]]);
    }

    let mut fidx_raw = vec![0u8; n_kp * 4];
    r.read_exact(&mut fidx_raw)
        .map_err(|e| format!("read fidx: {e}"))?;
    let mut floor_indices = Vec::with_capacity(n_kp);
    for c in fidx_raw.chunks_exact(4) {
        floor_indices.push(u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
    }

    let sizes = read_f32_vec(&mut r, n_kp)?;
    let angles = read_f32_vec(&mut r, n_kp)?;

    let mut descriptors =
        Mat::new_rows_cols_with_default(n_kp as i32, 128, CV_32FC1, Scalar::all(0.0))
            .map_err(|e| format!("UG load descriptors alloc: {e}"))?;
    {
        let need = n_kp * 128 * 4;
        let dst = descriptors
            .data_bytes_mut()
            .map_err(|e| format!("UG load descriptors bytes: {e}"))?;
        if dst.len() < need {
            return Err("UG descriptors buffer too small".to_string());
        }
        r.read_exact(&mut dst[..need])
            .map_err(|e| format!("read desc: {e}"))?;
    }

    let mut flann_idx =
        flann::Index::default().map_err(|e| format!("flann default: {e}"))?;
    if !flann_idx
        .load(&descriptors, &*flann_path.to_string_lossy())
        .unwrap_or(false)
    {
        return Err("Failed to load ug_flann_rs.index".to_string());
    }

    Ok(UndergroundFlannIndex {
        flann: flann_idx,
        descriptors,
        pts_local,
        floor_indices,
        sizes,
        angles,
    })
}

fn save_cached_index(
    meta_path: &Path,
    flann_path: &Path,
    fingerprint: u64,
    pts_local: &[[f32; 2]],
    floor_indices: &[u32],
    sizes: &[f32],
    angles: &[f32],
    desc_flat: &[f32],
    flann_idx: &flann::Index,
) -> Result<(), String> {
    let tmp_meta = meta_path.with_extension("bin.tmp");
    {
        let f = std::fs::File::create(&tmp_meta).map_err(|e| format!("create ug_meta: {e}"))?;
        let mut w = BufWriter::new(f);
        w.write_all(UG_INDEX_MAGIC).map_err(|e| e.to_string())?;
        w.write_all(&fingerprint.to_le_bytes())
            .map_err(|e| e.to_string())?;
        w.write_all(&(pts_local.len() as u32).to_le_bytes())
            .map_err(|e| e.to_string())?;
        for &[x, y] in pts_local {
            w.write_all(&x.to_le_bytes()).map_err(|e| e.to_string())?;
            w.write_all(&y.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        for &fi in floor_indices {
            w.write_all(&fi.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        for &sz in sizes {
            w.write_all(&sz.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        for &ang in angles {
            w.write_all(&ang.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        for &d in desc_flat {
            w.write_all(&d.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
    }
    let _ = std::fs::rename(&tmp_meta, meta_path);
    let _ = flann_idx.save(&*flann_path.to_string_lossy());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_floor_local_template_matches_including_near_edge() {
        let mw = 240i32;
        let mh = 200i32;
        let lx = -5000.0;
        let ly = -3000.0;

        let mut floor_gray =
            Mat::new_rows_cols_with_default(mh, mw, CV_8UC1, Scalar::all(UG_BG_LUMA)).unwrap();
        {
            let bytes = floor_gray.data_bytes_mut().unwrap();
            for y in 0..mh {
                for x in 0..mw {
                    let v = 110.0
                        + 45.0 * (x as f64 * 0.13).sin()
                        + 40.0 * (y as f64 * 0.17).cos()
                        + 25.0 * ((x - y) as f64 * 0.09).sin();
                    bytes[(y * mw + x) as usize] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        // Crop a 120x120 template near the left/top edge (center at local (42, 46))
        let crop_side = 120i32;
        let cx_local = 42i32;
        let cy_local = 46i32;
        let (patch, px0, py0) =
            UndergroundLocator::extract_padded_patch(&floor_gray, cx_local, cy_local, crop_side, crop_side, 0)
                .unwrap()
                .unwrap();
        assert_eq!(px0, cx_local - crop_side / 2);
        assert_eq!(py0, cy_local - crop_side / 2);

        let mut mask = Mat::new_rows_cols_with_default(crop_side, crop_side, CV_8UC1, Scalar::all(255.0)).unwrap();
        {
            let mb = mask.data_bytes_mut().unwrap();
            let r = crop_side / 2;
            for y in 0..crop_side {
                for x in 0..crop_side {
                    let d2 = (x - r) * (x - r) + (y - r) * (y - r);
                    mb[(y * crop_side + x) as usize] =
                        if d2 <= (r - 2) * (r - 2) && d2 >= 14 * 14 { 255 } else { 0 };
                }
            }
        }

        let ex = ExtractedMinimap {
            crop_gray: patch,
            mask_u8: mask,
            center: (60, 60),
            r_in: 60,
            r: 60,
            mode: "test".to_string(),
            has_cyan_arrow: true,
        };

        let fl = UndergroundFloor {
            floor_id: 999,
            group_id: 1,
            depth: 2,
            floor_name: "Test Cave".to_string(),
            floor_name_short: "B2".to_string(),
            overlay_url: String::new(),
            l_x: lx,
            l_y: ly,
            r_x: lx + mw as f64,
            r_y: ly + mh as f64,
        };
        let mut floor_idx_by_id = HashMap::new();
        floor_idx_by_id.insert(999, 0);
        let mut gray_cache = LruCache::new(NonZeroUsize::new(4).unwrap());
        gray_cache.put(999, floor_gray);

        let mut ug_loc = UndergroundLocator {
            floors: vec![fl],
            floor_idx_by_id,
            overlay_paths: HashMap::new(),
            gray_cache,
            index: None,
            sift: SIFT::create(400, 3, 0.015, 10.0, 1.6, false).unwrap(),
        };

        let pred_x = lx + cx_local as f64 + 14.0;
        let pred_y = ly + cy_local as f64 - 11.0;
        let (mx, my, sc, ncc, hit) = ug_loc
            .locate_local_on_floor(&ex, 999, (pred_x, pred_y), &[1.0], 24, 0.70)
            .unwrap()
            .expect("should match near-edge padded floor");

        assert_eq!(hit.floor_id, 999);
        assert_eq!(hit.depth, 2);
        assert!((sc - 1.0).abs() < 1e-3);
        assert!(ncc > 0.90, "ncc={ncc}");
        assert!((mx - (lx + cx_local as f64)).abs() < 1.5, "mx={mx}");
        assert!((my - (ly + cy_local as f64)).abs() < 1.5, "my={my}");
    }

    #[test]
    fn bucket_floor_keypoints_preserves_sparse_regions_on_large_floor() {
        let mut kps = Vector::<KeyPoint>::new();
        for i in 0..40 {
            let mut kp = KeyPoint::default().unwrap();
            kp.set_pt(opencv::core::Point2f::new(10.0 + (i % 5) as f32, 12.0 + (i / 5) as f32));
            kp.set_size(4.0);
            kp.set_response(100.0 + i as f32);
            kps.push(kp);
        }
        for i in 0..5 {
            let mut kp = KeyPoint::default().unwrap();
            kp.set_pt(opencv::core::Point2f::new(30.0 * 64.0 + i as f32, 30.0 * 64.0 + i as f32));
            kp.set_size(4.0);
            kp.set_response(1.0 + i as f32);
            kps.push(kp);
        }

        let kept = bucket_floor_keypoints(&kps, 64, 24);
        assert_eq!(kept.len(), 29);
        assert!(kept.windows(2).all(|w| w[0] < w[1]));
        // Top 24 responses in cell (0,0) are indices 16..40; all 5 in cell (30,30) are 40..45
        assert_eq!(&kept[..24], &(16..40).collect::<Vec<_>>()[..]);
        assert_eq!(&kept[24..], &[40, 41, 42, 43, 44]);
    }

    #[test]
    fn fingerprint_and_cache_roundtrip_detect_corruption_and_changes() {
        let dir = std::env::temp_dir().join(format!("teyvat_ug_cache_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let p1 = dir.join("100_a.png");
        let img = image::RgbaImage::from_pixel(64, 64, image::Rgba([80, 120, 160, 255]));
        img.save(&p1).unwrap();

        let fl1 = UndergroundFloor {
            floor_id: 100,
            group_id: 1,
            depth: 1,
            floor_name: "Test".into(),
            floor_name_short: "B1".into(),
            overlay_url: "https://example.com/100.png".into(),
            l_x: 0.0,
            l_y: 0.0,
            r_x: 64.0,
            r_y: 64.0,
        };
        let mut paths = HashMap::new();
        paths.insert(100, p1.clone());

        let fp1 = compute_underground_fingerprint(&[fl1.clone()], &paths);
        assert_eq!(fp1, compute_underground_fingerprint(&[fl1.clone()], &paths));

        let mut fl2 = fl1.clone();
        fl2.r_x = 128.0;
        let fp2 = compute_underground_fingerprint(&[fl2], &paths);
        assert_ne!(fp1, fp2);

        // Build tiny synthetic FLANN index and verify save/load roundtrip
        let n_kp = 6usize;
        let mut desc_mat =
            Mat::new_rows_cols_with_default(n_kp as i32, 128, CV_32FC1, Scalar::all(0.0)).unwrap();
        let mut desc_flat = vec![0.0f32; n_kp * 128];
        for r in 0..n_kp {
            desc_flat[r * 128 + r] = 1.0;
        }
        {
            let dst = desc_mat.data_bytes_mut().unwrap();
            for (c, &v) in dst.chunks_exact_mut(4).zip(desc_flat.iter()) {
                c.copy_from_slice(&v.to_le_bytes());
            }
        }
        let kd = flann::KDTreeIndexParams::new(2).unwrap();
        let params: flann::IndexParams = kd.into();
        let flann_idx =
            flann::Index::new(&desc_mat, &params, flann::flann_distance_t::FLANN_DIST_EUCLIDEAN)
                .unwrap();

        let meta_path = dir.join("ug_meta.bin");
        let flann_path = dir.join("ug_flann.index");
        let pts = vec![[10.0, 10.0]; n_kp];
        let fidx = vec![0u32; n_kp];
        let sizes = vec![4.0f32; n_kp];
        let angles = vec![0.0f32; n_kp];
        save_cached_index(
            &meta_path,
            &flann_path,
            fp1,
            &pts,
            &fidx,
            &sizes,
            &angles,
            &desc_flat,
            &flann_idx,
        )
        .unwrap();

        let loaded = load_cached_index(&meta_path, &flann_path, fp1).unwrap();
        assert_eq!(loaded.pts_local.len(), n_kp);
        assert!(load_cached_index(&meta_path, &flann_path, fp2).is_err());

        // Corrupt magic
        let mut raw = std::fs::read(&meta_path).unwrap();
        raw[0] = b'X';
        std::fs::write(&meta_path, &raw).unwrap();
        assert!(load_cached_index(&meta_path, &flann_path, fp1).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn synthetic_multi_floor_global_sift_and_nearby_switch() {
        let dir = std::env::temp_dir().join(format!("teyvat_ug_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let make_floor_png = |path: &Path, w: u32, h: u32, freq_x: f64, freq_y: f64| {
            let mut img = image::RgbaImage::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    let dx = x as f64 - w as f64 * 0.5;
                    let dy = y as f64 - h as f64 * 0.5;
                    let inside = (dx * dx + dy * dy).sqrt() <= (w.min(h) as f64 * 0.45);
                    if !inside {
                        img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
                        continue;
                    }
                    let v = 130.0
                        + 55.0 * (x as f64 * freq_x + (y as f64 * 0.05).sin()).sin()
                        + 45.0 * (y as f64 * freq_y - (x as f64 * 0.04).cos()).cos()
                        + 30.0 * ((x as f64 + y as f64) * 0.23).sin();
                    let u = v.round().clamp(10.0, 245.0) as u8;
                    img.put_pixel(x, y, image::Rgba([u, u, u, 255]));
                }
            }
            img.save(path).unwrap();
        };

        let p1 = dir.join("f101.png");
        let p2 = dir.join("f102.png");
        make_floor_png(&p1, 320, 320, 0.14, 0.18);
        make_floor_png(&p2, 320, 320, 0.27, 0.31);

        let floors = vec![
            UndergroundFloor {
                floor_id: 101,
                group_id: 1,
                depth: 1,
                floor_name: "Tầng 1".into(),
                floor_name_short: "B1".into(),
                overlay_url: "https://example.com/101.png".into(),
                l_x: -1000.0,
                l_y: -1000.0,
                r_x: -680.0,
                r_y: -680.0,
            },
            UndergroundFloor {
                floor_id: 102,
                group_id: 1,
                depth: 2,
                floor_name: "Tầng 2".into(),
                floor_name_short: "B2".into(),
                overlay_url: "https://example.com/102.png".into(),
                l_x: -1000.0,
                l_y: -1000.0,
                r_x: -680.0,
                r_y: -680.0,
            },
        ];
        let mut floor_idx_by_id = HashMap::new();
        floor_idx_by_id.insert(101, 0);
        floor_idx_by_id.insert(102, 1);
        let mut overlay_paths = HashMap::new();
        overlay_paths.insert(101, p1.clone());
        overlay_paths.insert(102, p2.clone());

        let sift = SIFT::create(1000, 3, 0.015, 10.0, 1.6, false).unwrap();
        // Build index in memory for these 2 floors
        let mut pts_local = Vec::new();
        let mut floor_indices = Vec::new();
        let mut sizes = Vec::new();
        let mut angles = Vec::new();
        let mut desc_flat = Vec::new();
        for (fi, fl) in floors.iter().enumerate() {
            let (gray, mask) = load_floor_gray_and_mask(fl, &overlay_paths[&fl.floor_id]).unwrap();
            let mut kps = Vector::<KeyPoint>::new();
            let mut des = Mat::default();
            let mut s = SIFT::create(0, 3, 0.015, 10.0, 1.6, false).unwrap();
            s.detect_and_compute(&gray, &mask, &mut kps, &mut des, false).unwrap();
            let mut des_f32 = Mat::default();
            des.convert_to(&mut des_f32, CV_32F, 1.0, 0.0).unwrap();
            let raw = des_f32.data_bytes().unwrap();
            for idx in 0..kps.len() {
                let kp = kps.get(idx).unwrap();
                pts_local.push([kp.pt().x, kp.pt().y]);
                floor_indices.push(fi as u32);
                sizes.push(kp.size());
                angles.push(kp.angle());
                let row = &raw[idx * 128 * 4..(idx + 1) * 128 * 4];
                for c in row.chunks_exact(4) {
                    desc_flat.push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
                }
            }
        }
        let n_kp = pts_local.len();
        let mut desc_mat =
            Mat::new_rows_cols_with_default(n_kp as i32, 128, CV_32FC1, Scalar::all(0.0)).unwrap();
        {
            let dst = desc_mat.data_bytes_mut().unwrap();
            for (c, &v) in dst.chunks_exact_mut(4).zip(desc_flat.iter()) {
                c.copy_from_slice(&v.to_le_bytes());
            }
        }
        let kd = flann::KDTreeIndexParams::new(4).unwrap();
        let params: flann::IndexParams = kd.into();
        let flann_idx =
            flann::Index::new(&desc_mat, &params, flann::flann_distance_t::FLANN_DIST_EUCLIDEAN)
                .unwrap();

        let mut ug_loc = UndergroundLocator {
            floors,
            floor_idx_by_id,
            overlay_paths,
            gray_cache: LruCache::new(NonZeroUsize::new(12).unwrap()),
            index: Some(UndergroundFlannIndex {
                flann: flann_idx,
                descriptors: desc_mat,
                pts_local,
                floor_indices,
                sizes,
                angles,
            }),
            sift,
        };

        // Synthesize query crop from floor 102 around local (160, 160) -> map (-840, -840)
        // at scale_z0 = 0.833 (crop 142x142 -> resize to 170x170 with r = 85) so both global SIFT and local scales match.
        let (f2_gray, _) = load_floor_gray_and_mask(&ug_loc.floors[1], &p2).unwrap();
        let patch_side = (170.0f64 * 0.833).round() as i32;
        let half = patch_side / 2;
        let crop_roi = Mat::roi(
            &f2_gray,
            opencv::core::Rect::new(160 - half, 160 - half, patch_side, patch_side),
        )
        .unwrap();
        let mut crop_resized = Mat::default();
        imgproc::resize(
            &crop_roi,
            &mut crop_resized,
            Size::new(170, 170),
            0.0,
            0.0,
            imgproc::INTER_LINEAR,
        )
        .unwrap();
        let mut mask_u8 =
            Mat::new_rows_cols_with_default(170, 170, CV_8UC1, Scalar::all(0.0)).unwrap();
        {
            let mb = mask_u8.data_bytes_mut().unwrap();
            for y in 0..170i32 {
                for x in 0..170i32 {
                    let d2 = (x - 85).pow(2) + (y - 85).pow(2);
                    if (18 * 18..=83 * 83).contains(&d2) {
                        mb[(y * 170 + x) as usize] = 255;
                    }
                }
            }
        }
        let ex = ExtractedMinimap {
            crop_gray: crop_resized,
            mask_u8,
            center: (85, 85),
            r_in: 85,
            r: 85,
            mode: "cropped_minimap".into(),
            has_cyan_arrow: true,
        };

        // Case 1: global SIFT+FLANN must pick floor 102 over overlapping floor 101
        let (mx, my, _, _, _, _, _, hit) = ug_loc
            .locate_global(&ex, 64)
            .unwrap()
            .expect("global underground locate should succeed");
        assert_eq!(hit.floor_id, 102);
        assert!((mx - (-840.0)).abs() < 4.0, "mx={mx}");
        assert!((my - (-840.0)).abs() < 4.0, "my={my}");

        // Case 2: locate_local_nearby excluding 101 switches to 102
        let (nmx, nmy, _, _, nhit) = ug_loc
            .locate_local_nearby(&ex, (-832.0, -848.0), Some(101), 48, 0.55)
            .unwrap()
            .expect("nearby switch should find floor 102");
        assert_eq!(nhit.floor_id, 102);
        assert!((nmx - (-840.0)).abs() < 2.0);
        assert!((nmy - (-840.0)).abs() < 2.0);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
