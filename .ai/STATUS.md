# Project Status

- **Updated:** 2026-12-06 14:28
- **Branch / Focus:** `main` — Bổ sung hệ thống ghi log lỗi ra file (`logs/teyvat_map.log`) & panic hook

## Vừa làm xong
- Thêm [src/logger.rs](file:///d:/Teyvat__map/src/logger.rs): ghi log ra `%USERPROFILE%\.cache\teyvat_map\logs\teyvat_map.log` (tự xoay vòng ở 5 MB sang `.1`), timestamp giờ địa phương (`GetLocalTime`), `log_*_throttled!` chống spam vòng lặp, và global panic hook kèm backtrace cho bản release (`windows_subsystem = "windows"`).
- Gắn log vào các điểm lỗi/cảnh báo ở [src/main.rs](file:///d:/Teyvat__map/src/main.rs), [src/config.rs](file:///d:/Teyvat__map/src/config.rs), [src/data.rs](file:///d:/Teyvat__map/src/data.rs), [src/capture.rs](file:///d:/Teyvat__map/src/capture.rs), [src/locator.rs](file:///d:/Teyvat__map/src/locator.rs), [src/underground_locator.rs](file:///d:/Teyvat__map/src/underground_locator.rs), [src/tray.rs](file:///d:/Teyvat__map/src/tray.rs), [src/app.rs](file:///d:/Teyvat__map/src/app.rs).
- Thêm nút `Mở log` trong Debug HUD ([src/ui_overlay.rs](file:///d:/Teyvat__map/src/ui_overlay.rs)) để mở nhanh thư mục log.
- Kiểm thử: `cargo test --release` (50 passed), `cargo build --release`, và `target\release\teyvat_map.exe --self-check` (`SELF_CHECK_PASSED`, `EXIT=0`, log đã ghi timestamp thực tế).

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp khi chạy/tele liên tục trong game thật giữa mặt đất và các tầng hầm chồng nhau.
- Còn 7 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`, `src/underground_locator.rs`.

## Bước tiếp theo
- Mở `target\release\teyvat_map.exe`, bật Live Tracker (`[L]`/`Ctrl+V`) và test thực tế trong game; nếu gặp lỗi định vị/capture/mạng, bấm nút Info -> `Mở log` để xem chi tiết trong `teyvat_map.log`.
