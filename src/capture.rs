use crate::bubble::bubble_viewport_id;
use crate::config::{MAX_SCAN_HZ, MIN_SCAN_HZ};
use crate::locator::{
    mat_from_bgr_bytes, LocateResult, TeyvatMinimapLocator, TrackingSession, HUD_REF_H, HUD_REF_W,
};
use crossbeam_channel::Sender;
use eframe::egui;
use opencv::core::Mat;
use opencv::prelude::{MatTraitConst, MatTraitConstManual};
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Interface, BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication,
    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetSystemMetrics, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SM_CXSCREEN, SM_CYSCREEN,
};

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct ScreenDcGuard(HDC);
impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = ReleaseDC(None, self.0);
            }
        }
    }
}

struct MemDcGuard(HDC);
impl Drop for MemDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct BitmapGuard(HDC, HBITMAP, HGDIOBJ);
impl Drop for BitmapGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() && !self.2.is_invalid() {
                SelectObject(self.0, self.2);
            }
            if !self.1.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.1.0));
            }
        }
    }
}

struct FrameReleaseGuard(IDXGIOutputDuplication);
impl Drop for FrameReleaseGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.ReleaseFrame();
        }
    }
}

#[derive(Debug, Clone)]
pub struct CaptureTarget {
    pub hwnd_raw: isize,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub label: String,
    pub win_left: i32,
    pub win_top: i32,
    pub win_width: i32,
    pub win_height: i32,
}

impl CaptureTarget {
    pub fn hwnd(&self) -> Option<HWND> {
        if self.hwnd_raw != 0 {
            Some(HWND(self.hwnd_raw as *mut c_void))
        } else {
            None
        }
    }
}

pub struct CapturedHud {
    pub mat: Mat,
    pub full_size: (i32, i32),
    pub source_label: String,
    pub backend: &'static str,
    pub max_luma: u8,
}

pub fn mat_max_luma(mat: &Mat) -> u8 {
    let Ok(bytes) = mat.data_bytes() else {
        return 0;
    };
    let mut mx = 0u8;
    for &b in bytes.iter().step_by(3) {
        if b > mx {
            mx = b;
            if mx >= 250 {
                return mx;
            }
        }
    }
    // Check G and R too in case B channel is low
    for &b in bytes.iter() {
        if b > mx {
            mx = b;
            if mx >= 250 {
                return mx;
            }
        }
    }
    mx
}

fn query_process_exe_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let _guard = HandleGuard(handle);
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_err()
        {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
    }
}

struct EnumState {
    best_priority: u8,
    best_area: i64,
    best: Option<CaptureTarget>,
}

