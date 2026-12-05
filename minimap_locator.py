"""Minimap localization engine, index builder, and Windows HUD capture for Teyvat Interactive Map."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import glob
import math
import os
from pathlib import Path
import re
import sys
import threading
import time
from typing import Any, Callable, Dict, Optional, Tuple, Union

import cv2
import numpy as np


# ============================================================
# CONSTANTS & PATH RESOLUTION
# ============================================================
LOCATOR_Z0_TILE_OFFSET_PX = 16 * 256  # 4096.0 px (z=0 starts at tile 16,16)

DEFAULT_TILE_CACHE_DIR = Path.home() / ".cache" / "teyvat_map" / "2"
DEFAULT_CACHE_INDEX_DIR = Path.home() / ".cache" / "teyvat_map" / "locator_index"
INDEX_REQUIRED_FILES = ("index_meta.npz", "flann.index", "map_z1_gray.npy")

# Calibrated Genshin 16:9 HUD minimap geometry at 1920x1080 reference resolution.
HUD_REF_W = 1920.0
HUD_REF_H = 1080.0
HUD_CX = 167.0
HUD_CY = 123.0
HUD_RADIUS = 85.0
NORM_RADIUS = 85

# z=-1 canvas dimensions: z=-4 is 7x6 tiles (1..7, 1..6), so z=-1 (8x scale) is 56x48 tiles of 256px.
CANVAS_W = 14336
CANVAS_H = 12288

# Composite from coarsest (-4) to finest (0) into z=-1 resolution (14336x12288):
# (zoom_dir, ox, oy, target_tile_px, interpolation)
ZOOM_LEVELS = (
    ("-4", 1, 1, 2048, cv2.INTER_LINEAR),
    ("-3", 2, 2, 1024, cv2.INTER_LINEAR),
    ("-2", 4, 4, 512, cv2.INTER_LINEAR),
    ("-1", 8, 8, 256, cv2.INTER_LINEAR),
    ("0", 16, 16, 128, cv2.INTER_AREA),
)


def has_valid_index(index_dir: Path) -> bool:
    """Return True if index_dir contains all required prebuilt locator files."""
    if not index_dir.is_dir():
        return False
    return all((index_dir / name).is_file() for name in INDEX_REQUIRED_FILES)


def resolve_index_dir(
    explicit_dir: Optional[Union[str, Path]] = None,
    base_dir: Optional[Path] = None,
) -> Optional[Path]:
    """Locate a valid prebuilt SIFT+FLANN index directory in priority order."""
    candidates = []
    if explicit_dir:
        candidates.append(Path(explicit_dir))
    env_dir = os.environ.get("TEYVAT_LOCATOR_INDEX_DIR")
    if env_dir:
        candidates.append(Path(env_dir))
    if base_dir is not None:
        candidates.append(Path(base_dir) / "locator_index")
    candidates.append(DEFAULT_CACHE_INDEX_DIR)

    for candidate in candidates:
        if has_valid_index(candidate):
            return candidate
    return None


def locator_z0_to_map_xy(
    x_z0: float,
    y_z0: float,
    origin: Tuple[float, float],
) -> Tuple[float, float]:
    """Convert locator z=0 coordinates into MapWidget world coordinates."""
    ox, oy = origin
    return (
        float(x_z0) + LOCATOR_Z0_TILE_OFFSET_PX - float(ox),
        float(y_z0) + LOCATOR_Z0_TILE_OFFSET_PX - float(oy),
    )


def read_image_unicode(
    path: Union[str, Path],
    flags: int = cv2.IMREAD_COLOR,
) -> Optional[np.ndarray]:
    """Decode an image from a path that may contain Unicode characters on Windows."""
    try:
        raw = np.fromfile(str(path), dtype=np.uint8)
    except OSError:
        return None
    if raw.size == 0:
        return None
    return cv2.imdecode(raw, flags)


# ============================================================
# INDEX BUILDER
# ============================================================
def stitch_all_zooms_to_z1(
    map_root: Union[str, Path],
    progress_cb: Optional[Callable[[str], None]] = None,
) -> np.ndarray:
    """Composite zoom levels -4..0 into a single 14336x12288 grayscale uint8 canvas."""
    canvas = np.zeros((CANVAS_H, CANVAS_W), dtype=np.uint8)
    map_root_str = str(map_root)

    for zoom_dir, ox, oy, target_px, interp in ZOOM_LEVELS:
        folder = os.path.join(map_root_str, zoom_dir)
        files = glob.glob(os.path.join(folder, "*.webp"))
        loaded = 0
        for path in files:
            match = re.match(r"^(\d+)_(\d+)\.webp$", os.path.basename(path))
            if not match:
                continue
            tx, ty = int(match.group(1)), int(match.group(2))
            px = (tx - ox) * target_px
            py = (ty - oy) * target_px
            if not (0 <= px < CANVAS_W and 0 <= py < CANVAS_H):
                continue

            img = read_image_unicode(path, cv2.IMREAD_GRAYSCALE)
            if img is None or int(img.max()) <= 5:
                continue

            if img.shape != (target_px, target_px):
                img = cv2.resize(img, (target_px, target_px), interpolation=interp)

            x1 = min(CANVAS_W, px + target_px)
            y1 = min(CANVAS_H, py + target_px)
            canvas[py:y1, px:x1] = img[: y1 - py, : x1 - px]
            loaded += 1

        if progress_cb is not None:
            progress_cb(f"Đã ghép zoom {zoom_dir}: {loaded} tile")

    return canvas


def extract_sift_grid(
    canvas: np.ndarray,
    stride: int = 768,
    pad: int = 128,
    nfeatures: int = 2500,
    contrast_threshold: float = 0.02,
    progress_cb: Optional[Callable[[str], None]] = None,
) -> Tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Extract SIFT keypoints using padded sliding windows to avoid border loss or duplicates."""
    h, w = canvas.shape
    sift = cv2.SIFT_create(nfeatures=nfeatures, contrastThreshold=contrast_threshold)

    pts_list = []
    sizes_list = []
    angles_list = []
    desc_list = []

    windows_processed = 0
    for y0 in range(0, h, stride):
        y1 = min(h, y0 + stride)
        for x0 in range(0, w, stride):
            x1 = min(w, x0 + stride)
            core = canvas[y0:y1, x0:x1]
            if core.max() == 0:
                continue

            wx0 = max(0, x0 - pad)
            wy0 = max(0, y0 - pad)
            wx1 = min(w, x1 + pad)
            wy1 = min(h, y1 + pad)
            patch = canvas[wy0:wy1, wx0:wx1]

            kps, des = sift.detectAndCompute(patch, None)
            windows_processed += 1
            if des is None or len(kps) == 0:
                continue

            local_x0 = x0 - wx0
            local_x1 = x1 - wx0
            local_y0 = y0 - wy0
            local_y1 = y1 - wy0

            keep_idx = []
            keep_pts = []
            keep_sizes = []
            keep_angles = []
            for idx, kp in enumerate(kps):
                kx, ky = kp.pt
                if local_x0 <= kx < local_x1 and local_y0 <= ky < local_y1:
                    keep_idx.append(idx)
                    keep_pts.append((kx + wx0, ky + wy0))
                    keep_sizes.append(kp.size)
                    keep_angles.append(kp.angle)

            if keep_idx:
                pts_list.append(np.asarray(keep_pts, dtype=np.float32))
                sizes_list.append(np.asarray(keep_sizes, dtype=np.float32))
                angles_list.append(np.asarray(keep_angles, dtype=np.float32))
                desc_list.append(np.ascontiguousarray(des[keep_idx], dtype=np.float32))

            if progress_cb is not None and windows_processed % 25 == 0:
                progress_cb(f"Đang trích SIFT ({windows_processed} vùng)...")

    if not pts_list:
        raise RuntimeError("Không tìm thấy dữ liệu tile bản đồ để tạo index SIFT.")

    pts = np.concatenate(pts_list, axis=0)
    sizes = np.concatenate(sizes_list, axis=0)
    angles = np.concatenate(angles_list, axis=0)
    descriptors = np.ascontiguousarray(np.concatenate(desc_list, axis=0), dtype=np.float32)
    return pts, sizes, angles, descriptors


