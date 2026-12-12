use crate::bubble::SharedMapView;
use crate::config::{MAX_SCAN_HZ, MIN_SCAN_HZ};
use crate::locator::{
    LocateResult, TeyvatMinimapLocator, TrackingSession, HUD_REF_H, HUD_REF_W,
};
use crossbeam_channel::Sender;
use eframe::egui;
use opencv::core::{Mat, Scalar, CV_8UC3};
use opencv::prelude::{MatTraitConst, MatTraitConstManual, MatTraitManual};
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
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
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, SM_CXSCREEN, SM_CYSCREEN,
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

struct FrameReleaseGuard(IDXGIOutputDuplication);
impl Drop for FrameReleaseGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.ReleaseFrame();
        }
    }
}

struct GdiCaptureCache {
    hdc_screen: HDC,
    hdc_mem: HDC,
    hbm: HBITMAP,
    old_obj: HGDIOBJ,
    bits_ptr: *mut c_void,
    w: i32,
    h: i32,
}

unsafe impl Send for GdiCaptureCache {}

impl Drop for GdiCaptureCache {
    fn drop(&mut self) {
        unsafe {
            if !self.hdc_mem.is_invalid() && !self.old_obj.is_invalid() {
                SelectObject(self.hdc_mem, self.old_obj);
            }
            if !self.hbm.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.hbm.0));
            }
            if !self.hdc_mem.is_invalid() {
                let _ = DeleteDC(self.hdc_mem);
            }
            if !self.hdc_screen.is_invalid() {
                let _ = ReleaseDC(None, self.hdc_screen);
            }
        }
    }
}

impl GdiCaptureCache {
    fn ensure(slot: &mut Option<Self>, w: i32, h: i32) -> Result<(HDC, HDC, *const u8), String> {
        if let Some(c) = slot.as_ref() {
            if c.w == w && c.h == h && !c.bits_ptr.is_null() {
                return Ok((c.hdc_screen, c.hdc_mem, c.bits_ptr as *const u8));
            }
        }
        *slot = None;
        unsafe {
            let hdc_screen = GetDC(None);
            if hdc_screen.is_invalid() {
                return Err("GetDC(None) thất bại.".to_string());
            }
            let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
            if hdc_mem.is_invalid() {
                let _ = ReleaseDC(None, hdc_screen);
                return Err("CreateCompatibleDC thất bại.".to_string());
            }
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits_ptr: *mut c_void = std::ptr::null_mut();
            let hbm = match CreateDIBSection(
                Some(hdc_mem),
                &bmi,
                DIB_RGB_COLORS,
                &mut bits_ptr,
                None,
                0,
            ) {
                Ok(h) => h,
                Err(e) => {
                    let _ = DeleteDC(hdc_mem);
                    let _ = ReleaseDC(None, hdc_screen);
                    return Err(format!("CreateDIBSection thất bại: {e}"));
                }
            };
            if hbm.is_invalid() || bits_ptr.is_null() {
                if !hbm.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(hbm.0));
                }
                let _ = DeleteDC(hdc_mem);
                let _ = ReleaseDC(None, hdc_screen);
                return Err("CreateDIBSection trả về con trỏ rỗng.".to_string());
            }
            let old_obj = SelectObject(hdc_mem, HGDIOBJ(hbm.0));
            let cache = Self {
                hdc_screen,
                hdc_mem,
                hbm,
                old_obj,
                bits_ptr,
                w,
                h,
            };
            let ptr = cache.bits_ptr as *const u8;
            *slot = Some(cache);
            Ok((hdc_screen, hdc_mem, ptr))
        }
    }
}

