# Project Status

- **Updated:** 2026-12-05 22:15
- **Branch / Focus:** `main` — Icon `.exe` sắc nét + System Tray icon khi chạy ngầm

## Vừa làm xong
- Xử lý ảnh Paimon được tải lên (khử nhiễu JPEG bằng `bilateralFilter`, upscale 2× `INTER_LANCZOS4`, làm nét Unsharp Mask, tách nền trong suốt bằng `FLOODFILL_FIXED_RANGE` và làm nét riêng cho các cỡ nhỏ) tạo ra [icons/app_icon.ico](file:///d:/Teyvat__map/icons/app_icon.ico) (7 kích thước: `16`–`256` px) và [icons/app_icon.png](file:///d:/Teyvat__map/icons/app_icon.png).
- Nhúng icon vào `target\release\teyvat_map.exe` qua [app.rc](file:///d:/Teyvat__map/app.rc) + [build.rs](file:///d:/Teyvat__map/build.rs) (`llvm-rc`) và gắn icon cho cửa sổ chính trong [src/main.rs](file:///d:/Teyvat__map/src/main.rs).
- Thêm module [src/tray.rs](file:///d:/Teyvat__map/src/tray.rs) dùng `Shell_NotifyIconW` (feature `Win32_UI_Shell` trong [Cargo.toml](file:///d:/Teyvat__map/Cargo.toml)) và tích hợp vào [src/app.rs](file:///d:/Teyvat__map/src/app.rs):
  - Hiển thị icon ở khay hệ thống (Show hidden icons) khi ứng dụng chạy, kể cả lúc thu về bong bóng/chạy ngầm.
  - Click trái/double-click: bật hoặc khôi phục cửa sổ bản đồ; chuột phải: menu `Mở bản đồ (Ctrl+M)`, `Thu về bong bóng (Esc)`, `Thoát Teyvat Map`.
- Đảo thứ tự ưu tiên trong [src/capture.rs](file:///d:/Teyvat__map/src/capture.rs) (`capture_hud_roi`): khi tìm thấy `HWND` của game thì ưu tiên **`PrintWindow(PW_RENDERFULLCONTENT)`** trước `DXGI` và `BitBlt`, giúp kéo bong bóng nổi đè trực tiếp lên minimap ingame mà tool vẫn quét được lớp minimap bên dưới.
- Kiểm thử: `cargo test --release` đạt **39/39 passed**, `cargo build --release` thành công.

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp với cửa sổ game thật (điều hướng route trên map chính + bong bóng nổi + thao tác trực tiếp trên tray icon).
- Còn 6 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`.

## Bước tiếp theo
- Mở `target\release\teyvat_map.exe`, kiểm tra icon ngoài Desktop/Explorer, thu về bong bóng để kiểm tra icon trong vùng Show hidden icons, và test route + Live tracker cùng game.
