# Teyvat Interactive Map Viewer & Minimap Locator

Ứng dụng desktop xem bản đồ tương tác Genshin Impact (Teyvat) kết hợp định vị vị trí nhân vật theo thời gian thực từ minimap trong game. Dự án được viết bằng **Rust (`eframe`/`egui` GPU + OpenCV 5.1.0 C++)** tại `D:\Teyvat__map` (kèm bản backup Python PySide6) và đã hợp nhất toàn bộ dữ liệu index vào trong project, không còn phụ thuộc vào repo cũ `D:\teyvat_minimap_locator`.

---

## 1. Tính năng chính

- **Bản đồ tương tác tăng tốc GPU (`eframe`/`egui 0.38`)**:
  - Nạp và lọc **90,298 markers** thuộc **719 loại điểm** (`spot_kinds.json`), kèm **65 vùng parent anchors**.
  - Downscale icon về tối đa `64×64` khi nạp để tối ưu RAM, tải & giải mã tile `.webp` đa luồng qua `AssetWorkerPool`.
- **Định vị minimap live (hỗ trợ cả ngoài trời & trong thành phố)**:
  - Hoạt động với cài đặt **Minimap cố định hướng Bắc (Lock)**.
  - Chỉnh tay tần số quét **`scan_hz` (`0.5 – 15.0 Hz`)** bằng slider và nút preset (`1 / 2 / 4 / 8 / 10 Hz`), cập nhật tức thì qua `AtomicU32`.
  - Hỗ trợ cả định vị từ ảnh chụp màn hình / clipboard (`SingleLocate`).
- **Chế độ bong bóng nổi kiểu chat-head (`src/bubble.rs`)**:
  - Tự động thu về bong bóng tròn khi cửa sổ chính mất focus hoặc thu nhỏ (có thể bật/tắt `auto_bubble`).
  - Dùng secondary viewport kết hợp Win32 `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` + `CreateEllipticRgn` / `SetWindowRgn`.
  - Kéo thả tự do trên màn hình (`GetCursorPos`), cuộn chuột để zoom, menu chuột phải thao tác nhanh.

---

## 2. Cấu trúc thư mục dự án (`D:\Teyvat__map`)

```text
D:\Teyvat__map\
├── Cargo.toml               # Khai báo dependencies Rust (eframe, opencv, windows, memmap2...)
├── .gitignore               # Bỏ qua /target/, /locator_index/, *.dll, __pycache__/, *.pyc
├── README.md                # Tài liệu tổng hợp dự án (file này)
├── HANDOFF.md               # Ghi chú bàn giao phiên trước
├── spot_kinds.json          # Dữ liệu 90,298 markers & 719 loại điểm (~22.5 MB)
├── icons_data\              # Pin marker và icon cục bộ
├── locator_index\           # Bộ index SIFT+FLANN & bản đồ xám (không commit Git)
│   ├── index_meta.npz       # 92,578 keypoints + descriptors (~48.9 MB)
│   ├── flann.index          # KD-Tree FLANN index (~17.8 MB)
│   └── map_z1_gray.npy      # Bản đồ xám z=-1 kích thước 14336×12288 (~176 MB)
├── src\
│   ├── main.rs              # Entry point, CLI (--no-cache, --index-dir, --self-check, --test-capture)
│   ├── config.rs            # Hằng số, UserSettings, resolve_index_dir
│   ├── data.rs              # fetch_map_meta, fetch_anchors, load_spot_kinds, MarkerIndex, AssetWorkerPool
│   ├── locator.rs           # TeyvatMinimapLocator, Hybrid 3-tier TrackingSession, Visual Odometry, build_index_from_tiles
│   ├── capture.rs           # Chụp màn hình 3 tầng (DXGI -> PrintWindow -> BitBlt) & LiveTracker
│   ├── bubble.rs            # SharedMapView & render_bubble_viewport (bong bóng nổi GPU)
│   └── app.rs               # TeyvatMapApp UI, bộ lọc, font tiếng Việt, run_self_check, run_capture_test
├── test.py                  # Bản backup Python (PySide6)
├── minimap_locator.py       # Module định vị Python backup
└── prefetch_tiles.py        # Script tải trước tile bản đồ
```