fn alloc_bgr_mat(w: i32, h: i32) -> Result<Mat, String> {
    Mat::new_rows_cols_with_default(h, w, CV_8UC3, Scalar::all(0.0))
        .map_err(|e| format!("Mat alloc error: {e}"))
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

enum DxgiCaptureResult {
    Frame(Mat),
    Timeout(Option<Mat>),
    Err(bool, String),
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
    ) -> DxgiCaptureResult {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res_opt = None;
            let hr = self.duplication.AcquireNextFrame(16, &mut info, &mut res_opt);
            if let Err(err) = hr {
                let code = err.code();
                if code == DXGI_ERROR_WAIT_TIMEOUT {
                    let cached = self.last_roi.as_ref().and_then(|(lx, ly, lw, lh, ref m)| {
                        if *lx == left && *ly == top && *lw == roi_w && *lh == roi_h {
                            m.try_clone().ok()
                        } else {
                            None
                        }
                    });
                    return DxgiCaptureResult::Timeout(cached);
                }
                let lost = code == DXGI_ERROR_ACCESS_LOST;
                return DxgiCaptureResult::Err(lost, format!("AcquireNextFrame: {err}"));
            }
            let _release_guard = FrameReleaseGuard(self.duplication.clone());

            let Some(dxgi_res) = res_opt else {
                return DxgiCaptureResult::Err(false, "AcquireNextFrame empty resource".to_string());
            };
            let src_tex: ID3D11Texture2D = match dxgi_res.cast() {
                Ok(t) => t,
                Err(e) => return DxgiCaptureResult::Err(false, format!("Cast ID3D11Texture2D: {e}")),
            };

            let mut src_desc = D3D11_TEXTURE2D_DESC::default();
            src_tex.GetDesc(&mut src_desc);

            let out_w = (self.output_rect.right - self.output_rect.left).max(1);
            let out_h = (self.output_rect.bottom - self.output_rect.top).max(1);
            let rx = (left - self.output_rect.left).clamp(0, out_w - 1);
            let ry = (top - self.output_rect.top).clamp(0, out_h - 1);
            let cw = roi_w.min(out_w - rx).max(1);
            let ch = roi_h.min(out_h - ry).max(1);

            let staging = match self.ensure_staging(cw, ch, src_desc.Format) {
                Ok(s) => s,
                Err(e) => return DxgiCaptureResult::Err(false, e),
            };

            let src_res: ID3D11Resource = match src_tex.cast() {
                Ok(r) => r,
                Err(e) => return DxgiCaptureResult::Err(false, format!("Cast src ID3D11Resource: {e}")),
            };
            let dst_res: ID3D11Resource = match staging.cast() {
                Ok(r) => r,
                Err(e) => return DxgiCaptureResult::Err(false, format!("Cast dst ID3D11Resource: {e}")),
            };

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
            if let Err(e) = self.context.Map(&dst_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) {
                return DxgiCaptureResult::Err(false, format!("Map staging: {e}"));
            }

            let mut mat = match alloc_bgr_mat(cw, ch) {
                Ok(m) => m,
                Err(e) => {
                    self.context.Unmap(&dst_res, 0);
                    return DxgiCaptureResult::Err(false, e);
                }
            };
            let pitch = mapped.RowPitch as usize;
            let raw = std::slice::from_raw_parts(mapped.pData as *const u8, pitch * ch as usize);
            let Ok(dst) = mat.data_bytes_mut() else {
                self.context.Unmap(&dst_res, 0);
                return DxgiCaptureResult::Err(false, "Mat data_bytes_mut failed".to_string());
            };

            let fmt = src_desc.Format;
            let row_bytes = cw as usize * 3;
            if fmt == DXGI_FORMAT_R16G16B16A16_FLOAT {
                for row in 0..ch as usize {
                    let line = &raw[row * pitch..row * pitch + cw as usize * 8];
                    let out_row = &mut dst[row * row_bytes..(row + 1) * row_bytes];
                    for (px, out_px) in line.chunks_exact(8).zip(out_row.chunks_exact_mut(3)) {
                        let r = f16_to_f32(u16::from_le_bytes([px[0], px[1]]));
                        let g = f16_to_f32(u16::from_le_bytes([px[2], px[3]]));
                        let b = f16_to_f32(u16::from_le_bytes([px[4], px[5]]));
                        out_px[0] = linear_to_srgb_u8(b);
                        out_px[1] = linear_to_srgb_u8(g);
                        out_px[2] = linear_to_srgb_u8(r);
                    }
                }
            } else if fmt == DXGI_FORMAT_R8G8B8A8_UNORM || fmt == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
                for row in 0..ch as usize {
                    let line = &raw[row * pitch..row * pitch + cw as usize * 4];
                    let out_row = &mut dst[row * row_bytes..(row + 1) * row_bytes];
                    for (px, out_px) in line.chunks_exact(4).zip(out_row.chunks_exact_mut(3)) {
                        out_px[0] = px[2];
                        out_px[1] = px[1];
                        out_px[2] = px[0];
                    }
                }
            } else if fmt == DXGI_FORMAT_B8G8R8A8_UNORM || fmt == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB {
                for row in 0..ch as usize {
                    let line = &raw[row * pitch..row * pitch + cw as usize * 4];
                    let out_row = &mut dst[row * row_bytes..(row + 1) * row_bytes];
                    for (px, out_px) in line.chunks_exact(4).zip(out_row.chunks_exact_mut(3)) {
                        out_px[0] = px[0];
                        out_px[1] = px[1];
                        out_px[2] = px[2];
                    }
                }
            } else {
                self.context.Unmap(&dst_res, 0);
                return DxgiCaptureResult::Err(false, format!("Unsupported DXGI format: {:?}", fmt));
            }

            self.context.Unmap(&dst_res, 0);

            if let Ok(cloned) = mat.try_clone() {
                self.last_roi = Some((left, top, roi_w, roi_h, cloned));
            }
            DxgiCaptureResult::Frame(mat)
        }
    }
}

