# TASKS (Sprint Backlog)

> **Leader** (Antigravity) chia nhỏ yêu cầu lớn thành các ticket có `OWNED_PATHS` tách biệt tại đây, phân tuyến `[Senior]` hoặc `[Copilot-Junior]`, rồi điều phối thực thi song song.

## Quy ước trạng thái
- `[ ]` Chờ làm (`BACKLOG`)
- `[-]` Đang xử lý (`IN_PROGRESS`)
- `[x]` Đã nghiệm thu & merge/commit local (`DONE`)
- `[!]` Bị chặn cần Senior / người dùng xử lý (`BLOCKED`)

## Danh sách Ticket
- [x] **T-001** `[Copilot-Junior]` (Phụ thuộc: none | Own: `src/app.rs`): Đọc `.ai/MAP.md`, `.ai/STATUS.md`, `.ai/modules/locator.md` để nắm tình hình dự án; sửa vùng tương tác (hover hit-test + vòng highlight) của marker nằm ở tâm phần icon thay vì ở mũi nhọn tọa độ chính xác, đồng thời giữ nguyên vị trí vẽ mũi nhọn tại tọa độ chính xác của marker.
- [x] **T-002** `[Senior]` (Phụ thuộc: none | Own: `src/theme.rs`, `src/data.rs`, `src/config.rs`, `src/main.rs`, `src/ui_sidebar.rs` contract, `src/ui_overlay.rs` contract, `ARCHITECTURE.md`): Dựng hệ thống màu/font/icon vector phong cách Genshin Impact (`src/theme.rs`), bảng tên danh mục tiếng Việt (`src/data.rs`), lưu `sidebar_open`/`show_debug_hud` (`src/config.rs`), và interface hợp đồng cho `ui_sidebar` & `ui_overlay`.
- [-] **T-003** `[Copilot-Junior]` (Phụ thuộc: T-002 | Own: `src/ui_sidebar.rs`): Thiết kế lại sidebar trái đóng/mở được theo phong cách HoYoLAB / Genshin Impact (tab Điểm Đánh Dấu & La Bàn Định Vị, lưới 2 cột card gọn, huy hiệu khu vực Teyvat, không dùng emoji).
- [-] **T-004** `[Copilot-Junior]` (Phụ thuộc: T-002 | Own: `src/ui_overlay.rs`): Xây dựng HUD nổi trên bản đồ (nút mở sidebar, thanh điều khiển phải kèm thanh trượt zoom dọc, pill thông tin dưới trái có bật/tắt debug, thẻ tooltip marker & nhãn vùng Genshin).
- [-] **T-005** `[Copilot-Junior]` (Phụ thuộc: T-002 | Own: `src/bubble.rs`): Nâng cấp bong bóng nổi với viền vàng kép kiểu la bàn minimap Genshin và tick hướng Bắc, giữ nguyên FOV cone, chấm xanh & thao tác kéo/zoom.
- [ ] **T-006** `[Senior]` (Phụ thuộc: T-003, T-004, T-005 | Own: `src/app.rs`, `.ai/MAP.md`, `.ai/STATUS.md`, `ARCHITECTURE.md`, `TASKS.md`, `.dev-team/BOARD.md`): Tích hợp `theme`, `ui_sidebar`, `ui_overlay` vào `TeyvatMapApp` trong `src/app.rs`, chặn kéo/hover bản đồ khi con trỏ nằm trên HUD nổi, đồng bộ bộ nhớ `.ai/`.
