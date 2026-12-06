# Project Status

- **Updated:** 2026-12-06 15:35
- **Branch / Focus:** `main` — Chuyển renderer `eframe` sang `glow` (OpenGL) & tối ưu cache phân tầng theo chế độ bong bóng

## Vừa làm xong
- Khắc phục lỗi crash `egui-wgpu` (`Failed to create staging buffer for index data`): tắt `wgpu` mặc định, chuyển `eframe` sang backend `glow` trong [Cargo.toml](file:///d:/Teyvat__map/Cargo.toml), đặt `renderer: eframe::Renderer::Glow` trong [src/main.rs](file:///d:/Teyvat__map/src/main.rs), và cập nhật chữ ký `on_exit(&mut self, _gl: Option<&eframe::glow::Context>)` trong [src/app.rs](file:///d:/Teyvat__map/src/app.rs).
- Khắc phục nháy map phân tầng khi zoom xa: tăng `underground_textures` lên `256` ở bản đồ chính ([src/bubble.rs](file:///d:/Teyvat__map/src/bubble.rs)), và chỉ thu gọn về `24` khi vào chế độ bong bóng (`enter_bubble_mode`) / khôi phục `256` khi mở lại bản đồ (`restore_from_bubble`) trong [src/app.rs](file:///d:/Teyvat__map/src/app.rs).
- Tối ưu **CPU & Capture** ([src/capture.rs](file:///d:/Teyvat__map/src/capture.rs), [src/main.rs](file:///d:/Teyvat__map/src/main.rs)): cache `HWND`, tái sử dụng GDI DIB, ưu tiên DXGI copy ROI `300×260` (tự fallback `PrintWindow`), `Condvar` + idle backoff, `opencv::core::set_num_threads(2)`, `[profile.release]` (`lto = "thin"`, `codegen-units = 1`).
- Tối ưu **Locator 2A** & **GPU/VRAM/RAM UI** ([src/locator.rs](file:///d:/Teyvat__map/src/locator.rs), [src/underground_locator.rs](file:///d:/Teyvat__map/src/underground_locator.rs), [src/data.rs](file:///d:/Teyvat__map/src/data.rs), [src/bubble.rs](file:///d:/Teyvat__map/src/bubble.rs), [src/app.rs](file:///d:/Teyvat__map/src/app.rs)): Stationary Frame Diff, 1-pass `extract_minimap`, zero-alloc template scan, `UGIDX002`, `Arc` sharing, LRU cache texture, `SidebarStatsCache`.
- Kiểm thử: `cargo test --release` (53 passed), `cargo build --release`, và `target\release\teyvat_map.exe --self-check` (`EXIT=0`).

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp khi chạy/tele liên tục trong game thật giữa mặt đất và các tầng hầm chồng nhau.
- Còn 7 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`, `src/underground_locator.rs`.

## Bước tiếp theo
- Mở `target\release\teyvat_map.exe`, bật Live Tracker (`[L]`/`Ctrl+V`) và test thực tế trong game; nếu gặp lỗi định vị/capture/mạng, bấm nút Info -> `Mở log` để xem chi tiết trong `teyvat_map.log`.
