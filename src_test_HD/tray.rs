use crossbeam_channel::Sender;
use eframe::egui::{self, ViewportId};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Arc;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, LoadIconW, LoadImageW,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    TrackPopupMenu, TranslateMessage, HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR,
    LR_SHARED, MF_SEPARATOR, MF_STRING, MSG, SM_CXSMICON, SM_CYSMICON, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE,
    WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAYICON: u32 = WM_APP + 1;
const TRAY_ICON_ID: u32 = 1;
const CMD_SHOW_MAP: usize = 1001;
const CMD_HIDE_TO_BUBBLE: usize = 1002;
const CMD_QUIT: usize = 1003;

#[derive(Debug, Clone, Copy)]
pub enum TrayEvent {
    ToggleOrRestore,
    ShowMap,
    HideToBubble,
    Quit,
}

pub struct TrayHandle {
    hwnd: Arc<AtomicIsize>,
}

impl TrayHandle {
    pub fn stop(&self) {
        let raw = self.hwnd.swap(0, Ordering::SeqCst);
        if raw != 0 {
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

struct TrayThreadState {
    ctx: egui::Context,
    tx: Sender<TrayEvent>,
    taskbar_created_msg: u32,
    nid: NOTIFYICONDATAW,
}

thread_local! {
    static TRAY_STATE: RefCell<Option<TrayThreadState>> = const { RefCell::new(None) };
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn load_tray_icon(hinstance: HINSTANCE) -> HICON {
    unsafe {
        let cx = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy = GetSystemMetrics(SM_CYSMICON).max(16);
        if let Ok(handle) = LoadImageW(
            Some(hinstance),
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR | LR_SHARED,
        ) {
            if !handle.0.is_null() {
                return HICON(handle.0);
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

fn make_nid(hwnd: HWND, hicon: HICON) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAYICON,
        hIcon: hicon,
        ..Default::default()
    };
    let tip: Vec<u16> = "Teyvat Interactive Map".encode_utf16().collect();
    let max_len = nid.szTip.len().saturating_sub(1);
    let copy_len = tip.len().min(max_len);
    nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
    nid
}

fn emit_event(ev: TrayEvent) {
    TRAY_STATE.with(|cell| {
        if let Some(st) = cell.borrow().as_ref() {
            let _ = st.tx.send(ev);
            st.ctx.request_repaint_of(ViewportId::ROOT);
        }
    });
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let show_label = wide_null("Mở bản đồ (Ctrl+M)");
    let bubble_label = wide_null("Thu về bong bóng (Esc)");
    let quit_label = wide_null("Thoát Teyvat Map");

    let _ = AppendMenuW(menu, MF_STRING, CMD_SHOW_MAP, PCWSTR(show_label.as_ptr()));
    let _ = AppendMenuW(menu, MF_STRING, CMD_HIDE_TO_BUBBLE, PCWSTR(bubble_label.as_ptr()));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, PCWSTR(quit_label.as_ptr()));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        Some(0),
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);

    match cmd.0 as usize {
        CMD_SHOW_MAP => emit_event(TrayEvent::ShowMap),
        CMD_HIDE_TO_BUBBLE => emit_event(TrayEvent::HideToBubble),
        CMD_QUIT => emit_event(TrayEvent::Quit),
        _ => {}
    }
}

unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let mut handled_taskbar_restart = false;
    TRAY_STATE.with(|cell| {
        if let Some(st) = cell.borrow().as_ref() {
            if st.taskbar_created_msg != 0 && msg == st.taskbar_created_msg {
                let _ = Shell_NotifyIconW(NIM_ADD, &st.nid);
                handled_taskbar_restart = true;
            }
        }
    });
    if handled_taskbar_restart {
        return LRESULT(0);
    }

    match msg {
        WM_TRAYICON => {
            let notif = (lparam.0 as u32) & 0xFFFF;
            match notif {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    emit_event(TrayEvent::ToggleOrRestore);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    show_context_menu(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            TRAY_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().take() {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &st.nid);
                }
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn spawn_tray_icon(ctx: egui::Context, tx: Sender<TrayEvent>) -> TrayHandle {
    let hwnd_out = Arc::new(AtomicIsize::new(0));
    let hwnd_setter = Arc::clone(&hwnd_out);

    std::thread::spawn(move || unsafe {
        let hmod = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(e) => {
                crate::log_error!("tray", "GetModuleHandleW thất bại: {e}");
                return;
            }
        };
        let hinstance = HINSTANCE(hmod.0);
        let class_name = wide_null("TeyvatMapTrayWindowClass");
        let window_name = wide_null("TeyvatMapTrayWindow");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wndproc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            crate::log_warn!("tray", "RegisterClassW trả về 0 cho tray window");
        }

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(window_name.as_ptr()),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                crate::log_error!("tray", "CreateWindowExW thất bại cho tray window: {e}");
                return;
            }
        };

        hwnd_setter.store(hwnd.0 as isize, Ordering::SeqCst);

        let taskbar_msg_name = wide_null("TaskbarCreated");
        let taskbar_created_msg = RegisterWindowMessageW(PCWSTR(taskbar_msg_name.as_ptr()));
        let hicon = load_tray_icon(hinstance);
        let nid = make_nid(hwnd, hicon);
        if !Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
            crate::log_warn!("tray", "Shell_NotifyIconW(NIM_ADD) trả về false");
        }

        TRAY_STATE.with(|cell| {
            *cell.borrow_mut() = Some(TrayThreadState {
                ctx,
                tx,
                taskbar_created_msg,
                nid,
            });
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        hwnd_setter.store(0, Ordering::SeqCst);
    });

    TrayHandle { hwnd: hwnd_out }
}