unsafe extern "system" fn enum_genshin_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut EnumState);
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let exe_name = query_process_exe_name(pid).unwrap_or_default();

    let len = GetWindowTextLengthW(hwnd);
    let title = if len > 0 {
        let mut title_buf = vec![0u16; (len + 1) as usize];
        let n = GetWindowTextW(hwnd, &mut title_buf);
        if n > 0 {
            String::from_utf16_lossy(&title_buf[..n as usize])
                .trim()
                .to_string()
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let title_low = title.to_lowercase();

    let mut cls_buf = [0u16; 128];
    let cls_len = GetClassNameW(hwnd, &mut cls_buf);
    let cls_name = String::from_utf16_lossy(&cls_buf[..cls_len.max(0) as usize]);

    let priority = if exe_name == "genshinimpact.exe" || exe_name == "yuanshen.exe" {
        2
    } else if cls_name == "UnityWndClass"
        && (title_low.contains("genshin") || title.contains("原神"))
    {
        1
    } else {
        0
    };
    if priority == 0 {
        return BOOL(1);
    }

    let mut crect = RECT::default();
    if GetClientRect(hwnd, &mut crect).is_err() {
        return BOOL(1);
    }
    let cw = crect.right - crect.left;
    let ch = crect.bottom - crect.top;
    if cw < 640 || ch < 360 {
        return BOOL(1);
    }

    let mut pt = POINT { x: 0, y: 0 };
    if !ClientToScreen(hwnd, &mut pt).as_bool() {
        return BOOL(1);
    }
    let mut wrect = RECT::default();
    let _ = GetWindowRect(hwnd, &mut wrect);

    let area = (cw as i64) * (ch as i64);
    if priority > state.best_priority || (priority == state.best_priority && area > state.best_area)
    {
        let label = if !title.is_empty() {
            title
        } else if !exe_name.is_empty() {
            exe_name
        } else {
            "GenshinImpact.exe".to_string()
        };
        state.best_priority = priority;
        state.best_area = area;
        state.best = Some(CaptureTarget {
            hwnd_raw: hwnd.0 as isize,
            left: pt.x,
            top: pt.y,
            width: cw,
            height: ch,
            label,
            win_left: wrect.left,
            win_top: wrect.top,
            win_width: (wrect.right - wrect.left).max(cw),
            win_height: (wrect.bottom - wrect.top).max(ch),
        });
    }
    BOOL(1)
}

pub fn find_genshin_target() -> CaptureTarget {
    let mut state = EnumState {
        best_priority: 0,
        best_area: 0,
        best: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_genshin_proc),
            LPARAM(&mut state as *mut EnumState as isize),
        );
    }
    if let Some(target) = state.best {
        return target;
    }
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    CaptureTarget {
        hwnd_raw: 0,
        left: 0,
        top: 0,
        width: sw,
        height: sh,
        label: "Màn hình chính".to_string(),
        win_left: 0,
        win_top: 0,
        win_width: sw,
        win_height: sh,
    }
}

fn compute_roi_size(fw: i32, fh: i32) -> (i32, i32) {
    let s = (fw as f64 / HUD_REF_W).min(fh as f64 / HUD_REF_H);
    let roi_w = ((300.0 * s).ceil() as i32).max(200).min(fw);
    let roi_h = ((260.0 * s).ceil() as i32).max(200).min(fh);
    (roi_w, roi_h)
}

#[inline]
fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1F) as u32;
    let mant = (bits & 0x03FF) as u32;
    let f_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = 113u32;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x03FF) << 13)
        }
    } else if exp == 31 {
        sign | 0x7F80_0000 | (mant << 13)
    } else {
        sign | ((exp + 112) << 23) | (mant << 13)
    };
    f32::from_bits(f_bits)
}

