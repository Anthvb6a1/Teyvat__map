# Project Status

- **Updated:** 2026-12-05 17:25
- **Branch / Focus:** `main` — Sửa lỗi treo Not Responding khi khởi động sau đại tu UI

## Vừa làm xong
- Sửa deadlock `egui::Context` trong [src/app.rs](file:///d:/Teyvat__map/src/app.rs): tách `ctx.layer_id_at(pos)` ra khỏi `ctx.input(...)` qua `is_pointer_on_foreground(ctx)` và sửa thứ tự khóa `self.shared` vs `ctx.input` ở `save_current_settings` / `enter_bubble_mode`.
- Đưa việc đọc/giải mã/thu nhỏ 720 icon PNG cục bộ sang luồng nền (`load_downscaled_icon_from_path`) và nạp dần tối đa 24 texture mỗi frame qua `icon_preload_rx` để tránh đơ UI khi mở app.
- Thêm unit test `pointer_on_foreground_does_not_deadlock_and_detects_overlay` trong [src/app.rs](file:///d:/Teyvat__map/src/app.rs).
- Thiết kế & tích hợp giao diện phong cách Genshin Impact ([src/theme.rs](file:///d:/Teyvat__map/src/theme.rs), [src/ui_sidebar.rs](file:///d:/Teyvat__map/src/ui_sidebar.rs), [src/ui_overlay.rs](file:///d:/Teyvat__map/src/ui_overlay.rs), [src/bubble.rs](file:///d:/Teyvat__map/src/bubble.rs)).

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp với cửa sổ game thật sau đại tu giao diện.
- Còn 6 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`.

## Bước tiếp theo
- Mở `target\release\teyvat_map.exe` kiểm tra thực tế đóng/mở sidebar, thanh trượt zoom dọc, chip khu vực, tooltip marker, và chế độ bong bóng cùng game.
