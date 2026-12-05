# Project Status

- **Updated:** 2026-12-05 16:40
- **Branch / Focus:** `main` — Chấm vị trí xanh + quạt sáng FOV camera xoay mượt (bản đồ chính & bong bóng)

## Vừa làm xong
- Giữ lại duy nhất quạt sáng FOV camera (`draw_camera_fov_cone`, `step_heading_smooth`) trên cả [src/app.rs](file:///d:/Teyvat__map/src/app.rs) và [src/bubble.rs](file:///d:/Teyvat__map/src/bubble.rs), khôi phục chấm vị trí xanh lá + chữ thập cũ ở tâm.
- Gỡ bỏ code trích xuất góc mũi tên cyan dư thừa trong [src/locator.rs](file:///d:/Teyvat__map/src/locator.rs); giữ `find_cyan_arrow_centroid` (ngưỡng cyan thuần tách bờ biển) và `estimate_camera_fov_heading` (signed radial-edge 180 bins với điều kiện 2 biên).
- `cargo test --release` pass **13/13**; `cargo build --release` & `--self-check` pass (`SELF_CHECK_PASSED`), đã chạy lại `teyvat_map.exe`.

## Đang dở / Vấn đề cần lưu ý
- Còn khoảng 8 cảnh báo `dead_code` chưa dọn (xem `README.md` mục 7).
- Chưa quyết định đưa `.ai/` vào `.gitignore` hay theo dõi trong Git.

## Bước tiếp theo
- Test thực tế trong game (`target\release\teyvat_map.exe`) khi di chuyển/teleport giữa ngoài trời và các thành phố để tinh chỉnh ngưỡng odometry / `scan_hz`.
- (Tùy chọn) Dọn cảnh báo `dead_code` và xóa các file backup Python (`test.py`, `minimap_locator.py`, `prefetch_tiles.py`) khi không còn cần đối chiếu.