#[inline]
fn linear_to_srgb_u8(v: f32) -> u8 {
    let clamped = v.clamp(0.0, 1.0);
    let srgb = if clamped <= 0.0031308 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

struct DxgiDuplicator {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    output_rect: RECT,
    staging: Option<(i32, i32, DXGI_FORMAT, ID3D11Texture2D)>,
    last_roi: Option<(i32, i32, i32, i32, Mat)>,
}

impl DxgiDuplicator {
    fn new_for_point(px: i32, py: i32) -> Result<Self, String> {
        unsafe {
            let factory: IDXGIFactory1 =
                CreateDXGIFactory1().map_err(|e| format!("CreateDXGIFactory1: {e}"))?;

            let mut fallback: Option<(IDXGIAdapter, IDXGIOutput1, RECT)> = None;
            let mut chosen: Option<(IDXGIAdapter, IDXGIOutput1, RECT)> = None;

            let mut a_idx = 0u32;
            while let Ok(adapter1) = factory.EnumAdapters1(a_idx) {
                a_idx += 1;
                let adapter: IDXGIAdapter = adapter1
                    .cast()
                    .map_err(|e| format!("Adapter cast: {e}"))?;
                let mut o_idx = 0u32;
                while let Ok(output) = adapter1.EnumOutputs(o_idx) {
                    o_idx += 1;
                    let Ok(desc) = output.GetDesc() else {
                        continue;
                    };
                    if !desc.AttachedToDesktop.as_bool() {
                        continue;
                    }
                    let Ok(output1) = output.cast::<IDXGIOutput1>() else {
                        continue;
                    };
                    let r = desc.DesktopCoordinates;
                    if fallback.is_none() {
                        fallback = Some((adapter.clone(), output1.clone(), r));
                    }
                    if px >= r.left && px < r.right && py >= r.top && py < r.bottom {
                        chosen = Some((adapter, output1, r));
                        break;
                    }
                }
                if chosen.is_some() {
                    break;
                }
            }

            let (adapter, output1, output_rect) = chosen
                .or(fallback)
                .ok_or_else(|| "Không tìm thấy màn hình DXGI đang bật.".to_string())?;

            let mut device_opt: Option<ID3D11Device> = None;
            let mut context_opt: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                Some(&adapter),
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device_opt),
                None,
                Some(&mut context_opt),
            )
            .map_err(|e| format!("D3D11CreateDevice: {e}"))?;

            let device = device_opt.ok_or_else(|| "D3D11CreateDevice null device".to_string())?;
            let context =
                context_opt.ok_or_else(|| "D3D11CreateDevice null context".to_string())?;

            let duplication = output1
                .DuplicateOutput(&device)
                .map_err(|e| format!("DuplicateOutput: {e}"))?;

            Ok(Self {
                device,
                context,
                duplication,
                output_rect,
                staging: None,
                last_roi: None,
            })
        }
    }

    fn contains_point(&self, px: i32, py: i32) -> bool {
        px >= self.output_rect.left
            && px < self.output_rect.right
            && py >= self.output_rect.top
            && py < self.output_rect.bottom
    }

    fn ensure_staging(&mut self, w: i32, h: i32, fmt: DXGI_FORMAT) -> Result<ID3D11Texture2D, String> {
        if let Some((sw, sh, sfmt, ref tex)) = self.staging {
            if sw == w && sh == h && sfmt == fmt {
                return Ok(tex.clone());
            }
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w as u32,
            Height: h as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: fmt,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut tex_opt: Option<ID3D11Texture2D> = None;
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut tex_opt))
                .map_err(|e| format!("CreateTexture2D staging: {e}"))?;
        }
        let tex = tex_opt.ok_or_else(|| "CreateTexture2D returned None".to_string())?;
        self.staging = Some((w, h, fmt, tex.clone()));
        Ok(tex)
    }

    fn capture_roi(
        &mut self,
        left: i32,
        top: i32,
        roi_w: i32,
        roi_h: i32,
    ) -> Result<Mat, (bool, String)> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res_opt = None;
            let hr = self.duplication.AcquireNextFrame(50, &mut info, &mut res_opt);
            if let Err(err) = hr {
                let code = err.code();
                if code == DXGI_ERROR_WAIT_TIMEOUT {
                    if let Some((lx, ly, lw, lh, ref cached)) = self.last_roi {
                        if lx == left && ly == top && lw == roi_w && lh == roi_h {
                            return cached
                                .try_clone()
                                .map_err(|e| (false, format!("Clone cached DXGI ROI: {e}")));
                        }
                    }
                    return Err((false, "DXGI_WAIT_TIMEOUT".to_string()));
                }
                let lost = code == DXGI_ERROR_ACCESS_LOST;
                return Err((lost, format!("AcquireNextFrame: {err}")));
            }
            let _release_guard = FrameReleaseGuard(self.duplication.clone());

            let dxgi_res = res_opt.ok_or_else(|| (false, "AcquireNextFrame empty resource".to_string()))?;
            let src_tex: ID3D11Texture2D = dxgi_res
                .cast()
                .map_err(|e| (false, format!("Cast ID3D11Texture2D: {e}")))?;

            let mut src_desc = D3D11_TEXTURE2D_DESC::default();
            src_tex.GetDesc(&mut src_desc);

            let out_w = (self.output_rect.right - self.output_rect.left).max(1);
            let out_h = (self.output_rect.bottom - self.output_rect.top).max(1);
            let rx = (left - self.output_rect.left).clamp(0, out_w - 1);
            let ry = (top - self.output_rect.top).clamp(0, out_h - 1);
            let cw = roi_w.min(out_w - rx).max(1);
            let ch = roi_h.min(out_h - ry).max(1);

            let staging = self
                .ensure_staging(cw, ch, src_desc.Format)
                .map_err(|e| (false, e))?;

            let src_res: ID3D11Resource = src_tex
                .cast()
                .map_err(|e| (false, format!("Cast src ID3D11Resource: {e}")))?;
            let dst_res: ID3D11Resource = staging
                .cast()
                .map_err(|e| (false, format!("Cast dst ID3D11Resource: {e}")))?;

            let src_box = D3D11_BOX {
                left: rx as u32,
                top: ry as u32,
                front: 0,
                right: (rx + cw) as u32,
                bottom: (ry + ch) as u32,
                back: 1,
            };
            self.context
                .CopySubresourceRegion(&dst_res, 0, 0, 0, 0, &src_res, 0, Some(&src_box));

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&dst_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| (false, format!("Map staging: {e}")))?;

            let pitch = mapped.RowPitch as usize;
            let raw = std::slice::from_raw_parts(mapped.pData as *const u8, pitch * ch as usize);
            let mut bgr = Vec::with_capacity((cw * ch * 3) as usize);

            let fmt = src_desc.Format;
            if fmt == DXGI_FORMAT_R16G16B16A16_FLOAT {
                for row in 0..ch as usize {
                    let line = &raw[row * pitch..row * pitch + cw as usize * 8];
                    for px in line.chunks_exact(8) {
                        let r = f16_to_f32(u16::from_le_bytes([px[0], px[1]]));
                        let g = f16_to_f32(u16::from_le_bytes([px[2], px[3]]));
                        let b = f16_to_f32(u16::from_le_bytes([px[4], px[5]]));
                        bgr.push(linear_to_srgb_u8(b));
                        bgr.push(linear_to_srgb_u8(g));
                        bgr.push(linear_to_srgb_u8(r));
                    }
                }
            } else if fmt == DXGI_FORMAT_R8G8B8A8_UNORM || fmt == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
                for row in 0..ch as usize {
                    let line = &raw[row * pitch..row * pitch + cw as usize * 4];
                    for px in line.chunks_exact(4) {
                        bgr.push(px[2]);
                        bgr.push(px[1]);
                        bgr.push(px[0]);
                    }
                }
            } else if fmt == DXGI_FORMAT_B8G8R8A8_UNORM || fmt == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB {
                for row in 0..ch as usize {
                    let line = &raw[row * pitch..row * pitch + cw as usize * 4];
                    for px in line.chunks_exact(4) {
                        bgr.push(px[0]);
                        bgr.push(px[1]);
                        bgr.push(px[2]);
                    }
                }
            } else {
                self.context.Unmap(&dst_res, 0);
                return Err((false, format!("Unsupported DXGI format: {:?}", fmt)));
            }

            self.context.Unmap(&dst_res, 0);

            let mat = mat_from_bgr_bytes(&bgr, cw, ch).map_err(|e| (false, e))?;
            if let Ok(cloned) = mat.try_clone() {
                self.last_roi = Some((left, top, roi_w, roi_h, cloned));
            }
            Ok(mat)
        }
    }
}

