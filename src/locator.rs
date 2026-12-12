use crate::config::{
    anchors_cache_path, default_cache_index_dir, point_group_cache_path, DEFAULT_MAP_ORIGIN,
    LOCATOR_Z0_TILE_OFFSET_PX,
};
use crate::data::{Anchor, UndergroundData};
use crate::underground_locator::UndergroundLocator;
use flate2::read::GzDecoder;
use memmap2::Mmap;
use opencv::{
    core::{
        self, AlgorithmHint, KeyPoint, Mat, Ptr, Rect, Scalar, Size, Vector, CV_32F, CV_32FC1,
        CV_32S, CV_8UC1, CV_8UC3,
    },
    features2d::{BFMatcher, Feature2DTrait, SIFT},
    flann, imgcodecs, imgproc,
    prelude::*,
};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zip::ZipArchive;

pub const HUD_REF_W: f64 = 1920.0;
pub const HUD_REF_H: f64 = 1080.0;
pub const HUD_CX: f64 = 167.0;
pub const HUD_CY: f64 = 123.0;
pub const HUD_RADIUS: f64 = 85.0;
pub const NORM_RADIUS: i32 = 85;

pub const CANVAS_W: usize = 14336;
pub const CANVAS_H: usize = 12288;

#[derive(Debug, Clone)]
pub struct LocateTimings {
    pub preprocess_ms: f64,
    pub sift_ms: f64,
    pub flann_ms: f64,
    pub voting_ransac_ms: f64,
}

pub struct ExtractedMinimap {
    pub crop_gray: Mat,
    pub mask_u8: Mat,
    pub center: (i32, i32),
    pub r_in: i32,
    pub r: i32,
    pub mode: String,
    pub has_cyan_arrow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndergroundFloorHit {
    pub floor_id: i64,
    pub depth: u8,
    pub floor_name: String,
}

pub struct TrackingSession {
    pub last_z0: (f64, f64),
    pub last_scale_z1: f64,
    pub last_crop_gray: Option<Mat>,
    pub last_crop_small: Option<Mat>,
    pub last_anchor_ts: Instant,
    pub odometry_streak: u32,
    pub lost_frames: u32,
    pub active_floor_id: Option<i64>,
    pub active_floor_hit: Option<UndergroundFloorHit>,
}

#[derive(Debug, Clone)]
pub struct LocateResult {
    pub x_z1: f64,
    pub y_z1: f64,
    pub x_z0: f64,
    pub y_z0: f64,
    pub scale_z1: f64,
    pub scale_z0: f64,
    pub angle_deg: f64,
    pub inliers: usize,
    pub total_candidates: usize,
    pub reproj_err: f64,
    pub minimap_center: (i32, i32),
    pub minimap_radius: i32,
    pub footprint_radius_z0: f64,
    pub crop_mode: String,
    pub stage: String,
    pub elapsed_ms: f64,
    pub timings: LocateTimings,
    pub underground_floor: Option<UndergroundFloorHit>,
}

fn find_cyan_arrow_centroid(
    hsv: &Mat,
    min_area: i32,
    restrict_center_half: bool,
) -> Result<Option<(f64, f64)>, String> {
    let w = hsv.cols();
    let h = hsv.rows();
    let tiers = [
        (Scalar::new(86.0, 190.0, 200.0, 0.0), Scalar::new(98.0, 255.0, 255.0, 0.0)),
        (Scalar::new(85.0, 160.0, 160.0, 0.0), Scalar::new(105.0, 255.0, 255.0, 0.0)),
    ];
    for (lo, hi) in tiers {
        let mut mask_cyan = Mat::default();
        core::in_range(hsv, &lo, &hi, &mut mask_cyan)
            .map_err(|e| format!("inRange: {e}"))?;
        if restrict_center_half {
            let y_top = h / 4;
            let y_bot = 3 * h / 4;
            let x_left = w / 4;
            let x_right = 3 * w / 4;
            if let Ok(mask_bytes) = mask_cyan.data_bytes_mut() {
                let stride = w as usize;
                for y in 0..h as usize {
                    let row = &mut mask_bytes[y * stride..(y + 1) * stride];
                    if (y as i32) < y_top || (y as i32) >= y_bot {
                        row.fill(0);
                    } else {
                        row[..x_left as usize].fill(0);
                        row[x_right as usize..].fill(0);
                    }
                }
            }
        }
        let mut labels = Mat::default();
        let mut stats = Mat::default();
        let mut centroids = Mat::default();
        let num_labels = imgproc::connected_components_with_stats(
            &mask_cyan,
            &mut labels,
            &mut stats,
            &mut centroids,
            8,
            CV_32S,
        )
        .map_err(|e| format!("CC stats: {e}"))?;
        if num_labels > 1 {
            let mut best_label = 1;
            let mut best_area = -1;
            for lbl in 1..num_labels {
                let area = *stats
                    .at_2d::<i32>(lbl, imgproc::CC_STAT_AREA)
                    .unwrap_or(&0);
                if area > best_area {
                    best_area = area;
                    best_label = lbl;
                }
            }
            if best_area >= min_area {
                let c_x = *centroids.at_2d::<f64>(best_label, 0).unwrap_or(&0.0);
                let c_y = *centroids.at_2d::<f64>(best_label, 1).unwrap_or(&0.0);
                return Ok(Some((c_x, c_y)));
            }
        }
    }
    Ok(None)
}

pub fn locator_z0_to_map_xy(x_z0: f64, y_z0: f64, origin: [f64; 2]) -> [f64; 2] {
    [
        x_z0 + LOCATOR_Z0_TILE_OFFSET_PX - origin[0],
        y_z0 + LOCATOR_Z0_TILE_OFFSET_PX - origin[1],
    ]
}

pub fn map_xy_to_locator_z0(map_x: f64, map_y: f64, origin: [f64; 2]) -> (f64, f64) {
    (
        map_x + origin[0] - LOCATOR_Z0_TILE_OFFSET_PX,
        map_y + origin[1] - LOCATOR_Z0_TILE_OFFSET_PX,
    )
}

pub fn read_image_unicode(path: &Path) -> Result<Mat, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Không đọc được ảnh {}: {e}", path.display()))?;
    if bytes.is_empty() {
        return Err("Tệp ảnh rỗng.".to_string());
    }
    let buf = Vector::<u8>::from_slice(&bytes);
    let mat = imgcodecs::imdecode(&buf, imgcodecs::IMREAD_COLOR)
        .map_err(|e| format!("Lỗi giải mã ảnh: {e}"))?;
    if mat.empty() {
        return Err("Không giải mã được tệp ảnh đầu vào.".to_string());
    }
    Ok(mat)
}

pub fn mat_from_bgr_bytes(bgr: &[u8], width: i32, height: i32) -> Result<Mat, String> {
    if width <= 0 || height <= 0 || bgr.len() < (width * height * 3) as usize {
        return Err("Dữ liệu ảnh BGR không hợp lệ.".to_string());
    }
    let mut mat = Mat::new_rows_cols_with_default(height, width, CV_8UC3, Scalar::all(0.0))
        .map_err(|e| format!("Mat alloc error: {e}"))?;
    let dst = mat.data_bytes_mut().map_err(|e| format!("Mat data_bytes_mut: {e}"))?;
    let need = (width * height * 3) as usize;
    dst[..need].copy_from_slice(&bgr[..need]);
    Ok(mat)
}

struct NpyHeader {
    descr: String,
    shape: Vec<usize>,
    data_offset: usize,
}

fn parse_npy_header(buf: &[u8]) -> Result<NpyHeader, String> {
    if buf.len() < 10 || &buf[..6] != b"\x93NUMPY" {
        return Err("Invalid NPY magic header".to_string());
    }
    let major = buf[6];
    let (header_len, header_start) = match major {
        1 => (u16::from_le_bytes([buf[8], buf[9]]) as usize, 10usize),
        2 | 3 => {
            if buf.len() < 12 {
                return Err("Truncated NPY v2 header".to_string());
            }
            (
                u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize,
                12usize,
            )
        }
        _ => return Err(format!("Unsupported NPY version {major}")),
    };
    let data_offset = header_start + header_len;
    if buf.len() < data_offset {
        return Err("Truncated NPY header payload".to_string());
    }
    let hdr_str = String::from_utf8_lossy(&buf[header_start..data_offset]);

    let descr = extract_quoted_field(&hdr_str, "'descr'")
        .or_else(|| extract_quoted_field(&hdr_str, "\"descr\""))
        .ok_or_else(|| "Missing descr in NPY header".to_string())?;
    let shape = extract_shape(&hdr_str)?;

    Ok(NpyHeader {
        descr,
        shape,
        data_offset,
    })
}

