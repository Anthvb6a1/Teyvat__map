# Module: Minimap Locator & Live Capture

- **File chính:** `src/locator.rs`, `src/capture.rs`
- **Trạng thái:** Đang ổn định (đã pass `--self-check` & unit tests, chờ test thêm thực tế trong game)

## Luồng chính & Quy ước
- **Hệ tọa độ (`locator_z0_to_map_xy`):** Index `z=0` đặt gốc tại tile `(16, 16)` (`LOCATOR_Z0_TILE_OFFSET_PX = 4096.0`), quy đổi `map_xy = x_z0/y_z0 + 4096.0 - origin` (`origin = [24207.0, 16411.0]`).
- **Pipeline chụp màn hình (`src/capture.rs`):** Tìm tiến trình `genshinimpact.exe`/`yuanshen.exe` (fallback `UnityWndClass`), chụp ROI góc minimap theo 3 tầng DXGI (hỗ trợ HDR/BGRA/RGBA) → `PrintWindow(PW_RENDERFULLCONTENT)` → `BitBlt`; khung đen (`mat_max_luma <= 5`) tự fallback.
- **Định vị Hybrid 3 tầng (`TeyvatMinimapLocator::track_frame` + `TrackingSession`):**
  1. **Visual Odometry (`estimate_minimap_odometry`):** So khớp frame `t` với `t-1` ở `0.5×` bằng `TM_CCOEFF_NORMED` với mask vành khuyên (`0.38*rc..R_out`) che mũi tên + FOV cone; cập nhật subpixel liên tục ngay cả trong thành phố zoom 3×.
  2. **Local Multi-Scale Masked Template (`locate_local_template_on_crop`):** Cắt patch từ `map_z1_gray.npy` (`memmap2`), đối chiếu các mốc zoom (`0.278..0.833`) để khóa tọa độ tuyệt đối và khử drift; dự phòng `locate_local_sift_on_crop`.
  3. **Global SIFT + FLANN & City Template (`locate_global_extracted`):** Pass 1 (`1.0×`) + Pass 2 (`0.45×`, `_city`, scale `0.20..=2.50`; khi inliers `6–7` xác thực `verify_template_score >= 0.55`) → Pass 3 (`locate_global_city_template`, stage `"global_city_template"`): quét `2×` high-pass đa luồng trên `anchor_patches_2x` (cần `has_cyan_arrow`) rồi tinh chỉnh `1×` multi-scale + `highpass_masked_corr` (cooldown `1.0s` khi miss trong `track_frame`).
- **Đồng bộ anchors:** `TeyvatMinimapLocator::load` nạp sẵn từ `anchors_cache.json.gz` với `DEFAULT_MAP_ORIGIN`, và `TeyvatMapApp::sync_locator_anchors` cập nhật lại khi có `MapMeta` + `StartupEvent::Anchors`.
- **Phát hiện mở map/menu & góc nhìn camera:** Cờ `has_cyan_arrow` trong `ExtractedMinimap` (tâm cyan tách khỏi bờ biển qua `find_cyan_arrow_centroid`) tránh ghi đè `last_crop_gray` bằng ảnh menu và bỏ qua Pass 3 ngay; `estimate_camera_fov_heading` (signed radial-edge 180 bins với điều kiện 2 biên trái/phải) trích xuất `camera_heading_rad` và làm mượt qua `smooth_tracker_heading`.

## Đã làm & Lưu ý / TODO
- **Thứ tự drop bắt buộc:** Trong `TeyvatMinimapLocator`, trường `flann: flann::Index` phải khai báo **trước** `descriptors: Mat` để drop đúng thứ tự.
- **OpenCV 5.1.0 (`opencv` 0.102):** `cvtColor` và `warp_affine` yêu cầu `AlgorithmHint::ALGO_HINT_DEFAULT`.
- **Mask `match_template`:** Có thể sinh `NaN`/`Inf` ở vùng đồng nhất — luôn lọc qua `scan_template_peak` (chấp nhận `[-1.001, 1.001]`).
- **TODO:** Tinh chỉnh thêm ngưỡng odometry / `scan_hz` (`AtomicU32`, `0.5–15.0 Hz`) qua test trực tiếp trong game.