fn capture_print_window_roi(target: &CaptureTarget, roi_w: i32, roi_h: i32) -> Result<Mat, String> {
    let hwnd = target
        .hwnd()
        .ok_or_else(|| "Không có HWND cho PrintWindow.".to_string())?;
    let off_x = (target.left - target.win_left).max(0);
    let off_y = (target.top - target.win_top).max(0);
    let cap_w = (off_x + roi_w).min(target.win_width).max(roi_w);
    let cap_h = (off_y + roi_h).min(target.win_height).max(roi_h);

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("GetDC(None) thất bại.".to_string());
        }
        let _screen_guard = ScreenDcGuard(hdc_screen);

        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            return Err("CreateCompatibleDC thất bại.".to_string());
        }
        let _mem_guard = MemDcGuard(hdc_mem);

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: cap_w,
            biHeight: -cap_h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };

        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let hbm = CreateDIBSection(
            Some(hdc_mem),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        )
        .map_err(|e| format!("CreateDIBSection: {e}"))?;
        if hbm.is_invalid() || bits_ptr.is_null() {
            return Err("CreateDIBSection null".to_string());
        }
        let old_obj = SelectObject(hdc_mem, HGDIOBJ(hbm.0));
        let _bmp_guard = BitmapGuard(hdc_mem, hbm, old_obj);

        // PW_RENDERFULLCONTENT = 2 (works for D3D11/Flip-Model windows)
        if !PrintWindow(hwnd, hdc_mem, PRINT_WINDOW_FLAGS(2)).as_bool() {
            return Err("PrintWindow trả về false.".to_string());
        }

        let total = (cap_w * cap_h) as usize;
        let bgra = std::slice::from_raw_parts(bits_ptr as *const u8, total * 4);
        let cw = roi_w.min(cap_w - off_x).max(1);
        let ch = roi_h.min(cap_h - off_y).max(1);
        let mut bgr = Vec::with_capacity((cw * ch * 3) as usize);
        for row in 0..ch as usize {
            let y = off_y as usize + row;
            for col in 0..cw as usize {
                let x = off_x as usize + col;
                let idx = (y * cap_w as usize + x) * 4;
                bgr.push(bgra[idx]);
                bgr.push(bgra[idx + 1]);
                bgr.push(bgra[idx + 2]);
            }
        }
        mat_from_bgr_bytes(&bgr, cw, ch)
    }
}

