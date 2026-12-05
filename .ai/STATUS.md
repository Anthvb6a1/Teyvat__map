# Project Status

- **Updated:** 2026-12-05 15:05
- **Branch / Focus:** `main` — Thêm bộ lọc hiển thị marker theo vùng (`area_id`)

## Vừa làm xong
- Thêm chức năng lọc marker theo vùng (`Vùng hiển thị`) trong `src/app.rs`, ánh xạ tên vùng (`Mondstadt`, `Liyue`, `Inazuma`, `Sumeru`, `Fontaine`, `Natlan`, `Nod-Krai`, `Snezhnaya`, `Khác`) trong `src/data.rs`, đồng bộ sang chế độ bong bóng ở `src/bubble.rs`, và lưu cấu hình `visible_area_ids` trong `src/config.rs`.
- `cargo test --release` pass **8/8**, `cargo build --release` & `target\release\teyvat_map.exe --self-check` đều pass (`EXIT=0`).
- Bổ sung Pass 3 `global_city_template` trong `src/locator.rs` (high-pass `2×` coarse đa luồng + `1×` multi-scale + `highpass_masked_corr`); đồng bộ leaf anchors từ `src/app.rs`.
- Sửa lỗi zoom cuộn chuột quá mức ở `src/app.rs` (`compute_wheel_zoom_step`) và `src/bubble.rs` (`compute_bubble_zoom_factor`).

## Đang dở / Vấn đề cần lưu ý
- Còn khoảng 8 cảnh báo `dead_code` chưa dọn (xem `README.md` mục 7).
- Chưa quyết định đưa `.ai/` vào `.gitignore` hay theo dõi trong Git.

## Bước tiếp theo
- Test thực tế trong game (`target\release\teyvat_map.exe`) khi di chuyển/teleport giữa ngoài trời và các thành phố để tinh chỉnh ngưỡng odometry / `scan_hz`.
- (Tùy chọn) Dọn cảnh báo `dead_code` và xóa các file backup Python (`test.py`, `minimap_locator.py`, `prefetch_tiles.py`) khi không còn cần đối chiếu.
