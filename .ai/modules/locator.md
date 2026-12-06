# Module: Minimap Locator & Live Capture

- **File chính:** `src/locator.rs`, `src/underground_locator.rs`, `src/capture.rs`
- **Trạng thái:** Đang ổn định (đã pass `cargo test --release` & `--self-check` cả mặt đất, thành phố, và 312 tầng lòng đất Case 1 & Case 2)

## Luồng chính & Quy ước
- **Hệ tọa độ (`locator_z0_to_map_xy` / `map_xy_to_locator_z0`):** Index `z=0` đặt gốc tại tile `(16, 16)` (`LOCATOR_Z0_TILE_OFFSET_PX = 4096.0`), quy đổi `map_xy = x_z0/y_z0 + 4096.0 - origin` (`origin = [24207.0, 16411.0]`).
- **Pipeline chụp màn hình (`src/capture.rs`):** Cache `HWND` tiến trình `genshinimpact.exe`/`yuanshen.exe` (chỉ gọi `EnumWindows` khi mất cửa sổ), tái sử dụng GDI DIB & ghi thẳng vào `Mat`; mặc định ưu tiên `DXGI` copy đúng ROI `300×260` (trả `CaptureOutcome::Unchanged` khi timeout lúc đứng yên), tự động chuyển `PrintWindow(PW_RENDERFULLCONTENT)` khi bong bóng nổi che vùng minimap hoặc khi DXGI miss dù có `HWND` game, fallback `BitBlt`. `LiveTracker` dùng `Condvar` + idle backoff (`0.5 Hz` khi không thấy game, `2 Hz` khi miss liên tục) và bỏ qua repaint khi minimap đứng yên.
- **Định vị Hybrid 3 tầng (`TeyvatMinimapLocator::track_frame` + `TrackingSession`):**
  0. **Stationary Frame Diff (`is_crop_stationary`):** Khi `odometry_streak == 0` và `lost_frames == 0`, kiểm tra nhanh MAD vành khuyên `crop_gray` (`<= 1.5`) để trả kết quả `"stationary"` không cần chạy odometry/template và không repaint UI.
  1. **Visual Odometry (`estimate_minimap_odometry_cached`):** So khớp frame `t` với `t-1` ở `0.5×` bằng `TM_CCOEFF_NORMED` (cache `last_crop_small` & `odom_mask_cache`).
  2. **Local Multi-Scale Masked Template (`locate_local_template_on_crop` / `UndergroundLocator::locate_local_on_floor` & `locate_local_nearby`):**
     - Khi đang ở mặt đất (`active_floor_id == None`): snap mặt đất; nếu hụt → thử `locate_local_nearby` quanh tọa độ hiện tại để bắt **Case 2 đi bộ chui hầm** (`local_underground_enter`). Tự dọn `gray_cache` sau 30s ở trên mặt đất.
     - Khi đang dưới lòng đất (`active_floor_id == Some(fid)`): snap trực tiếp trên overlay `fid` (`local_underground_template`, cache LRU 12 tầng); nếu hụt → thử các tầng chồng lân cận (`local_underground_switch`) hoặc quay lên mặt đất quanh tọa độ hiện tại.
  3. **Global SIFT + FLANN & City Template (`locate_global_extracted`):** Mặt đất Pass 1 (`1.0×`, gồm Stage 1 FLANN, Stage 2 dense local SIFT, Stage 3 `stage3_flann_template` quanh top-3 bin FLANN khi địa hình thưa ít keypoint) → Pass 2 (`0.45×`) → **Global Underground SIFT+FLANN (`UndergroundLocator::locate_global`, `global_underground_sift`)** với xác thực Template NCC để tách tầng chồng (**Case 1 tele thẳng xuống lòng đất**) → Pass 3 (`locate_global_city_template`).
- **Index mặt đất (`build_index_from_tiles` / `extract_sift_grid_bucketed`):** Trích xuất SIFT không cap cục bộ (`contrastThreshold=0.015`) rồi giữ tối đa 20 keypoint/ô `64×64` để không bị núi/đô thị cạnh bên đẩy mất keypoint ở vùng băng tuyết/hồ/bãi biển; hỗ trợ rebuild qua `--rebuild-index`.
- **Index lòng đất (`src/underground_locator.rs`):** Tự động nạp 312 PNG từ `underground_overlays/` chuẩn hóa về `z0` (composite lên nền tối `RGB(35,42,52)`), trích xuất SIFT không cap + grid-bucket `64×64` (`24` kp/ô, cache `UGIDX002` tại `%USERPROFILE%\.cache\teyvat_map\underground_index\`, `ug_meta_v1.bin` + `ug_flann_rs.index`), vote scale `0.833`/`1.666` để hỗ trợ cả hang hẹp lẫn tầng lớn như Hồ Fontaine (`fid=78`).
- **Tự động chuyển lớp bản đồ (`TeyvatMapApp::apply_locate_result`):** Tự bật/tắt `show_underground` và chuyển đúng `underground_depth` (`B1..B6`) trên bản đồ chính + bong bóng nổi (hysteresis 1–2 frame), không ghi đè `user_settings.json`.
- **Đồng bộ dữ liệu:** `TeyvatMinimapLocator::load` nạp sẵn `anchors_cache.json.gz` & `point_group_cache.json.gz`, và `TeyvatMapApp` đồng bộ lại qua `sync_locator_anchors` / `sync_locator_underground` khi có `MapMeta`.

## Đã làm & Lưu ý / TODO
- **Thứ tự drop bắt buộc:** Trong `TeyvatMinimapLocator` và `UndergroundFlannIndex`, trường `flann: flann::Index` phải khai báo **trước** `descriptors: Mat` để drop đúng thứ tự.
- **OpenCV 5.1.0 (`opencv` 0.102):** `cvtColor` và `warp_affine` yêu cầu `AlgorithmHint::ALGO_HINT_DEFAULT`.
- **Mask `match_template`:** Có thể sinh `NaN`/`Inf` ở vùng đồng nhất — luôn lọc qua `scan_template_peak` (chấp nhận `[-1.001, 1.001]`).
- **TODO:** Tinh chỉnh thêm ngưỡng odometry / `scan_hz` (`AtomicU32`, `0.5–15.0 Hz`) qua test trực tiếp trong game.
