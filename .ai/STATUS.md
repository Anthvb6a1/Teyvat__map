# Project Status

- **Updated:** 2026-12-07 00:28
- **Branch / Focus:** `main` — Đã chuyển `src_test_HD/` thành mã nguồn chính `src/` (nguồn tile AppSample HD 2× + index SIFT+FLANN HoYoLAB)

## Vừa làm xong
- Chuyển toàn bộ mã nguồn từ `src_test_HD/` sang [src/](file:///d:/Teyvat__map/src), bỏ hậu tố `(HD Test)` khỏi tiêu đề cửa sổ trong [src/main.rs](file:///d:/Teyvat__map/src/main.rs).
- Gỡ binary phụ `teyvat_map_hd` khỏi [Cargo.toml](file:///d:/Teyvat__map/Cargo.toml), xóa thư mục `src_test_HD/` và file `target/release/teyvat_map_hd.*`.
- Chạy `cargo test --release`: **53/53** unit test pass (`0 failed`, 9 cảnh báo `dead_code` cũ).
- Build lại bản phát hành [target/release/teyvat_map.exe](file:///d:/Teyvat__map/target/release/teyvat_map.exe) (`14,132,736` bytes), có sẵn `opencv_world510.dll` cạnh `.exe`.

## Đang dở / Vấn đề cần lưu ý
- Còn 9 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`, `src/underground_locator.rs`.
- Nếu muốn mở rộng sang test thực tế trên game hoặc chạy `--self-check`, có thể chạy trực tiếp `target\release\teyvat_map.exe`.

## Bước tiếp theo
- Commit thay đổi chuyển `src_test_HD/` sang `src/` nếu đã sẵn sàng lưu snapshot Git.
