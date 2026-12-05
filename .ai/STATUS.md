# Project Status

- **Updated:** 2026-12-05 22:58
- **Branch / Focus:** `main` — Route điều hướng hỗ trợ Điểm dịch chuyển & Thất Thiên Thần Tượng + chỉ dẫn đỏ đặc biệt trên bong bóng

## Vừa làm xong
- Nâng cấp [src/route.rs](file:///d:/Teyvat__map/src/route.rs) với bộ giải đường đi ngắn nhất hỗ trợ dịch chuyển (`build_shortest_route_with_teleports`, `collect_route_teleports`, `count_route_teleports`):
  - Giữ nguyên thuật toán chọn & sắp xếp thứ tự vật phẩm như cũ (bắt đầu từ vật phẩm gần nhân vật nhất rồi nối các điểm lân cận), sau đó hậu xử lý từng chặng `A → B`: chèn Điểm dịch chuyển (`label_id = 3`) hoặc Thất Thiên Thần Tượng (`label_id = 2`) làm bước trung gian `A → C → B` khi `teleport_cost + dist(C, B) < dist(A, B)` (mặc định `DEFAULT_TELEPORT_COST = 60.0`).
  - Điểm tele có `is_teleport = true`, hoàn thành riêng qua `auto_complete_teleport_at` (khi Live Tracker định vị tới bán kính `30.0`) hoặc `Ctrl+G` mà không ghim vào `pinned_marker_ids`; `remaining_path_length` chỉ tính quãng đi bộ.
- Thêm màu `TELEPORT_ACCENT`/`TELEPORT_BRIGHT`/`TELEPORT_TEXT_FG` trong [src/theme.rs](file:///d:/Teyvat__map/src/theme.rs) và vẽ chỉ dẫn đỏ đặc biệt trong `paint_route_overlay`: tia/đường đứt nét đỏ phát sáng, mũi tên kép, vòng hào quang kép 4 kim cương ở mục tiêu, và mũi tên cánh đỏ + huy hiệu sao 4 cánh trên vành bong bóng chat.
- Thêm tham số `route_use_teleports`, `route_use_statues`, `route_teleport_cost` trong [src/config.rs](file:///d:/Teyvat__map/src/config.rs), UI cấu hình & trạng thái trong [src/ui_sidebar.rs](file:///d:/Teyvat__map/src/ui_sidebar.rs), menu chuột phải trong [src/bubble.rs](file:///d:/Teyvat__map/src/bubble.rs), và tích hợp hoàn chỉnh vào [src/app.rs](file:///d:/Teyvat__map/src/app.rs).
- Kiểm thử: `cargo test --release` & `cargo build --release` thành công.

## Đang dở / Vấn đề cần lưu ý
- Chưa test tương tác GUI trực tiếp với cửa sổ game thật (chỉ định tele theo route + auto-complete khi Live Tracker nhảy tới điểm dịch chuyển + quan sát chỉ dẫn đỏ trên bong bóng).
- Còn 6 cảnh báo `dead_code` cũ ở `src/config.rs`, `src/data.rs`, `src/locator.rs`.

## Bước tiếp theo
- Mở `target\release\teyvat_map.exe`, vào tab Điều Hướng để bật/tắt Điểm dịch chuyển, Thất Thiên Thần Tượng, thử tạo route và kiểm tra chỉ dẫn đỏ trên bong bóng chat trong game.