fn extract_quoted_field(hdr: &str, key: &str) -> Option<String> {
    let pos = hdr.find(key)?;
    let rest = &hdr[pos + key.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let quote = after.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let inner = &after[quote.len_utf8()..];
    let end = inner.find(quote)?;
    Some(inner[..end].to_string())
}

fn extract_shape(hdr: &str) -> Result<Vec<usize>, String> {
    let pos = hdr
        .find("'shape'")
        .or_else(|| hdr.find("\"shape\""))
        .ok_or_else(|| "Missing shape in NPY header".to_string())?;
    let rest = &hdr[pos..];
    let lp = rest.find('(').ok_or_else(|| "Missing '(' in NPY shape".to_string())?;
    let rp = rest[lp + 1..]
        .find(')')
        .ok_or_else(|| "Missing ')' in NPY shape".to_string())?;
    let inner = rest[lp + 1..lp + 1 + rp].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut dims = Vec::new();
    for tok in inner.split(',') {
        let t = tok.trim();
        if t.is_empty() {
            continue;
        }
        dims.push(
            t.parse::<usize>()
                .map_err(|e| format!("Invalid shape dim '{t}': {e}"))?,
        );
    }
    Ok(dims)
}

fn read_npy_f32_bytes(bytes: &[u8]) -> Result<(Vec<usize>, Vec<f32>), String> {
    let hdr = parse_npy_header(bytes)?;
    if hdr.descr != "<f4" && hdr.descr != "f4" {
        return Err(format!("Unsupported float32 descr: {}", hdr.descr));
    }
    let count: usize = hdr.shape.iter().copied().product::<usize>().max(1);
    let data = &bytes[hdr.data_offset..];
    if data.len() < count * 4 {
        return Err("Truncated NPY f32 payload".to_string());
    }
    let mut out = Vec::with_capacity(count);
    for chunk in data[..count * 4].chunks_exact(4) {
        out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok((hdr.shape, out))
}

fn write_npy_u8(path: &Path, rows: usize, cols: usize, data: &[u8]) -> Result<(), String> {
    let dict = format!(
        "{{'descr': '|u1', 'fortran_order': False, 'shape': ({rows}, {cols}), }}"
    );
    let mut hdr_bytes = dict.into_bytes();
    let total_unpadded = 10 + hdr_bytes.len() + 1;
    let pad = (64 - (total_unpadded % 64)) % 64;
    hdr_bytes.extend(std::iter::repeat_n(b' ', pad));
    hdr_bytes.push(b'\n');

    let mut out = Vec::with_capacity(10 + hdr_bytes.len() + data.len());
    out.extend_from_slice(b"\x93NUMPY\x01\x00");
    out.extend_from_slice(&(hdr_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&hdr_bytes);
    out.extend_from_slice(data);
    std::fs::write(path, &out).map_err(|e| format!("Write {}: {e}", path.display()))
}

fn encode_npy_f32(shape: &[usize], data: &[f32]) -> Vec<u8> {
    let shape_str = match shape.len() {
        0 => "()".to_string(),
        1 => format!("({},)", shape[0]),
        _ => {
            let parts: Vec<String> = shape.iter().map(|d| d.to_string()).collect();
            format!("({})", parts.join(", "))
        }
    };
    let dict = format!(
        "{{'descr': '<f4', 'fortran_order': False, 'shape': {shape_str}, }}"
    );
    let mut hdr_bytes = dict.into_bytes();
    let total_unpadded = 10 + hdr_bytes.len() + 1;
    let pad = (64 - (total_unpadded % 64)) % 64;
    hdr_bytes.extend(std::iter::repeat_n(b' ', pad));
    hdr_bytes.push(b'\n');

    let mut out = Vec::with_capacity(10 + hdr_bytes.len() + data.len() * 4);
    out.extend_from_slice(b"\x93NUMPY\x01\x00");
    out.extend_from_slice(&(hdr_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&hdr_bytes);
    for &v in data {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

struct AnchorPatch2x {
    x0_z1: usize,
    y0_z1: usize,
    w2: i32,
    h2: i32,
    hp2: Vec<u8>,
}

fn mat_from_u8_slice(data: &[u8], rows: i32, cols: i32) -> Result<Mat, String> {
    if rows <= 0 || cols <= 0 || data.len() < (rows * cols) as usize {
        return Err("Invalid u8 slice dimensions".to_string());
    }
    let mut mat = Mat::new_rows_cols_with_default(rows, cols, CV_8UC1, Scalar::all(0.0))
        .map_err(|e| format!("Mat u8 alloc error: {e}"))?;
    let need = (rows * cols) as usize;
    let dst = mat.data_bytes_mut().map_err(|e| format!("Mat u8 bytes_mut: {e}"))?;
    if dst.len() >= need {
        dst[..need].copy_from_slice(&data[..need]);
    } else {
        let r_us = rows as usize;
        let c_us = cols as usize;
        for r in 0..r_us {
            let row_bytes = mat.at_row_mut::<u8>(r as i32).map_err(|e| format!("at_row_mut: {e}"))?;
            row_bytes[..c_us].copy_from_slice(&data[r * c_us..(r + 1) * c_us]);
        }
    }
    Ok(mat)
}

fn mat_to_u8_vec(mat: &Mat) -> Result<Vec<u8>, String> {
    let rows = mat.rows();
    let cols = mat.cols();
    if rows <= 0 || cols <= 0 {
        return Err("Empty Mat".to_string());
    }
    let r_us = rows as usize;
    let c_us = cols as usize;
    if mat.is_continuous() {
        let bytes = mat.data_bytes().map_err(|e| format!("data_bytes: {e}"))?;
        if bytes.len() >= r_us * c_us {
            return Ok(bytes[..r_us * c_us].to_vec());
        }
    }
    let mut out = Vec::with_capacity(r_us * c_us);
    for r in 0..rows {
        let row = mat.at_row::<u8>(r).map_err(|e| format!("at_row: {e}"))?;
        out.extend_from_slice(&row[..c_us]);
    }
    Ok(out)
}

fn blur5x5_u8(src: &[u8], w: usize, h: usize) -> Vec<f32> {
    if w == 0 || h == 0 || src.len() < w * h {
        return Vec::new();
    }
    let mut horiz = vec![0.0f32; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out_row = &mut horiz[y * w..(y + 1) * w];
        for x in 0..w {
            let x_m2 = x.saturating_sub(2);
            let x_m1 = x.saturating_sub(1);
            let x_p1 = (x + 1).min(w - 1);
            let x_p2 = (x + 2).min(w - 1);
            let sum = row[x_m2] as f32
                + 4.0 * row[x_m1] as f32
                + 6.0 * row[x] as f32
                + 4.0 * row[x_p1] as f32
                + row[x_p2] as f32;
            out_row[x] = sum * (1.0 / 16.0);
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let y_m2 = y.saturating_sub(2) * w;
        let y_m1 = y.saturating_sub(1) * w;
        let y_0 = y * w;
        let y_p1 = (y + 1).min(h - 1) * w;
        let y_p2 = (y + 2).min(h - 1) * w;
        for x in 0..w {
            let sum = horiz[y_m2 + x]
                + 4.0 * horiz[y_m1 + x]
                + 6.0 * horiz[y_0 + x]
                + 4.0 * horiz[y_p1 + x]
                + horiz[y_p2 + x];
            out[y_0 + x] = sum * (1.0 / 16.0);
        }
    }
    out
}

fn highpass_u8(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let blur = blur5x5_u8(src, w, h);
    src.iter()
        .zip(blur.iter())
        .map(|(&s, &b)| ((s as f32 - b).round() + 128.0).clamp(0.0, 255.0) as u8)
        .collect()
}

fn highpass_masked_corr(patch: &[u8], tpl: &[u8], mask: &[u8], w: usize, h: usize) -> f64 {
    let n = w * h;
    if n == 0 || patch.len() < n || tpl.len() < n || mask.len() < n {
        return -1.0;
    }
    let blur_p = blur5x5_u8(patch, w, h);
    let blur_t = blur5x5_u8(tpl, w, h);
    let mut count = 0usize;
    let mut sum_p = 0.0f64;
    let mut sum_t = 0.0f64;
    for i in 0..n {
        if mask[i] > 0 {
            sum_p += patch[i] as f64 - blur_p[i] as f64;
            sum_t += tpl[i] as f64 - blur_t[i] as f64;
            count += 1;
        }
    }
    if count < 16 {
        return -1.0;
    }
    let mean_p = sum_p / count as f64;
    let mean_t = sum_t / count as f64;
    let mut num = 0.0f64;
    let mut norm_p = 0.0f64;
    let mut norm_t = 0.0f64;
    for i in 0..n {
        if mask[i] > 0 {
            let dp = (patch[i] as f64 - blur_p[i] as f64) - mean_p;
            let dt = (tpl[i] as f64 - blur_t[i] as f64) - mean_t;
            num += dp * dt;
            norm_p += dp * dp;
            norm_t += dt * dt;
        }
    }
    let denom = (norm_p * norm_t).sqrt();
    if denom < 1e-6 {
        return 0.0;
    }
    (num / denom).clamp(-1.0, 1.0)
}

pub fn collect_leaf_anchor_boxes(anchors: &[Anchor]) -> Vec<(f64, f64, f64, f64)> {
    fn walk(a: &Anchor, out: &mut Vec<(f64, f64, f64, f64)>) {
        if a.children.is_empty() {
            out.push((a.l_x, a.l_y, a.r_x, a.r_y));
        } else {
            for ch in &a.children {
                walk(ch, out);
            }
        }
    }
    let mut out = Vec::new();
    for a in anchors {
        walk(a, &mut out);
    }
    out
}

fn load_cached_anchor_boxes() -> Vec<(f64, f64, f64, f64)> {
    let Ok(bytes) = std::fs::read(anchors_cache_path()) else {
        return Vec::new();
    };
    let mut dec = GzDecoder::new(&bytes[..]);
    let mut s = String::new();
    if dec.read_to_string(&mut s).is_err() {
        return Vec::new();
    }
    let Ok(anchors) = serde_json::from_str::<Vec<Anchor>>(&s) else {
        return Vec::new();
    };
    collect_leaf_anchor_boxes(&anchors)
}

fn load_cached_underground_data() -> Option<UndergroundData> {
    let bytes = std::fs::read(point_group_cache_path()).ok()?;
    let mut dec = GzDecoder::new(&bytes[..]);
    let mut s = String::new();
    dec.read_to_string(&mut s).ok()?;
    serde_json::from_str::<UndergroundData>(&s).ok()
}

pub struct TeyvatMinimapLocator {
    // Drop flann before descriptors because OpenCV FLANN can hold a reference to the training Mat.
    flann: flann::Index,
    descriptors: Mat,
    pts: Vec<[f32; 2]>,
    sizes: Vec<f32>,
    angles: Vec<f32>,
    z1_to_z0: f64,
    map_mmap: Mmap,
    map_data_offset: usize,
    map_h: usize,
    map_w: usize,
    sift: Ptr<SIFT>,
    sift_local: Ptr<SIFT>,
    bf: Ptr<BFMatcher>,
    anchor_patches_2x: Vec<AnchorPatch2x>,
    anchor_origin: Option<[f64; 2]>,
    anchor_box_count: usize,
    odom_mask_cache: Option<(i32, i32, Mat)>,
    surface_since: Option<Instant>,
    last_city_template_miss: Option<Instant>,
    last_underground_global_miss: Option<Instant>,
    map_origin: [f64; 2],
    underground: Option<UndergroundLocator>,
}

impl TeyvatMinimapLocator {
    pub fn load(index_dir: &Path) -> Result<Self, String> {
        let meta_path = index_dir.join("index_meta.npz");
        let map_path = index_dir.join("map_z1_gray.npy");

        let meta_file =
            File::open(&meta_path).map_err(|e| format!("Không mở được {}: {e}", meta_path.display()))?;
        let mut archive =
            ZipArchive::new(meta_file).map_err(|e| format!("Lỗi đọc zip npz: {e}"))?;

        let read_entry = |arch: &mut ZipArchive<File>, name: &str| -> Result<(Vec<usize>, Vec<f32>), String> {
            let mut f = arch
                .by_name(name)
                .map_err(|e| format!("Thiếu entry {name} trong npz: {e}"))?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)
                .map_err(|e| format!("Lỗi đọc {name}: {e}"))?;
            read_npy_f32_bytes(&buf)
        };

        let (pts_shape, pts_flat) = read_entry(&mut archive, "pts.npy")?;
        if pts_shape.len() != 2 || pts_shape[1] != 2 {
            return Err(format!("Shape pts.npy không hợp lệ: {:?}", pts_shape));
        }
        let n_kp = pts_shape[0];
        let mut pts = Vec::with_capacity(n_kp);
        for chunk in pts_flat.chunks_exact(2) {
            pts.push([chunk[0], chunk[1]]);
        }

        let (_, sizes) = read_entry(&mut archive, "sizes.npy")?;
        let (_, angles) = read_entry(&mut archive, "angles.npy")?;
        let mut descriptors =
            Mat::new_rows_cols_with_default(n_kp as i32, 128, CV_32FC1, Scalar::all(0.0))
                .map_err(|e| format!("Mat descriptors error: {e}"))?;
        {
            let mut f = archive
                .by_name("descriptors.npy")
                .map_err(|e| format!("Thiếu entry descriptors.npy trong npz: {e}"))?;
            let mut prefix = [0u8; 10];
            f.read_exact(&mut prefix)
                .map_err(|e| format!("Lỗi đọc header descriptors.npy: {e}"))?;
            if &prefix[..6] != b"\x93NUMPY" {
                return Err("Invalid NPY magic header in descriptors.npy".to_string());
            }
            let major = prefix[6];
            let mut hdr_buf = prefix.to_vec();
            let hdr_len = match major {
                1 => u16::from_le_bytes([prefix[8], prefix[9]]) as usize,
                2 | 3 => {
                    let mut extra = [0u8; 2];
                    f.read_exact(&mut extra)
                        .map_err(|e| format!("Lỗi đọc v2 header descriptors.npy: {e}"))?;
                    hdr_buf.extend_from_slice(&extra);
                    u32::from_le_bytes([prefix[8], prefix[9], extra[0], extra[1]]) as usize
                }
                _ => return Err(format!("Unsupported NPY version {major} in descriptors.npy")),
            };
            let hdr_start = hdr_buf.len();
            hdr_buf.resize(hdr_start + hdr_len, 0);
            f.read_exact(&mut hdr_buf[hdr_start..])
                .map_err(|e| format!("Lỗi đọc payload header descriptors.npy: {e}"))?;
            let hdr = parse_npy_header(&hdr_buf)?;
            if hdr.descr != "<f4" && hdr.descr != "f4" {
                return Err(format!("Unsupported descriptors descr: {}", hdr.descr));
            }
            if hdr.shape.len() != 2 || hdr.shape[0] != n_kp || hdr.shape[1] != 128 {
                return Err(format!("Shape descriptors.npy không hợp lệ: {:?}", hdr.shape));
            }
            let need = n_kp * 128 * 4;
            let dst = descriptors
                .data_bytes_mut()
                .map_err(|e| format!("descriptors bytes_mut: {e}"))?;
            if dst.len() < need {
                return Err("Descriptors Mat buffer too small".to_string());
            }
            f.read_exact(&mut dst[..need])
                .map_err(|e| format!("Lỗi đọc descriptors.npy: {e}"))?;
        }
        let z1_to_z0 = read_entry(&mut archive, "z1_scale_to_z0.npy")
            .ok()
            .and_then(|(_, v)| v.first().copied())
            .unwrap_or(2.0) as f64;

        // Memory-map map_z1_gray.npy
        let map_file =
            File::open(&map_path).map_err(|e| format!("Không mở được {}: {e}", map_path.display()))?;
        let map_mmap = unsafe { Mmap::map(&map_file) }
            .map_err(|e| format!("Mmap map_z1_gray.npy lỗi: {e}"))?;
        let hdr_len = map_mmap.len().min(512);
        let map_hdr = parse_npy_header(&map_mmap[..hdr_len])?;
        if map_hdr.descr != "|u1" || map_hdr.shape.len() != 2 {
            return Err(format!(
                "Định dạng map_z1_gray.npy không hợp lệ: {} {:?}",
                map_hdr.descr, map_hdr.shape
            ));
        }
        let map_h = map_hdr.shape[0];
        let map_w = map_hdr.shape[1];

        // Load or build FLANN KD-tree index
        let flann = Self::load_or_build_flann(index_dir, &descriptors)?;

        let sift = SIFT::create(1200, 3, 0.015, 10.0, 1.6, false)
            .map_err(|e| format!("SIFT create error: {e}"))?;
        let sift_local = SIFT::create(900, 3, 0.015, 10.0, 1.6, false)
            .map_err(|e| format!("SIFT local create error: {e}"))?;
        let bf = BFMatcher::create(core::NORM_L2, false)
            .map_err(|e| format!("BFMatcher create error: {e}"))?;

        let mut loc = Self {
            flann,
            descriptors,
            pts,
            sizes,
            angles,
            z1_to_z0,
            map_mmap,
            map_data_offset: map_hdr.data_offset,
            map_h,
            map_w,
            sift,
            sift_local,
            bf,
            anchor_patches_2x: Vec::new(),
            anchor_origin: None,
            anchor_box_count: 0,
            odom_mask_cache: None,
            surface_since: None,
            last_city_template_miss: None,
            last_underground_global_miss: None,
            map_origin: DEFAULT_MAP_ORIGIN,
            underground: None,
        };
        loc.set_anchor_boxes(&load_cached_anchor_boxes(), DEFAULT_MAP_ORIGIN);
        if let Some(ug) = load_cached_underground_data() {
            loc.underground = UndergroundLocator::new(&ug);
        }
        Ok(loc)
    }

    pub fn needs_underground_rebuild(&self, floor_count: usize) -> bool {
        self.underground.as_ref().map(|u| u.floor_count()) != Some(floor_count)
    }

    pub fn set_underground_origin(&mut self, origin: [f64; 2]) {
        self.map_origin = origin;
    }

    pub fn set_underground_data(&mut self, ug: &UndergroundData, origin: [f64; 2]) {
        self.map_origin = origin;
        if self.needs_underground_rebuild(ug.floors.len()) {
            self.underground = UndergroundLocator::new(ug);
        }
    }

    pub fn set_anchor_boxes(&mut self, boxes_map_xy: &[(f64, f64, f64, f64)], origin: [f64; 2]) {
        self.map_origin = origin;
        if boxes_map_xy.is_empty() || self.z1_to_z0 <= 0.0 {
            return;
        }
        if self.anchor_origin == Some(origin)
            && self.anchor_box_count == boxes_map_xy.len()
            && !self.anchor_patches_2x.is_empty()
        {
            return;
        }
        let mut patches = Vec::with_capacity(boxes_map_xy.len());
        let pad_z1 = 48isize;
        for &(ax0, ay0, ax1, ay1) in boxes_map_xy {
            let (lx, rx) = if ax0 <= ax1 { (ax0, ax1) } else { (ax1, ax0) };
            let (ly, ry) = if ay0 <= ay1 { (ay0, ay1) } else { (ay1, ay0) };
            let x0 = (((lx + origin[0] - LOCATOR_Z0_TILE_OFFSET_PX) / self.z1_to_z0).floor()
                as isize
                - pad_z1)
                .clamp(0, self.map_w as isize) as usize;
            let x1 = (((rx + origin[0] - LOCATOR_Z0_TILE_OFFSET_PX) / self.z1_to_z0).ceil()
                as isize
                + pad_z1)
                .clamp(0, self.map_w as isize) as usize;
            let y0 = (((ly + origin[1] - LOCATOR_Z0_TILE_OFFSET_PX) / self.z1_to_z0).floor()
                as isize
                - pad_z1)
                .clamp(0, self.map_h as isize) as usize;
            let y1 = (((ry + origin[1] - LOCATOR_Z0_TILE_OFFSET_PX) / self.z1_to_z0).ceil()
                as isize
                + pad_z1)
                .clamp(0, self.map_h as isize) as usize;
            let pw = x1.saturating_sub(x0);
            let ph = y1.saturating_sub(y0);
            if pw < 64 || ph < 64 {
                continue;
            }
            let Ok(patch) = self.read_map_patch(x0, y0, x1, y1) else {
                continue;
            };
            let mut max_val = 0.0;
            let _ = core::min_max_loc(
                &patch,
                None,
                Some(&mut max_val),
                None,
                None,
                &core::no_array(),
            );
            if max_val <= 5.0 {
                continue;
            }
            let w2 = (pw / 2) as i32;
            let h2 = (ph / 2) as i32;
            if w2 < 24 || h2 < 24 {
                continue;
            }
            let mut p2 = Mat::default();
            if imgproc::resize(
                &patch,
                &mut p2,
                Size::new(w2, h2),
                0.0,
                0.0,
                imgproc::INTER_AREA,
            )
            .is_err()
            {
                continue;
            }
            let Ok(p2_bytes) = mat_to_u8_vec(&p2) else {
                continue;
            };
            let hp2 = highpass_u8(&p2_bytes, w2 as usize, h2 as usize);
            patches.push(AnchorPatch2x {
                x0_z1: x0,
                y0_z1: y0,
                w2,
                h2,
                hp2,
            });
        }
        if !patches.is_empty() {
            self.anchor_patches_2x = patches;
            self.anchor_origin = Some(origin);
            self.anchor_box_count = boxes_map_xy.len();
        }
    }

    fn load_or_build_flann(index_dir: &Path, descriptors: &Mat) -> Result<flann::Index, String> {
        for name in ["flann_rs.index", "flann.index"] {
            let p = index_dir.join(name);
            if p.is_file() {
                if let Ok(mut idx) = flann::Index::default() {
                    if idx.load(descriptors, &*p.to_string_lossy()).unwrap_or(false) {
                        return Ok(idx);
                    }
                }
            }
        }
        let kd = flann::KDTreeIndexParams::new(4)
            .map_err(|e| format!("KDTreeIndexParams error: {e}"))?;
        let params: flann::IndexParams = kd.into();
        let idx = flann::Index::new(
            descriptors,
            &params,
            flann::flann_distance_t::FLANN_DIST_EUCLIDEAN,
        )
        .map_err(|e| format!("FLANN Index::new error: {e}"))?;
        let save_dir = if index_dir.is_dir() {
            index_dir.to_path_buf()
        } else {
            default_cache_index_dir()
        };
        let _ = idx.save(&*save_dir.join("flann_rs.index").to_string_lossy());
        Ok(idx)
    }

    pub fn keypoint_count(&self) -> usize {
        self.pts.len()
    }

    fn read_map_patch(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Result<Mat, String> {
        let pw = x1 - x0;
        let ph = y1 - y0;
        let mut patch = Mat::new_rows_cols_with_default(ph as i32, pw as i32, CV_8UC1, Scalar::all(0.0))
            .map_err(|e| format!("Patch alloc error: {e}"))?;
        let dst = patch.data_bytes_mut().map_err(|e| format!("Patch bytes_mut: {e}"))?;
        for row in 0..ph {
            let src_start = self.map_data_offset + (y0 + row) * self.map_w + x0;
            let src_end = src_start + pw;
            let dst_start = row * pw;
            dst[dst_start..dst_start + pw].copy_from_slice(&self.map_mmap[src_start..src_end]);
        }
        Ok(patch)
    }

    pub fn extract_minimap(
        img_bgr: &Mat,
        full_size: Option<(i32, i32)>,
    ) -> Result<ExtractedMinimap, String> {
        let w = img_bgr.cols();
        let h = img_bgr.rows();
        if w < 48 || h < 48 {
            return Err("Ảnh đầu vào quá nhỏ.".to_string());
        }

        let (cx, cy, r_in, mode, has_cyan_arrow) = if full_size.is_some() || (w >= 640 && h >= 360) {
            let (fw, fh) = full_size.unwrap_or((w, h));
            let s = (fw as f64 / HUD_REF_W).min(fh as f64 / HUD_REF_H);
            let mut cx = (HUD_CX * s).round() as i32;
            let mut cy = (HUD_CY * s).round() as i32;
            let r_est = ((HUD_RADIUS * s).round() as i32).max(24);
            let pad = ((12.0 * s).round() as i32).max(6);
            let mut found_arrow = false;

            let x0 = (cx - pad).max(0);
            let y0 = (cy - pad).max(0);
            let x1 = (cx + pad).min(w);
            let y1 = (cy + pad).min(h);
            if x1 > x0 && y1 > y0 {
                let roi = Mat::roi(img_bgr, Rect::new(x0, y0, x1 - x0, y1 - y0))
                    .map_err(|e| format!("ROI error: {e}"))?;
                let mut sub_hsv = Mat::default();
                imgproc::cvt_color(
                    &roi,
                    &mut sub_hsv,
                    imgproc::COLOR_BGR2HSV,
                    0,
                    AlgorithmHint::ALGO_HINT_DEFAULT,
                )
                .map_err(|e| format!("cvtColor HSV: {e}"))?;
                if let Some((c_x, c_y)) = find_cyan_arrow_centroid(&sub_hsv, 5, false)? {
                    found_arrow = true;
                    cx = x0 + c_x.round() as i32;
                    cy = y0 + c_y.round() as i32;
                }
            }
            let r_in = r_est.min(cx).min(cy).min(w - cx).min(h - cy);
            (cx, cy, r_in, "fullscreen_hud".to_string(), found_arrow)
        } else {
            let mut hsv = Mat::default();
            imgproc::cvt_color(
                img_bgr,
                &mut hsv,
                imgproc::COLOR_BGR2HSV,
                0,
                AlgorithmHint::ALGO_HINT_DEFAULT,
            )
            .map_err(|e| format!("cvtColor HSV: {e}"))?;
            let mut cx = w / 2;
            let mut cy = h / 2;
            let mut found_arrow = false;
            if let Some((c_x, c_y)) = find_cyan_arrow_centroid(&hsv, 10, true)? {
                found_arrow = true;
                cx = c_x.round() as i32;
                cy = c_y.round() as i32;
            }
            let r_in = NORM_RADIUS.min(cx).min(cy).min(w - cx).min(h - cy);
            (cx, cy, r_in, "cropped_minimap".to_string(), found_arrow)
        };

        if r_in < 24 {
            return Err(format!(
                "Không tìm thấy vùng minimap hợp lệ (tâm ({cx}, {cy}), bán kính {r_in})."
            ));
        }

        let crop_roi = Mat::roi(
            img_bgr,
            Rect::new(cx - r_in, cy - r_in, 2 * r_in, 2 * r_in),
        )
        .map_err(|e| format!("Crop ROI error: {e}"))?;
        let (crop, r) = if r_in < NORM_RADIUS {
            let mut resized = Mat::default();
            imgproc::resize(
                &crop_roi,
                &mut resized,
                Size::new(2 * NORM_RADIUS, 2 * NORM_RADIUS),
                0.0,
                0.0,
                imgproc::INTER_CUBIC,
            )
            .map_err(|e| format!("Resize error: {e}"))?;
            (resized, NORM_RADIUS)
        } else {
            (crop_roi.try_clone().map_err(|e| format!("Clone crop: {e}"))?, r_in)
        };
        let crop = if crop.is_continuous() {
            crop
        } else {
            crop.try_clone().map_err(|e| format!("Clone contiguous crop: {e}"))?
        };

        let side = (2 * r) as usize;
        let mut crop_gray = Mat::new_rows_cols_with_default(side as i32, side as i32, CV_8UC1, Scalar::all(0.0))
            .map_err(|e| format!("Gray alloc error: {e}"))?;
        let mut mask_u8 = Mat::new_rows_cols_with_default(side as i32, side as i32, CV_8UC1, Scalar::all(0.0))
            .map_err(|e| format!("Mask alloc error: {e}"))?;
        let r_arrow = (0.21 * r as f64).round().max(12.0) as i32;
        let r_outer2 = (r - 2) * (r - 2);
        let r_arrow2 = r_arrow * r_arrow;

        let bgr_bytes = crop.data_bytes().map_err(|e| format!("bgr bytes: {e}"))?;
        let gray_bytes = crop_gray.data_bytes_mut().map_err(|e| format!("gray bytes: {e}"))?;
        let mask_bytes = mask_u8.data_bytes_mut().map_err(|e| format!("mask bytes: {e}"))?;

        for y in 0..side {
            let dy = y as i32 - r;
            let dy2 = dy * dy;
            for x in 0..side {
                let dx = x as i32 - r;
                let dist2 = dx * dx + dy2;
                let idx = y * side + x;
                let b_off = idx * 3;
                let b = bgr_bytes[b_off];
                let g = bgr_bytes[b_off + 1];
                let r_ch = bgr_bytes[b_off + 2];
                gray_bytes[idx] =
                    ((29u32 * b as u32 + 150u32 * g as u32 + 77u32 * r_ch as u32 + 128) >> 8) as u8;
                let v = b.max(g).max(r_ch);
                let mn = b.min(g).min(r_ch);
                let not_white = !(v > 235 && ((v - mn) as u32) * 255 < 28 * (v as u32));
                mask_bytes[idx] = if dist2 <= r_outer2 && dist2 >= r_arrow2 && not_white {
                    255
                } else {
                    0
                };
            }
        }

        Ok(ExtractedMinimap {
            crop_gray,
            mask_u8,
            center: (cx, cy),
            r_in,
            r,
            mode,
            has_cyan_arrow,
        })
    }

    pub fn extract_minimap_and_mask(
        img_bgr: &Mat,
        full_size: Option<(i32, i32)>,
    ) -> Result<(Mat, Mat, (i32, i32), i32, i32, String), String> {
        let ex = Self::extract_minimap(img_bgr, full_size)?;
        Ok((ex.crop_gray, ex.mask_u8, ex.center, ex.r_in, ex.r, ex.mode))
    }

    fn fit_similarity_pair(
        q0: [f32; 2],
        q1: [f32; 2],
        m0: [f32; 2],
        m1: [f32; 2],
        scale_min: f64,
        scale_max: f64,
    ) -> Option<(f64, f64, f64, f64)> {
        let dqx = (q1[0] - q0[0]) as f64;
        let dqy = (q1[1] - q0[1]) as f64;
        let denom = dqx * dqx + dqy * dqy;
        if denom < 4.0 {
            return None;
        }
        let dmx = (m1[0] - m0[0]) as f64;
        let dmy = (m1[1] - m0[1]) as f64;
        let a = (dqx * dmx + dqy * dmy) / denom;
        let b = (dqx * dmy - dqy * dmx) / denom;
        let scale = a.hypot(b);
        let angle_deg = b.atan2(a).to_degrees();
        if angle_deg.abs() >= 8.0 || !(scale_min..=scale_max).contains(&scale) {
            return None;
        }
        let tx = m0[0] as f64 - (a * q0[0] as f64 - b * q0[1] as f64);
        let ty = m0[1] as f64 - (b * q0[0] as f64 + a * q0[1] as f64);
        Some((a, b, tx, ty))
    }

    pub(crate) fn fit_affine_candidate(
        sub_q: &[[f32; 2]],
        sub_m: &[[f32; 2]],
        rf: f64,
        reproj_thr: f64,
        scale_min: f64,
        scale_max: f64,
    ) -> Option<(usize, f64, f64, f64, f64, f64)> {
        let n = sub_q.len();
        if n < 4 || n != sub_m.len() {
            return None;
        }
        let thr2 = reproj_thr * reproj_thr;
        let mut best_cnt = 0usize;
        let mut best_err_sum = f64::INFINITY;
        let mut best_model: Option<(f64, f64, f64, f64)> = None;

        let mut eval_model = |a: f64, b: f64, tx: f64, ty: f64| {
            let mut cnt = 0usize;
            let mut err_sum = 0.0f64;
            for k in 0..n {
                let qx = sub_q[k][0] as f64;
                let qy = sub_q[k][1] as f64;
                let px = a * qx - b * qy + tx;
                let py = b * qx + a * qy + ty;
                let dx = px - sub_m[k][0] as f64;
                let dy = py - sub_m[k][1] as f64;
                let d2 = dx * dx + dy * dy;
                if d2 <= thr2 {
                    cnt += 1;
                    err_sum += d2.sqrt();
                }
            }
            if cnt >= 4 && (cnt > best_cnt || (cnt == best_cnt && err_sum < best_err_sum)) {
                best_cnt = cnt;
                best_err_sum = err_sum;
                best_model = Some((a, b, tx, ty));
            }
        };

        if n <= 28 {
            for i in 0..n {
                for j in (i + 1)..n {
                    if let Some((a, b, tx, ty)) = Self::fit_similarity_pair(
                        sub_q[i],
                        sub_q[j],
                        sub_m[i],
                        sub_m[j],
                        scale_min,
                        scale_max,
                    ) {
                        eval_model(a, b, tx, ty);
                    }
                }
            }
        } else {
            let mut rng: u64 = 0x9E3779B97F4A7C15 ^ (n as u64);
            for _ in 0..450 {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let i = ((rng >> 32) as usize) % n;
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let j = ((rng >> 32) as usize) % n;
                if i == j {
                    continue;
                }
                if let Some((a, b, tx, ty)) = Self::fit_similarity_pair(
                    sub_q[i],
                    sub_q[j],
                    sub_m[i],
                    sub_m[j],
                    scale_min,
                    scale_max,
                ) {
                    eval_model(a, b, tx, ty);
                }
            }
        }

        let (a0, b0, tx0, ty0) = best_model?;

        // Refit closed-form 2D similarity on consensus inliers
        let mut inlier_idx = Vec::with_capacity(best_cnt);
        let mut qmx = 0.0f64;
        let mut qmy = 0.0f64;
        let mut mmx = 0.0f64;
        let mut mmy = 0.0f64;
        for k in 0..n {
            let qx = sub_q[k][0] as f64;
            let qy = sub_q[k][1] as f64;
            let px = a0 * qx - b0 * qy + tx0;
            let py = b0 * qx + a0 * qy + ty0;
            let dx = px - sub_m[k][0] as f64;
            let dy = py - sub_m[k][1] as f64;
            if dx * dx + dy * dy <= thr2 {
                inlier_idx.push(k);
                qmx += qx;
                qmy += qy;
                mmx += sub_m[k][0] as f64;
                mmy += sub_m[k][1] as f64;
            }
        }
        let nin = inlier_idx.len();
        if nin < 4 {
            return None;
        }
        let inv = 1.0 / nin as f64;
        qmx *= inv;
        qmy *= inv;
        mmx *= inv;
        mmy *= inv;

        let mut denom = 0.0f64;
        let mut num_a = 0.0f64;
        let mut num_b = 0.0f64;
        for &k in &inlier_idx {
            let dqx = sub_q[k][0] as f64 - qmx;
            let dqy = sub_q[k][1] as f64 - qmy;
            let dmx = sub_m[k][0] as f64 - mmx;
            let dmy = sub_m[k][1] as f64 - mmy;
            denom += dqx * dqx + dqy * dqy;
            num_a += dqx * dmx + dqy * dmy;
            num_b += dqx * dmy - dqy * dmx;
        }
        if denom < 1e-6 {
            return None;
        }
        let a = num_a / denom;
        let b = num_b / denom;
        let tx = mmx - (a * qmx - b * qmy);
        let ty = mmy - (b * qmx + a * qmy);

        let scale_z1 = a.hypot(b);
        let angle_deg = b.atan2(a).to_degrees();
        if angle_deg.abs() >= 8.0 || !(scale_min..=scale_max).contains(&scale_z1) {
            return None;
        }

        let mut err_sum = 0.0f64;
        for &k in &inlier_idx {
            let qx = sub_q[k][0] as f64;
            let qy = sub_q[k][1] as f64;
            let px = a * qx - b * qy + tx;
            let py = b * qx + a * qy + ty;
            let dx = px - sub_m[k][0] as f64;
            let dy = py - sub_m[k][1] as f64;
            err_sum += (dx * dx + dy * dy).sqrt();
        }
        let err = err_sum * inv;
        let cx_z1 = a * rf - b * rf + tx;
        let cy_z1 = b * rf + a * rf + ty;
        Some((nin, -err, cx_z1, cy_z1, scale_z1, angle_deg))
    }

    fn build_result(
        &self,
        fit: (usize, f64, f64, f64, f64, f64),
        n_cand: usize,
        stage: &str,
        cx: i32,
        cy: i32,
        r_in: i32,
        r: i32,
        mode: String,
        timings: LocateTimings,
        elapsed_ms: f64,
    ) -> LocateResult {
        let (nin, neg_err, x_z1, y_z1, scale_z1, angle_deg) = fit;
        let scale_z0 = scale_z1 * self.z1_to_z0;
        LocateResult {
            x_z1,
            y_z1,
            x_z0: x_z1 * self.z1_to_z0,
            y_z0: y_z1 * self.z1_to_z0,
            scale_z1,
            scale_z0,
            angle_deg,
            inliers: nin,
            total_candidates: n_cand,
            reproj_err: -neg_err,
            minimap_center: (cx, cy),
            minimap_radius: r_in,
            footprint_radius_z0: r as f64 * scale_z0,
            crop_mode: mode,
            stage: stage.to_string(),
            elapsed_ms,
            timings,
            underground_floor: None,
        }
    }

    pub(crate) fn scan_template_peak(
        res: &Mat,
        excl_rad: i32,
    ) -> Result<Option<(f64, f64, f64, f64, i32, i32)>, String> {
        #[inline]
        fn sanitize_f32(v: f32) -> f64 {
            let vf = v as f64;
            if vf.is_finite() && (-1.001..=1.001).contains(&vf) {
                vf
            } else {
                -1.0
            }
        }

        let rows = res.rows();
        let cols = res.cols();
        if rows <= 0 || cols <= 0 {
            return Ok(None);
        }
        let mut best_val = f64::NEG_INFINITY;
        let mut best_x = 0i32;
        let mut best_y = 0i32;

        for y in 0..rows {
            let row = res.at_row::<f32>(y).map_err(|e| format!("res at_row: {e}"))?;
            for (x, &raw) in row.iter().take(cols as usize).enumerate() {
                let sv = sanitize_f32(raw);
                if sv > best_val {
                    best_val = sv;
                    best_x = x as i32;
                    best_y = y;
                }
            }
        }

        if !best_val.is_finite() || best_val <= -0.999 {
            return Ok(None);
        }

        let mut second_val = -1.0f64;
        for y in 0..rows {
            let row = res.at_row::<f32>(y).map_err(|e| format!("res at_row2: {e}"))?;
            let in_y = (y - best_y).abs() <= excl_rad;
            for (x, &raw) in row.iter().take(cols as usize).enumerate() {
                if in_y && (x as i32 - best_x).abs() <= excl_rad {
                    continue;
                }
                let sv = sanitize_f32(raw);
                if sv > second_val {
                    second_val = sv;
                }
            }
        }

        let best_row = res.at_row::<f32>(best_y).map_err(|e| format!("res best_row: {e}"))?;
        let mut sub_x = best_x as f64;
        if best_x > 0 && best_x + 1 < cols {
            let bx = best_x as usize;
            let l = sanitize_f32(best_row[bx - 1]);
            let c = sanitize_f32(best_row[bx]);
            let r = sanitize_f32(best_row[bx + 1]);
            let denom = l - 2.0 * c + r;
            if denom.abs() > 1e-6 && denom < 0.0 {
                sub_x += (0.5 * (l - r) / denom).clamp(-0.5, 0.5);
            }
        }
        let mut sub_y = best_y as f64;
        if best_y > 0 && best_y + 1 < rows {
            let bx = best_x as usize;
            let up_row = res.at_row::<f32>(best_y - 1).map_err(|e| format!("res up_row: {e}"))?;
            let dn_row = res.at_row::<f32>(best_y + 1).map_err(|e| format!("res dn_row: {e}"))?;
            let u = sanitize_f32(up_row[bx]);
            let c = sanitize_f32(best_row[bx]);
            let d = sanitize_f32(dn_row[bx]);
            let denom = u - 2.0 * c + d;
            if denom.abs() > 1e-6 && denom < 0.0 {
                sub_y += (0.5 * (u - d) / denom).clamp(-0.5, 0.5);
            }
        }

        Ok(Some((best_val, second_val, sub_x, sub_y, best_x, best_y)))
    }

    fn verify_template_score(
        &self,
        crop_gray: &Mat,
        mask_u8: &Mat,
        x_z1: f64,
        y_z1: f64,
        scale_z1: f64,
    ) -> Result<f64, String> {
        if !(0.15..=2.5).contains(&scale_z1) {
            return Ok(-1.0);
        }
        let nw = ((crop_gray.cols() as f64 * scale_z1).round() as i32).max(16);
        let nh = ((crop_gray.rows() as f64 * scale_z1).round() as i32).max(16);
        let mut tq = Mat::default();
        imgproc::resize(
            crop_gray,
            &mut tq,
            Size::new(nw, nh),
            0.0,
            0.0,
            imgproc::INTER_AREA,
        )
        .map_err(|e| format!("verify resize q: {e}"))?;
        let mut tm = Mat::default();
        imgproc::resize(
            mask_u8,
            &mut tm,
            Size::new(nw, nh),
            0.0,
            0.0,
            imgproc::INTER_NEAREST,
        )
        .map_err(|e| format!("verify resize m: {e}"))?;

        let cx1 = x_z1.round() as isize;
        let cy1 = y_z1.round() as isize;
        let rad = 6isize;
        let x0 = (cx1 - (nw as isize) / 2 - rad).max(0) as usize;
        let y0 = (cy1 - (nh as isize) / 2 - rad).max(0) as usize;
        let x1 = (cx1 + (nw as isize) / 2 + rad).min(self.map_w as isize).max(0) as usize;
        let y1 = (cy1 + (nh as isize) / 2 + rad).min(self.map_h as isize).max(0) as usize;
        if x1.saturating_sub(x0) < nw as usize || y1.saturating_sub(y0) < nh as usize {
            return Ok(-1.0);
        }
        let patch = self.read_map_patch(x0, y0, x1, y1)?;
        let mut res = Mat::default();
        imgproc::match_template(&patch, &tq, &mut res, imgproc::TM_CCOEFF_NORMED, &tm)
            .map_err(|e| format!("verify match_template: {e}"))?;
        Ok(Self::scan_template_peak(&res, 4)?.map(|p| p.0).unwrap_or(-1.0))
    }

    pub fn locate_global(
        &mut self,
        img_bgr: &Mat,
        checks: i32,
        full_size: Option<(i32, i32)>,
    ) -> Result<Option<LocateResult>, String> {
        let t0 = Instant::now();
        let ex = Self::extract_minimap(img_bgr, full_size)?;
        let prep_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Some(mut res) = self.locate_global_extracted(&ex, checks)? {
            res.timings.preprocess_ms += prep_ms;
            res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            return Ok(Some(res));
        }
        Ok(None)
    }

    pub fn locate_global_extracted(
        &mut self,
        ex: &ExtractedMinimap,
        checks: i32,
    ) -> Result<Option<LocateResult>, String> {
        self.locate_global_extracted_inner(ex, checks, true, true)
    }

    fn build_underground_result(
        &self,
        ex: &ExtractedMinimap,
        map_x: f64,
        map_y: f64,
        scale_z0: f64,
        angle_deg: f64,
        inliers: usize,
        total_candidates: usize,
        reproj_err: f64,
        stage: &str,
        elapsed_ms: f64,
        hit: UndergroundFloorHit,
    ) -> LocateResult {
        let (x_z0, y_z0) = map_xy_to_locator_z0(map_x, map_y, self.map_origin);
        let z1_to_z0 = self.z1_to_z0.max(1e-6);
        LocateResult {
            x_z1: x_z0 / z1_to_z0,
            y_z1: y_z0 / z1_to_z0,
            x_z0,
            y_z0,
            scale_z1: scale_z0 / z1_to_z0,
            scale_z0,
            angle_deg,
            inliers,
            total_candidates,
            reproj_err,
            minimap_center: ex.center,
            minimap_radius: ex.r_in,
            footprint_radius_z0: ex.r as f64 * scale_z0,
            crop_mode: ex.mode.clone(),
            stage: stage.to_string(),
            elapsed_ms,
            timings: LocateTimings {
                preprocess_ms: 0.0,
                sift_ms: 0.0,
                flann_ms: 0.0,
                voting_ransac_ms: elapsed_ms,
            },
            underground_floor: Some(hit),
        }
    }

    fn locate_global_extracted_inner(
        &mut self,
        ex: &ExtractedMinimap,
        checks: i32,
        allow_city_template: bool,
        allow_underground: bool,
    ) -> Result<Option<LocateResult>, String> {
        if let Some(res) = self.locate_global_pass(ex, 1.0, checks, "")? {
            self.last_city_template_miss = None;
            self.last_underground_global_miss = None;
            return Ok(Some(res));
        }
        if let Some(res) = self.locate_global_pass(ex, 0.45, checks, "_city")? {
            self.last_city_template_miss = None;
            self.last_underground_global_miss = None;
            return Ok(Some(res));
        }
        if allow_underground {
            if let Some(ref mut ug) = self.underground {
                let t_ug = Instant::now();
                if let Some((mx, my, sc_z0, ang, inl, n_cand, err, hit)) =
                    ug.locate_global(ex, checks)?
                {
                    let elapsed_ms = t_ug.elapsed().as_secs_f64() * 1000.0;
                    self.last_city_template_miss = None;
                    self.last_underground_global_miss = None;
                    return Ok(Some(self.build_underground_result(
                        ex,
                        mx,
                        my,
                        sc_z0,
                        ang,
                        inl,
                        n_cand,
                        err,
                        "global_underground_sift",
                        elapsed_ms,
                        hit,
                    )));
                }
                if ex.has_cyan_arrow {
                    self.last_underground_global_miss = Some(Instant::now());
                }
            }
        }
        if allow_city_template {
            if let Some(res) = self.locate_global_city_template(ex)? {
                self.last_city_template_miss = None;
                return Ok(Some(res));
            }
            if ex.has_cyan_arrow && !self.anchor_patches_2x.is_empty() {
                self.last_city_template_miss = Some(Instant::now());
            }
        }
        Ok(None)
    }

    fn locate_global_city_template(
        &self,
        ex: &ExtractedMinimap,
    ) -> Result<Option<LocateResult>, String> {
        if self.anchor_patches_2x.is_empty() || !ex.has_cyan_arrow {
            return Ok(None);
        }
        let t0 = Instant::now();
        let n_threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 8))
            .unwrap_or(4)
            .min(self.anchor_patches_2x.len().max(1));
        let diam_crop = (2 * ex.r).max(1) as f64;

        for &nw2 in &[24i32, 22i32, 26i32] {
            let mut q2_mat = Mat::default();
            imgproc::resize(
                &ex.crop_gray,
                &mut q2_mat,
                Size::new(nw2, nw2),
                0.0,
                0.0,
                imgproc::INTER_AREA,
            )
            .map_err(|e| format!("city tpl resize q2: {e}"))?;
            let q2_bytes = mat_to_u8_vec(&q2_mat)?;
            let tq2_hp = highpass_u8(&q2_bytes, nw2 as usize, nw2 as usize);

            let mut m2_mat = Mat::default();
            imgproc::resize(
                &ex.mask_u8,
                &mut m2_mat,
                Size::new(nw2, nw2),
                0.0,
                0.0,
                imgproc::INTER_NEAREST,
            )
            .map_err(|e| format!("city tpl resize m2: {e}"))?;
            let tm2_bytes = mat_to_u8_vec(&m2_mat)?;

            let patches = &self.anchor_patches_2x;
            let chunk_size = (patches.len() + n_threads - 1) / n_threads;
            let mut coarse_cands: Vec<(f64, f64, f64)> = Vec::new();
            let mut thread_err: Option<String> = None;

            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(n_threads);
                for chunk in patches.chunks(chunk_size) {
                    let tq2_ref = &tq2_hp;
                    let tm2_ref = &tm2_bytes;
                    handles.push(s.spawn(move || -> Result<Vec<(f64, f64, f64)>, String> {
                        let tq2_local = mat_from_u8_slice(tq2_ref, nw2, nw2)?;
                        let tm2_local = mat_from_u8_slice(tm2_ref, nw2, nw2)?;
                        let mut out = Vec::with_capacity(chunk.len());
                        let mut res = Mat::default();
                        for ap in chunk {
                            if ap.w2 < nw2 || ap.h2 < nw2 {
                                continue;
                            }
                            let p2_local = mat_from_u8_slice(&ap.hp2, ap.h2, ap.w2)?;
                            imgproc::match_template(
                                &p2_local,
                                &tq2_local,
                                &mut res,
                                imgproc::TM_CCOEFF_NORMED,
                                &tm2_local,
                            )
                            .map_err(|e| format!("city coarse match_template: {e}"))?;
                            if let Some((bval, _, sub_x, sub_y, _, _)) =
                                Self::scan_template_peak(&res, 6)?
                            {
                                let cx1 = ap.x0_z1 as f64 + (sub_x + nw2 as f64 * 0.5) * 2.0;
                                let cy1 = ap.y0_z1 as f64 + (sub_y + nw2 as f64 * 0.5) * 2.0;
                                out.push((bval, cx1, cy1));
                            }
                        }
                        Ok(out)
                    }));
                }
                for h in handles {
                    match h.join() {
                        Ok(Ok(v)) => coarse_cands.extend(v),
                        Ok(Err(e)) => {
                            if thread_err.is_none() {
                                thread_err = Some(e);
                            }
                        }
                        Err(_) => {
                            crate::log_error!("locator", "city coarse worker thread panicked");
                            if thread_err.is_none() {
                                thread_err = Some("city coarse worker panicked".to_string());
                            }
                        }
                    }
                }
            });
            if let Some(e) = thread_err {
                return Err(e);
            }

            coarse_cands.sort_by(|a, b| b.0.total_cmp(&a.0));
            if coarse_cands.first().map(|c| c.0).unwrap_or(-1.0) < 0.40 {
                continue;
            }

            let mut dedup_coarse: Vec<(f64, f64, f64)> = Vec::new();
            for &(score, cx1, cy1) in &coarse_cands {
                if dedup_coarse
                    .iter()
                    .all(|&(_, dx, dy)| (cx1 - dx).powi(2) + (cy1 - dy).powi(2) > 24.0 * 24.0)
                {
                    dedup_coarse.push((score, cx1, cy1));
                    if dedup_coarse.len() >= 12 {
                        break;
                    }
                }
            }

            let base_sc = ((nw2 as f64 * 2.0) / diam_crop).clamp(0.16, 0.55);
            let fine_scales = [
                (base_sc * 0.93).clamp(0.16, 0.55),
                base_sc,
                (base_sc * 1.07).clamp(0.16, 0.55),
            ];

            // (combined, ncc, hp_corr, sc, x_z1, y_z1)
            let mut refined: Vec<(f64, f64, f64, f64, f64, f64)> = Vec::new();
            for &(_, cx1, cy1) in &dedup_coarse {
                let mut best_cand: Option<(f64, f64, f64, f64, f64, f64)> = None;
                let cx_i = cx1.round() as isize;
                let cy_i = cy1.round() as isize;
                for &sc in &fine_scales {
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
                    .map_err(|e| format!("city fine resize q: {e}"))?;
                    let mut tm = Mat::default();
                    imgproc::resize(
                        &ex.mask_u8,
                        &mut tm,
                        Size::new(nw, nh),
                        0.0,
                        0.0,
                        imgproc::INTER_NEAREST,
                    )
                    .map_err(|e| format!("city fine resize m: {e}"))?;

                    let rad = 12isize;
                    let px0 = (cx_i - (nw as isize) / 2 - rad).max(0) as usize;
                    let py0 = (cy_i - (nh as isize) / 2 - rad).max(0) as usize;
                    let px1 = (cx_i + (nw as isize) / 2 + rad).min(self.map_w as isize).max(0) as usize;
                    let py1 = (cy_i + (nh as isize) / 2 + rad).min(self.map_h as isize).max(0) as usize;
                    if px1.saturating_sub(px0) < nw as usize || py1.saturating_sub(py0) < nh as usize {
                        continue;
                    }
                    let patch = self.read_map_patch(px0, py0, px1, py1)?;
                    let mut res = Mat::default();
                    imgproc::match_template(&patch, &tq, &mut res, imgproc::TM_CCOEFF_NORMED, &tm)
                        .map_err(|e| format!("city fine match_template: {e}"))?;
                    if let Some((bval, _, sub_x, sub_y, best_x, best_y)) =
                        Self::scan_template_peak(&res, 6)?
                    {
                        let rx0 = best_x.clamp(0, patch.cols() - nw);
                        let ry0 = best_y.clamp(0, patch.rows() - nh);
                        let matched_roi = Mat::roi(&patch, Rect::new(rx0, ry0, nw, nh))
                            .map_err(|e| format!("city matched roi: {e}"))?;
                        let matched_mat = matched_roi
                            .try_clone()
                            .map_err(|e| format!("city matched clone: {e}"))?;
                        let mp_bytes = mat_to_u8_vec(&matched_mat)?;
                        let qp_bytes = mat_to_u8_vec(&tq)?;
                        let mk_bytes = mat_to_u8_vec(&tm)?;
                        let hp_corr =
                            highpass_masked_corr(&mp_bytes, &qp_bytes, &mk_bytes, nw as usize, nh as usize);
                        let combined = bval + 0.6 * hp_corr;
                        let x_z1 = px0 as f64 + sub_x + nw as f64 * 0.5;
                        let y_z1 = py0 as f64 + sub_y + nh as f64 * 0.5;
                        let better = match best_cand {
                            None => true,
                            Some((cur_comb, _, _, _, _, _)) => combined > cur_comb,
                        };
                        if better {
                            best_cand = Some((combined, bval, hp_corr, sc, x_z1, y_z1));
                        }
                    }
                }
                if let Some(c) = best_cand {
                    refined.push(c);
                }
            }

            refined.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut dedup_refined: Vec<(f64, f64, f64, f64, f64, f64)> = Vec::new();
            for item in refined {
                if dedup_refined
                    .iter()
                    .all(|d| (item.4 - d.4).powi(2) + (item.5 - d.5).powi(2) > 24.0 * 24.0)
                {
                    dedup_refined.push(item);
                }
            }

            if let Some(&(_, ncc1, hp1, sc1, x_z1, y_z1)) = dedup_refined.first() {
                let (ncc2, hp2) = dedup_refined
                    .get(1)
                    .map(|c| (c.1, c.2))
                    .unwrap_or((0.0, 0.0));
                let accepted = ncc1 >= 0.60
                    && hp1 >= 0.35
                    && ((hp1 >= 0.50 && (hp1 - hp2) >= 0.18)
                        || ((ncc1 - ncc2) >= 0.10 && (hp1 - hp2) >= 0.12));
                if accepted {
                    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                    let scale_z0 = sc1 * self.z1_to_z0;
                    return Ok(Some(LocateResult {
                        x_z1,
                        y_z1,
                        x_z0: x_z1 * self.z1_to_z0,
                        y_z0: y_z1 * self.z1_to_z0,
                        scale_z1: sc1,
                        scale_z0,
                        angle_deg: 0.0,
                        inliers: (ncc1 * 100.0).round() as usize,
                        total_candidates: 100,
                        reproj_err: (1.0 - ncc1).max(0.0),
                        minimap_center: ex.center,
                        minimap_radius: ex.r_in,
                        footprint_radius_z0: ex.r as f64 * scale_z0,
                        crop_mode: ex.mode.clone(),
                        stage: "global_city_template".to_string(),
                        elapsed_ms,
                        timings: LocateTimings {
                            preprocess_ms: 0.0,
                            sift_ms: 0.0,
                            flann_ms: 0.0,
                            voting_ransac_ms: elapsed_ms,
                        },
                        underground_floor: None,
                    }));
                }
            }
        }
        Ok(None)
    }

    fn locate_global_pass(
        &mut self,
        ex: &ExtractedMinimap,
        crop_scale_in: f64,
        checks: i32,
        stage_suffix: &str,
    ) -> Result<Option<LocateResult>, String> {
        let t0 = Instant::now();
        let (q_gray, q_mask) = if crop_scale_in < 0.99 {
            let nw = ((ex.crop_gray.cols() as f64 * crop_scale_in).round() as i32).max(24);
            let nh = ((ex.crop_gray.rows() as f64 * crop_scale_in).round() as i32).max(24);
            let mut cg = Mat::default();
            imgproc::resize(
                &ex.crop_gray,
                &mut cg,
                Size::new(nw, nh),
                0.0,
                0.0,
                imgproc::INTER_AREA,
            )
            .map_err(|e| format!("global resize q: {e}"))?;
            let mut mk = Mat::default();
            imgproc::resize(
                &ex.mask_u8,
                &mut mk,
                Size::new(nw, nh),
                0.0,
                0.0,
                imgproc::INTER_NEAREST,
            )
            .map_err(|e| format!("global resize m: {e}"))?;
            (cg, mk)
        } else {
            (
                ex.crop_gray
                    .try_clone()
                    .map_err(|e| format!("clone gray: {e}"))?,
                ex.mask_u8
                    .try_clone()
                    .map_err(|e| format!("clone mask: {e}"))?,
            )
        };
        let rf = q_gray.cols() as f64 * 0.5;
        let scale_min_fit = 0.20 / crop_scale_in;
        let scale_max_fit = 2.50 / crop_scale_in;
        let t1 = Instant::now();

        let mut kp_q = Vector::<KeyPoint>::new();
        let mut des_q = Mat::default();
        self.sift
            .detect_and_compute(&q_gray, &q_mask, &mut kp_q, &mut des_q, false)
            .map_err(|e| format!("SIFT detectAndCompute: {e}"))?;
        let t2 = Instant::now();

        if des_q.empty() || kp_q.len() < 4 {
            return Ok(None);
        }
        if des_q.typ() != CV_32F {
            let mut tmp = Mat::default();
            des_q
                .convert_to(&mut tmp, CV_32F, 1.0, 0.0)
                .map_err(|e| format!("convert_to f32: {e}"))?;
            des_q = tmp;
        }

        let nq = kp_q.len();
        let mut indices = Mat::default();
        let mut dists = Mat::default();
        let search_params = flann::SearchParams::new(checks, 0.0, true, false)
            .map_err(|e| format!("SearchParams error: {e}"))?;
        self.flann
            .knn_search(&des_q, &mut indices, &mut dists, 3, &search_params)
            .map_err(|e| format!("FLANN knn_search error: {e}"))?;
        let t3 = Instant::now();

        let mut q_pts: Vec<[f32; 2]> = Vec::new();
        let mut m_pts: Vec<[f32; 2]> = Vec::new();
        let mut pred_centers: Vec<[f32; 2]> = Vec::new();

        for i in 0..nq {
            let kp = kp_q.get(i).map_err(|e| format!("kp get: {e}"))?;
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
                if mi_raw < 0 || (mi_raw as usize) >= self.pts.len() {
                    continue;
                }
                let mi = mi_raw as usize;
                let da = ((self.angles[mi] - q_angle + 180.0).rem_euclid(360.0) - 180.0).abs();
                let sc = self.sizes[mi] / q_size;
                let eff_sc = sc * crop_scale_in as f32;
                if da >= 22.0 || !(0.20..=2.5).contains(&eff_sc) {
                    continue;
                }
                let mpt = self.pts[mi];
                let sc_vote = if (0.55..=1.35).contains(&eff_sc) {
                    0.833 / crop_scale_in as f32
                } else if (0.20..=0.38).contains(&eff_sc) {
                    0.278 / crop_scale_in as f32
                } else {
                    sc
                };
                let px = mpt[0] - sc_vote * (qx - rf as f32);
                let py = mpt[1] - sc_vote * (qy - rf as f32);
                q_pts.push([qx, qy]);
                m_pts.push(mpt);
                pred_centers.push([px, py]);
            }
        }

        if pred_centers.is_empty() {
            return Ok(None);
        }

        // 2D spatial grid voting across 2 half-cell shifts
        let cell_size = 64.0f32;
        let mut cluster_candidates: Vec<(usize, f32, f32)> = Vec::new();
        for shift in [0.0f32, cell_size * 0.5] {
            let mut bins: HashMap<(i32, i32), (usize, f64, f64)> = HashMap::new();
            for &[px, py] in &pred_centers {
                let gx = ((px + shift) / cell_size).floor() as i32;
                let gy = ((py + shift) / cell_size).floor() as i32;
                let entry = bins.entry((gx, gy)).or_insert((0, 0.0, 0.0));
                entry.0 += 1;
                entry.1 += px as f64;
                entry.2 += py as f64;
            }
            let mut sorted: Vec<(usize, f32, f32)> = bins
                .into_values()
                .filter(|(cnt, _, _)| *cnt >= 2)
                .map(|(cnt, sx, sy)| (cnt, (sx / cnt as f64) as f32, (sy / cnt as f64) as f32))
                .collect();
            sorted.sort_by(|a, b| b.0.cmp(&a.0));
            sorted.truncate(6);
            cluster_candidates.extend(sorted);
        }
        cluster_candidates.sort_by(|a, b| b.0.cmp(&a.0));

        let mut dedup_centers: Vec<(usize, f32, f32)> = Vec::new();
        for (cnt, mx, my) in cluster_candidates {
            if dedup_centers
                .iter()
                .all(|&(_, dx, dy)| (mx - dx).powi(2) + (my - dy).powi(2) > 100.0 * 100.0)
            {
                dedup_centers.push((cnt, mx, my));
                if dedup_centers.len() >= 6 {
                    break;
                }
            }
        }

        let mut best_score: Option<(usize, f64)> = None;
        let mut best_result: Option<((usize, f64, f64, f64, f64, f64), usize, String)> = None;

        let is_better = |score: (usize, f64), cur: Option<(usize, f64)>| -> bool {
            match cur {
                None => true,
                Some(c) => score.0 > c.0 || (score.0 == c.0 && score.1 > c.1),
            }
        };

        // Stage 1: direct RANSAC on FLANN matches
        for &(_, cx_cand, cy_cand) in &dedup_centers {
            let mut sub_q = Vec::new();
            let mut sub_m = Vec::new();
            for i in 0..pred_centers.len() {
                let d_pred2 =
                    (pred_centers[i][0] - cx_cand).powi(2) + (pred_centers[i][1] - cy_cand).powi(2);
                let d_map2 = (m_pts[i][0] - cx_cand).powi(2) + (m_pts[i][1] - cy_cand).powi(2);
                if d_pred2 <= 160.0 * 160.0 || d_map2 <= 260.0 * 260.0 {
                    sub_q.push(q_pts[i]);
                    sub_m.push(m_pts[i]);
                }
            }
            let n_cand = sub_q.len();
            if n_cand < 4 {
                continue;
            }
            if let Some(fit) = Self::fit_affine_candidate(
                &sub_q,
                &sub_m,
                rf,
                5.0,
                scale_min_fit,
                scale_max_fit,
            ) {
                let eff_scale_z1 = fit.4 * crop_scale_in;
                if fit.0 >= 6 {
                    let ok = if fit.0 >= 8 {
                        true
                    } else {
                        self.verify_template_score(
                            &ex.crop_gray,
                            &ex.mask_u8,
                            fit.2,
                            fit.3,
                            eff_scale_z1,
                        )? >= 0.55
                    };
                    if ok {
                        let score = (fit.0, fit.1);
                        if is_better(score, best_score) {
                            best_score = Some(score);
                            let fixed_fit = (fit.0, fit.1, fit.2, fit.3, eff_scale_z1, fit.5);
                            best_result =
                                Some((fixed_fit, n_cand, format!("stage1_flann{stage_suffix}")));
                        }
                    }
                }
            }
        }

        // Stage 2: dense local SIFT verification on mmap patch
        if best_result.is_none() && !dedup_centers.is_empty() {
            for &(_, cx1, cy1) in dedup_centers.iter().take(6) {
                let cx_i = cx1.round() as isize;
                let cy_i = cy1.round() as isize;
                let x0 = (cx_i - 180).max(0) as usize;
                let y0 = (cy_i - 180).max(0) as usize;
                let x1 = (cx_i + 180).min(self.map_w as isize).max(0) as usize;
                let y1 = (cy_i + 180).min(self.map_h as isize).max(0) as usize;
                if x1.saturating_sub(x0) < 32 || y1.saturating_sub(y0) < 32 {
                    continue;
                }
                let patch = self.read_map_patch(x0, y0, x1, y1)?;
                let mut kp_p = Vector::<KeyPoint>::new();
                let mut des_p = Mat::default();
                let no_mask = Mat::default();
                self.sift_local
                    .detect_and_compute(&patch, &no_mask, &mut kp_p, &mut des_p, false)
                    .map_err(|e| format!("SIFT local: {e}"))?;
                if des_p.empty() || kp_p.len() < 4 {
                    continue;
                }

                let mut matches = Vector::<Vector<core::DMatch>>::new();
                opencv::prelude::DescriptorMatcherTrait::clear(&mut self.bf)
                    .map_err(|e| format!("BFMatcher clear: {e}"))?;
                self.bf.add(&des_p).map_err(|e| format!("BFMatcher add: {e}"))?;
                self.bf
                    .knn_match_def(&des_q, &mut matches, 2)
                    .map_err(|e| format!("BFMatcher knn_match: {e}"))?;

                let mut sub_q = Vec::new();
                let mut sub_m = Vec::new();
                for pair in matches.iter() {
                    if pair.len() < 2 {
                        continue;
                    }
                    let m = pair.get(0).map_err(|e| format!("dmatch0: {e}"))?;
                    let n = pair.get(1).map_err(|e| format!("dmatch1: {e}"))?;
                    if m.distance < 0.80 * n.distance {
                        let kq = kp_q.get(m.query_idx as usize).map_err(|e| format!("kq: {e}"))?;
                        let kp = kp_p.get(m.train_idx as usize).map_err(|e| format!("kp: {e}"))?;
                        let da =
                            ((kp.angle() - kq.angle() + 180.0).rem_euclid(360.0) - 180.0).abs();
                        if da < 22.0 {
                            sub_q.push([kq.pt().x, kq.pt().y]);
                            sub_m.push([kp.pt().x + x0 as f32, kp.pt().y + y0 as f32]);
                        }
                    }
                }
                let n_good = sub_q.len();
                if n_good < 4 {
                    continue;
                }
                if let Some(fit) = Self::fit_affine_candidate(
                    &sub_q,
                    &sub_m,
                    rf,
                    4.0,
                    scale_min_fit,
                    scale_max_fit,
                ) {
                    let eff_scale_z1 = fit.4 * crop_scale_in;
                    if fit.0 >= 5 {
                        let ok = if eff_scale_z1 >= 0.45 && crop_scale_in >= 0.99 {
                            true
                        } else {
                            self.verify_template_score(
                                &ex.crop_gray,
                                &ex.mask_u8,
                                fit.2,
                                fit.3,
                                eff_scale_z1,
                            )? >= 0.55
                        };
                        if ok {
                            let score = (fit.0, fit.1);
                            if is_better(score, best_score) {
                                best_score = Some(score);
                                let fixed_fit =
                                    (fit.0, fit.1, fit.2, fit.3, eff_scale_z1, fit.5);
                                best_result = Some((
                                    fixed_fit,
                                    n_good,
                                    format!("stage2_local_sift{stage_suffix}"),
                                ));
                            }
                        }
                    }
                }
            }
        }

        // Stage 3: masked template fallback around top FLANN vote bins when sparse terrain yields < 5 local SIFT inliers
        if best_result.is_none()
            && crop_scale_in >= 0.99
            && ex.has_cyan_arrow
            && !dedup_centers.is_empty()
        {
            let mut best_tpl: Option<(LocateResult, f64)> = None;
            for &(_, cx1, cy1) in dedup_centers.iter().take(3) {
                let pred_z0 = (cx1 as f64 * self.z1_to_z0, cy1 as f64 * self.z1_to_z0);
                if let Some((res, score)) = self.locate_local_template_on_crop(
                    ex,
                    pred_z0,
                    &[0.833, 0.72, 0.92, 0.45],
                    96,
                    0.72,
                )? {
                    if best_tpl.as_ref().map(|(_, s)| score > *s).unwrap_or(true) {
                        best_tpl = Some((res, score));
                    }
                }
            }
            if let Some((mut res, _)) = best_tpl {
                let t4 = Instant::now();
                res.stage = format!("stage3_flann_template{stage_suffix}");
                res.timings = LocateTimings {
                    preprocess_ms: (t1 - t0).as_secs_f64() * 1000.0,
                    sift_ms: (t2 - t1).as_secs_f64() * 1000.0,
                    flann_ms: (t3 - t2).as_secs_f64() * 1000.0,
                    voting_ransac_ms: (t4 - t3).as_secs_f64() * 1000.0,
                };
                res.elapsed_ms = (t4 - t0).as_secs_f64() * 1000.0;
                return Ok(Some(res));
            }
        }

        let t4 = Instant::now();
        let Some((fit, n_cand, stage)) = best_result else {
            return Ok(None);
        };

        let timings = LocateTimings {
            preprocess_ms: (t1 - t0).as_secs_f64() * 1000.0,
            sift_ms: (t2 - t1).as_secs_f64() * 1000.0,
            flann_ms: (t3 - t2).as_secs_f64() * 1000.0,
            voting_ransac_ms: (t4 - t3).as_secs_f64() * 1000.0,
        };
        Ok(Some(self.build_result(
            fit,
            n_cand,
            &stage,
            ex.center.0,
            ex.center.1,
            ex.r_in,
            ex.r,
            ex.mode.clone(),
            timings,
            (t4 - t0).as_secs_f64() * 1000.0,
        )))
    }

    pub fn locate_local_sift(
        &mut self,
        img_bgr: &Mat,
        prev_z0_xy: (f64, f64),
        search_radius_z1: isize,
        full_size: Option<(i32, i32)>,
    ) -> Result<Option<LocateResult>, String> {
        let t0 = Instant::now();
        let ex = Self::extract_minimap(img_bgr, full_size)?;
        let prep_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Some(mut res) = self.locate_local_sift_on_crop(&ex, prev_z0_xy, search_radius_z1)? {
            res.timings.preprocess_ms += prep_ms;
            res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            return Ok(Some(res));
        }
        Ok(None)
    }

    pub fn locate_local_sift_on_crop(
        &mut self,
        ex: &ExtractedMinimap,
        prev_z0_xy: (f64, f64),
        search_radius_z1: isize,
    ) -> Result<Option<LocateResult>, String> {
        let t0 = Instant::now();

        let mut kp_q = Vector::<KeyPoint>::new();
        let mut des_q = Mat::default();
        self.sift
            .detect_and_compute(&ex.crop_gray, &ex.mask_u8, &mut kp_q, &mut des_q, false)
            .map_err(|e| format!("SIFT detectAndCompute: {e}"))?;
        let t2 = Instant::now();
        if des_q.empty() || kp_q.len() < 4 {
            return Ok(None);
        }

        let cx1 = (prev_z0_xy.0 / self.z1_to_z0).round() as isize;
        let cy1 = (prev_z0_xy.1 / self.z1_to_z0).round() as isize;
        let x0 = (cx1 - search_radius_z1).max(0) as usize;
        let y0 = (cy1 - search_radius_z1).max(0) as usize;
        let x1 = (cx1 + search_radius_z1).min(self.map_w as isize).max(0) as usize;
        let y1 = (cy1 + search_radius_z1).min(self.map_h as isize).max(0) as usize;
        if x1.saturating_sub(x0) < 32 || y1.saturating_sub(y0) < 32 {
            return Ok(None);
        }

        let patch = self.read_map_patch(x0, y0, x1, y1)?;
        let mut kp_p = Vector::<KeyPoint>::new();
        let mut des_p = Mat::default();
        let no_mask = Mat::default();
        self.sift_local
            .detect_and_compute(&patch, &no_mask, &mut kp_p, &mut des_p, false)
            .map_err(|e| format!("SIFT local: {e}"))?;
        if des_p.empty() || kp_p.len() < 4 {
            return Ok(None);
        }

        let mut matches = Vector::<Vector<core::DMatch>>::new();
        opencv::prelude::DescriptorMatcherTrait::clear(&mut self.bf)
            .map_err(|e| format!("BFMatcher clear: {e}"))?;
        self.bf.add(&des_p).map_err(|e| format!("BFMatcher add: {e}"))?;
        self.bf
            .knn_match_def(&des_q, &mut matches, 2)
            .map_err(|e| format!("BFMatcher knn_match: {e}"))?;

        let mut sub_q = Vec::new();
        let mut sub_m = Vec::new();
        for pair in matches.iter() {
            if pair.len() < 2 {
                continue;
            }
            let m = pair.get(0).map_err(|e| format!("dmatch0: {e}"))?;
            let n = pair.get(1).map_err(|e| format!("dmatch1: {e}"))?;
            if m.distance < 0.80 * n.distance {
                let kq = kp_q.get(m.query_idx as usize).map_err(|e| format!("kq: {e}"))?;
                let kp = kp_p.get(m.train_idx as usize).map_err(|e| format!("kp: {e}"))?;
                let da = ((kp.angle() - kq.angle() + 180.0).rem_euclid(360.0) - 180.0).abs();
                if da < 22.0 {
                    sub_q.push([kq.pt().x, kq.pt().y]);
                    sub_m.push([kp.pt().x + x0 as f32, kp.pt().y + y0 as f32]);
                }
            }
        }
        let n_good = sub_q.len();
        if n_good < 4 {
            return Ok(None);
        }
        let rf = ex.crop_gray.cols() as f64 * 0.5;
        let fit = Self::fit_affine_candidate(&sub_q, &sub_m, rf, 4.0, 0.20, 2.50);
        let t3 = Instant::now();
        let Some(fit) = fit else {
            return Ok(None);
        };
        if fit.0 < 5 {
            return Ok(None);
        }

        let timings = LocateTimings {
            preprocess_ms: 0.0,
            sift_ms: (t2 - t0).as_secs_f64() * 1000.0,
            flann_ms: 0.0,
            voting_ransac_ms: (t3 - t2).as_secs_f64() * 1000.0,
        };
        Ok(Some(self.build_result(
            fit,
            n_good,
            "local_sift",
            ex.center.0,
            ex.center.1,
            ex.r_in,
            ex.r,
            ex.mode.clone(),
            timings,
            (t3 - t0).as_secs_f64() * 1000.0,
        )))
    }

    pub fn locate_local_template(
        &self,
        img_bgr: &Mat,
        pred_z0_xy: (f64, f64),
        scales_z1: &[f64],
        search_radius_z1: isize,
        min_score: f64,
        full_size: Option<(i32, i32)>,
    ) -> Result<Option<(LocateResult, f64)>, String> {
        let t0 = Instant::now();
        let ex = Self::extract_minimap(img_bgr, full_size)?;
        let prep_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Some((mut res, score)) = self.locate_local_template_on_crop(
            &ex,
            pred_z0_xy,
            scales_z1,
            search_radius_z1,
            min_score,
        )? {
            res.timings.preprocess_ms += prep_ms;
            res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            return Ok(Some((res, score)));
        }
        Ok(None)
    }

    pub fn locate_local_template_on_crop(
        &self,
        ex: &ExtractedMinimap,
        pred_z0_xy: (f64, f64),
        scales_z1: &[f64],
        search_radius_z1: isize,
        min_score: f64,
    ) -> Result<Option<(LocateResult, f64)>, String> {
        let t0 = Instant::now();
        let pred_x1 = (pred_z0_xy.0 / self.z1_to_z0).round() as isize;
        let pred_y1 = (pred_z0_xy.1 / self.z1_to_z0).round() as isize;

        let mut best: Option<(f64, f64, f64, f64, f64)> = None;
        for &sc in scales_z1 {
            if !(0.20..=1.60).contains(&sc) {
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
            .map_err(|e| format!("tpl resize q: {e}"))?;
            let mut tm = Mat::default();
            imgproc::resize(
                &ex.mask_u8,
                &mut tm,
                Size::new(nw, nh),
                0.0,
                0.0,
                imgproc::INTER_NEAREST,
            )
            .map_err(|e| format!("tpl resize m: {e}"))?;

            let half_w = (nw as isize) / 2 + search_radius_z1;
            let half_h = (nh as isize) / 2 + search_radius_z1;
            let px0 = (pred_x1 - half_w).max(0) as usize;
            let py0 = (pred_y1 - half_h).max(0) as usize;
            let px1 = (pred_x1 + half_w).min(self.map_w as isize).max(0) as usize;
            let py1 = (pred_y1 + half_h).min(self.map_h as isize).max(0) as usize;
            if px1.saturating_sub(px0) < nw as usize || py1.saturating_sub(py0) < nh as usize {
                continue;
            }

            let patch = self.read_map_patch(px0, py0, px1, py1)?;
            let mut res = Mat::default();
            imgproc::match_template(&patch, &tq, &mut res, imgproc::TM_CCOEFF_NORMED, &tm)
                .map_err(|e| format!("local match_template: {e}"))?;

            if let Some((bval, sval, sub_x, sub_y, _, _)) = Self::scan_template_peak(&res, 10)? {
                let x_z1 = px0 as f64 + sub_x + nw as f64 * 0.5;
                let y_z1 = py0 as f64 + sub_y + nh as f64 * 0.5;
                let replace = match best {
                    None => true,
                    Some((cur, _, _, _, _)) => bval > cur,
                };
                if replace {
                    best = Some((bval, sval, x_z1, y_z1, sc));
                }
                if bval >= 0.84 {
                    break;
                }
            }
        }

        let Some((best_val, second_val, x_z1, y_z1, best_sc)) = best else {
            return Ok(None);
        };
        let thr = if best_sc < 0.42 {
            min_score.max(0.64)
        } else {
            min_score
        };
        if best_val < thr || (best_val < 0.75 && (best_val - second_val) < 0.07) {
            return Ok(None);
        }

        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let scale_z0 = best_sc * self.z1_to_z0;
        let stage = if best_sc < 0.42 {
            "local_template_city"
        } else {
            "local_template"
        };
        let res = LocateResult {
            x_z1,
            y_z1,
            x_z0: x_z1 * self.z1_to_z0,
            y_z0: y_z1 * self.z1_to_z0,
            scale_z1: best_sc,
            scale_z0,
            angle_deg: 0.0,
            inliers: (best_val * 100.0).round() as usize,
            total_candidates: 100,
            reproj_err: (1.0 - best_val).max(0.0),
            minimap_center: ex.center,
            minimap_radius: ex.r_in,
            footprint_radius_z0: ex.r as f64 * scale_z0,
            crop_mode: ex.mode.clone(),
            stage: stage.to_string(),
            elapsed_ms,
            timings: LocateTimings {
                preprocess_ms: 0.0,
                sift_ms: 0.0,
                flann_ms: 0.0,
                voting_ransac_ms: elapsed_ms,
            },
            underground_floor: None,
        };
        Ok(Some((res, best_val)))
    }

    pub fn is_crop_stationary(
        prev_gray: &Mat,
        curr_gray: &Mat,
        mask_u8: &Mat,
        max_mad: f64,
    ) -> bool {
        let rows = prev_gray.rows();
        let cols = prev_gray.cols();
        if rows <= 0
            || cols <= 0
            || curr_gray.rows() != rows
            || curr_gray.cols() != cols
            || mask_u8.rows() != rows
            || mask_u8.cols() != cols
        {
            return false;
        }
        let max_sum_est = max_mad * (rows as f64 * cols as f64);
        let mut sum = 0u64;
        let mut count = 0usize;
        let w = cols as usize;
        for y in 0..rows {
            let Ok(pr) = prev_gray.at_row::<u8>(y) else {
                return false;
            };
            let Ok(cr) = curr_gray.at_row::<u8>(y) else {
                return false;
            };
            let Ok(mr) = mask_u8.at_row::<u8>(y) else {
                return false;
            };
            for x in 0..w {
                if mr[x] > 0 {
                    sum += (pr[x] as i32 - cr[x] as i32).unsigned_abs() as u64;
                    count += 1;
                }
            }
            if (sum as f64) > max_sum_est {
                return false;
            }
        }
        if count < 64 {
            return false;
        }
        (sum as f64 / count as f64) <= max_mad
    }

    fn build_odom_mask(tw: i32, th: i32, rc: i32) -> Result<Option<Mat>, String> {
        let mut mask =
            Mat::new_rows_cols_with_default(th, tw, CV_8UC1, Scalar::all(0.0))
                .map_err(|e| format!("odom mask alloc: {e}"))?;
        let r_in = 0.38 * rc as f64;
        let r_out = (tw.min(th) as f64 * 0.5) - 1.0;
        if r_out <= r_in {
            return Ok(None);
        }
        let r_in2 = r_in * r_in;
        let r_out2 = r_out * r_out;
        let cx_m = tw as f64 * 0.5;
        let cy_m = th as f64 * 0.5;
        let mask_bytes = mask.data_bytes_mut().map_err(|e| format!("odom mask bytes: {e}"))?;
        for y in 0..th as usize {
            let dy = y as f64 - cy_m;
            let dy2 = dy * dy;
            for x in 0..tw as usize {
                let dx = x as f64 - cx_m;
                let d2 = dx * dx + dy2;
                mask_bytes[y * tw as usize + x] = if d2 >= r_in2 && d2 <= r_out2 { 255 } else { 0 };
            }
        }
        Ok(Some(mask))
    }

    pub fn estimate_minimap_odometry(
        prev_crop_gray: &Mat,
        curr_crop_gray: &Mat,
    ) -> Result<Option<(f64, f64, f64)>, String> {
        let cols = prev_crop_gray.cols();
        let rows = prev_crop_gray.rows();
        if cols != curr_crop_gray.cols() || rows != curr_crop_gray.rows() || cols < 64 || rows < 64
        {
            return Ok(None);
        }

        let dw = ((cols as f64 * 0.5).round() as i32).max(32);
        let dh = ((rows as f64 * 0.5).round() as i32).max(32);
        let mut prev_small = Mat::default();
        imgproc::resize(
            prev_crop_gray,
            &mut prev_small,
            Size::new(dw, dh),
            0.0,
            0.0,
            imgproc::INTER_AREA,
        )
        .map_err(|e| format!("odom resize prev: {e}"))?;
        let mut curr_small = Mat::default();
        imgproc::resize(
            curr_crop_gray,
            &mut curr_small,
            Size::new(dw, dh),
            0.0,
            0.0,
            imgproc::INTER_AREA,
        )
        .map_err(|e| format!("odom resize curr: {e}"))?;

        let rc = dw.min(dh) / 2;
        let margin = ((0.28 * rc as f64).round() as i32).max(8).min(rc / 2);
        let tw = dw - 2 * margin;
        let th = dh - 2 * margin;
        if tw < 16 || th < 16 {
            return Ok(None);
        }
        let Some(mask) = Self::build_odom_mask(tw, th, rc)? else {
            return Ok(None);
        };
        Self::run_odom_match(&prev_small, &curr_small, &mask, cols, rows, dw, dh, margin, tw, th)
    }

    fn estimate_minimap_odometry_cached(
        &mut self,
        prev_crop_gray: &Mat,
        prev_crop_small: Option<&Mat>,
        curr_crop_gray: &Mat,
    ) -> Result<(Option<Mat>, Option<(f64, f64, f64)>), String> {
        let cols = prev_crop_gray.cols();
        let rows = prev_crop_gray.rows();
        if cols != curr_crop_gray.cols() || rows != curr_crop_gray.rows() || cols < 64 || rows < 64
        {
            return Ok((None, None));
        }

        let dw = ((cols as f64 * 0.5).round() as i32).max(32);
        let dh = ((rows as f64 * 0.5).round() as i32).max(32);

        let mut curr_small = Mat::default();
        imgproc::resize(
            curr_crop_gray,
            &mut curr_small,
            Size::new(dw, dh),
            0.0,
            0.0,
            imgproc::INTER_AREA,
        )
        .map_err(|e| format!("odom resize curr: {e}"))?;

        let prev_small_owned;
        let prev_small_ref = match prev_crop_small {
            Some(ps) if ps.cols() == dw && ps.rows() == dh => ps,
            _ => {
                let mut ps = Mat::default();
                imgproc::resize(
                    prev_crop_gray,
                    &mut ps,
                    Size::new(dw, dh),
                    0.0,
                    0.0,
                    imgproc::INTER_AREA,
                )
                .map_err(|e| format!("odom resize prev: {e}"))?;
                prev_small_owned = ps;
                &prev_small_owned
            }
        };

        let rc = dw.min(dh) / 2;
        let margin = ((0.28 * rc as f64).round() as i32).max(8).min(rc / 2);
        let tw = dw - 2 * margin;
        let th = dh - 2 * margin;
        if tw < 16 || th < 16 {
            return Ok((Some(curr_small), None));
        }

        let need_mask = match &self.odom_mask_cache {
            Some((cw, ch, _)) => *cw != tw || *ch != th,
            None => true,
        };
        if need_mask {
            let Some(mask) = Self::build_odom_mask(tw, th, rc)? else {
                return Ok((Some(curr_small), None));
            };
            self.odom_mask_cache = Some((tw, th, mask));
        }
        let mask_ref = &self.odom_mask_cache.as_ref().unwrap().2;
        let res = Self::run_odom_match(
            prev_small_ref,
            &curr_small,
            mask_ref,
            cols,
            rows,
            dw,
            dh,
            margin,
            tw,
            th,
        )?;
        Ok((Some(curr_small), res))
    }

    fn run_odom_match(
        prev_small: &Mat,
        curr_small: &Mat,
        mask: &Mat,
        cols: i32,
        rows: i32,
        dw: i32,
        dh: i32,
        margin: i32,
        tw: i32,
        th: i32,
    ) -> Result<Option<(f64, f64, f64)>, String> {
        let s_x = dw as f64 / cols as f64;
        let s_y = dh as f64 / rows as f64;
        let tpl = Mat::roi(curr_small, Rect::new(margin, margin, tw, th))
            .map_err(|e| format!("odom tpl roi: {e}"))?;

        let mut res = Mat::default();
        imgproc::match_template(prev_small, &tpl, &mut res, imgproc::TM_CCOEFF_NORMED, mask)
            .map_err(|e| format!("odom match_template: {e}"))?;

        let Some((best_val, _, sub_x, sub_y, mx, my)) = Self::scan_template_peak(&res, 4)? else {
            return Ok(None);
        };
        if best_val < 0.55 {
            return Ok(None);
        }
        if (mx == 0 || mx == res.cols() - 1 || my == 0 || my == res.rows() - 1) && best_val < 0.72
        {
            return Ok(None);
        }

        let move_x_px = (sub_x - margin as f64) / s_x;
        let move_y_px = (sub_y - margin as f64) / s_y;
        Ok(Some((move_x_px, move_y_px, best_val)))
    }

    pub fn track_frame(
        &mut self,
        img_bgr: &Mat,
        session: &mut Option<TrackingSession>,
        full_size: Option<(i32, i32)>,
        checks: i32,
    ) -> Result<Option<LocateResult>, String> {
        let t0 = Instant::now();
        let ex = Self::extract_minimap(img_bgr, full_size)?;
        let prep_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let allow_city = self
            .last_city_template_miss
            .map(|t| t.elapsed() >= Duration::from_secs(1))
            .unwrap_or(true);
        let allow_ug = self
            .last_underground_global_miss
            .map(|t| t.elapsed() >= Duration::from_secs(1))
            .unwrap_or(true);

        if session.is_none() {
            if let Some(mut res) =
                self.locate_global_extracted_inner(&ex, checks, allow_city, allow_ug)?
            {
                res.timings.preprocess_ms += prep_ms;
                res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                *session = Some(TrackingSession {
                    last_z0: (res.x_z0, res.y_z0),
                    last_scale_z1: res.scale_z1,
                    last_crop_gray: ex.crop_gray.try_clone().ok(),
                    last_crop_small: None,
                    last_anchor_ts: Instant::now(),
                    odometry_streak: 0,
                    lost_frames: 0,
                    active_floor_id: res.underground_floor.as_ref().map(|u| u.floor_id),
                    active_floor_hit: res.underground_floor.clone(),
                });
                return Ok(Some(res));
            }
            return Ok(None);
        }

        if let Some(sess) = session.as_mut() {
            if sess.active_floor_id.is_some() {
                self.surface_since = None;
            } else {
                let since = self.surface_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_secs(30) {
                    if let Some(ref mut ug) = self.underground {
                        ug.clear_gray_cache();
                    }
                    self.surface_since = Some(Instant::now());
                }
            }

            if ex.has_cyan_arrow
                && sess.odometry_streak == 0
                && sess.lost_frames == 0
                && sess.last_anchor_ts.elapsed() < Duration::from_millis(2500)
                && sess
                    .last_crop_gray
                    .as_ref()
                    .is_some_and(|prev| Self::is_crop_stationary(prev, &ex.crop_gray, &ex.mask_u8, 1.5))
            {
                let scale_z0 = sess.last_scale_z1 * self.z1_to_z0;
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                return Ok(Some(LocateResult {
                    x_z1: sess.last_z0.0 / self.z1_to_z0,
                    y_z1: sess.last_z0.1 / self.z1_to_z0,
                    x_z0: sess.last_z0.0,
                    y_z0: sess.last_z0.1,
                    scale_z1: sess.last_scale_z1,
                    scale_z0,
                    angle_deg: 0.0,
                    inliers: 100,
                    total_candidates: 100,
                    reproj_err: 0.0,
                    minimap_center: ex.center,
                    minimap_radius: ex.r_in,
                    footprint_radius_z0: ex.r as f64 * scale_z0,
                    crop_mode: ex.mode,
                    stage: "stationary".to_string(),
                    elapsed_ms,
                    timings: LocateTimings {
                        preprocess_ms: prep_ms,
                        sift_ms: 0.0,
                        flann_ms: 0.0,
                        voting_ransac_ms: (elapsed_ms - prep_ms).max(0.0),
                    },
                    underground_floor: sess.active_floor_hit.clone(),
                }));
            }

            if let Some(cur_fid) = sess.active_floor_id {
                if ex.has_cyan_arrow {
                    let (curr_small, odom) = if let Some(prev_crop) = sess.last_crop_gray.as_ref() {
                        self.estimate_minimap_odometry_cached(
                            prev_crop,
                            sess.last_crop_small.as_ref(),
                            &ex.crop_gray,
                        )?
                    } else {
                        (None, None)
                    };
                    let scale_z0 = sess.last_scale_z1 * self.z1_to_z0;
                    let pred_z0 = if let Some((mv_x, mv_y, _)) = odom {
                        (
                            sess.last_z0.0 + mv_x * scale_z0,
                            sess.last_z0.1 + mv_y * scale_z0,
                        )
                    } else {
                        sess.last_z0
                    };
                    let pred_map_xy = locator_z0_to_map_xy(pred_z0.0, pred_z0.1, self.map_origin);

                    if let Some((_, _, odom_score)) = odom {
                        let search_rad = if sess.odometry_streak >= 6 { 44 } else { 24 };
                        let near_scales_z0 = [scale_z0, scale_z0 * 0.92, scale_z0 * 1.08];
                        if let Some(ref mut ug) = self.underground {
                            if let Some((mx, my, sc_z0, score, hit)) = ug.locate_local_on_floor(
                                &ex,
                                cur_fid,
                                (pred_map_xy[0], pred_map_xy[1]),
                                &near_scales_z0,
                                search_rad,
                                0.58,
                            )? {
                                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                                let mut res = self.build_underground_result(
                                    &ex,
                                    mx,
                                    my,
                                    sc_z0,
                                    0.0,
                                    (score * 100.0).round() as usize,
                                    100,
                                    (1.0 - score).max(0.0),
                                    "local_underground_template",
                                    elapsed_ms,
                                    hit.clone(),
                                );
                                res.timings.preprocess_ms += prep_ms;
                                sess.last_z0 = (res.x_z0, res.y_z0);
                                sess.last_scale_z1 = res.scale_z1;
                                sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                                sess.last_crop_small = curr_small.clone();
                                sess.last_anchor_ts = Instant::now();
                                sess.odometry_streak = 0;
                                sess.lost_frames = 0;
                                sess.active_floor_id = Some(hit.floor_id);
                                sess.active_floor_hit = Some(hit);
                                return Ok(Some(res));
                            }
                        }

                        if sess.odometry_streak < 3 {
                            sess.last_z0 = pred_z0;
                            sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                            sess.last_crop_small = curr_small;
                            sess.odometry_streak = sess.odometry_streak.saturating_add(1);
                            sess.lost_frames = 0;
                            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            return Ok(Some(LocateResult {
                                x_z1: pred_z0.0 / self.z1_to_z0,
                                y_z1: pred_z0.1 / self.z1_to_z0,
                                x_z0: pred_z0.0,
                                y_z0: pred_z0.1,
                                scale_z1: sess.last_scale_z1,
                                scale_z0,
                                angle_deg: 0.0,
                                inliers: (odom_score * 100.0).round() as usize,
                                total_candidates: 100,
                                reproj_err: (1.0 - odom_score).max(0.0),
                                minimap_center: ex.center,
                                minimap_radius: ex.r_in,
                                footprint_radius_z0: ex.r as f64 * scale_z0,
                                crop_mode: ex.mode,
                                stage: "odometry".to_string(),
                                elapsed_ms,
                                timings: LocateTimings {
                                    preprocess_ms: prep_ms,
                                    sift_ms: 0.0,
                                    flann_ms: 0.0,
                                    voting_ransac_ms: (elapsed_ms - prep_ms).max(0.0),
                                },
                                underground_floor: sess.active_floor_hit.clone(),
                            }));
                        }
                    }

                    if sess.lost_frames < 3 {
                        if let Some(ref mut ug) = self.underground {
                            if let Some((mx, my, sc_z0, score, hit)) = ug.locate_local_nearby(
                                &ex,
                                (pred_map_xy[0], pred_map_xy[1]),
                                Some(cur_fid),
                                80,
                                0.62,
                            )? {
                                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                                let mut res = self.build_underground_result(
                                    &ex,
                                    mx,
                                    my,
                                    sc_z0,
                                    0.0,
                                    (score * 100.0).round() as usize,
                                    100,
                                    (1.0 - score).max(0.0),
                                    "local_underground_switch",
                                    elapsed_ms,
                                    hit.clone(),
                                );
                                res.timings.preprocess_ms += prep_ms;
                                sess.last_z0 = (res.x_z0, res.y_z0);
                                sess.last_scale_z1 = res.scale_z1;
                                sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                                sess.last_crop_small = None;
                                sess.last_anchor_ts = Instant::now();
                                sess.odometry_streak = 0;
                                sess.lost_frames = 0;
                                sess.active_floor_id = Some(hit.floor_id);
                                sess.active_floor_hit = Some(hit);
                                return Ok(Some(res));
                            }
                        }

                        if let Some((mut res, _)) = self.locate_local_template_on_crop(
                            &ex,
                            pred_z0,
                            &[0.833, 0.278, 0.45, 0.65],
                            80,
                            0.64,
                        )? {
                            res.timings.preprocess_ms += prep_ms;
                            res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            sess.last_z0 = (res.x_z0, res.y_z0);
                            sess.last_scale_z1 = res.scale_z1;
                            sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                            sess.last_crop_small = None;
                            sess.last_anchor_ts = Instant::now();
                            sess.odometry_streak = 0;
                            sess.lost_frames = 0;
                            sess.active_floor_id = None;
                            sess.active_floor_hit = None;
                            return Ok(Some(res));
                        }
                    }
                }
            } else if ex.has_cyan_arrow {
                // Tier 1: Frame-to-frame visual odometry + fast local map snap
                let (curr_small, odom) = if let Some(prev_crop) = sess.last_crop_gray.as_ref() {
                    self.estimate_minimap_odometry_cached(
                        prev_crop,
                        sess.last_crop_small.as_ref(),
                        &ex.crop_gray,
                    )?
                } else {
                    (None, None)
                };
                if let Some((mv_x, mv_y, odom_score)) = odom {
                    let scale_z0 = sess.last_scale_z1 * self.z1_to_z0;
                    let pred_z0 = (
                        sess.last_z0.0 + mv_x * scale_z0,
                        sess.last_z0.1 + mv_y * scale_z0,
                    );
                    let search_rad = if sess.odometry_streak >= 6 { 44 } else { 24 };
                    let near_scales = [
                        sess.last_scale_z1,
                        sess.last_scale_z1 * 0.92,
                        sess.last_scale_z1 * 1.08,
                    ];

                    let mut snap = self.locate_local_template_on_crop(
                        &ex,
                        pred_z0,
                        &near_scales,
                        search_rad,
                        0.62,
                    )?;
                    if snap.is_none() && sess.odometry_streak % 3 == 0 {
                        snap = self.locate_local_template_on_crop(
                            &ex,
                            pred_z0,
                            &[0.278, 0.32, 0.45, 0.65, 0.833],
                            44,
                            0.64,
                        )?;
                    }

                    if let Some((mut res, _)) = snap {
                        res.timings.preprocess_ms += prep_ms;
                        res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                        sess.last_z0 = (res.x_z0, res.y_z0);
                        sess.last_scale_z1 = res.scale_z1;
                        sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                        sess.last_crop_small = curr_small;
                        sess.last_anchor_ts = Instant::now();
                        sess.odometry_streak = 0;
                        sess.lost_frames = 0;
                        return Ok(Some(res));
                    }

                    if sess.odometry_streak > 0 && sess.odometry_streak % 12 == 0 {
                        if let Some(mut res) = self.locate_local_sift_on_crop(&ex, pred_z0, 140)? {
                            res.timings.preprocess_ms += prep_ms;
                            res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            sess.last_z0 = (res.x_z0, res.y_z0);
                            sess.last_scale_z1 = res.scale_z1;
                            sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                            sess.last_crop_small = curr_small;
                            sess.last_anchor_ts = Instant::now();
                            sess.odometry_streak = 0;
                            sess.lost_frames = 0;
                            return Ok(Some(res));
                        }
                    }

                    if sess.odometry_streak >= 3 {
                        if let Some(ref mut ug) = self.underground {
                            let pred_map_xy = locator_z0_to_map_xy(pred_z0.0, pred_z0.1, self.map_origin);
                            if let Some((mx, my, sc_z0, score, hit)) = ug.locate_local_nearby(
                                &ex,
                                (pred_map_xy[0], pred_map_xy[1]),
                                None,
                                96,
                                0.62,
                            )? {
                                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                                let mut res = self.build_underground_result(
                                    &ex,
                                    mx,
                                    my,
                                    sc_z0,
                                    0.0,
                                    (score * 100.0).round() as usize,
                                    100,
                                    (1.0 - score).max(0.0),
                                    "local_underground_enter",
                                    elapsed_ms,
                                    hit.clone(),
                                );
                                res.timings.preprocess_ms += prep_ms;
                                sess.last_z0 = (res.x_z0, res.y_z0);
                                sess.last_scale_z1 = res.scale_z1;
                                sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                                sess.last_crop_small = curr_small;
                                sess.last_anchor_ts = Instant::now();
                                sess.odometry_streak = 0;
                                sess.lost_frames = 0;
                                sess.active_floor_id = Some(hit.floor_id);
                                sess.active_floor_hit = Some(hit);
                                return Ok(Some(res));
                            }
                        }
                    }

                    // Pure Odometry Fallback
                    sess.last_z0 = pred_z0;
                    sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                    sess.last_crop_small = curr_small;
                    sess.odometry_streak = sess.odometry_streak.saturating_add(1);
                    sess.lost_frames = 0;
                    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                    return Ok(Some(LocateResult {
                        x_z1: pred_z0.0 / self.z1_to_z0,
                        y_z1: pred_z0.1 / self.z1_to_z0,
                        x_z0: pred_z0.0,
                        y_z0: pred_z0.1,
                        scale_z1: sess.last_scale_z1,
                        scale_z0,
                        angle_deg: 0.0,
                        inliers: (odom_score * 100.0).round() as usize,
                        total_candidates: 100,
                        reproj_err: (1.0 - odom_score).max(0.0),
                        minimap_center: ex.center,
                        minimap_radius: ex.r_in,
                        footprint_radius_z0: ex.r as f64 * scale_z0,
                        crop_mode: ex.mode,
                        stage: "odometry".to_string(),
                        elapsed_ms,
                        timings: LocateTimings {
                            preprocess_ms: prep_ms,
                            sift_ms: 0.0,
                            flann_ms: 0.0,
                            voting_ransac_ms: (elapsed_ms - prep_ms).max(0.0),
                        },
                        underground_floor: None,
                    }));
                }

                // Tier 2: Wider local recovery on 1-frame jump / sudden zoom change
                if sess.lost_frames < 3 {
                    if let Some((mut res, _)) = self.locate_local_template_on_crop(
                        &ex,
                        sess.last_z0,
                        &[sess.last_scale_z1, 0.278, 0.833, 0.45, 0.65],
                        96,
                        0.65,
                    )? {
                        res.timings.preprocess_ms += prep_ms;
                        res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                        sess.last_z0 = (res.x_z0, res.y_z0);
                        sess.last_scale_z1 = res.scale_z1;
                        sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                        sess.last_crop_small = None;
                        sess.last_anchor_ts = Instant::now();
                        sess.odometry_streak = 0;
                        sess.lost_frames = 0;
                        return Ok(Some(res));
                    }

                    // Case 2: walked from surface into cave/tunnel
                    if let Some(ref mut ug) = self.underground {
                        let pred_map_xy =
                            locator_z0_to_map_xy(sess.last_z0.0, sess.last_z0.1, self.map_origin);
                        if let Some((mx, my, sc_z0, score, hit)) = ug.locate_local_nearby(
                            &ex,
                            (pred_map_xy[0], pred_map_xy[1]),
                            None,
                            96,
                            0.62,
                        )? {
                            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            let mut res = self.build_underground_result(
                                &ex,
                                mx,
                                my,
                                sc_z0,
                                0.0,
                                (score * 100.0).round() as usize,
                                100,
                                (1.0 - score).max(0.0),
                                "local_underground_enter",
                                elapsed_ms,
                                hit.clone(),
                            );
                            res.timings.preprocess_ms += prep_ms;
                            sess.last_z0 = (res.x_z0, res.y_z0);
                            sess.last_scale_z1 = res.scale_z1;
                            sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                            sess.last_crop_small = None;
                            sess.last_anchor_ts = Instant::now();
                            sess.odometry_streak = 0;
                            sess.lost_frames = 0;
                            sess.active_floor_id = Some(hit.floor_id);
                            sess.active_floor_hit = Some(hit);
                            return Ok(Some(res));
                        }
                    }
                }
            }

            // Tier 3: Global re-localize (teleport / loading / post-menu)
            if let Some(mut res) =
                self.locate_global_extracted_inner(&ex, checks, allow_city, allow_ug)?
            {
                res.timings.preprocess_ms += prep_ms;
                res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                sess.last_z0 = (res.x_z0, res.y_z0);
                sess.last_scale_z1 = res.scale_z1;
                sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                sess.last_crop_small = None;
                sess.last_anchor_ts = Instant::now();
                sess.odometry_streak = 0;
                sess.lost_frames = 0;
                sess.active_floor_id = res.underground_floor.as_ref().map(|u| u.floor_id);
                sess.active_floor_hit = res.underground_floor.clone();
                return Ok(Some(res));
            }

            if ex.has_cyan_arrow && sess.lost_frames < 2 {
                if let Some(mut res) = self.locate_local_sift_on_crop(&ex, sess.last_z0, 180)? {
                    res.timings.preprocess_ms += prep_ms;
                    res.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                    sess.last_z0 = (res.x_z0, res.y_z0);
                    sess.last_scale_z1 = res.scale_z1;
                    sess.last_crop_gray = ex.crop_gray.try_clone().ok();
                    sess.last_crop_small = None;
                    sess.last_anchor_ts = Instant::now();
                    sess.odometry_streak = 0;
                    sess.lost_frames = 0;
                    return Ok(Some(res));
                }
            }

            sess.lost_frames = sess.lost_frames.saturating_add(1);
            let should_reset =
                sess.lost_frames > 40 && sess.last_anchor_ts.elapsed() > Duration::from_secs(8);
            if should_reset {
                *session = None;
            }
        }

        Ok(None)
    }

    pub fn locate_with_fallback(
        &mut self,
        img_bgr: &Mat,
        prev_z0_xy: Option<(f64, f64)>,
        full_size: Option<(i32, i32)>,
        checks: i32,
    ) -> Result<Option<LocateResult>, String> {
        if let Some(res) = self.locate_global(img_bgr, checks, full_size)? {
            return Ok(Some(res));
        }
        if let Some(prev) = prev_z0_xy {
            return self.locate_local_sift(img_bgr, prev, 180, full_size);
        }
        Ok(None)
    }
}

pub(crate) fn extract_sift_grid_bucketed<F: FnMut(String)>(
    canvas: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    pad: usize,
    cell_size: usize,
    max_per_cell: usize,
    mut progress_cb: F,
) -> Result<(Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>), String> {
    // Unlimited per-window nfeatures + spatial sub-cell bucketing so high-contrast
    // mountains/towns cannot evict keypoints from adjacent snowfields, lakes, or beaches.
    let mut sift = SIFT::create(0, 3, 0.015, 10.0, 1.6, false)
        .map_err(|e| format!("SIFT create: {e}"))?;

    let mut pts_flat: Vec<f32> = Vec::new();
    let mut sizes: Vec<f32> = Vec::new();
    let mut angles: Vec<f32> = Vec::new();
    let mut desc_flat: Vec<f32> = Vec::new();
    let mut windows_processed = 0usize;

    for y0 in (0..height).step_by(stride) {
        let y1 = (y0 + stride).min(height);
        for x0 in (0..width).step_by(stride) {
            let x1 = (x0 + stride).min(width);
            let mut non_zero = false;
            'scan: for r in y0..y1 {
                let row = &canvas[r * width + x0..r * width + x1];
                if row.iter().any(|&v| v > 0) {
                    non_zero = true;
                    break 'scan;
                }
            }
            if !non_zero {
                continue;
            }

            let wx0 = x0.saturating_sub(pad);
            let wy0 = y0.saturating_sub(pad);
            let wx1 = (x1 + pad).min(width);
            let wy1 = (y1 + pad).min(height);
            let pw = wx1 - wx0;
            let ph = wy1 - wy0;

            let mut patch =
                Mat::new_rows_cols_with_default(ph as i32, pw as i32, CV_8UC1, Scalar::all(0.0))
                    .map_err(|e| format!("Patch alloc: {e}"))?;
            {
                let dst = patch.data_bytes_mut().map_err(|e| format!("Patch mut: {e}"))?;
                for r in 0..ph {
                    let s0 = (wy0 + r) * width + wx0;
                    dst[r * pw..(r + 1) * pw].copy_from_slice(&canvas[s0..s0 + pw]);
                }
            }

            let mut kps = Vector::<KeyPoint>::new();
            let mut des = Mat::default();
            sift.detect_and_compute(&patch, &Mat::default(), &mut kps, &mut des, false)
                .map_err(|e| format!("SIFT grid: {e}"))?;
            windows_processed += 1;
            if des.empty() || kps.is_empty() {
                continue;
            }
            if des.typ() != CV_32F {
                let mut tmp = Mat::default();
                let _ = des.convert_to(&mut tmp, CV_32F, 1.0, 0.0);
                des = tmp;
            }
            let des_bytes = des.data_bytes().map_err(|e| format!("des bytes: {e}"))?;

            let lx0 = (x0 - wx0) as f32;
            let lx1 = (x1 - wx0) as f32;
            let ly0 = (y0 - wy0) as f32;
            let ly1 = (y1 - wy0) as f32;

            let mut buckets: HashMap<(usize, usize), Vec<(f32, f32, f32, f32, f32, usize)>> =
                HashMap::new();
            for i in 0..kps.len() {
                let kp = kps.get(i).map_err(|e| format!("kp get: {e}"))?;
                let kx = kp.pt().x;
                let ky = kp.pt().y;
                if kx >= lx0 && kx < lx1 && ky >= ly0 && ky < ly1 {
                    let gx = kx + wx0 as f32;
                    let gy = ky + wy0 as f32;
                    let bx = (gx.max(0.0) as usize) / cell_size.max(1);
                    let by = (gy.max(0.0) as usize) / cell_size.max(1);
                    buckets.entry((bx, by)).or_default().push((
                        kp.response().abs(),
                        gx,
                        gy,
                        kp.size(),
                        kp.angle(),
                        i,
                    ));
                }
            }

            let mut bucket_keys: Vec<(usize, usize)> = buckets.keys().copied().collect();
            bucket_keys.sort_unstable();
            for key in bucket_keys {
                if let Some(mut items) = buckets.remove(&key) {
                    items.sort_by(|a, b| b.0.total_cmp(&a.0));
                    for (_, gx, gy, sz, ang, idx) in items.into_iter().take(max_per_cell) {
                        pts_flat.push(gx);
                        pts_flat.push(gy);
                        sizes.push(sz);
                        angles.push(ang);
                        let off = idx * 128 * 4;
                        for chunk in des_bytes[off..off + 128 * 4].chunks_exact(4) {
                            desc_flat.push(f32::from_le_bytes([
                                chunk[0], chunk[1], chunk[2], chunk[3],
                            ]));
                        }
                    }
                }
            }
            if windows_processed % 25 == 0 {
                progress_cb(format!("Đang trích SIFT ({windows_processed} vùng)..."));
            }
        }
    }

    Ok((pts_flat, sizes, angles, desc_flat))
}

pub fn build_index_from_tiles<F: FnMut(String)>(
    map_root: &Path,
    out_dir: &Path,
    mut progress_cb: F,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("Create dir error: {e}"))?;
    progress_cb("Đang ghép các tile bản đồ (-4..0)...".to_string());

    let mut canvas = vec![0u8; CANVAS_H * CANVAS_W];
    let zoom_levels = [
        ("-4", 1i32, 1i32, 2048i32, imgproc::INTER_LINEAR),
        ("-3", 2, 2, 1024, imgproc::INTER_LINEAR),
        ("-2", 4, 4, 512, imgproc::INTER_LINEAR),
        ("-1", 8, 8, 256, imgproc::INTER_LINEAR),
        ("0", 16, 16, 128, imgproc::INTER_AREA),
    ];

    for (zoom_dir, ox, oy, target_px, interp) in zoom_levels {
        let folder = map_root.join(zoom_dir);
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut loaded = 0usize;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("webp") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some((sx, sy)) = stem.split_once('_') else {
                continue;
            };
            let (Ok(tx), Ok(ty)) = (sx.parse::<i32>(), sy.parse::<i32>()) else {
                continue;
            };
            let px = (tx - ox) * target_px;
            let py = (ty - oy) * target_px;
            if px < 0 || py < 0 || px as usize >= CANVAS_W || py as usize >= CANVAS_H {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else {
                continue;
            };
            let buf = Vector::<u8>::from_slice(&bytes);
            let Ok(mut img) = imgcodecs::imdecode(&buf, imgcodecs::IMREAD_GRAYSCALE) else {
                continue;
            };
            if img.empty() {
                continue;
            }
            let mut max_val = 0.0;
            let _ = core::min_max_loc(&img, None, Some(&mut max_val), None, None, &core::no_array());
            if max_val <= 5.0 {
                continue;
            }
            if img.cols() != target_px || img.rows() != target_px {
                let mut resized = Mat::default();
                if imgproc::resize(&img, &mut resized, Size::new(target_px, target_px), 0.0, 0.0, interp).is_ok() {
                    img = resized;
                }
            }
            let x0 = px as usize;
            let y0 = py as usize;
            let cw = (CANVAS_W - x0).min(target_px as usize);
            let ch = (CANVAS_H - y0).min(target_px as usize);
            if let Ok(src_bytes) = img.data_bytes() {
                let src_w = img.cols() as usize;
                for r in 0..ch {
                    let s0 = r * src_w;
                    let d0 = (y0 + r) * CANVAS_W + x0;
                    canvas[d0..d0 + cw].copy_from_slice(&src_bytes[s0..s0 + cw]);
                }
                loaded += 1;
            }
        }
        progress_cb(format!("Đã ghép zoom {zoom_dir}: {loaded} tile"));
    }

    let npy_path = out_dir.join("map_z1_gray.npy");
    write_npy_u8(&npy_path, CANVAS_H, CANVAS_W, &canvas)?;

    progress_cb("Đang trích xuất đặc trưng SIFT...".to_string());
    let (pts_flat, sizes, angles, desc_flat) = extract_sift_grid_bucketed(
        &canvas,
        CANVAS_W,
        CANVAS_H,
        768,
        128,
        64,
        20,
        &mut progress_cb,
    )?;

    let n_kp = sizes.len();
    if n_kp == 0 {
        return Err("Không tìm thấy dữ liệu tile bản đồ để tạo index SIFT.".to_string());
    }
    progress_cb(format!("Đang lưu index ({n_kp} keypoints)..."));

    let meta_path = out_dir.join("index_meta.npz");
    let meta_file = File::create(&meta_path).map_err(|e| format!("Create npz: {e}"))?;
    let mut zip = zip::ZipWriter::new(meta_file);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    for (name, bytes) in [
        ("pts.npy", encode_npy_f32(&[n_kp, 2], &pts_flat)),
        ("sizes.npy", encode_npy_f32(&[n_kp], &sizes)),
        ("angles.npy", encode_npy_f32(&[n_kp], &angles)),
        ("descriptors.npy", encode_npy_f32(&[n_kp, 128], &desc_flat)),
        ("z1_scale_to_z0.npy", encode_npy_f32(&[], &[2.0])),
    ] {
        zip.start_file(name, opt).map_err(|e| format!("Zip start: {e}"))?;
        zip.write_all(&bytes).map_err(|e| format!("Zip write: {e}"))?;
    }
    zip.finish().map_err(|e| format!("Zip finish: {e}"))?;

    let mut desc_mat = Mat::new_rows_cols_with_default(n_kp as i32, 128, CV_32FC1, Scalar::all(0.0))
        .map_err(|e| format!("Mat desc: {e}"))?;
    {
        let dst = desc_mat.data_bytes_mut().map_err(|e| format!("desc mut: {e}"))?;
        for (dst_chunk, &val) in dst.chunks_exact_mut(4).zip(desc_flat.iter()) {
            dst_chunk.copy_from_slice(&val.to_le_bytes());
        }
    }
    let kd = flann::KDTreeIndexParams::new(4).map_err(|e| format!("KDTree: {e}"))?;
    let params: flann::IndexParams = kd.into();
    let flann_idx = flann::Index::new(
        &desc_mat,
        &params,
        flann::flann_distance_t::FLANN_DIST_EUCLIDEAN,
    )
    .map_err(|e| format!("FLANN build: {e}"))?;
    flann_idx
        .save(&*out_dir.join("flann_rs.index").to_string_lossy())
        .map_err(|e| format!("FLANN save: {e}"))?;
    let legacy_flann = out_dir.join("flann.index");
    if legacy_flann.is_file() {
        let _ = std::fs::remove_file(legacy_flann);
    }

    progress_cb(format!("Hoàn tất index ({n_kp} keypoints)"));
    Ok(out_dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npy_f32_roundtrip_and_coord_conversion() {
        let vals = vec![1.5f32, -2.25, 3.75, 4.0];
        let encoded = encode_npy_f32(&[2, 2], &vals);
        let (shape, decoded) = read_npy_f32_bytes(&encoded).unwrap();
        assert_eq!(shape, vec![2, 2]);
        assert_eq!(decoded, vals);

        let [mx, my] = locator_z0_to_map_xy(19312.6, 11376.2, [24207.0, 16411.0]);
        assert!((mx - (-798.4)).abs() < 1e-3);
        assert!((my - (-938.8)).abs() < 1e-3);
        let (rx_z0, ry_z0) = map_xy_to_locator_z0(mx, my, [24207.0, 16411.0]);
        assert!((rx_z0 - 19312.6).abs() < 1e-6);
        assert!((ry_z0 - 11376.2).abs() < 1e-6);
    }

    #[test]
    fn odometry_recovers_synthetic_shift_and_rejects_unrelated() {
        let side = 170i32;
        let make_tex = |dx: f64, dy: f64, phase: f64| -> Mat {
            let mut m = Mat::new_rows_cols_with_default(side, side, CV_8UC1, Scalar::all(0.0)).unwrap();
            let bytes = m.data_bytes_mut().unwrap();
            for y in 0..side {
                for x in 0..side {
                    let xf = x as f64 - dx;
                    let yf = y as f64 - dy;
                    let v = 128.0
                        + 45.0 * (xf * 0.17 + phase).sin()
                        + 40.0 * (yf * 0.21 - phase).cos()
                        + 30.0 * ((xf + yf) * 0.11).sin();
                    bytes[(y * side + x) as usize] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
            m
        };

        let prev = make_tex(0.0, 0.0, 0.0);
        // Terrain shifted by (-10, +7) in curr -> player moved (+10, -7)
        let curr = make_tex(-10.0, 7.0, 0.0);
        let (mx, my, score) = TeyvatMinimapLocator::estimate_minimap_odometry(&prev, &curr)
            .unwrap()
            .expect("should match shifted minimap");
        assert!((mx - 10.0).abs() < 0.6, "mx={mx}");
        assert!((my - (-7.0)).abs() < 0.6, "my={my}");
        assert!(score > 0.85, "score={score}");

        let mut unrelated =
            Mat::new_rows_cols_with_default(side, side, CV_8UC1, Scalar::all(0.0)).unwrap();
        {
            let bytes = unrelated.data_bytes_mut().unwrap();
            for y in 0..side {
                for x in 0..side {
                    let xf = x as f64;
                    let yf = y as f64;
                    let v = 128.0
                        + 55.0 * (xf * 0.37 - yf * 0.29).cos()
                        + 45.0 * ((xf * 0.43 + yf * 0.19).sin());
                    bytes[(y * side + x) as usize] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        assert!(
            TeyvatMinimapLocator::estimate_minimap_odometry(&prev, &unrelated)
                .unwrap()
                .is_none(),
            "unrelated frame should be rejected"
        );
    }

    #[test]
    fn highpass_masked_corr_separates_structure_from_smooth_gradient() {
        let w = 32usize;
        let h = 32usize;
        let mask = vec![255u8; w * h];
        let mut textured = vec![0u8; w * h];
        let mut ramp = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let v = 128.0
                    + 50.0 * (x as f64 * 0.55).sin()
                    + 45.0 * (y as f64 * 0.48).cos();
                textured[y * w + x] = v.round().clamp(0.0, 255.0) as u8;
                ramp[y * w + x] = ((x + y) * 4).min(255) as u8;
            }
        }
        let hp_tex = highpass_u8(&textured, w, h);
        assert_eq!(hp_tex.len(), w * h);
        let self_corr = highpass_masked_corr(&textured, &textured, &mask, w, h);
        assert!(self_corr > 0.99, "self_corr={self_corr}");

        let cross_corr = highpass_masked_corr(&ramp, &textured, &mask, w, h);
        assert!(cross_corr.abs() < 0.25, "cross_corr={cross_corr}");
    }

    #[test]
    fn bucketed_sift_preserves_low_contrast_subcells() {
        let w = 256usize;
        let h = 256usize;
        let mut canvas = vec![120u8; w * h];
        // Left half: dense, high-contrast pattern that produces hundreds of strong SIFT keypoints
        for y in 0..h {
            for x in 0..128 {
                let v = 128.0
                    + 90.0 * (x as f64 * 0.42).sin() * (y as f64 * 0.37).cos()
                    + 35.0 * ((x + y) as f64 * 0.65).sin();
                canvas[y * w + x] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
        // Right half: gentle low-contrast contour features (amplitude ~10)
        for y in 64..192 {
            for x in 148..236 {
                let v = 125.0 + 10.0 * (x as f64 * 0.19).sin() + 10.0 * (y as f64 * 0.23).cos();
                canvas[y * w + x] = v.round().clamp(0.0, 255.0) as u8;
            }
        }

        let (pts_flat, sizes, _, _) =
            extract_sift_grid_bucketed(&canvas, w, h, 256, 0, 64, 10, |_| {}).unwrap();
        let right_half_kps = pts_flat
            .chunks_exact(2)
            .filter(|pt| pt[0] >= 140.0 && pt[0] <= 240.0 && pt[1] >= 60.0 && pt[1] <= 196.0)
            .count();
        assert!(
            right_half_kps >= 4,
            "expected low-contrast right half keypoints to be preserved, got {right_half_kps} (total {})",
            sizes.len()
        );
    }

    #[test]
    fn is_crop_stationary_accepts_identical_and_rejects_shifted() {
        let side = 120i32;
        let mut img_a =
            Mat::new_rows_cols_with_default(side, side, CV_8UC1, Scalar::all(0.0)).unwrap();
        let mut img_b =
            Mat::new_rows_cols_with_default(side, side, CV_8UC1, Scalar::all(0.0)).unwrap();
        let mut mask =
            Mat::new_rows_cols_with_default(side, side, CV_8UC1, Scalar::all(255.0)).unwrap();
        {
            let ba = img_a.data_bytes_mut().unwrap();
            let bb = img_b.data_bytes_mut().unwrap();
            let bm = mask.data_bytes_mut().unwrap();
            for y in 0..side {
                for x in 0..side {
                    let idx = (y * side + x) as usize;
                    let va = (128.0 + 50.0 * (x as f64 * 0.2).sin() + 40.0 * (y as f64 * 0.25).cos())
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    let vb = (128.0
                        + 50.0 * ((x + 6) as f64 * 0.2).sin()
                        + 40.0 * ((y - 4) as f64 * 0.25).cos())
                    .round()
                    .clamp(0.0, 255.0) as u8;
                    ba[idx] = va;
                    bb[idx] = vb;
                    if (x - side / 2).abs() < 12 && (y - side / 2).abs() < 12 {
                        bm[idx] = 0;
                    }
                }
            }
        }
        assert!(TeyvatMinimapLocator::is_crop_stationary(
            &img_a, &img_a, &mask, 1.5
        ));
        assert!(!TeyvatMinimapLocator::is_crop_stationary(
            &img_a, &img_b, &mask, 1.5
        ));
    }

    #[test]
    fn scan_template_peak_handles_nan_and_subpixel() {
        let mut res =
            Mat::new_rows_cols_with_default(9, 9, CV_32FC1, Scalar::all(0.1)).unwrap();
        *res.at_2d_mut::<f32>(0, 0).unwrap() = f32::NAN;
        *res.at_2d_mut::<f32>(1, 1).unwrap() = f32::INFINITY;
        *res.at_2d_mut::<f32>(4, 5).unwrap() = 0.90;
        *res.at_2d_mut::<f32>(4, 4).unwrap() = 0.70;
        *res.at_2d_mut::<f32>(4, 6).unwrap() = 0.80;
        *res.at_2d_mut::<f32>(3, 5).unwrap() = 0.75;
        *res.at_2d_mut::<f32>(5, 5).unwrap() = 0.75;
        *res.at_2d_mut::<f32>(8, 8).unwrap() = 0.42;

        let (bval, sval, sub_x, sub_y, bx, by) =
            TeyvatMinimapLocator::scan_template_peak(&res, 2)
                .unwrap()
                .expect("should find peak");
        assert!((bval - 0.90).abs() < 1e-5);
        assert!((sval - 0.42).abs() < 1e-5);
        assert_eq!((bx, by), (5, 4));
        assert!(sub_x > 5.0 && sub_x < 5.5, "sub_x={sub_x}");
        assert!((sub_y - 4.0).abs() < 1e-5, "sub_y={sub_y}");
    }

    #[test]
    fn mat_from_bgr_bytes_and_npy_parser_validate_inputs() {
        let bgr = vec![10u8, 20, 30, 40, 50, 60];
        let mat = mat_from_bgr_bytes(&bgr, 2, 1).unwrap();
        assert_eq!(mat.cols(), 2);
        assert_eq!(mat.rows(), 1);
        assert!(mat_from_bgr_bytes(&bgr, 3, 1).is_err());
        assert!(mat_from_bgr_bytes(&[], 0, 1).is_err());

        assert!(parse_npy_header(b"BADMAGIC").is_err());
        let bad_dtype = b"\x93NUMPY\x01\x00\x3c\x00{'descr': '<i4', 'fortran_order': False, 'shape': (2, 2), }   \n";
        assert!(read_npy_f32_bytes(bad_dtype).is_err());

        let tmp = std::env::temp_dir().join(format!("teyvat_npy_u8_{}.npy", std::process::id()));
        write_npy_u8(&tmp, 2, 3, &[1, 2, 3, 4, 5, 6]).unwrap();
        let raw = std::fs::read(&tmp).unwrap();
        let hdr = parse_npy_header(&raw).unwrap();
        assert_eq!(hdr.descr, "|u1");
        assert_eq!(hdr.shape, vec![2, 3]);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn collect_leaf_anchor_boxes_extracts_leaves_only() {
        let anchors = vec![Anchor {
            id: "1".into(),
            name: "Parent".into(),
            l_x: 0.0,
            l_y: 0.0,
            r_x: 100.0,
            r_y: 100.0,
            parent_id: String::new(),
            children: vec![
                Anchor {
                    id: "2".into(),
                    name: "Leaf1".into(),
                    l_x: 10.0,
                    l_y: 10.0,
                    r_x: 30.0,
                    r_y: 30.0,
                    parent_id: "1".into(),
                    children: Vec::new(),
                },
                Anchor {
                    id: "3".into(),
                    name: "Leaf2".into(),
                    l_x: 40.0,
                    l_y: 40.0,
                    r_x: 60.0,
                    r_y: 60.0,
                    parent_id: "1".into(),
                    children: Vec::new(),
                },
            ],
        }];
        let boxes = collect_leaf_anchor_boxes(&anchors);
        assert_eq!(boxes, vec![(10.0, 10.0, 30.0, 30.0), (40.0, 40.0, 60.0, 60.0)]);
    }

    #[test]
    fn fit_affine_candidate_recovers_transform_with_outliers_and_rejects_bad() {
        // Too few or mismatched length
        assert!(TeyvatMinimapLocator::fit_affine_candidate(
            &[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]],
            &[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]],
            96.0,
            4.5,
            0.25,
            2.5,
        )
        .is_none());

        // Test RANSAC branch (n > 28) with synthetic scale=0.833, angle=2 deg, and 5 outliers
        let scale = 0.833f64;
        let theta = 2.0f64.to_radians();
        let a = scale * theta.cos();
        let b = scale * theta.sin();
        let tx = 500.0f64;
        let ty = 300.0f64;
        let mut q_pts = Vec::new();
        let mut m_pts = Vec::new();
        for i in 0..32 {
            let qx = 20.0 + ((i * 37) % 140) as f64;
            let qy = 20.0 + ((i * 53) % 140) as f64;
            q_pts.push([qx as f32, qy as f32]);
            if i < 27 {
                let mx = a * qx - b * qy + tx;
                let my = b * qx + a * qy + ty;
                m_pts.push([mx as f32, my as f32]);
            } else {
                m_pts.push([9999.0, -9999.0]);
            }
        }
        let (inliers, _, cx, cy, est_scale, est_ang) =
            TeyvatMinimapLocator::fit_affine_candidate(&q_pts, &m_pts, 96.0, 4.5, 0.25, 2.5)
                .expect("RANSAC should recover similarity");
        assert!(inliers >= 25, "inliers={inliers}");
        let exp_cx = a * 96.0 - b * 96.0 + tx;
        let exp_cy = b * 96.0 + a * 96.0 + ty;
        assert!((cx - exp_cx).abs() < 1.0, "cx={cx} vs {exp_cx}");
        assert!((cy - exp_cy).abs() < 1.0, "cy={cy} vs {exp_cy}");
        assert!((est_scale - scale).abs() < 0.02);
        assert!((est_ang - 2.0).abs() < 0.5);

        // Rejects large rotation (>= 8 deg)
        let bad_theta = 25.0f64.to_radians();
        let bad_m: Vec<[f32; 2]> = q_pts[..8]
            .iter()
            .map(|&[qx, qy]| {
                let x = qx as f64;
                let y = qy as f64;
                [
                    (bad_theta.cos() * x - bad_theta.sin() * y + 100.0) as f32,
                    (bad_theta.sin() * x + bad_theta.cos() * y + 100.0) as f32,
                ]
            })
            .collect();
        assert!(TeyvatMinimapLocator::fit_affine_candidate(
            &q_pts[..8],
            &bad_m,
            96.0,
            4.5,
            0.25,
            2.5,
        )
        .is_none());
    }

    #[test]
    fn extract_minimap_handles_fullscreen_cropped_and_too_small() {
        let too_small =
            Mat::new_rows_cols_with_default(32, 32, core::CV_8UC3, Scalar::all(100.0)).unwrap();
        assert!(TeyvatMinimapLocator::extract_minimap(&too_small, None).is_err());

        // Cropped 220x220 with cyan arrow slightly off-center at (112, 108)
        let mut cropped =
            Mat::new_rows_cols_with_default(220, 220, core::CV_8UC3, Scalar::all(90.0)).unwrap();
        {
            let bytes = cropped.data_bytes_mut().unwrap();
            for y in 105..=111 {
                for x in 109..=115 {
                    let off = (y * 220 + x) * 3;
                    bytes[off] = 255;
                    bytes[off + 1] = 240;
                    bytes[off + 2] = 0;
                }
            }
        }
        let ex_crop = TeyvatMinimapLocator::extract_minimap(&cropped, None).unwrap();
        assert_eq!(ex_crop.mode, "cropped_minimap");
        assert!(ex_crop.has_cyan_arrow);
        assert!((ex_crop.center.0 - 112).abs() <= 2);
        assert!((ex_crop.center.1 - 108).abs() <= 2);
        assert_eq!(ex_crop.r, NORM_RADIUS);

        // Fullscreen ROI 300x260 with full_size=(1920, 1080)
        let mut roi =
            Mat::new_rows_cols_with_default(260, 300, core::CV_8UC3, Scalar::all(80.0)).unwrap();
        {
            let bytes = roi.data_bytes_mut().unwrap();
            for y in 127..=133 {
                for x in 173..=179 {
                    let off = (y * 300 + x) * 3;
                    bytes[off] = 255;
                    bytes[off + 1] = 235;
                    bytes[off + 2] = 0;
                }
            }
        }
        let ex_hud = TeyvatMinimapLocator::extract_minimap(&roi, Some((1920, 1080))).unwrap();
        assert_eq!(ex_hud.mode, "fullscreen_hud");
        assert!(ex_hud.has_cyan_arrow);
        assert_eq!(ex_hud.r, NORM_RADIUS);
    }

    #[test]
    fn build_index_load_locate_global_and_track_frame_end_to_end() {
        let base = std::env::temp_dir().join(format!("teyvat_loc_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let tile_dir = base.join("tiles").join("-2");
        let idx_dir = base.join("index");
        std::fs::create_dir_all(&tile_dir).unwrap();

        // Build a non-periodic deterministic 512x512 textured z1 tile at -2/4_4.webp -> z0=[0..1024, 0..1024]
        let side = 512i32;
        let mut tile_gray =
            Mat::new_rows_cols_with_default(side, side, core::CV_8UC1, Scalar::all(120.0)).unwrap();
        let mut rng: u64 = 0x1234_5678_9ABC_DEF0;
        for _ in 0..450 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let cx = 16 + ((rng >> 32) as i32).rem_euclid(side - 32);
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let cy = 16 + ((rng >> 32) as i32).rem_euclid(side - 32);
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let rad = 3 + ((rng >> 32) as i32).rem_euclid(14);
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let col = 20 + ((rng >> 32) as i32).rem_euclid(215);
            let _ = imgproc::circle(
                &mut tile_gray,
                core::Point::new(cx, cy),
                rad,
                Scalar::all(col as f64),
                -1,
                imgproc::LINE_AA,
                0,
            );
        }
        let tile_path = tile_dir.join("4_4.webp");
        imgcodecs::imwrite(
            &*tile_path.to_string_lossy(),
            &tile_gray,
            &Vector::new(),
        )
        .unwrap();

        build_index_from_tiles(&base.join("tiles"), &idx_dir, |_| {}).unwrap();
        let mut loc = TeyvatMinimapLocator::load(&idx_dir).unwrap();
        assert!(loc.keypoint_count() >= 50, "kps={}", loc.keypoint_count());

        // Synthesize a 220x220 BGR minimap crop centered at z1=(256,256) => z0=(512,512).
        // NORM_RADIUS=85 -> minimap diameter=170; at scale_z1=0.833, 170 px spans ~142 px in z1.
        let make_crop_bgr = |cx_z1: f64, cy_z1: f64| -> Mat {
            let patch_side = (170.0f64 * 0.833).round() as i32;
            let half = patch_side / 2;
            let x0 = cx_z1.round() as i32 - half;
            let y0 = cy_z1.round() as i32 - half;
            let patch = Mat::roi(&tile_gray, core::Rect::new(x0, y0, patch_side, patch_side)).unwrap();
            let mut inner = Mat::default();
            imgproc::resize(
                &patch,
                &mut inner,
                Size::new(170, 170),
                0.0,
                0.0,
                imgproc::INTER_LINEAR,
            )
            .unwrap();
            let mut canvas_gray =
                Mat::new_rows_cols_with_default(220, 220, core::CV_8UC1, Scalar::all(40.0)).unwrap();
            let mut dst_roi = Mat::roi_mut(&mut canvas_gray, core::Rect::new(25, 25, 170, 170)).unwrap();
            inner.copy_to(&mut dst_roi).unwrap();
            let mut bgr = Mat::default();
            imgproc::cvt_color(
                &canvas_gray,
                &mut bgr,
                imgproc::COLOR_GRAY2BGR,
                0,
                AlgorithmHint::ALGO_HINT_DEFAULT,
            )
            .unwrap();
            let bytes = bgr.data_bytes_mut().unwrap();
            for y in 107..=113 {
                for x in 107..=113 {
                    let off = (y * 220 + x) * 3;
                    bytes[off] = 255;
                    bytes[off + 1] = 240;
                    bytes[off + 2] = 0;
                }
            }
            bgr
        };

        let frame1 = make_crop_bgr(256.0, 256.0);
        let res1 = loc
            .locate_global(&frame1, 64, None)
            .unwrap()
            .expect("synthetic global locate should succeed");
        assert!((res1.x_z0 - 512.0).abs() < 6.0, "x_z0={}", res1.x_z0);
        assert!((res1.y_z0 - 512.0).abs() < 6.0, "y_z0={}", res1.y_z0);

        // Tracking session: initial -> stationary -> shifted
        let mut sess: Option<TrackingSession> = None;
        let t1 = loc.track_frame(&frame1, &mut sess, None, 64).unwrap().unwrap();
        assert!((t1.x_z0 - 512.0).abs() < 6.0);

        let t2 = loc.track_frame(&frame1, &mut sess, None, 64).unwrap().unwrap();
        assert_eq!(t2.stage, "stationary");

        let frame3 = make_crop_bgr(264.0, 250.0);
        let t3 = loc.track_frame(&frame3, &mut sess, None, 64).unwrap().unwrap();
        assert!((t3.x_z0 - 528.0).abs() < 8.0, "t3.x_z0={}", t3.x_z0);
        assert!((t3.y_z0 - 500.0).abs() < 8.0, "t3.y_z0={}", t3.y_z0);

        let _ = std::fs::remove_dir_all(&base);
    }
}