fn capture_gdi_bitblt_roi(left: i32, top: i32, roi_w: i32, roi_h: i32) -> Result<Mat, String> {
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("Không lấy được DC màn hình (GetDC thất bại).".to_string());
        }
        let _screen_guard = ScreenDcGuard(hdc_screen);

        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            return Err("CreateCompatibleDC thất bại.".to_string());
        }
        let _mem_guard = MemDcGuard(hdc_mem);

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: roi_w,
            biHeight: -roi_h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };

        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let hbm = CreateDIBSection(
            Some(hdc_mem),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        )
        .map_err(|e| format!("CreateDIBSection thất bại: {e}"))?;
        if hbm.is_invalid() || bits_ptr.is_null() {
            return Err("CreateDIBSection trả về con trỏ rỗng.".to_string());
        }
        let old_obj = SelectObject(hdc_mem, HGDIOBJ(hbm.0));
        let _bmp_guard = BitmapGuard(hdc_mem, hbm, old_obj);

        BitBlt(hdc_mem, 0, 0, roi_w, roi_h, Some(hdc_screen), left, top, SRCCOPY)
            .map_err(|e| format!("BitBlt chụp màn hình thất bại: {e}"))?;

        let npix = (roi_w * roi_h) as usize;
        let bgra = std::slice::from_raw_parts(bits_ptr as *const u8, npix * 4);
        let mut bgr = Vec::with_capacity(npix * 3);
        for px in bgra.chunks_exact(4) {
            bgr.push(px[0]);
            bgr.push(px[1]);
            bgr.push(px[2]);
        }
        mat_from_bgr_bytes(&bgr, roi_w, roi_h)
    }
}

pub struct ScreenCapturer {
    duplicator: Option<DxgiDuplicator>,
}

impl ScreenCapturer {
    pub fn new() -> Self {
        Self { duplicator: None }
    }

