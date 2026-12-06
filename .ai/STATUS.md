# Project Status

- **Updated:** 2026-12-06 22:20
- **Branch / Focus:** `main` — Ẩn title bar & thử nghiệm nguồn bản đồ AppSample HD 2× (`src_test_HD/`, `teyvat_map_hd.exe`)

## Vừa làm xong
- Ẩn thanh tiêu đề cửa sổ mặc định Windows (`.with_decorations(false)`) trong [src/main.rs](file:///d:/Teyvat__map/src/main.rs) và build lại [target/release/teyvat_map.exe](file:///d:/Teyvat__map/target/release/teyvat_map.exe).
- Tạo nhánh thử nghiệm độc lập `src_test_HD/` + binary `teyvat_map_hd` trong [Cargo.toml](file:///d:/Teyvat__map/Cargo.toml) (giữ nguyên `src/`):
  - Tích hợp nguồn tile AppSample `v72-rc1` (`z = 10..15`, nét gấp 2× HoYoLAB ở `z = 15`), hệ tọa độ Y-up đã hiệu chuẩn (1,315 điểm SIFT, sai số trung vị ~0.57 px) trong [src_test_HD/config.rs](file:///d:/Teyvat__map/src_test_HD/config.rs), [src_test_HD/app.rs](file:///d:/Teyvat__map/src_test_HD/app.rs), [src_test_HD/bubble.rs](file:///d:/Teyvat__map/src_test_HD/bubble.rs).
  - Tách cache đĩa riêng tại `%USERPROFILE%\.cache\teyvat_map\tiles_appsample\v72-rc1\` (`tile-{tx}_{ty}.jpg`) trong [src_test_HD/data.rs](file:///d:/Teyvat__map/src_test_HD/data.rs), chọn tầng theo HiDPI (`pixels_per_point`), bật mipmap (`TextureFilter::Linear`), tăng LRU `tile_textures` lên `360`.
  - Kiểm thử & build `teyvat_map_hd`: `cargo test --release --bin teyvat_map_hd` (53 passed), `cargo build --release --bin teyvat_map_hd`.
  - Prefetch sẵn toàn bộ **26,235** tile `.jpg` (`z = 10..15`, 78.10 MB, 0 lỗi) vào cache `tiles_appsample\v72-rc1\`.
- (Trước đó) Chuyển `eframe` sang backend `glow`, tối ưu cache tầng ngầm, CPU/Capture (`DXGI` ROI + `PrintWindow`), Locator 2A & UI/VRAM.

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp cho `teyvat_map_hd.exe` (độ khớp marker/tầng ngầm/Live Tracker) và khi chạy/tele liên tục trong game thật.
- Còn cảnh báo `dead_code` cũ ở `config.rs`, `data.rs`, `locator.rs`, `underground_locator.rs`.

## Bước tiếp theo
- Mở [target/release/teyvat_map_hd.exe](file:///d:/Teyvat__map/target/release/teyvat_map_hd.exe) kiểm tra thực tế độ nét, độ khớp marker/tầng ngầm và Live Tracker (`[L]`/`Ctrl+V`) trong game; nếu ổn sẽ gộp vào `src/` kèm tùy chọn chuyển đổi nguồn HoYoLAB ↔ AppSample HD.
