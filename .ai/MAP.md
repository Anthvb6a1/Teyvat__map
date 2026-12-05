# Project Map

## Tổng quan
- **Mục tiêu:** Ứng dụng desktop xem bản đồ tương tác Genshin Impact (Teyvat) kết hợp định vị vị trí nhân vật thời gian thực từ minimap (cả ngoài trời lẫn thành phố zoom 3×) và chế độ bong bóng nổi kiểu chat-head.
- **Tech stack:** Rust (`eframe`/`egui 0.38`, `opencv 0.102` + OpenCV C++ 5.1.0, `windows 0.61`, `memmap2`, `reqwest`, `image`, `crossbeam-channel`); bản backup Python cũ (`PySide6`, `cv2`).
- **Lệnh chính:** `cargo test --release --manifest-path D:\Teyvat__map\Cargo.toml` · `cargo build --release --manifest-path D:\Teyvat__map\Cargo.toml` · `target\debug\teyvat_map.exe --self-check`

## Bản đồ chức năng (Feature Index)
| Chức năng | File chính | Chi tiết | Ghi chú |
| :--- | :--- | :--- | :--- |
| Entry point & CLI | `src/main.rs` | - | Cờ `--no-cache`, `--index-dir`, `--self-check`, `--test-capture`; `windows_subsystem = "windows"` ở bản release |
| Cấu hình & Settings | `src/config.rs` | - | Hằng số (`API_POINT_INFO`), `UserSettings` (`scan_hz`, `auto_bubble`, `show_pinned_markers`, `pinned_marker_ids`), `resolve_index_dir` |
| Dữ liệu bản đồ & Tiles | `src/data.rs`, `spot_kinds.json` | - | 90,298 markers / 719 loại điểm, 65 parent anchors, `PointInfo` + cache ảnh (`point_images/`), `MarkerIndex`, `AssetWorkerPool` tải/giải mã `.webp` |
| Định vị minimap Hybrid 3 tầng | `src/locator.rs` | `.ai/modules/locator.md` | Visual Odometry → Local Multi-Scale Template/SIFT → Global SIFT+FLANN (`locator_index/`) |
| Chụp màn hình & Live Tracker | `src/capture.rs` | `.ai/modules/locator.md` | 3 tầng DXGI → `PrintWindow` → `BitBlt`, tự nhận tiến trình `genshinimpact.exe`/`yuanshen.exe`, `LiveTracker` |
| Chế độ bong bóng nổi (Chat-head) | `src/bubble.rs` | - | `SharedMapView`, `render_bubble_viewport`, viền vàng kép kiểu la bàn minimap + tick hướng Bắc, Win32 `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` + `CreateEllipticRgn` |
| Hệ thống theme & icon vector | `src/theme.rs` | - | Bảng màu Genshin (`BG_VOID`, `GOLD_PRIMARY`, `PARCHMENT_BG`), `setup_genshin_fonts`, `apply_genshin_theme`, `VectorIcon` (không emoji), WCAG >= 4.5:1 |
| Thanh bên trái Genshin | `src/ui_sidebar.rs` | - | Thanh bên 344px đóng/mở được: tab `Điểm Đánh Dấu` (bật/tắt điểm đã ghim, chip khu vực, lưới thẻ 2 cột) & `La Bàn Định Vị`, `SidebarAction` |
| Lớp phủ HUD & tooltip bản đồ | `src/ui_overlay.rs` | - | Nút mở sidebar, thanh điều khiển phải + trượt zoom dọc, pill thông tin/debug, `draw_genshin_tooltip`, `draw_marker_detail_popup`, `draw_point_image_lightbox`, `paint_genshin_anchor` |
| UI bản đồ chính & Kiểm thử tích hợp | `src/app.rs` | - | `TeyvatMapApp` (`eframe 0.38` tách `logic`/`ui`), tích hợp `theme`/`ui_sidebar`/`ui_overlay`, chặn thao tác nền khi hover HUD nổi, `run_self_check`, `run_capture_test` |
| Bản backup Python & tiện ích tile | `test.py`, `minimap_locator.py`, `prefetch_tiles.py` | - | Bản PySide6 cũ để đối chiếu, không dùng trong binary Rust |

## Cấu trúc thư mục chính
- `src/` — Toàn bộ mã nguồn ứng dụng Rust (`teyvat_map`).
- `locator_index/` — Bộ index SIFT+FLANN (`index_meta.npz`, `flann.index`, `map_z1_gray.npy`, bị ignore trong Git).
- `icons_data/` — Pin marker và icon cục bộ.
- `spot_kinds.json` — Dữ liệu 90,298 markers & 719 loại điểm (~22.5 MB).
- `%USERPROFILE%\.cache\teyvat_map\` — Cache runtime (tiles `.webp`, `anchors_cache.json.gz`, `user_settings.json`, `debug_last_roi.png`).

## Lưu ý build & runtime (Windows)
- Cần env: `OPENCV_INCLUDE_PATHS`, `OPENCV_LINK_PATHS`, `OPENCV_LINK_LIBS=opencv_world510`, `LIBCLANG_PATH`, và `PATH` chứa `cargo`, LLVM, OpenCV `vc16\bin` (chi tiết trong `README.md`).
- Copy `opencv_world510.dll` cạnh `target\release\teyvat_map.exe` sau khi build release.
- `eframe 0.38`: không spam `ViewportCommand::RequestPaintWhileHidden` trong `logic()` kẻo CPU 100% khi ẩn về bong bóng.
