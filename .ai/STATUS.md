# Project Status

- **Updated:** 2026-12-07 01:40
- **Branch / Focus:** `main` — Bù lệch tọa độ vùng đảo ngoài khơi (Inazuma & Khu Nghỉ Dưỡng Nhàn Nhã) giữa tile AppSample (`v72-rc1`) và dữ liệu HoYoLab

## Vừa làm xong
- Quét đối chiếu toàn bộ 65 `Anchor` của Teyvat giữa `map_z1_gray.npy` (HoYoLab) và AppSample `v72-rc1` (`z=12`/`z=13`): chỉ có 2 cụm đảo bị dịch trên AppSample là **Inazuma** (`dx = -2202.9, dy = 0.6`) và **Khu Nghỉ Dưỡng Nhàn Nhã** bên Natlan (`dx = +2000.7, dy = 0.1`); toàn bộ đất liền, Nod-Krai và Snezhnaya khớp chuẩn.
- Gom cấu hình bù tọa độ thành bảng `APPSAMPLE_REGION_OFFSETS` tại [src/config.rs](file:///d:/Teyvat__map/src/config.rs) (`hoyolab_xy_to_display_xy`, `hoyolab_box_to_display_box`).
- Áp dụng bù tọa độ khi nạp markers, anchor hiển thị, tầng ngầm hiển thị và kết quả định vị trong [src/app.rs](file:///d:/Teyvat__map/src/app.rs), giữ nguyên tọa độ HoYoLab gốc cho `TeyvatMinimapLocator` (`anchors_leaf_boxes`, `locator_underground_data`).
- Chạy `cargo test --release`: **58/58** unit test pass (`0 failed`).

## Đang dở / Vấn đề cần lưu ý
- Còn 9 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`, `src/underground_locator.rs`.
- Nếu muốn mở rộng sang test thực tế trên game hoặc chạy `--self-check`, có thể chạy trực tiếp `target\release\teyvat_map.exe`.

## Bước tiếp theo
- Commit thay đổi chuyển `src_test_HD/` sang `src/` nếu đã sẵn sàng lưu snapshot Git.