    pub fn capture_hud_roi(&mut self) -> Result<CapturedHud, String> {
        let target = find_genshin_target();
        if target.width < 640 || target.height < 360 {
            return Err(format!(
                "Kích thước cửa sổ không hợp lệ ({}x{}).",
                target.width, target.height
            ));
        }
        let (roi_w, roi_h) = compute_roi_size(target.width, target.height);

        // Tier 1 (when Genshin HWND is known): PrintWindow(PW_RENDERFULLCONTENT).
        // Captures the game window's own DWM surface directly, so placing the floating
        // bubble (or another window) on top of the in-game minimap does not occlude it.
        let mut pw_err = None;
        if target.hwnd().is_some() {
            match capture_print_window_roi(&target, roi_w, roi_h) {
                Ok(mat) => {
                    let luma = mat_max_luma(&mat);
                    if luma > 5 {
                        return Ok(CapturedHud {
                            mat,
                            full_size: (target.width, target.height),
                            source_label: target.label,
                            backend: "PrintWindow",
                            max_luma: luma,
                        });
                    }
                    pw_err = Some(format!("PrintWindow frame đen (max={luma})"));
                }
                Err(e) => pw_err = Some(e),
            }
        }

        // Tier 2: DXGI Desktop Duplication (fallback for Exclusive Fullscreen, HDR, or desktop)
        let pt_x = target.left + 10;
        let pt_y = target.top + 10;
        let need_reinit = match &self.duplicator {
            Some(dup) => !dup.contains_point(pt_x, pt_y),
            None => true,
        };
        if need_reinit {
            match DxgiDuplicator::new_for_point(pt_x, pt_y) {
                Ok(dup) => self.duplicator = Some(dup),
                Err(e) => {
                    self.duplicator = None;
                    crate::log_warn_throttled!(
                        "capture",
                        "dxgi_init",
                        15,
                        "Không khởi tạo được DXGI Duplicator tại ({pt_x},{pt_y}): {e}"
                    );
                }
            }
        }
        let mut dxgi_err = None;
        if let Some(dup) = &mut self.duplicator {
            match dup.capture_roi(target.left, target.top, roi_w, roi_h) {
                Ok(mat) => {
                    let luma = mat_max_luma(&mat);
                    if luma > 5 {
                        return Ok(CapturedHud {
                            mat,
                            full_size: (target.width, target.height),
                            source_label: target.label,
                            backend: "DXGI",
                            max_luma: luma,
                        });
                    }
                    dxgi_err = Some(format!("DXGI frame đen (max={luma})"));
                }
                Err((lost, msg)) => {
                    if lost {
                        self.duplicator = None;
                    }
                    dxgi_err = Some(msg);
                }
            }
        }

        // Tier 3: GDI BitBlt fallback
        match capture_gdi_bitblt_roi(target.left, target.top, roi_w, roi_h) {
            Ok(mat) => {
                let luma = mat_max_luma(&mat);
                Ok(CapturedHud {
                    mat,
                    full_size: (target.width, target.height),
                    source_label: target.label,
                    backend: "BitBlt",
                    max_luma: luma,
                })
            }
            Err(gdi_err) => Err(format!(
                "{}{}{}",
                pw_err.map(|e| format!("{e} | ")).unwrap_or_default(),
                dxgi_err.map(|e| format!("{e} | ")).unwrap_or_default(),
                gdi_err
            )),
        }
    }
}

pub enum TrackerEvent {
    Located {
        result: LocateResult,
        source_label: String,
    },
    Status(String),
}

