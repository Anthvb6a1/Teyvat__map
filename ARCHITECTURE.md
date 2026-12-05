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
  - `src/data.rs` — Dữ liệu bản đồ, `Marker`, `MarkerIndex`, `area_name`, `parent_category_name`, `parent_category_sort_key`, `AssetWorkerPool`.
  - `src/locator.rs` — Định vị minimap Hybrid 3 tầng (chi tiết ở `.ai/modules/locator.md`).
  - `src/capture.rs` — Chụp màn hình & `LiveTracker`.
  - `src/bubble.rs` — Chế độ bong bóng nổi (`SharedMapView`, `render_bubble_viewport`).
  - `src/theme.rs` — Design tokens Genshin Impact / HoYoLAB (`BG_VOID`, `BG_PANEL`, `BG_PANEL_HUD`, `BG_SURFACE`, `PARCHMENT_BG`, `PARCHMENT_TEXT`, `GOLD_PRIMARY`, `GOLD_BRIGHT`, `TEXT_PRIMARY`, `TEXT_SECONDARY`, `ANEMO_ACCENT`), font (`setup_genshin_fonts`, `serif_font`), theme `egui` (`apply_genshin_theme`), vector icons (`VectorIcon`, `draw_vector_icon`), và helper kiểm tra tương phản WCAG (`contrast_ratio`).
  - `src/ui_sidebar.rs` — UI thanh bên trái Genshin đóng/mở được (`SidebarState`, `SidebarAction`, `draw_genshin_sidebar`).
  - `src/ui_overlay.rs` — UI lớp phủ bản đồ nổi (`MapOverlayState`, `OverlayAction`, `draw_map_overlays`, `draw_genshin_tooltip`, `paint_genshin_anchor`).
  - `src/app.rs` — UI bản đồ chính (`TeyvatMapApp`), tích hợp `theme`/`ui_sidebar`/`ui_overlay`, bộ lọc vùng/nhóm danh mục Việt hóa, chặn kéo/hover khi con trỏ nằm trên HUD nổi, render & tương tác hover/tooltip marker.

## 4. Quy ước & Quyết định thiết kế
- Chỉ thao tác Git ở local (`git status`, `git diff`, `git add`, `git commit`); **tuyệt đối không chạy `git push`**.
- Mọi thay đổi phải chạy `cargo test --release` và `cargo build --release` thực tế trước khi chuyển `READY_FOR_REVIEW`.
- Vị trí mũi nhọn pin (`(sx, sy)` với `tip_y = MARKER_PIN_TIP_Y` hoặc `1.0` cho underground) luôn giữ nguyên để chỉ đúng tọa độ thật của marker trên bản đồ; tâm tương tác (hover hit-test & vòng tròn highlight) nằm tại tâm phần đầu icon của pin.
- **Hệ thống theme & token Genshin (`src/theme.rs`):** Nền tối ấm (`BG_VOID #161822`, `BG_PANEL #1C1F2B`, `BG_SURFACE #252938`), chữ kem ấm (`TEXT_PRIMARY #ECE5D8`, `TEXT_SECONDARY #B7B1A3`), nhấn vàng đồng (`GOLD_PRIMARY #D3BC8E`, `GOLD_BRIGHT #F2DC9B`), nút CTA kiểu giấy da (`PARCHMENT_BG #ECE5D8` / `PARCHMENT_TEXT #3B4255`), và họ font `genshin_serif` (`["win_serif", "win_ui"]`) để tiêu đề serif vẫn hiển thị đầy đủ dấu tiếng Việt; mọi cặp màu chữ/nền chính đảm bảo tương phản WCAG >= 4.5:1; không dùng emoji làm icon cấu trúc (dùng `draw_vector_icon`).
- **Quy ước API `egui 0.38`:**
  - Dùng `egui::Panel::left(...).show(ui, ...)` và `egui::CentralPanel::default().show(ui, ...)`.
  - Dùng `egui::Frame::NONE`, `CornerRadius::same(...)`, `Margin::symmetric(...)`.
  - Vẽ khung có viền sắc nét bằng `painter.rect(..., StrokeKind::Inside)`.
  - Đọc kích thước texture bằng `tex.resolution_vec2()`.
  - Cấu hình theme qua `ctx.style_of(egui::Theme::Dark)`, `ctx.set_style_of(egui::Theme::Dark, style)`, và `ctx.set_theme(egui::Theme::Dark)`.
