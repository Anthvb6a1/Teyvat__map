# Project Status

- **Updated:** 2026-12-05 17:15
- **Branch / Focus:** `main` — Hoàn thiện đại tu giao diện phong cách Genshin Impact / HoYoLAB (T-001..T-006)

## Vừa làm xong
- Thiết kế hệ thống màu/font/icon vector Genshin ([src/theme.rs](file:///d:/Teyvat__map/src/theme.rs)), tên nhóm Việt hóa & thứ tự danh mục ([src/data.rs](file:///d:/Teyvat__map/src/data.rs)), lưu `sidebar_open`/`show_debug_hud` ([src/config.rs](file:///d:/Teyvat__map/src/config.rs)).
- Nâng cấp thanh bên trái đóng/mở được 2 tab `Điểm Đánh Dấu` & `La Bàn Định Vị` ([src/ui_sidebar.rs](file:///d:/Teyvat__map/src/ui_sidebar.rs)), HUD nổi trên bản đồ + tooltip/nhãn vùng Genshin ([src/ui_overlay.rs](file:///d:/Teyvat__map/src/ui_overlay.rs)), và bong bóng nổi viền vàng kép la bàn minimap ([src/bubble.rs](file:///d:/Teyvat__map/src/bubble.rs)).
- Tích hợp toàn bộ vào `TeyvatMapApp` trong [src/app.rs](file:///d:/Teyvat__map/src/app.rs): chặn kéo/zoom/hover bản đồ khi con trỏ nằm trên HUD nổi, giữ nguyên định vị FOV cone, chấm xanh, phím tắt & `run_self_check`.
- Dọn sạch cảnh báo UI (`Id::unique`, bỏ `dead_code` cũ trong `app.rs` & `ui_overlay.rs`), còn 6 cảnh báo `dead_code` cũ trong `config.rs`/`data.rs`/`locator.rs`.
- `cargo clean --release -p teyvat_map` · `cargo test --release` pass **30/30** · `cargo build --release` pass · `--self-check` pass (`SELF_CHECK_PASSED`).

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp với cửa sổ game thật sau đại tu giao diện.
- Còn 6 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`.

## Bước tiếp theo
- Mở `target\release\teyvat_map.exe` kiểm tra thực tế đóng/mở sidebar, thanh trượt zoom dọc, chip khu vực, tooltip marker, và chế độ bong bóng cùng game.