pub struct LiveTracker {
    running: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl LiveTracker {
    pub fn start(
        locator: Arc<Mutex<TeyvatMinimapLocator>>,
        scan_hz_bits: Arc<AtomicU32>,
        tx: Sender<TrackerEvent>,
        ctx: egui::Context,
    ) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let run_flag = running.clone();

        let handle = std::thread::spawn(move || {
            let mut capturer = ScreenCapturer::new();
            let mut session: Option<TrackingSession> = None;
            let mut last_status_ts = Instant::now() - Duration::from_secs(10);
            let mut scan_count = 0u64;
            let mut had_lock = false;

            while run_flag.load(Ordering::Relaxed) {
                let iter_start = Instant::now();
                scan_count += 1;
                let hz = f32::from_bits(scan_hz_bits.load(Ordering::Relaxed))
                    .clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
                let interval = Duration::from_secs_f32(1.0 / hz);

                match capturer.capture_hud_roi() {
                    Ok(cap) => {
                        let locate_res = {
                            let mut guard = locator.lock().map_err(|_| {
                                crate::log_error_throttled!(
                                    "tracker",
                                    "mutex_poison",
                                    5,
                                    "Locator mutex bị poisoned"
                                );
                                "Locator mutex bị khóa.".to_string()
                            });
                            match guard {
                                Ok(ref mut loc) => loc.track_frame(
                                    &cap.mat,
                                    &mut session,
                                    Some(cap.full_size),
                                    96,
                                ),
                                Err(e) => Err(e),
                            }
                        };

                        match locate_res {
                            Ok(Some(res)) => {
                                if !had_lock {
                                    had_lock = true;
                                    crate::log_info!(
                                        "tracker",
                                        "Đã khớp minimap: z0=({:.1}, {:.1}) [{} · {} · {}]",
                                        res.x_z0,
                                        res.y_z0,
                                        res.stage,
                                        cap.backend,
                                        cap.source_label
                                    );
                                }
                                let _ = tx.send(TrackerEvent::Located {
                                    result: res,
                                    source_label: format!("{} · {}", cap.backend, cap.source_label),
                                });
                                ctx.request_repaint();
                                ctx.request_repaint_of(bubble_viewport_id());
                            }
                            Ok(None) => {
                                if had_lock {
                                    had_lock = false;
                                    crate::log_warn!(
                                        "tracker",
                                        "Mất dấu minimap sau frame #{scan_count} ({} · {} · {}x{} · max={})",
                                        cap.backend,
                                        cap.source_label,
                                        cap.full_size.0,
                                        cap.full_size.1,
                                        cap.max_luma
                                    );
                                } else {
                                    crate::log_warn_throttled!(
                                        "tracker",
                                        "no_match",
                                        15,
                                        "Chưa khớp minimap ({} · {} · {}x{} · max={})",
                                        cap.backend,
                                        cap.source_label,
                                        cap.full_size.0,
                                        cap.full_size.1,
                                        cap.max_luma
                                    );
                                }
                                if last_status_ts.elapsed() >= Duration::from_millis(500) {
                                    last_status_ts = Instant::now();
                                    let _ = tx.send(TrackerEvent::Status(format!(
                                        "#{scan_count} Chưa khớp minimap ({} · {} · max={})",
                                        cap.backend, cap.source_label, cap.max_luma
                                    )));
                                    ctx.request_repaint();
                                }
                            }
                            Err(err) => {
                                had_lock = false;
                                crate::log_error_throttled!(
                                    "tracker",
                                    "locate_err",
                                    5,
                                    "#{scan_count} Lỗi định vị ({} · {} · max={}): {err}",
                                    cap.backend,
                                    cap.source_label,
                                    cap.max_luma
                                );
                                if last_status_ts.elapsed() >= Duration::from_millis(500) {
                                    last_status_ts = Instant::now();
                                    let _ = tx.send(TrackerEvent::Status(format!(
                                        "#{scan_count} {} ({} · max={})",
                                        err, cap.backend, cap.max_luma
                                    )));
                                    ctx.request_repaint();
                                }
                            }
                        }
                    }
                    Err(err) => {
                        had_lock = false;
                        crate::log_error_throttled!(
                            "capture",
                            "capture_err",
                            5,
                            "#{scan_count} Lỗi capture: {err}"
                        );
                        if last_status_ts.elapsed() >= Duration::from_millis(500) {
                            last_status_ts = Instant::now();
                            let _ = tx.send(TrackerEvent::Status(format!(
                                "#{scan_count} Lỗi capture: {err}"
                            )));
                            ctx.request_repaint();
                        }
                    }
                }

                // Sleep remaining interval in small increments for instant stop / Hz update
                loop {
                    if !run_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let cur_hz = f32::from_bits(scan_hz_bits.load(Ordering::Relaxed))
                        .clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
                    let cur_interval = Duration::from_secs_f32(1.0 / cur_hz);
                    let elapsed = iter_start.elapsed();
                    if elapsed >= cur_interval.min(interval.max(cur_interval)) {
                        break;
                    }
                    let rem = cur_interval.saturating_sub(elapsed);
                    std::thread::sleep(rem.min(Duration::from_millis(15)));
                }
            }
        });

        Self {
            running,
            handle: Some(handle),
        }
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for LiveTracker {
    fn drop(&mut self) {
        self.stop();
    }
}
