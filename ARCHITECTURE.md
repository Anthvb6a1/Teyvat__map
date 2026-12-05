# ARCHITECTURE

> Tài liệu ngữ cảnh dùng chung cho toàn đội (PM/Tech Lead, Coder, Reviewer/QA). Mọi phiên Copilot mới đều đọc file này cùng các tài liệu trong `.ai/` (`.ai/MAP.md`, `.ai/STATUS.md`, `.ai/modules/locator.md`) trước khi code để nắm đúng thiết kế hiện tại.

## 1. Tổng quan dự án
- **Tên dự án:** Teyvat Map (`teyvat_map`)
- **Mục tiêu:** Ứng dụng desktop xem bản đồ tương tác Genshin Impact (Teyvat) kết hợp định vị vị trí nhân vật thời gian thực từ minimap (cả ngoài trời lẫn thành phố zoom 3×) và chế độ bong bóng nổi kiểu chat-head.

## 2. Tech Stack & Runtime
- **Ngôn ngữ / Framework:** Rust (`eframe`/`egui 0.38`, `opencv 0.102` + OpenCV C++ 5.1.0, `windows 0.61`, `memmap2`, `reqwest`, `image`, `crossbeam-channel`).
- **Lệnh chạy & Kiểm thử chuẩn:**
  - Test: `cargo test --release --manifest-path D:\Teyvat__map\Cargo.toml` (hoặc `--manifest-path Cargo.toml` trong worktree)
  - Build: `cargo build --release`
  - Self-check: `target\release\teyvat_map.exe --self-check`

## 3. Cấu trúc thư mục
- Xem chi tiết trong `.ai/MAP.md` và trạng thái mới nhất trong `.ai/STATUS.md`:
  - `src/main.rs` — Entry point & CLI (`--no-cache`, `--index-dir`, `--self-check`, `--test-capture`).
  - `src/config.rs` — Hằng số marker (`MARKER_PIN_TIP_Y`, `MARKER_PIN_ICON_CENTER_Y`, `UNDERGROUND_MARKER_ICON_CENTER_Y`, ...), `UserSettings`.
  - `src/data.rs` — Dữ liệu bản đồ, `Marker`, `MarkerIndex`, `area_name`, `AssetWorkerPool`.
  - `src/locator.rs` — Định vị minimap Hybrid 3 tầng (chi tiết ở `.ai/modules/locator.md`).
  - `src/capture.rs` — Chụp màn hình & `LiveTracker`.
  - `src/bubble.rs` — Chế độ bong bóng nổi (`SharedMapView`, `render_bubble_viewport`).
  - `src/app.rs` — UI bản đồ chính (`TeyvatMapApp`), bộ lọc vùng/loại điểm, render & tương tác hover/tooltip marker.

## 4. Quy ước & Quyết định thiết kế
- Chỉ thao tác Git ở local (`git status`, `git diff`, `git add`, `git commit`); **tuyệt đối không chạy `git push`**.
- Mọi thay đổi phải chạy `cargo test --release` và `cargo build --release` thực tế trước khi chuyển `READY_FOR_REVIEW`.
- Vị trí mũi nhọn pin (`(sx, sy)` với `tip_y = MARKER_PIN_TIP_Y` hoặc `1.0` cho underground) luôn giữ nguyên để chỉ đúng tọa độ thật của marker trên bản đồ; tâm tương tác (hover hit-test & vòng tròn highlight) nằm tại tâm phần đầu icon của pin.