fn capture_print_window_roi(
    gdi_cache: &mut Option<GdiCaptureCache>,
    target: &CaptureTarget,
    roi_w: i32,
    roi_h: i32,
) -> Result<Mat, String> {
    let hwnd = target
        .hwnd()
        .ok_or_else(|| "Không có HWND cho PrintWindow.".to_string())?;
    let off_x = (target.left - target.win_left).max(0);
    let off_y = (target.top - target.win_top).max(0);
    let cap_w = (off_x + roi_w).min(target.win_width).max(roi_w);
    let cap_h = (off_y + roi_h).min(target.win_height).max(roi_h);

    unsafe {
        let (_hdc_screen, hdc_mem, bits_ptr) = GdiCaptureCache::ensure(gdi_cache, cap_w, cap_h)?;

        // PW_RENDERFULLCONTENT = 2 (works for D3D11/Flip-Model windows)
        if !PrintWindow(hwnd, hdc_mem, PRINT_WINDOW_FLAGS(2)).as_bool() {
            return Err("PrintWindow trả về false.".to_string());
        }

        let total = (cap_w * cap_h) as usize;
        let bgra = std::slice::from_raw_parts(bits_ptr, total * 4);
        let cw = roi_w.min(cap_w - off_x).max(1);
        let ch = roi_h.min(cap_h - off_y).max(1);
        let mut mat = alloc_bgr_mat(cw, ch)?;
        let dst = mat.data_bytes_mut().map_err(|e| format!("Mat bytes_mut: {e}"))?;
        let row_bytes = cw as usize * 3;
        for row in 0..ch as usize {
            let y = off_y as usize + row;
            let src_row = &bgra[(y * cap_w as usize + off_x as usize) * 4..];
            let out_row = &mut dst[row * row_bytes..(row + 1) * row_bytes];
            for (px, out_px) in src_row.chunks_exact(4).take(cw as usize).zip(out_row.chunks_exact_mut(3)) {
                out_px[0] = px[0];
                out_px[1] = px[1];
                out_px[2] = px[2];
            }
        }
        Ok(mat)
    }
}