def build_index(
    map_root: Union[str, Path] = DEFAULT_TILE_CACHE_DIR,
    out_dir: Union[str, Path] = DEFAULT_CACHE_INDEX_DIR,
    progress_cb: Optional[Callable[[str], None]] = None,
) -> Path:
    """Build and save grayscale mmap canvas, SIFT metadata, and FLANN KD-tree index."""
    out_path = Path(out_dir)
    out_path.mkdir(parents=True, exist_ok=True)

    if progress_cb is not None:
        progress_cb("Đang ghép các tile bản đồ (-4..0)...")
    canvas = stitch_all_zooms_to_z1(map_root, progress_cb=progress_cb)
    npy_path = out_path / "map_z1_gray.npy"
    np.save(npy_path, canvas)

    if progress_cb is not None:
        progress_cb("Đang trích xuất đặc trưng SIFT...")
    pts, sizes, angles, descriptors = extract_sift_grid(canvas, progress_cb=progress_cb)

    if progress_cb is not None:
        progress_cb(f"Đang lưu index ({len(pts):,} keypoints)...")
    meta_path = out_path / "index_meta.npz"
    np.savez(
        meta_path,
        pts=pts,
        sizes=sizes,
        angles=angles,
        descriptors=descriptors,
        z1_scale_to_z0=np.float32(2.0),
    )

    flann = cv2.flann.Index(descriptors, dict(algorithm=1, trees=4))
    flann_path = out_path / "flann.index"
    flann.save(str(flann_path))

    if progress_cb is not None:
        progress_cb(f"Hoàn tất index ({len(pts):,} keypoints)")
    return out_path


