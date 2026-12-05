# Project Status

- **Updated:** 2026-12-05 20:20
- **Branch / Focus:** `main` — Popup chi tiết marker (`point/info`) & tính năng ghim marker

## Vừa làm xong
- Thêm tải & cache thông tin điểm từ HoYoLAB `v1/map/point/info` (`fetch_point_info`, `fetch_or_load_point_image`, hỗ trợ giải mã cả `.gif` qua feature `gif` của `image`) trong [src/data.rs](file:///d:/Teyvat__map/src/data.rs), [src/config.rs](file:///d:/Teyvat__map/src/config.rs), [Cargo.toml](file:///d:/Teyvat__map/Cargo.toml).
- Thêm hộp thoại chi tiết khi click marker trên bản đồ (`draw_marker_detail_popup`) & lightbox phóng to ảnh (`draw_point_image_lightbox`) trong [src/ui_overlay.rs](file:///d:/Teyvat__map/src/ui_overlay.rs): tự ẩn vùng ảnh nếu `img` rỗng, hiển thị tag độ cao/khu vực/tầng ngầm, nội dung, thời gian cập nhật, nút mở link API và nút `Ghim` / `Đã ghim`.
- Thêm tính năng ghim marker (`pinned_marker_ids`, `show_pinned_markers` lưu trong `user_settings.json`): marker đã ghim hiển thị mờ (alpha 95/255) trên cả bản đồ chính [src/app.rs](file:///d:/Teyvat__map/src/app.rs) lẫn bong bóng [src/bubble.rs](file:///d:/Teyvat__map/src/bubble.rs), kèm tùy chọn bật/tắt marker đã ghim trong sidebar [src/ui_sidebar.rs](file:///d:/Teyvat__map/src/ui_sidebar.rs), thanh HUD phải [src/ui_overlay.rs](file:///d:/Teyvat__map/src/ui_overlay.rs) và phím tắt `P`.

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp với cửa sổ game thật sau đại tu giao diện & thêm popup marker.
- Còn 6 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`.

## Bước tiếp theo
- Mở `target\release\teyvat_map.exe` kiểm tra thực tế click marker (có ảnh / `.gif` / không ảnh), ghim mờ, nút bật/tắt điểm đã ghim, và chế độ bong bóng cùng game.