fn capture_gdi_bitblt_roi(
    gdi_cache: &mut Option<GdiCaptureCache>,
    left: i32,
    top: i32,
    roi_w: i32,
    roi_h: i32,
) -> Result<Mat, String> {
    unsafe {
        let (hdc_screen, hdc_mem, bits_ptr) = GdiCaptureCache::ensure(gdi_cache, roi_w, roi_h)?;

        BitBlt(hdc_mem, 0, 0, roi_w, roi_h, Some(hdc_screen), left, top, SRCCOPY)
            .map_err(|e| format!("BitBlt chụp màn hình thất bại: {e}"))?;

        let npix = (roi_w * roi_h) as usize;
        let bgra = std::slice::from_raw_parts(bits_ptr, npix * 4);
        let mut mat = alloc_bgr_mat(roi_w, roi_h)?;
        let dst = mat.data_bytes_mut().map_err(|e| format!("Mat bytes_mut: {e}"))?;
        for (px, out_px) in bgra.chunks_exact(4).zip(dst.chunks_exact_mut(3)) {
            out_px[0] = px[0];
            out_px[1] = px[1];
            out_px[2] = px[2];
        }
        Ok(mat)
    }
}

pub enum CaptureOutcome {
    Frame(CapturedHud),
    Unchanged { has_game_hwnd: bool },
}

