# Project Map

## Tổng quan
- **Mục tiêu:** Ứng dụng desktop xem bản đồ tương tác Genshin Impact (Teyvat) kết hợp định vị vị trí nhân vật thời gian thực từ minimap (cả ngoài trời lẫn thành phố zoom 3×) và chế độ bong bóng nổi kiểu chat-head.
- **Tech stack:** Rust (`eframe`/`egui 0.38`, `opencv 0.102` + OpenCV C++ 5.1.0, `windows 0.61`, `memmap2`, `reqwest`, `image`, `crossbeam-channel`); bản backup Python cũ (`PySide6`, `cv2`).
- **Lệnh chính:** `cargo test --release --manifest-path D:\Teyvat__map\Cargo.toml` · `cargo build --release --manifest-path D:\Teyvat__map\Cargo.toml` · `target\debug\teyvat_map.exe --self-check`

## Bản đồ chức năng (Feature Index)
| Chức năng | File chính | Chi tiết | Ghi chú |
| :--- | :--- | :--- | :--- |
| Entry point & CLI | `src/main.rs`, `build.rs`, `app.rc` | - | Cờ `--no-cache`, `--index-dir`, `--self-check`, `--test-capture`, `--rebuild-index`; nhúng icon `.ico` vào `.exe` + cửa sổ (`icons/app_icon.*`); `windows_subsystem = "windows"` ở bản release |
| Log lỗi & Panic hook | `src/logger.rs` | - | Ghi log xoay vòng (`logs/teyvat_map.log`, tối đa 5 MB + `.1`), `log_*_throttled!` chống spam, panic hook kèm backtrace, nút `Mở log` trong Debug HUD |
| Cấu hình & Settings | `src/config.rs` | - | Hằng số (`API_POINT_INFO`, `APPSAMPLE_*`), `UserSettings` (`scan_hz`, `auto_bubble`, `show_pinned_markers`, `pinned_marker_ids`, `route_node_count`, `route_label_ids`), `resolve_index_dir`, `hoyolab_auth_path`, `hoyomap_marks_cache_path`, `log_dir` |
| Đồng bộ HoYoMap 1 chiều | `src/hoyomap.rs` | - | Kéo danh sách điểm đã mark (`GET mark_map_point_list`), parser Cookie / `Copy as cURL`, lưu `hoyolab_auth.json` & `hoyomap_marks.json.gz`, merge cộng dồn giữ nguyên ghim local |
| Dữ liệu bản đồ & Tiles | `src/data.rs`, `spot_kinds.json` | - | 90,298 markers / 719 loại điểm, 65 parent anchors, `PointInfo` + cache ảnh (`point_images/`), `MarkerIndex`, `AssetWorkerPool` tải/giải mã tile AppSample `.jpg` (`v72-rc1`, `z=10..15`) |
| Định vị minimap Hybrid 3 tầng | `src/locator.rs`, `src/underground_locator.rs` | `.ai/modules/locator.md` | Visual Odometry → Local Multi-Scale Template/SIFT (mặt đất & tầng ngầm lân cận) → Global SIFT+FLANN (`locator_index/`, `underground_index/`) |
| Chụp màn hình & Live Tracker | `src/capture.rs` | `.ai/modules/locator.md` | 3 tầng `PrintWindow` (khi bắt được `HWND` game, không bị bong bóng che) → `DXGI` → `BitBlt`, tự nhận tiến trình `genshinimpact.exe`/`yuanshen.exe`, `LiveTracker` |
| Chế độ bong bóng nổi (Chat-head) | `src/bubble.rs` | - | `SharedMapView`, `render_bubble_viewport`, viền vàng kép kiểu la bàn minimap + tick hướng Bắc, vẽ route điều hướng + mũi tên vành + menu chuột phải, Win32 `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` + `CreateEllipticRgn` |
| System Tray (chạy ngầm) | `src/tray.rs` | - | Icon khay hệ thống (`Shell_NotifyIconW`) hiển thị ở vùng Show hidden icons khi chạy/chạy ngầm, click trái bật/khôi phục bản đồ, chuột phải mở menu (`Mở bản đồ`, `Thu về bong bóng`, `Thoát`) |
| Điều hướng Route chim bay | `src/route.rs` | - | `ActiveRoute`, `collect_route_candidates`, `build_shortest_route` (Fixed-Start Open k-TSP 3 pha), `paint_route_overlay` + clip hình tròn & mũi tên vành bong bóng |
| Asset UI HoYoLAB | `src/ui_assets.rs`, `icons_data/ui/` | - | Nạp 12 texture PNG chính thức từ HoYoLAB (crest Teyvat, icon 8 khu vực, avatar khách, `pop_bg_texture.png`) vào `egui::TextureHandle` |
| Hệ thống theme & icon vector | `src/theme.rs` | - | Bảng màu HoYoLAB (`BG_VOID`, `BG_RAIL`, `BG_PANEL`, `BG_TILE_DARK`, `GOLD_PRIMARY`, `PARCHMENT_BG`), `setup_genshin_fonts`, `draw_hoyolab_toggle_switch`, `draw_hoyolab_primary_cta`, `VectorIcon`, WCAG >= 4.5:1 |
| Thanh bên nổi HoYoLAB | `src/ui_sidebar.rs` | - | Bảng nổi bo góc (`376px`): header khu vực + dropdown chuyển vùng, tìm kiếm + nút `Ghim`, rail danh mục trái (`94px`) + lưới ghim 4 cột, tab `Tuyến Đường`, `La Bàn Định Vị`, thanh pill ghim đang bật |
| Lớp phủ HUD, modal & popup | `src/ui_overlay.rs` | - | Toolbar nổi góc phải trên, slider zoom dọc kim cương, bộ lọc tầng + switch `Điểm Dịch Chuyển` góc dưới trái, modal `Thiết Lập` & `Đồng Bộ HoYoMap`, `draw_marker_detail_popup`, `paint_genshin_anchor` |
| UI bản đồ chính & Kiểm thử tích hợp | `src/app.rs` | - | `TeyvatMapApp` (`eframe 0.38` tách `logic`/`ui`), tích hợp `theme`/`ui_sidebar`/`ui_overlay`, chặn thao tác nền khi hover HUD nổi, `run_self_check`, `run_capture_test` |
| Bản backup Python & tiện ích tile | `test.py`, `minimap_locator.py`, `prefetch_tiles.py` | - | Bản PySide6 cũ để đối chiếu, không dùng trong binary Rust |

