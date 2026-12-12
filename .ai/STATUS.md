# Project Status

- **Updated:** 2026-12-12 11:19
- **Branch / Focus:** `main` — Clone giao diện & tải asset chính thức từ HoYoLAB Interactive Map

## Vừa làm xong
- Tải 12 asset PNG chính thức từ HoYoLAB vào [icons_data/ui/](file:///d:/Teyvat__map/icons_data/ui/) và tạo module [src/ui_assets.rs](file:///d:/Teyvat__map/src/ui_assets.rs) nạp texture cho app.
- Cập nhật bảng màu HoYoLAB (`#2C323D`, `#323846`, `#3B4252`, `#DAC69C`, `#E7D8B3`, `#F4EFE8`), font Segoe UI và thêm các widget đặc trưng (`draw_hoyolab_toggle_switch`, `draw_hoyolab_primary_cta`, `draw_hoyolab_outline_cta`, 8 `VectorIcon` mới) trong [src/theme.rs](file:///d:/Teyvat__map/src/theme.rs).
- Thiết kế lại hoàn toàn giao diện desktop theo bản web HoYoLAB trong [src/ui_sidebar.rs](file:///d:/Teyvat__map/src/ui_sidebar.rs), [src/ui_overlay.rs](file:///d:/Teyvat__map/src/ui_overlay.rs) và đấu nối vào [src/app.rs](file:///d:/Teyvat__map/src/app.rs) (bảng lọc nổi 2 cột rail + lưới 4 cột, dropdown chọn khu vực, thanh pill ghim đang bật, toolbar nổi phải, zoom slider kim cương, bộ lọc tầng + switch Điểm Dịch Chuyển, modal Thiết Lập & Đồng Bộ HoYoMap, popup điểm HoYoLAB).
- Kiểm thử toàn diện: `cargo test` (debug) **105 + 2 pass**, `cargo test --release` **105 + 2 pass**, `cargo clippy --all-targets` pass (`0 errors`), `cargo build --release` và `--self-check` đạt `SELF_CHECK_PASSED`.

## Đang dở / Vấn đề cần lưu ý
- Chưa test live capture trực tiếp trên cửa sổ game đang chạy (`--test-capture`) vì cần tiến trình Genshin Impact mở sẵn.

## Bước tiếp theo
- Mở app để kiểm tra trực quan giao diện mới với dữ liệu thật và commit khi hài lòng.