fn rects_intersect(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

pub struct ScreenCapturer {
    duplicator: Option<DxgiDuplicator>,
    cached_target: Option<(CaptureTarget, Instant)>,
    gdi_cache: Option<GdiCaptureCache>,
}

impl ScreenCapturer {
    pub fn new() -> Self {
        Self {
            duplicator: None,
            cached_target: None,
            gdi_cache: None,
        }
    }

    fn resolve_target(&mut self) -> CaptureTarget {
        if let Some((ref mut target, ts)) = self.cached_target {
            if let Some(hwnd) = target.hwnd() {
                unsafe {
                    if IsWindow(Some(hwnd)).as_bool()
                        && IsWindowVisible(hwnd).as_bool()
                        && !IsIconic(hwnd).as_bool()
                    {
                        let mut crect = RECT::default();
                        let mut pt = POINT { x: 0, y: 0 };
                        if GetClientRect(hwnd, &mut crect).is_ok()
                            && ClientToScreen(hwnd, &mut pt).as_bool()
                        {
                            let cw = crect.right - crect.left;
                            let ch = crect.bottom - crect.top;
                            if cw >= 640 && ch >= 360 {
                                let mut wrect = RECT::default();
                                let _ = GetWindowRect(hwnd, &mut wrect);
                                target.left = pt.x;
                                target.top = pt.y;
                                target.width = cw;
                                target.height = ch;
                                target.win_left = wrect.left;
                                target.win_top = wrect.top;
                                target.win_width = (wrect.right - wrect.left).max(cw);
                                target.win_height = (wrect.bottom - wrect.top).max(ch);
                                return target.clone();
                            }
                        }
                    }
                }
            } else if ts.elapsed() < Duration::from_secs(2) {
                return target.clone();
            }
        }
        let fresh = find_genshin_target();
        self.cached_target = Some((fresh.clone(), Instant::now()));
        fresh
    }

    fn try_dxgi(
        &mut self,
        target: &CaptureTarget,
        roi_w: i32,
        roi_h: i32,
        allow_unchanged: bool,
    ) -> Result<Option<CaptureOutcome>, String> {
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
                    return Err(e);
                }
            }
        }
        if let Some(dup) = &mut self.duplicator {
            match dup.capture_roi(target.left, target.top, roi_w, roi_h) {
                DxgiCaptureResult::Frame(mat) => {
                    let luma = mat_max_luma(&mat);
                    if luma > 5 {
                        return Ok(Some(CaptureOutcome::Frame(CapturedHud {
                            mat,
                            full_size: (target.width, target.height),
                            source_label: target.label.clone(),
                            backend: "DXGI",
                            max_luma: luma,
                        })));
                    }
                    return Err(format!("DXGI frame đen (max={luma})"));
                }
                DxgiCaptureResult::Timeout(cached_mat) => {
                    if allow_unchanged {
                        return Ok(Some(CaptureOutcome::Unchanged {
                            has_game_hwnd: target.hwnd().is_some(),
                        }));
                    }
                    if let Some(mat) = cached_mat {
                        let luma = mat_max_luma(&mat);
                        if luma > 5 {
                            return Ok(Some(CaptureOutcome::Frame(CapturedHud {
                                mat,
                                full_size: (target.width, target.height),
                                source_label: target.label.clone(),
                                backend: "DXGI",
                                max_luma: luma,
                            })));
                        }
                    }
                    return Err("DXGI_WAIT_TIMEOUT".to_string());
                }
                DxgiCaptureResult::Err(lost, msg) => {
                    if lost {
                        self.duplicator = None;
                    }
                    return Err(msg);
                }
            }
        }
        Err("DXGI unavailable".to_string())
    }

    pub fn capture_hud_roi_smart(
        &mut self,
        bubble_rect_px: Option<[i32; 4]>,
        prefer_print_window: bool,
        allow_unchanged: bool,
    ) -> Result<CaptureOutcome, String> {
        let target = self.resolve_target();
        if target.width < 640 || target.height < 360 {
            return Err(format!(
                "Kích thước cửa sổ không hợp lệ ({}x{}).",
                target.width, target.height
            ));
        }
        let (roi_w, roi_h) = compute_roi_size(target.width, target.height);
        let roi_rect = [
            target.left,
            target.top,
            target.left + roi_w,
            target.top + roi_h,
        ];
        let bubble_overlaps = bubble_rect_px.is_some_and(|br| rects_intersect(br, roi_rect));
        let use_pw_first = target.hwnd().is_some() && (bubble_overlaps || prefer_print_window);

        let mut pw_err = None;
        let mut dxgi_err = None;

        if use_pw_first {
            match capture_print_window_roi(&mut self.gdi_cache, &target, roi_w, roi_h) {
                Ok(mat) => {
                    let luma = mat_max_luma(&mat);
                    if luma > 5 {
                        return Ok(CaptureOutcome::Frame(CapturedHud {
                            mat,
                            full_size: (target.width, target.height),
                            source_label: target.label,
                            backend: "PrintWindow",
                            max_luma: luma,
                        }));
                    }
                    pw_err = Some(format!("PrintWindow frame đen (max={luma})"));
                }
                Err(e) => pw_err = Some(e),
            }
            match self.try_dxgi(&target, roi_w, roi_h, allow_unchanged) {
                Ok(Some(outcome)) => return Ok(outcome),
                Ok(None) => {}
                Err(e) => dxgi_err = Some(e),
            }
        } else {
            match self.try_dxgi(&target, roi_w, roi_h, allow_unchanged) {
                Ok(Some(outcome)) => return Ok(outcome),
                Ok(None) => {}
                Err(e) => dxgi_err = Some(e),
            }
            if target.hwnd().is_some() {
                match capture_print_window_roi(&mut self.gdi_cache, &target, roi_w, roi_h) {
                    Ok(mat) => {
                        let luma = mat_max_luma(&mat);
                        if luma > 5 {
                            return Ok(CaptureOutcome::Frame(CapturedHud {
                                mat,
                                full_size: (target.width, target.height),
                                source_label: target.label,
                                backend: "PrintWindow",
                                max_luma: luma,
                            }));
                        }
                        pw_err = Some(format!("PrintWindow frame đen (max={luma})"));
                    }
                    Err(e) => pw_err = Some(e),
                }
            }
        }

        // Tier 3: GDI BitBlt fallback
        match capture_gdi_bitblt_roi(&mut self.gdi_cache, target.left, target.top, roi_w, roi_h) {
            Ok(mat) => {
                let luma = mat_max_luma(&mat);
                Ok(CaptureOutcome::Frame(CapturedHud {
                    mat,
                    full_size: (target.width, target.height),
                    source_label: target.label,
                    backend: "BitBlt",
                    max_luma: luma,
                }))
            }
            Err(gdi_err) => Err(format!(
                "{}{}{}",
                pw_err.map(|e| format!("{e} | ")).unwrap_or_default(),
                dxgi_err.map(|e| format!("{e} | ")).unwrap_or_default(),
                gdi_err
            )),
        }
    }

    pub fn capture_hud_roi(&mut self) -> Result<CapturedHud, String> {
        match self.capture_hud_roi_smart(None, false, false)? {
            CaptureOutcome::Frame(hud) => Ok(hud),
            CaptureOutcome::Unchanged { .. } => Err("No new frame".to_string()),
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
    control: Arc<(Mutex<bool>, Condvar)>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl LiveTracker {
    pub fn notify_hz_changed(&self) {
        self.control.1.notify_all();
    }

    pub fn start(
        locator: Arc<Mutex<TeyvatMinimapLocator>>,
        shared: Arc<Mutex<SharedMapView>>,
        scan_hz_bits: Arc<AtomicU32>,
        tx: Sender<TrackerEvent>,
        ctx: egui::Context,
    ) -> Self {
        let control = Arc::new((Mutex::new(true), Condvar::new()));
        let ctrl_bg = control.clone();

        let handle = std::thread::spawn(move || {
            let mut capturer = ScreenCapturer::new();
            let mut session: Option<TrackingSession> = None;
            let mut last_status_ts = Instant::now() - Duration::from_secs(10);
            let mut last_sent_ts = Instant::now() - Duration::from_secs(10);
            let mut last_sent_pos: Option<(f64, f64, Option<i64>)> = None;
            let mut scan_count = 0u64;
            let mut had_lock = false;
            let mut consecutive_misses = 0u32;
            let mut prefer_print_window = false;
            let mut pw_probe_left = 0u32;
            let mut last_has_game_hwnd = true;

            loop {
                {
                    let guard = ctrl_bg.0.lock().unwrap();
                    if !*guard {
                        break;
                    }
                }
                let iter_start = Instant::now();
                scan_count += 1;
                let hz = f32::from_bits(scan_hz_bits.load(Ordering::Relaxed))
                    .clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
                let interval = Duration::from_secs_f32(1.0 / hz);

                let bubble_rect_px = shared
                    .lock()
                    .ok()
                    .and_then(|s| s.bubble_screen_rect_px);
                let allow_unchanged = had_lock
                    && session.is_some()
                    && last_sent_ts.elapsed() < Duration::from_millis(2500);
                let use_pw = prefer_print_window && pw_probe_left > 0;
                if pw_probe_left > 0 {
                    pw_probe_left -= 1;
                    if pw_probe_left == 0 {
                        prefer_print_window = false;
                    }
                }

                match capturer.capture_hud_roi_smart(bubble_rect_px, use_pw, allow_unchanged) {
                    Ok(CaptureOutcome::Unchanged { has_game_hwnd }) => {
                        last_has_game_hwnd = has_game_hwnd;
                    }
                    Ok(CaptureOutcome::Frame(mut cap)) => {
                        last_has_game_hwnd = capturer
                            .cached_target
                            .as_ref()
                            .is_some_and(|(t, _)| t.hwnd().is_some());
                        let mut locate_res = {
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

                        if matches!(locate_res, Ok(None))
                            && cap.backend == "DXGI"
                            && last_has_game_hwnd
                            && !use_pw
                        {
                            if let Ok(CaptureOutcome::Frame(pw_cap)) =
                                capturer.capture_hud_roi_smart(bubble_rect_px, true, false)
                            {
                                if pw_cap.backend == "PrintWindow" {
                                    let pw_res = {
                                        let mut guard = locator
                                            .lock()
                                            .map_err(|_| "Locator mutex bị khóa.".to_string());
                                        match guard {
                                            Ok(ref mut loc) => loc.track_frame(
                                                &pw_cap.mat,
                                                &mut session,
                                                Some(pw_cap.full_size),
                                                96,
                                            ),
                                            Err(e) => Err(e),
                                        }
                                    };
                                    if matches!(pw_res, Ok(Some(_))) {
                                        cap = pw_cap;
                                        locate_res = pw_res;
                                        prefer_print_window = true;
                                        pw_probe_left = 15;
                                    }
                                }
                            }
                        }

                        match locate_res {
                            Ok(Some(res)) => {
                                consecutive_misses = 0;
                                let is_stationary = res.stage == "stationary";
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
                                    let floor_id = res.underground_floor.as_ref().map(|u| u.floor_id);
                                    last_sent_pos = Some((res.x_z0, res.y_z0, floor_id));
                                    last_sent_ts = Instant::now();
                                    let _ = tx.send(TrackerEvent::Located {
                                        result: res,
                                        source_label: format!("{} · {}", cap.backend, cap.source_label),
                                    });
                                    ctx.request_repaint();
                                } else if is_stationary {
                                    // Stationary frame: skip UI update and repaint
                                } else {
                                    let floor_id = res.underground_floor.as_ref().map(|u| u.floor_id);
                                    let small_delta = last_sent_pos.is_some_and(|(lx, ly, lfid)| {
                                        lfid == floor_id
                                            && (res.x_z0 - lx).hypot(res.y_z0 - ly) < 0.5
                                    });
                                    if !small_delta || last_sent_ts.elapsed() >= Duration::from_secs(1) {
                                        last_sent_pos = Some((res.x_z0, res.y_z0, floor_id));
                                        last_sent_ts = Instant::now();
                                        let _ = tx.send(TrackerEvent::Located {
                                            result: res,
                                            source_label: format!(
                                                "{} · {}",
                                                cap.backend, cap.source_label
                                            ),
                                        });
                                        ctx.request_repaint();
                                    }
                                }
                            }
                            Ok(None) => {
                                consecutive_misses = consecutive_misses.saturating_add(1);
                                if had_lock {
                                    had_lock = false;
                                    last_sent_pos = None;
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
                                consecutive_misses = consecutive_misses.saturating_add(1);
                                had_lock = false;
                                last_sent_pos = None;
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
                        consecutive_misses = consecutive_misses.saturating_add(1);
                        had_lock = false;
                        last_sent_pos = None;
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

                let effective_interval = if !last_has_game_hwnd {
                    interval.max(Duration::from_millis(2000))
                } else if consecutive_misses >= 8 {
                    interval.max(Duration::from_millis(500))
                } else {
                    interval
                };
                let elapsed = iter_start.elapsed();
                if elapsed < effective_interval {
                    let rem = effective_interval.saturating_sub(elapsed);
                    let guard = ctrl_bg.0.lock().unwrap();
                    if *guard {
                        let _ = ctrl_bg.1.wait_timeout(guard, rem);
                    }
                }
            }
        });

        Self {
            control,
            handle: Some(handle),
        }
    }

    pub fn stop(&mut self) {
        {
            let mut guard = self.control.0.lock().unwrap();
            *guard = false;
            self.control.1.notify_all();
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_roi_size_scales_and_clamps() {
        assert_eq!(compute_roi_size(1920, 1080), (300, 260));
        assert_eq!(compute_roi_size(3840, 2160), (600, 520));
        // Ultrawide 2560x1080 is limited by height scale 1.0
        assert_eq!(compute_roi_size(2560, 1080), (300, 260));
        // Small 640x360 clamps up to minimum 200x200
        assert_eq!(compute_roi_size(640, 360), (200, 200));
        // Tiny frame clamps to frame bounds
        assert_eq!(compute_roi_size(150, 120), (150, 120));
    }

    #[test]
    fn f16_to_f32_decodes_zero_normal_subnormal_inf_nan() {
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert!(f16_to_f32(0x8000).is_sign_negative() && f16_to_f32(0x8000) == 0.0);
        assert!((f16_to_f32(0x3C00) - 1.0).abs() < 1e-6);
        assert!((f16_to_f32(0xC000) - (-2.0)).abs() < 1e-6);
        // Smallest positive subnormal: 2^-24
        let sub = f16_to_f32(0x0001);
        assert!((sub - 2.0f32.powi(-24)).abs() < 1e-10);
        assert!(f16_to_f32(0x7C00).is_infinite() && f16_to_f32(0x7C00).is_sign_positive());
        assert!(f16_to_f32(0xFC00).is_infinite() && f16_to_f32(0xFC00).is_sign_negative());
        assert!(f16_to_f32(0x7E00).is_nan());
    }

    #[test]
    fn linear_to_srgb_u8_handles_clamping_and_gamma() {
        assert_eq!(linear_to_srgb_u8(-1.0), 0);
        assert_eq!(linear_to_srgb_u8(0.0), 0);
        assert_eq!(linear_to_srgb_u8(1.0), 255);
        assert_eq!(linear_to_srgb_u8(2.5), 255);
        // Linear segment <= 0.0031308
        assert_eq!(linear_to_srgb_u8(0.002), 7);
        // Gamma segment: 0.5^(1/2.4)*1.055 - 0.055 ≈ 0.7353 -> ~188
        let mid = linear_to_srgb_u8(0.5);
        assert!((186..=190).contains(&mid), "mid={mid}");
    }

    #[test]
    fn rects_intersect_checks_overlap_edges_and_disjoint() {
        assert!(rects_intersect([0, 0, 100, 100], [50, 50, 150, 150]));
        assert!(rects_intersect([0, 0, 100, 100], [20, 20, 40, 40]));
        // Touching edges do not overlap
        assert!(!rects_intersect([0, 0, 100, 100], [100, 0, 200, 100]));
        assert!(!rects_intersect([0, 0, 100, 100], [0, 100, 100, 200]));
        assert!(!rects_intersect([0, 0, 10, 10], [20, 20, 30, 30]));
    }

    #[test]
    fn mat_max_luma_and_alloc_bgr_mat_work_correctly() {
        let empty = Mat::default();
        assert_eq!(mat_max_luma(&empty), 0);

        let mut mat = alloc_bgr_mat(16, 12).unwrap();
        assert_eq!(mat.cols(), 16);
        assert_eq!(mat.rows(), 12);
        assert_eq!(mat_max_luma(&mat), 0);

        {
            let bytes = mat.data_bytes_mut().unwrap();
            // Set R channel only on pixel 5
            bytes[5 * 3 + 2] = 197;
        }
        assert_eq!(mat_max_luma(&mat), 197);

        {
            let bytes = mat.data_bytes_mut().unwrap();
            bytes[0] = 252;
        }
        assert_eq!(mat_max_luma(&mat), 252);

        let t_none = CaptureTarget {
            hwnd_raw: 0,
            left: 0,
            top: 0,
            width: 100,
            height: 100,
            label: "none".into(),
            win_left: 0,
            win_top: 0,
            win_width: 100,
            win_height: 100,
        };
        assert!(t_none.hwnd().is_none());
        let t_some = CaptureTarget {
            hwnd_raw: 0x1234,
            ..t_none
        };
        assert!(t_some.hwnd().is_some());
    }
}