## Cấu trúc thư mục chính
- `src/` — Toàn bộ mã nguồn ứng dụng Rust (`teyvat_map`).
- `locator_index/` — Bộ index SIFT+FLANN (`index_meta.npz`, `flann.index`, `map_z1_gray.npy`, bị ignore trong Git).
- `icons_data/` — Pin marker, icon 719 loại điểm (`icons/`), và asset UI chính thức từ HoYoLAB (`ui/`).
- `spot_kinds.json` — Dữ liệu 90,298 markers & 719 loại điểm (~22.5 MB).
- `%USERPROFILE%\.cache\teyvat_map\` — Cache runtime (`tiles_appsample\v72-rc1\` `.jpg`, `anchors_cache.json.gz`, `user_settings.json`, `debug_last_roi.png`, `logs\teyvat_map.log`).

## Lưu ý build & runtime (Windows)
- Cần env: `OPENCV_INCLUDE_PATHS`, `OPENCV_LINK_PATHS`, `OPENCV_LINK_LIBS=opencv_world510`, `LIBCLANG_PATH`, và `PATH` chứa `cargo`, LLVM, OpenCV `vc16\bin` (chi tiết trong `README.md`).
- Copy `opencv_world510.dll` cạnh `target\release\teyvat_map.exe` sau khi build release.
- `eframe 0.38`: không spam `ViewportCommand::RequestPaintWhileHidden` trong `logic()` kẻo CPU 100% khi ẩn về bong bóng.