### Thư mục cache & cấu hình runtime (`%USERPROFILE%\.cache\teyvat_map`)
- `2\{z}\{tx}_{ty}.webp` — Cache tile bản đồ Teyvat.
- `anchors_cache.json.gz` — Cache danh sách vùng bản đồ (TTL 24 giờ).
- `labels_cache.bin`, `markers_cache.bin`, `underground_marker.png`.
- `user_settings.json` — Lưu cấu hình người dùng (`scan_hz`, `auto_bubble`, `bubble_size`, `bubble_pos`, `zoom`, `center`, `visible_label_ids`, ...; tương thích ngược nhờ `#[serde(flatten)] extra`).
- `debug_last_roi.png` — Ảnh ROI góc minimap được lưu khi chạy `--test-capture`.

---

## 3. Kiến trúc kỹ thuật cốt lõi

### 3.1. Hệ quy chiếu tọa độ
- Index `z=0` của locator đặt gốc tại tile `(16, 16)` tương ứng `LOCATOR_Z0_TILE_OFFSET_PX = 4096.0 px`.
- Công thức quy đổi sang tọa độ bản đồ trong `locator_z0_to_map_xy`:
  ```rust
  map_x = x_z0 + 4096.0 - origin[0]
  map_y = y_z0 + 4096.0 - origin[1]
  ```
  (Với `origin = [24207.0, 16411.0]` mặc định của bản đồ Teyvat).

### 3.2. Thuật toán định vị Hybrid 3 tầng (`src/locator.rs`)
Minimap trong Genshin Impact khi đi vào **thành phố** (như Cảng Dornman, Thị Trấn Nasha, Mondstadt, Liyue...) tự zoom gần **3×** (`scale_z1 ≈ 0.277` so với `0.833` ngoài trời) và chứa rất nhiều icon shop/NPC/quest, khiến SIFT thuần dễ mất dấu. `TeyvatMinimapLocator::track_frame` sử dụng `TrackingSession` theo 3 tầng:

1. **Tầng 1 — Frame-to-Frame Minimap Visual Odometry (`estimate_minimap_odometry`)**:
   - So khớp trực tiếp frame minimap hiện tại `t` với frame trước `t-1` ở độ phân giải `0.5×` bằng `TM_CCOEFF_NORMED`.
   - Dùng mask hình vành khuyên (`0.38 * rc .. R_out`) để che mũi tên nhân vật và phần nón sáng góc nhìn camera (FOV cone) ở tâm.
   - Icon shop/NPC trượt đồng bộ với mặt đất nên trở thành điểm bám tốt, tính ra độ dịch chuyển `(move_x_px, move_y_px)` với độ chính xác subpixel; nếu chưa khóa lại được vào bản đồ gốc thì vẫn trả về tọa độ cập nhật liên tục (`stage = "odometry"`).
2. **Tầng 2 — Local Multi-Scale Masked `matchTemplate` (`locate_local_template_on_crop`)**:
   - Cắt một patch quanh vị trí dự đoán trên `map_z1_gray.npy` (đọc qua `memmap2`) và đối chiếu ở các tỷ lệ lân cận (kèm các mốc chuyển zoom `0.278, 0.32, 0.45, 0.65, 0.833`).
   - Khóa lại tọa độ tuyệt đối (`local_template` / `local_template_city`) để triệt tiêu sai số tích lũy (drift), đồng thời giữ bám ở những khu vực thưa keypoint SIFT như Thị Trấn Nasha.
   - Định kỳ gọi dự phòng `locate_local_sift_on_crop` nếu template chưa khớp.
3. **Tầng 3 — Global SIFT + FLANN (`locate_global_extracted`)**:
   - **Pass 1 (`1.0×`)** + **Pass 2 (`0.45×`, `_city`)** với dải tỷ lệ mở rộng `0.20..=2.50`.
   - Khi số inliers từ `6–7` (thường gặp ở minimap thành phố bị zoom 3×), bắt buộc xác thực chéo bằng `verify_template_score >= 0.55` để tránh khớp nhầm.
   - Khi người chơi **Teleport / Loading**, odometry tự loại do mất tương quan → rơi xuống Tầng 3 để khóa lại vị trí mới trên toàn bản đồ.
   - Cờ `has_cyan_arrow` trong `ExtractedMinimap` giúp phát hiện lúc người chơi mở bản đồ lớn/menu (không ghi đè `last_crop_gray` bằng khung menu, tránh trôi vị trí).

