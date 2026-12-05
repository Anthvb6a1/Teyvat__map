Khi thực hiện ticket từ `AGENT_BUS.md` qua Copilot CLI:
1. Đọc `ARCHITECTURE.md` (để nắm ngữ cảnh và quy ước dự án) và `AGENT_BUS.md`.
2. Chỉ làm việc khi `STATUS` là `TODO` hoặc `CHANGES_REQUESTED`. Nếu không phải 2 trạng thái này thì dừng ngay và không sửa code.
3. Ngay khi bắt đầu làm, đổi `STATUS` thành `IN_PROGRESS` trong `AGENT_BUS.md` để báo đã nhận ticket.
4. Nếu `STATUS` là `CHANGES_REQUESTED`, ưu tiên sửa triệt để toàn bộ lỗi nêu trong `REVIEWER_FEEDBACK`.
5. **Tuân thủ tuyệt đối `OWNED_PATHS` và `FORBIDDEN_PATHS` trong `AGENT_BUS.md`** (chỉ sửa file thuộc phạm vi được giao để tránh xung đột với các thành viên khác). Tuyệt đối không tác động tới file bên ngoài workspace, không cài gói global, không sửa cấu hình hệ thống/Registry, không chạy `git commit` và tuyệt đối không chạy `git push`.
6. Sau khi code xong, chạy toàn bộ lệnh trong `VERIFY_COMMANDS` (và kiểm tra cú pháp/test liên quan). Nếu bị kẹt bởi lỗi môi trường, thiếu interface từ module khác, hoặc yêu cầu ngoài `OWNED_PATHS`, ghi rõ nguyên nhân vào `COPILOT_REPORT` và đặt `STATUS: BLOCKED`.
7. Khi mọi kiểm tra đều đạt, ghi danh sách file đã tạo/sửa + kết quả test thực tế vào `COPILOT_REPORT` và đổi `STATUS` thành `READY_FOR_REVIEW`.