# ============================================================
# MINIMAP LOCATOR ENGINE
# ============================================================
class TeyvatMinimapLocator:
    """Locate a Genshin Impact minimap, HUD ROI, or screenshot on the 28672x24576 Teyvat map."""

    def __init__(self, index_dir: Union[str, Path]) -> None:
        index_path = Path(index_dir)
        meta_path = index_path / "index_meta.npz"
        flann_path = index_path / "flann.index"
        map_path = index_path / "map_z1_gray.npy"

        meta = np.load(str(meta_path))
        self.pts = np.ascontiguousarray(meta["pts"], dtype=np.float32)
        self.sizes = np.ascontiguousarray(meta["sizes"], dtype=np.float32)
        self.angles = np.ascontiguousarray(meta["angles"], dtype=np.float32)
        self.descriptors = np.ascontiguousarray(meta["descriptors"], dtype=np.float32)
        self.z1_to_z0 = float(meta["z1_scale_to_z0"]) if "z1_scale_to_z0" in meta else 2.0

        self.flann = cv2.flann.Index()
        ok = self.flann.load(self.descriptors, str(flann_path))
        if not ok:
            raise RuntimeError(f"Failed to load FLANN index from {flann_path}")

        self.map_z1 = np.load(str(map_path), mmap_mode="r")
        self.sift = cv2.SIFT_create(nfeatures=1200, contrastThreshold=0.015)
        self.sift_local = cv2.SIFT_create(nfeatures=900, contrastThreshold=0.015)
        self.bf = cv2.BFMatcher(cv2.NORM_L2)
        self._lock = threading.Lock()

    @staticmethod
    def extract_minimap_and_mask(
        img_bgr: np.ndarray,
        full_size: Optional[Tuple[int, int]] = None,
    ) -> Tuple[np.ndarray, np.ndarray, Tuple[int, int], int, int, str]:
        """Extract strictly the minimap terrain circle from a screenshot, HUD ROI, or crop."""
        h, w = img_bgr.shape[:2]

        if full_size is not None or (w >= 640 and h >= 360):
            fw, fh = full_size if full_size is not None else (w, h)
            s = min(fw / HUD_REF_W, fh / HUD_REF_H)
            cx = int(round(HUD_CX * s))
            cy = int(round(HUD_CY * s))
            r_in = max(24, int(round(HUD_RADIUS * s)))

            pad = max(6, int(round(12 * s)))
            x0, y0 = max(0, cx - pad), max(0, cy - pad)
            x1, y1 = min(w, cx + pad), min(h, cy + pad)
            if x1 > x0 and y1 > y0:
                sub_hsv = cv2.cvtColor(img_bgr[y0:y1, x0:x1], cv2.COLOR_BGR2HSV)
                mask_cyan = cv2.inRange(sub_hsv, (85, 160, 160), (105, 255, 255))
                num_labels, _, stats, centroids = cv2.connectedComponentsWithStats(mask_cyan)
                if num_labels > 1:
                    best_label = 1 + int(np.argmax(stats[1:, cv2.CC_STAT_AREA]))
                    if stats[best_label, cv2.CC_STAT_AREA] >= 5:
                        cx = x0 + int(round(centroids[best_label][0]))
                        cy = y0 + int(round(centroids[best_label][1]))

            r_in = min(r_in, cx, cy, w - cx, h - cy)
            mode = "fullscreen_hud"
        else:
            hsv = cv2.cvtColor(img_bgr, cv2.COLOR_BGR2HSV)
            mask_cyan = cv2.inRange(hsv, (85, 160, 160), (105, 255, 255))
            mask_cyan[: h // 4, :] = 0
            mask_cyan[3 * h // 4 :, :] = 0
            mask_cyan[:, : w // 4] = 0
            mask_cyan[:, 3 * w // 4 :] = 0

            cx, cy = w // 2, h // 2
            num_labels, _, stats, centroids = cv2.connectedComponentsWithStats(mask_cyan)
            if num_labels > 1:
                best_label = 1 + int(np.argmax(stats[1:, cv2.CC_STAT_AREA]))
                if stats[best_label, cv2.CC_STAT_AREA] >= 10:
                    cx = int(round(centroids[best_label][0]))
                    cy = int(round(centroids[best_label][1]))

            r_in = min(NORM_RADIUS, cx, cy, w - cx, h - cy)
            mode = "cropped_minimap"

        if r_in < 24:
            raise ValueError(
                f"Không tìm thấy vùng minimap hợp lệ (tâm ({cx}, {cy}), bán kính {r_in})."
            )

        crop = img_bgr[cy - r_in : cy + r_in, cx - r_in : cx + r_in]
        if r_in < NORM_RADIUS:
            crop = cv2.resize(crop, (2 * NORM_RADIUS, 2 * NORM_RADIUS), interpolation=cv2.INTER_CUBIC)
            r = NORM_RADIUS
        else:
            r = r_in

        crop_gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY)
        crop_hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)

        yy, xx = np.ogrid[: 2 * r, : 2 * r]
        dist2 = (xx - r) ** 2 + (yy - r) ** 2
        r_arrow = max(12, int(round(0.21 * r)))
        not_white = ~((crop_hsv[:, :, 1] < 28) & (crop_hsv[:, :, 2] > 235))
        mask_bool = (dist2 <= (r - 2) ** 2) & (dist2 >= r_arrow ** 2) & not_white
        mask_u8 = mask_bool.astype(np.uint8) * 255
        return crop_gray, mask_u8, (cx, cy), r_in, r, mode

    def _fit_affine_candidate(
        self, sub_q: np.ndarray, sub_m: np.ndarray, r: int, reproj_thr: float
    ) -> Optional[Tuple[int, float, float, float, float, float]]:
        """Fit North-up similarity transform via RANSAC and return (inliers, -err, x_z1, y_z1, scale_z1, angle)."""
        mat, inliers = cv2.estimateAffinePartial2D(
            sub_q, sub_m, method=cv2.RANSAC, ransacReprojThreshold=reproj_thr
        )
        if mat is None or inliers is None:
            return None
        inlier_mask = inliers.ravel().astype(bool)
        nin = int(inlier_mask.sum())
        if nin < 4:
            return None

        scale_z1 = float(np.hypot(mat[0, 0], mat[1, 0]))
        angle_deg = float(np.degrees(np.arctan2(mat[1, 0], mat[0, 0])))
        if abs(angle_deg) >= 8.0 or not (0.4 <= scale_z1 <= 2.5):
            return None

        proj = (mat[:, :2] @ sub_q[inlier_mask].T).T + mat[:, 2]
        err = float(np.mean(np.linalg.norm(proj - sub_m[inlier_mask], axis=1)))
        center_z1 = mat @ np.array([float(r), float(r), 1.0], dtype=np.float64)
        return nin, -err, float(center_z1[0]), float(center_z1[1]), scale_z1, angle_deg

    def _build_result(
        self,
        fit: Tuple[int, float, float, float, float, float],
        n_cand: int,
        stage: str,
        cx: int,
        cy: int,
        r_in: int,
        r: int,
        mode: str,
        timings: Dict[str, float],
        elapsed_ms: float,
    ) -> Dict[str, Any]:
        nin, neg_err, x_z1, y_z1, scale_z1, angle_deg = fit
        scale_z0 = scale_z1 * self.z1_to_z0
        return {
            "x_z1": x_z1,
            "y_z1": y_z1,
            "x_z0": x_z1 * self.z1_to_z0,
            "y_z0": y_z1 * self.z1_to_z0,
            "scale_z1": scale_z1,
            "scale_z0": scale_z0,
            "angle_deg": angle_deg,
            "inliers": nin,
            "total_candidates": n_cand,
            "reproj_err": -neg_err,
            "minimap_center": (cx, cy),
            "minimap_radius": r_in,
            "footprint_radius_z0": r * scale_z0,
            "crop_mode": mode,
            "stage": stage,
            "elapsed_ms": elapsed_ms,
            "timings": timings,
        }

    def locate_global(
        self,
        img_bgr: np.ndarray,
        checks: int = 96,
        full_size: Optional[Tuple[int, int]] = None,
    ) -> Optional[Dict[str, Any]]:
        """Locate the minimap anywhere on Teyvat using FLANN + 2D Hough voting + 2-stage RANSAC."""
        with self._lock:
            t0 = time.perf_counter()
            crop_gray, mask_u8, (cx, cy), r_in, r, mode = self.extract_minimap_and_mask(
                img_bgr, full_size=full_size
            )
            t1 = time.perf_counter()

            kp_q, des_q = self.sift.detectAndCompute(crop_gray, mask_u8)
            t2 = time.perf_counter()
            if des_q is None or len(kp_q) < 4:
                return None

            des_q = np.ascontiguousarray(des_q, dtype=np.float32)
            indices, dists = self.flann.knnSearch(des_q, 3, params=dict(checks=checks))
            t3 = time.perf_counter()

            q_pts_l, m_pts_l, px_l, py_l = [], [], [], []
            q_angles = np.asarray([kp.angle for kp in kp_q], dtype=np.float32)
            q_sizes = np.asarray([kp.size for kp in kp_q], dtype=np.float32)
            q_xy = np.asarray([kp.pt for kp in kp_q], dtype=np.float32)

            for k, ratio_thr in ((0, 0.84 ** 2), (1, 0.88 ** 2)):
                ratio_mask = dists[:, k] < ratio_thr * dists[:, k + 1]
                q_idx = np.where(ratio_mask)[0]
                if len(q_idx) == 0:
                    continue
                m_idx = indices[q_idx, k]
                da = np.abs((self.angles[m_idx] - q_angles[q_idx] + 180.0) % 360.0 - 180.0)
                s_all = self.sizes[m_idx] / np.maximum(q_sizes[q_idx], 1e-3)
                om = (da < 22.0) & (s_all >= 0.4) & (s_all <= 2.5)
                if not np.any(om):
                    continue

                qi_ok = q_idx[om]
                mi_ok = m_idx[om]
                sc_ok = s_all[om]
                q_pts_sel = q_xy[qi_ok]
                m_pts_sel = self.pts[mi_ok]
                q_pts_l.append(q_pts_sel)
                m_pts_l.append(m_pts_sel)
                sc_vote = np.where((sc_ok >= 0.45) & (sc_ok <= 1.55), 0.833, sc_ok)
                px_l.append(m_pts_sel[:, 0] - sc_vote * (q_pts_sel[:, 0] - r))
                py_l.append(m_pts_sel[:, 1] - sc_vote * (q_pts_sel[:, 1] - r))

            if not px_l:
                return None

            q_pts = np.concatenate(q_pts_l, axis=0)
            m_pts = np.concatenate(m_pts_l, axis=0)
            px = np.concatenate(px_l, axis=0)
            py = np.concatenate(py_l, axis=0)
            pred_centers = np.column_stack((px, py))

            cell_size = 64.0
            cluster_candidates = []
            for shift in (0.0, cell_size * 0.5):
                gx = np.floor((px + shift) / cell_size).astype(np.int64)
                gy = np.floor((py + shift) / cell_size).astype(np.int64)
                keys = (gx << 32) | (gy & 0xFFFFFFFF)
                _, inv, counts = np.unique(keys, return_inverse=True, return_counts=True)
                for cid in np.argsort(-counts)[:6]:
                    if counts[cid] < 2:
                        continue
                    members = pred_centers[inv == cid]
                    cluster_candidates.append(
                        (int(counts[cid]), float(members[:, 0].mean()), float(members[:, 1].mean()))
                    )

            cluster_candidates.sort(key=lambda item: -item[0])

            dedup_centers = []
            for cnt, mx, my in cluster_candidates:
                if all((mx - dx) ** 2 + (my - dy) ** 2 > 100.0 ** 2 for _, dx, dy in dedup_centers):
                    dedup_centers.append((cnt, mx, my))
                    if len(dedup_centers) >= 6:
                        break

            best_score = (-1, -1e9)
            best_result = None

            for _, cx_cand, cy_cand in dedup_centers:
                dist_pred2 = (px - cx_cand) ** 2 + (py - cy_cand) ** 2
                dist_map2 = (m_pts[:, 0] - cx_cand) ** 2 + (m_pts[:, 1] - cy_cand) ** 2
                near = (dist_pred2 <= 160.0 ** 2) | (dist_map2 <= 260.0 ** 2)
                n_cand = int(near.sum())
                if n_cand < 4:
                    continue

                fit = self._fit_affine_candidate(q_pts[near], m_pts[near], r, reproj_thr=5.0)
                if fit is None or fit[0] < 8:
                    continue

                score = (fit[0], fit[1])
                if score > best_score:
                    best_score = score
                    best_result = (fit, n_cand, "stage1_flann")

            if best_result is None and dedup_centers:
                hm, wm = self.map_z1.shape
                for _, cx1, cy1 in dedup_centers[:6]:
                    x0 = max(0, int(round(cx1)) - 180)
                    y0 = max(0, int(round(cy1)) - 180)
                    x1 = min(wm, int(round(cx1)) + 180)
                    y1 = min(hm, int(round(cy1)) + 180)
                    if x1 - x0 < 32 or y1 - y0 < 32:
                        continue

                    patch = np.array(self.map_z1[y0:y1, x0:x1], copy=False)
                    kp_p, des_p = self.sift_local.detectAndCompute(patch, None)
                    if des_p is None or len(kp_p) < 4:
                        continue

                    matches = self.bf.knnMatch(des_q, des_p, k=2)
                    good = []
                    for pair in matches:
                        if len(pair) < 2:
                            continue
                        m, n = pair
                        if m.distance < 0.80 * n.distance:
                            da = abs(
                                (kp_p[m.trainIdx].angle - kp_q[m.queryIdx].angle + 180.0) % 360.0
                                - 180.0
                            )
                            if da < 22.0:
                                good.append(m)
                    if len(good) < 4:
                        continue

                    sub_q = np.float32([kp_q[m.queryIdx].pt for m in good])
                    sub_m = np.float32([kp_p[m.trainIdx].pt for m in good]) + np.float32([x0, y0])
                    fit = self._fit_affine_candidate(sub_q, sub_m, r, reproj_thr=4.0)
                    if fit is None or fit[0] < 5:
                        continue

                    score = (fit[0], fit[1])
                    if score > best_score:
                        best_score = score
                        best_result = (fit, len(good), "stage2_local_sift")

            t4 = time.perf_counter()
            if best_result is None:
                return None

            fit, n_cand, stage = best_result
            timings = {
                "preprocess_ms": (t1 - t0) * 1000.0,
                "sift_ms": (t2 - t1) * 1000.0,
                "flann_ms": (t3 - t2) * 1000.0,
                "voting_ransac_ms": (t4 - t3) * 1000.0,
            }
            return self._build_result(
                fit, n_cand, stage, cx, cy, r_in, r, mode, timings, (t4 - t0) * 1000.0
            )

    def locate_local_sift(
        self,
        img_bgr: np.ndarray,
        prev_z0_xy: Tuple[float, float],
        search_radius_z1: int = 180,
        full_size: Optional[Tuple[int, int]] = None,
    ) -> Optional[Dict[str, Any]]:
        """Local SIFT fallback around prev_z0_xy on mmap z=-1 canvas when global search misses."""
        with self._lock:
            t0 = time.perf_counter()
            crop_gray, mask_u8, (cx, cy), r_in, r, mode = self.extract_minimap_and_mask(
                img_bgr, full_size=full_size
            )
            t1 = time.perf_counter()

            kp_q, des_q = self.sift.detectAndCompute(crop_gray, mask_u8)
            t2 = time.perf_counter()
            if des_q is None or len(kp_q) < 4:
                return None

            hm, wm = self.map_z1.shape
            cx1 = int(round(prev_z0_xy[0] / self.z1_to_z0))
            cy1 = int(round(prev_z0_xy[1] / self.z1_to_z0))
            x0 = max(0, cx1 - search_radius_z1)
            y0 = max(0, cy1 - search_radius_z1)
            x1 = min(wm, cx1 + search_radius_z1)
            y1 = min(hm, cy1 + search_radius_z1)
            if x1 - x0 < 32 or y1 - y0 < 32:
                return None

            patch = np.array(self.map_z1[y0:y1, x0:x1], copy=False)
            kp_p, des_p = self.sift_local.detectAndCompute(patch, None)
            if des_p is None or len(kp_p) < 4:
                return None

            matches = self.bf.knnMatch(des_q, des_p, k=2)
            good = []
            for pair in matches:
                if len(pair) < 2:
                    continue
                m, n = pair
                if m.distance < 0.80 * n.distance:
                    da = abs(
                        (kp_p[m.trainIdx].angle - kp_q[m.queryIdx].angle + 180.0) % 360.0 - 180.0
                    )
                    if da < 22.0:
                        good.append(m)
            if len(good) < 4:
                return None

            sub_q = np.float32([kp_q[m.queryIdx].pt for m in good])
            sub_m = np.float32([kp_p[m.trainIdx].pt for m in good]) + np.float32([x0, y0])
            fit = self._fit_affine_candidate(sub_q, sub_m, r, reproj_thr=4.0)
            t3 = time.perf_counter()
            if fit is None or fit[0] < 5:
                return None

            timings = {
                "preprocess_ms": (t1 - t0) * 1000.0,
                "sift_ms": (t2 - t1) * 1000.0,
                "flann_ms": 0.0,
                "voting_ransac_ms": (t3 - t2) * 1000.0,
            }
            return self._build_result(
                fit, len(good), "local_sift", cx, cy, r_in, r, mode, timings, (t3 - t0) * 1000.0
            )

    def locate_local(
        self,
        img_bgr: np.ndarray,
        prev_z0_xy: Tuple[float, float],
        scale_z1: float,
        search_radius_z1: int = 160,
        full_size: Optional[Tuple[int, int]] = None,
    ) -> Optional[Dict[str, Any]]:
        """Fast local frame-to-frame tracking on mmap z=-1 canvas using masked matchTemplate."""
        with self._lock:
            t0 = time.perf_counter()
            crop_gray, mask_u8, (cx, cy), r_in, _, _ = self.extract_minimap_and_mask(
                img_bgr, full_size=full_size
            )
            nw = max(16, int(round(crop_gray.shape[1] * scale_z1)))
            nh = max(16, int(round(crop_gray.shape[0] * scale_z1)))
            tq = cv2.resize(crop_gray, (nw, nh), interpolation=cv2.INTER_AREA)
            tm = cv2.resize(mask_u8, (nw, nh), interpolation=cv2.INTER_NEAREST)

            prev_x1 = int(round(prev_z0_xy[0] / self.z1_to_z0))
            prev_y1 = int(round(prev_z0_xy[1] / self.z1_to_z0))
            h_map, w_map = self.map_z1.shape

            half_w = nw // 2 + search_radius_z1
            half_h = nh // 2 + search_radius_z1
            px0 = max(0, prev_x1 - half_w)
            py0 = max(0, prev_y1 - half_h)
            px1 = min(w_map, prev_x1 + half_w)
            py1 = min(h_map, prev_y1 + half_h)
            if px1 - px0 < nw or py1 - py0 < nh:
                return None

            patch = np.array(self.map_z1[py0:py1, px0:px1], copy=False)
            res = cv2.matchTemplate(patch, tq, cv2.TM_CCOEFF_NORMED, mask=tm)
            res = np.where(np.isfinite(res) & (res <= 1.001) & (res >= -1.001), res, -1.0)
            _, max_val, _, max_loc = cv2.minMaxLoc(res)

            x_z1 = float(px0 + max_loc[0] + nw * 0.5)
            y_z1 = float(py0 + max_loc[1] + nh * 0.5)
            t1 = time.perf_counter()

            return {
                "x_z1": x_z1,
                "y_z1": y_z1,
                "x_z0": x_z1 * self.z1_to_z0,
                "y_z0": y_z1 * self.z1_to_z0,
                "score": float(max_val),
                "elapsed_ms": (t1 - t0) * 1000.0,
                "minimap_center": (cx, cy),
                "minimap_radius": r_in,
            }

    def locate_with_fallback(
        self,
        img_bgr: np.ndarray,
        prev_z0_xy: Optional[Tuple[float, float]] = None,
        full_size: Optional[Tuple[int, int]] = None,
        checks: int = 96,
    ) -> Optional[Dict[str, Any]]:
        """Run global FLANN search and fall back to local SIFT around prev_z0_xy if needed."""
        res = self.locate_global(img_bgr, checks=checks, full_size=full_size)
        if res is not None:
            return res
        if prev_z0_xy is not None:
            return self.locate_local_sift(img_bgr, prev_z0_xy=prev_z0_xy, full_size=full_size)
        return None


# ============================================================
# WINDOWS FAST HUD CAPTURE (Win32 GDI)
# ============================================================
if sys.platform == "win32":
    _user32 = ctypes.windll.user32
    _gdi32 = ctypes.windll.gdi32

    _WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    class _BITMAPINFOHEADER(ctypes.Structure):
        _fields_ = [
            ("biSize", wintypes.DWORD),
            ("biWidth", wintypes.LONG),
            ("biHeight", wintypes.LONG),
            ("biPlanes", wintypes.WORD),
            ("biBitCount", wintypes.WORD),
            ("biCompression", wintypes.DWORD),
            ("biSizeImage", wintypes.DWORD),
            ("biXPelsPerMeter", wintypes.LONG),
            ("biYPelsPerMeter", wintypes.LONG),
            ("biClrUsed", wintypes.DWORD),
            ("biClrImportant", wintypes.DWORD),
        ]

    class _BITMAPINFO(ctypes.Structure):
        _fields_ = [
            ("bmiHeader", _BITMAPINFOHEADER),
            ("bmiColors", wintypes.DWORD * 3),
        ]

    _SRCCOPY = 0x00CC0020
    _BI_RGB = 0
    _DIB_RGB_COLORS = 0

    _user32.EnumWindows.argtypes = [_WNDENUMPROC, wintypes.LPARAM]
    _user32.EnumWindows.restype = wintypes.BOOL
    _user32.IsWindowVisible.argtypes = [wintypes.HWND]
    _user32.IsWindowVisible.restype = wintypes.BOOL
    _user32.IsIconic.argtypes = [wintypes.HWND]
    _user32.IsIconic.restype = wintypes.BOOL
    _user32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
    _user32.GetWindowTextLengthW.restype = ctypes.c_int
    _user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    _user32.GetWindowTextW.restype = ctypes.c_int
    _user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    _user32.GetClassNameW.restype = ctypes.c_int
    _user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    _user32.GetClientRect.restype = wintypes.BOOL
    _user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
    _user32.ClientToScreen.restype = wintypes.BOOL
    _user32.GetSystemMetrics.argtypes = [ctypes.c_int]
    _user32.GetSystemMetrics.restype = ctypes.c_int
    _user32.GetDC.argtypes = [wintypes.HWND]
    _user32.GetDC.restype = wintypes.HDC
    _user32.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]
    _user32.ReleaseDC.restype = ctypes.c_int

    _gdi32.CreateCompatibleDC.argtypes = [wintypes.HDC]
    _gdi32.CreateCompatibleDC.restype = wintypes.HDC
    _gdi32.CreateDIBSection.argtypes = [
        wintypes.HDC,
        ctypes.POINTER(_BITMAPINFO),
        wintypes.UINT,
        ctypes.POINTER(ctypes.c_void_p),
        wintypes.HANDLE,
        wintypes.DWORD,
    ]
    _gdi32.CreateDIBSection.restype = wintypes.HBITMAP
    _gdi32.SelectObject.argtypes = [wintypes.HDC, wintypes.HGDIOBJ]
    _gdi32.SelectObject.restype = wintypes.HGDIOBJ
    _gdi32.BitBlt.argtypes = [
        wintypes.HDC,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        wintypes.HDC,
        ctypes.c_int,
        ctypes.c_int,
        wintypes.DWORD,
    ]
    _gdi32.BitBlt.restype = wintypes.BOOL
    _gdi32.DeleteObject.argtypes = [wintypes.HGDIOBJ]
    _gdi32.DeleteObject.restype = wintypes.BOOL
    _gdi32.DeleteDC.argtypes = [wintypes.HDC]
    _gdi32.DeleteDC.restype = wintypes.BOOL


def _find_genshin_client_rect() -> Optional[Tuple[int, int, int, int, str]]:
    """Return (left, top, width, height, title) for a visible Genshin Impact client area."""
    if sys.platform != "win32":
        return None

    found: Optional[Tuple[int, int, int, int, str]] = None

    @_WNDENUMPROC
    def _enum_cb(hwnd: wintypes.HWND, _lparam: wintypes.LPARAM) -> bool:
        nonlocal found
        if not _user32.IsWindowVisible(hwnd) or _user32.IsIconic(hwnd):
            return True
        length = _user32.GetWindowTextLengthW(hwnd)
        if length <= 0:
            return True

        title_buf = ctypes.create_unicode_buffer(length + 1)
        _user32.GetWindowTextW(hwnd, title_buf, length + 1)
        title = title_buf.value.strip()
        title_low = title.lower()

        cls_buf = ctypes.create_unicode_buffer(128)
        _user32.GetClassNameW(hwnd, cls_buf, 128)
        cls_name = cls_buf.value

        is_genshin = (
            title_low in ("genshin impact", "原神")
            or (cls_name == "UnityWndClass" and ("genshin" in title_low or "原神" in title))
        )
        if not is_genshin:
            return True

        rect = wintypes.RECT()
        if not _user32.GetClientRect(hwnd, ctypes.byref(rect)):
            return True
        cw = rect.right - rect.left
        ch = rect.bottom - rect.top
        if cw < 640 or ch < 360:
            return True

        pt = wintypes.POINT(0, 0)
        if not _user32.ClientToScreen(hwnd, ctypes.byref(pt)):
            return True

        found = (int(pt.x), int(pt.y), int(cw), int(ch), title)
        return False

    _user32.EnumWindows(_enum_cb, 0)
    return found


def capture_game_hud_roi() -> Tuple[np.ndarray, Tuple[int, int], str]:
    """Capture only the top-left minimap HUD ROI from Genshin window or primary display."""
    if sys.platform != "win32":
        raise RuntimeError("Chụp màn hình trực tiếp hiện chỉ hỗ trợ Windows.")

    target = _find_genshin_client_rect()
    if target is not None:
        left, top, fw, fh, source_label = target
    else:
        fw = int(_user32.GetSystemMetrics(0))
        fh = int(_user32.GetSystemMetrics(1))
        if fw < 640 or fh < 360:
            raise RuntimeError(f"Kích thước màn hình không hợp lệ ({fw}x{fh}).")
        left, top = 0, 0
        source_label = "Màn hình chính"

    s = min(fw / HUD_REF_W, fh / HUD_REF_H)
    roi_w = min(fw, max(200, int(math.ceil(300.0 * s))))
    roi_h = min(fh, max(200, int(math.ceil(260.0 * s))))

    hdc_screen = None
    hdc_mem = None
    hbm = None
    old_obj = None
    try:
        hdc_screen = _user32.GetDC(None)
        if not hdc_screen:
            raise RuntimeError("Không lấy được DC màn hình (GetDC thất bại).")

        hdc_mem = _gdi32.CreateCompatibleDC(hdc_screen)
        if not hdc_mem:
            raise RuntimeError("CreateCompatibleDC thất bại.")

        bmi = _BITMAPINFO()
        bmi.bmiHeader.biSize = ctypes.sizeof(_BITMAPINFOHEADER)
        bmi.bmiHeader.biWidth = roi_w
        bmi.bmiHeader.biHeight = -roi_h  # top-down DIB
        bmi.bmiHeader.biPlanes = 1
        bmi.bmiHeader.biBitCount = 32
        bmi.bmiHeader.biCompression = _BI_RGB

        bits_ptr = ctypes.c_void_p()
        hbm = _gdi32.CreateDIBSection(
            hdc_mem,
            ctypes.byref(bmi),
            _DIB_RGB_COLORS,
            ctypes.byref(bits_ptr),
            None,
            0,
        )
        if not hbm or not bits_ptr.value:
            raise RuntimeError("CreateDIBSection thất bại.")

        old_obj = _gdi32.SelectObject(hdc_mem, hbm)
        ok = _gdi32.BitBlt(hdc_mem, 0, 0, roi_w, roi_h, hdc_screen, left, top, _SRCCOPY)
        if not ok:
            raise RuntimeError("BitBlt chụp màn hình thất bại.")

        nbytes = roi_w * roi_h * 4
        raw = (ctypes.c_ubyte * nbytes).from_address(bits_ptr.value)
        bgra = np.ctypeslib.as_array(raw).reshape((roi_h, roi_w, 4))
        roi_bgr = np.ascontiguousarray(bgra[:, :, :3].copy())
        return roi_bgr, (fw, fh), source_label
    finally:
        if hdc_mem and old_obj:
            _gdi32.SelectObject(hdc_mem, old_obj)
        if hbm:
            _gdi32.DeleteObject(hbm)
        if hdc_mem:
            _gdi32.DeleteDC(hdc_mem)
        if hdc_screen:
            _user32.ReleaseDC(None, hdc_screen)