### 3.3. Pipeline chụp màn hình game (`src/capture.rs`)
- Tự tìm cửa sổ game theo đúng tên tiến trình `genshinimpact.exe` / `yuanshen.exe` (`OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW`), fallback sang `UnityWndClass`.
- Chụp vùng ROI góc trên trái minimap qua **3 tầng tự động**:
  1. `DXGI Desktop Duplication` (hỗ trợ cả HDR `R16G16B16A16_FLOAT`, `BGRA`, `RGBA`).
  2. `PrintWindow(PW_RENDERFULLCONTENT)`.
  3. GDI `BitBlt`.
- Phát hiện khung hình đen (`mat_max_luma <= 5`) để tự fallback sang tầng tiếp theo.

### 3.4. Lưu ý kỹ thuật quan trọng khi code tiếp
- **OpenCV 5.1.0 + `opencv` crate `0.102`**:
  - `cvtColor` và `warp_affine` yêu cầu tham số `AlgorithmHint::ALGO_HINT_DEFAULT`.
  - `imgproc::match_template` khi truyền `mask` có thể trả về `NaN`/`Inf` trên vùng đồng nhất — hàm `scan_template_peak` luôn lọc giá trị ngoài `[-1.001, 1.001]`.
  - Trong `TeyvatMinimapLocator`, trường `flann: flann::Index` **phải khai báo trước** `descriptors: Mat` để drop đúng thứ tự.
- **`eframe 0.38.0`**:
  - Trait `eframe::App` tách `logic(&mut self, ctx, frame)` và `ui(&mut self, ui, frame)`.
  - Không gửi `ViewportCommand::RequestPaintWhileHidden` liên tục trong `logic()` để tránh CPU 100% khi ẩn cửa sổ chính sang bong bóng.
- **Console trên bản Release**:
  - `src/main.rs` đặt `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`. Khi chạy `--self-check` hoặc `--test-capture` từ shell không gắn console trực tiếp (pipe), bản `target\debug\teyvat_map.exe` sẽ in đầy đủ log ra stdout.

---

## 4. Môi trường & Toolchain (Windows)

| Thành phần | Phiên bản / Đường dẫn |
| :--- | :--- |
| **Rust** | `rustc 1.100.1` / `cargo 1.100.1` (`stable-x86_64-pc-windows-msvc`) |
| **VS Build Tools 2022** | `17.14.45` (`MSVC 14.44.35207`) |
| **LLVM (`libclang`)** | `23.1.7` (`C:\Program Files\LLVM\bin\libclang.dll`) |
| **OpenCV C++** | `5.1.0` tại `C:\Users\anthv\tools\opencv` (`opencv_world510.lib`, `opencv_world510.dll`) |
| **Python (bản backup)** | `PySide6 6.12.0`, `cv2 5.1.0`, `numpy 2.5.5`, `PIL 13.0.0`, `requests 2.34.2` |

### Biến môi trường cần thiết khi build Rust
- `OPENCV_INCLUDE_PATHS` = `C:\Users\anthv\tools\opencv\build\include`
- `OPENCV_LINK_PATHS` = `C:\Users\anthv\tools\opencv\build\x64\vc16\lib`
- `OPENCV_LINK_LIBS` = `opencv_world510`
- `LIBCLANG_PATH` = `C:\Program Files\LLVM\bin`
- `PATH` gồm `%USERPROFILE%\.cargo\bin`, `C:\Program Files\LLVM\bin`, `C:\Users\anthv\tools\opencv\build\x64\vc16\bin`

---

## 5. Hướng dẫn Build, Chạy & Kiểm thử

### Thứ tự tìm kiếm `locator_index` (`resolve_index_dir`)
1. Tham số CLI `--index-dir <path>`
2. Biến môi trường `TEYVAT_LOCATOR_INDEX_DIR`
3. `<thư_mục_dự_án>\locator_index` (mặc định nạp từ `D:\Teyvat__map\locator_index`)
4. `%USERPROFILE%\.cache\teyvat_map\locator_index`

### Lệnh PowerShell build & chạy

```powershell
# Nạp biến môi trường (nếu shell mới chưa tự nhận)
$env:PATH = "$env:USERPROFILE\.cargo\bin;C:\Program Files\LLVM\bin;C:\Users\anthv\tools\opencv\build\x64\vc16\bin;$env:PATH"
$env:OPENCV_INCLUDE_PATHS = 'C:\Users\anthv\tools\opencv\build\include'
$env:OPENCV_LINK_PATHS = 'C:\Users\anthv\tools\opencv\build\x64\vc16\lib'
$env:OPENCV_LINK_LIBS = 'opencv_world510'
$env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'

# 1. Chạy unit test
cargo test --release --manifest-path D:\Teyvat__map\Cargo.toml

# 2. Build bản Release và copy OpenCV DLL
cargo build --release --manifest-path D:\Teyvat__map\Cargo.toml
Copy-Item "C:\Users\anthv\tools\opencv\build\x64\vc16\bin\opencv_world510.dll" "D:\Teyvat__map\target\release\" -Force

# 3. Chạy ứng dụng
D:\Teyvat__map\target\release\teyvat_map.exe
```

### Các cờ CLI hỗ trợ
- `--no-cache` — Bỏ qua cache anchors và tải lại mới.
- `--index-dir <path>` — Chỉ định thư mục chứa bộ index locator.
- `--self-check` — Tự kiểm tra toàn bộ dữ liệu, load index và đối chiếu bộ ảnh mẫu trong `D:\Img_test` (nên dùng `target\debug\teyvat_map.exe --self-check` nếu muốn xem đầy đủ log stdout qua pipe).
- `--test-capture` — Chụp thử 3 lần từ cửa sổ game đang mở, lưu ROI ra `debug_last_roi.png` và chạy `track_frame`.

---

## 6. Trạng thái kiểm thử hiện tại

- **`cargo test --release`**: **4/4 passed**:
  - `config::tests::settings_clamps_scan_hz`
  - `config::tests::settings_roundtrip_preserves_scan_hz_and_extra`
  - `locator::tests::npy_f32_roundtrip_and_coord_conversion`
  - `locator::tests::odometry_recovers_synthetic_shift_and_rejects_unrelated`
- **`cargo build --release`**: Biên dịch thành công, đã cập nhật `D:\Teyvat__map\target\release\teyvat_map.exe`.
- **`target\debug\teyvat_map.exe --self-check`**: **EXIT=0 (`SELF_CHECK_PASSED`)**:
  - Nạp `90,298` markers, `719` labels, `65` parent anchors và `92,578` keypoints từ `D:\Teyvat__map\locator_index`.
  - **Cảng Dornman (2 ảnh thành phố)**: khớp toàn cục ở `scale_z1 ≈ 0.277` (`stage1_flann` & `stage2_local_sift`), kiểm tra chuyển mượt từ zoom ngoài trời `0.833` sang `local_template_city`.
  - **Thị Trấn Nasha (thành phố ít keypoint)**: khóa qua `local_template_city` với `score = 0.7685`, kiểm thử odometry dịch chuyển `(-10, +7) px` ra `(9.89, -7.04) px` (`score = 0.8827`), và phục hồi vị trí khi teleport sang Cảng Dornman.

---

## 7. Gợi ý việc làm tiếp cho project mới

1. **Test trực tiếp trong game** với `D:\Teyvat__map\target\release\teyvat_map.exe` khi đi bộ / chạy / teleport giữa ngoài trời và các thành phố (Cảng Dornman, Thị Trấn Nasha, Mondstadt, Liyue, Fontaine) để tinh chỉnh thêm ngưỡng odometry / `scan_hz` nếu cần.
2. **Dọn gọn code (tùy chọn)**: xử lý 8 cảnh báo `dead_code` hiện có (`force_refresh`, `API_BASE`, `area_id`, `LocateTimings`, `extract_minimap_and_mask`, `locate_with_fallback`, v.v.).
3. **Khởi tạo Git sạch**: xóa các file backup Python cũ (`test.py`, `minimap_locator.py`, `prefetch_tiles.py`, `HANDOFF.md`) khi không còn cần đối chiếu, sau đó `git init` / `git commit` tại `D:\Teyvat__map`.
