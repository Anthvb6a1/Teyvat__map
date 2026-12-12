use crate::bubble::{
    bubble_viewport_id, render_bubble_viewport, AppCommand, SharedMapView,
};
use crate::capture::{find_genshin_target, LiveTracker, ScreenCapturer, TrackerEvent};
use crate::config::{
    base_dir, cache_root, default_cache_index_dir, hoyolab_box_to_display_box,
    hoyolab_xy_to_display_xy, load_user_settings, resolve_index_dir, save_user_settings,
    tile_cache_dir, UserSettings, APPSAMPLE_MAX_Z, APPSAMPLE_MIN_Z, APPSAMPLE_ORIGIN_MX,
    APPSAMPLE_ORIGIN_MY, APPSAMPLE_Z15_SCALE_X, APPSAMPLE_Z15_SCALE_Y, MARKER_PIN_ICON_CENTER_Y,
    MARKER_PIN_ICON_SCALE, MARKER_PIN_TIP_Y, MARKER_SCALE, MAX_SCAN_HZ, MIN_SCAN_HZ, TILE_SIZE,
    UNDERGROUND_MARKER_ICON_CENTER_Y, UNDERGROUND_MARKER_ICON_SCALE,
};
use crate::data::{
    area_name, area_sort_key, fetch_anchors, fetch_map_meta, fetch_or_load_point_image,
    fetch_point_info, fetch_underground_data, load_color_image_from_path,
    load_or_fetch_underground_marker, load_spot_kinds, marker_matches_underground_filter,
    parent_category_name, parent_category_sort_key, point_info_url, Anchor, AssetResult,
    AssetWorkerPool, LabelInfo, MapMeta, Marker, MarkerIndex, PointInfo, UndergroundData,
};
use crate::hoyomap::{
    clear_hoyolab_auth, extract_cookie_from_input, fetch_hoyomap_marks, load_hoyolab_auth,
    load_hoyomap_marks_cache, mask_cookie_summary, merge_hoyomap_marks, save_hoyolab_auth,
    save_hoyomap_marks_cache, HoyolabAuthConfig, HoyomapMarkRecord, HoyomapMarksCache,
    HoyomapSyncError,
};
use crate::locator::{
    build_index_from_tiles, collect_leaf_anchor_boxes, locator_z0_to_map_xy, mat_from_bgr_bytes,
    read_image_unicode, LocateResult, TeyvatMinimapLocator, TrackingSession,
};
use crate::route::{
    build_shortest_route_with_teleports, collect_route_candidates, collect_route_teleports,
    count_route_teleports, count_visible_unpinned_by_label, paint_route_overlay, ActiveRoute,
    RoutePaintStyle, MAX_ROUTE_NODE_COUNT, MAX_TELEPORT_COST, MIN_ROUTE_NODE_COUNT,
    STATUE_OF_SEVEN_LABEL_ID, TELEPORT_ARRIVAL_RADIUS, TELEPORT_WAYPOINT_LABEL_ID,
};
use crate::theme;
use crate::tray::{spawn_tray_icon, TrayEvent, TrayHandle};
use crate::ui_assets::UiAssets;
use crate::ui_overlay::{
    draw_genshin_tooltip, draw_map_overlays, draw_marker_detail_popup, draw_point_image_lightbox,
    paint_genshin_anchor, LightboxAction, MapOverlayState, MarkerDetailState, MarkerPopupAction,
    MarkerTooltipInfo, OverlayAction,
};
use crate::ui_sidebar::{
    draw_genshin_sidebar_overlay, LocatorBadgeState, SidebarAction, SidebarAreaItem,
    SidebarFilterGroup, SidebarFilterItem, SidebarRouteSummary, SidebarState, SidebarTab,
};
use crossbeam_channel::{Receiver, Sender};
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, CursorIcon, Key, Pos2, Rect, Sense, Stroke,
    TextureHandle, TextureOptions, Vec2, ViewportCommand, ViewportId, WindowLevel,
};
use image::{imageops::FilterType, Rgba, RgbaImage};
use lru::LruCache;
use opencv::prelude::MatTraitConst;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, SetFocus, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, FindWindowW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    PostThreadMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, MSG,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW, WM_HOTKEY, WM_QUIT,
};

const MAIN_WINDOW_TITLE: &str = "Teyvat Interactive Map Viewer";
const HOTKEY_TOGGLE_MAP_ID: i32 = 1;
const HOTKEY_PIN_NEXT_ID: i32 = 2;

#[derive(Debug, Clone, Copy)]
enum GlobalHotkeyEvent {
    ToggleMap,
    PinNextNode,
}

fn find_main_hwnd() -> Option<HWND> {
    let wide: Vec<u16> = MAIN_WINDOW_TITLE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        match FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) {
            Ok(h) if !h.0.is_null() => Some(h),
            _ => None,
        }
    }
}

fn bring_main_window_to_front() {
    let Some(hwnd) = find_main_hwnd() else {
        return;
    };
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        if !SetForegroundWindow(hwnd).as_bool() {
            let fg = GetForegroundWindow();
            let fg_tid = if !fg.0.is_null() {
                GetWindowThreadProcessId(fg, None)
            } else {
                0
            };
            let cur_tid = GetCurrentThreadId();
            if fg_tid != 0 && fg_tid != cur_tid {
                let attached = AttachThreadInput(cur_tid, fg_tid, true).as_bool();
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
                if attached {
                    let _ = AttachThreadInput(cur_tid, fg_tid, false);
                }
            } else {
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

fn spawn_global_hotkey_listener(
    ctx: egui::Context,
    tx: Sender<GlobalHotkeyEvent>,
    thread_id_out: Arc<AtomicU32>,
) {
    std::thread::spawn(move || unsafe {
        thread_id_out.store(GetCurrentThreadId(), Ordering::Relaxed);
        let mods = MOD_CONTROL | MOD_NOREPEAT;
        if let Err(err) = RegisterHotKey(None, HOTKEY_TOGGLE_MAP_ID, mods, b'M' as u32) {
            crate::log_warn!("hotkey", "Không đăng ký được phím tắt Ctrl+M: {err}");
        }
        if let Err(err) = RegisterHotKey(None, HOTKEY_PIN_NEXT_ID, mods, b'G' as u32) {
            crate::log_warn!("hotkey", "Không đăng ký được phím tắt Ctrl+G: {err}");
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                let ev = match msg.wParam.0 as i32 {
                    HOTKEY_TOGGLE_MAP_ID => Some(GlobalHotkeyEvent::ToggleMap),
                    HOTKEY_PIN_NEXT_ID => Some(GlobalHotkeyEvent::PinNextNode),
                    _ => None,
                };
                if let Some(ev) = ev {
                    let _ = tx.send(ev);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            }
        }

        let _ = UnregisterHotKey(None, HOTKEY_TOGGLE_MAP_ID);
        let _ = UnregisterHotKey(None, HOTKEY_PIN_NEXT_ID);
    });
}

enum StartupEvent {
    Meta(MapMeta),
    Spots(Result<(Vec<Marker>, HashMap<i64, LabelInfo>), String>),
    Anchors(Vec<Anchor>),
    UndergroundPin(Option<ColorImage>),
    UndergroundData(UndergroundData),
    LocatorReady {
        locator: Arc<Mutex<TeyvatMinimapLocator>>,
        index_dir: PathBuf,
        keypoints: usize,
    },
    LocatorMissing,
    LocatorFailed(String),
    IndexBuildProgress(String),
    IndexBuildDone(PathBuf),
    IndexBuildFailed(String),
    SingleLocateDone {
        result: Option<LocateResult>,
        source_label: String,
    },
    SingleLocateFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LocatorState {
    Loading,
    Ready,
    Missing,
    Building,
    Error,
}

enum PointDetailEvent {
    InfoLoaded {
        point_id: i64,
        result: Result<PointInfo, String>,
    },
    ImageLoaded {
        url: String,
        result: Result<ColorImage, String>,
    },
}

struct SidebarStatsCache {
    dirty: bool,
    route_dirty: bool,
    visible_markers_count: usize,
    selected_labels_count: usize,
    total_labels_count: usize,
    route_eligible_by_label: HashMap<i64, usize>,
    route_available_teleports: usize,
    route_available_statues: usize,
}

impl Default for SidebarStatsCache {
    fn default() -> Self {
        Self {
            dirty: true,
            route_dirty: true,
            visible_markers_count: 0,
            selected_labels_count: 0,
            total_labels_count: 0,
            route_eligible_by_label: HashMap::new(),
            route_available_teleports: 0,
            route_available_statues: 0,
        }
    }
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h = h_deg / 60.0;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if h < 1.0 {
        (c, x, 0.0)
    } else if h < 2.0 {
        (x, c, 0.0)
    } else if h < 3.0 {
        (0.0, c, x)
    } else if h < 4.0 {
        (0.0, x, c)
    } else if h < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c * 0.5;
    [
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    ]
}

fn color_image_to_rgba(ci: &ColorImage) -> RgbaImage {
    let w = ci.width() as u32;
    let h = ci.height() as u32;
    let mut raw = Vec::with_capacity((w * h * 4) as usize);
    for px in ci.pixels() {
        raw.extend_from_slice(&px.to_array());
    }
    RgbaImage::from_raw(w, h, raw).unwrap_or_else(|| RgbaImage::new(1, 1))
}

fn downscale_icon_ci(ci: &ColorImage, max_dim: u32) -> (ColorImage, RgbaImage) {
    let src = color_image_to_rgba(ci);
    let (w, h) = (src.width(), src.height());
    let resized = if w > max_dim || h > max_dim {
        let scale = (max_dim as f32 / w as f32).min(max_dim as f32 / h as f32);
        let nw = (w as f32 * scale).round().max(1.0) as u32;
        let nh = (h as f32 * scale).round().max(1.0) as u32;
        image::imageops::resize(&src, nw, nh, FilterType::Triangle)
    } else {
        src
    };
    let out_ci = ColorImage::from_rgba_unmultiplied(
        [resized.width() as usize, resized.height() as usize],
        resized.as_raw(),
    );
    (out_ci, resized)
}

fn load_downscaled_icon_from_path(
    path: &std::path::Path,
    max_dim: u32,
) -> Option<(ColorImage, RgbaImage)> {
    let bytes = std::fs::read(path).ok()?;
    let src = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = (src.width(), src.height());
    let resized = if w > max_dim || h > max_dim {
        let scale = (max_dim as f32 / w as f32).min(max_dim as f32 / h as f32);
        let nw = (w as f32 * scale).round().max(1.0) as u32;
        let nh = (h as f32 * scale).round().max(1.0) as u32;
        image::imageops::resize(&src, nw, nh, FilterType::Triangle)
    } else {
        src
    };
    let out_ci = ColorImage::from_rgba_unmultiplied(
        [resized.width() as usize, resized.height() as usize],
        resized.as_raw(),
    );
    Some((out_ci, resized))
}

fn is_pointer_on_foreground(ctx: &egui::Context) -> bool {
    let pointer_pos = ctx.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()));
    pointer_pos
        .and_then(|pos| ctx.layer_id_at(pos))
        .is_some_and(|layer| layer.order != egui::Order::Background)
}

fn make_fallback_dot(label_id: i64, size: u32) -> RgbaImage {
    let size = size.max(6);
    let mut img = RgbaImage::new(size, size);
    let hue = ((label_id.rem_euclid(360) * 137) % 360) as f32;
    let [r, g, b] = hsl_to_rgb(hue, 210.0 / 255.0, 155.0 / 255.0);
    let cx = (size as f32 - 1.0) * 0.5;
    let cy = cx;
    let radius = cx - 1.0;
    let border = (radius - (size as f32 / 10.0).max(1.0)).max(1.0);
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if d <= border {
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            } else if d <= radius {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
    }
    img
}

fn compose_marker_rgba(
    pin: &RgbaImage,
    icon_opt: Option<&RgbaImage>,
    label_id: i64,
    size: i32,
    underground: bool,
) -> ColorImage {
    let size = size.max(12) as u32;
    let (frame_w, frame_h, icon_scale, icon_cy) = if underground {
        let fw = ((size as f32 * pin.width() as f32) / pin.height() as f32)
            .round()
            .max(1.0) as u32;
        (
            fw,
            size,
            UNDERGROUND_MARKER_ICON_SCALE,
            UNDERGROUND_MARKER_ICON_CENTER_Y,
        )
    } else {
        let pw = ((size as f32 * pin.width() as f32) / pin.height() as f32)
            .round()
            .max(1.0) as u32;
        (pw, size, MARKER_PIN_ICON_SCALE, MARKER_PIN_ICON_CENTER_Y)
    };

    let mut canvas = image::imageops::resize(pin, frame_w, frame_h, FilterType::Triangle);
    let icon_sz = ((frame_w as f32) * icon_scale).round().max(1.0) as u32;
    let icon_img = match icon_opt {
        Some(src) => {
            let scale = (icon_sz as f32 / src.width() as f32)
                .min(icon_sz as f32 / src.height() as f32);
            let nw = (src.width() as f32 * scale).round().max(1.0) as u32;
            let nh = (src.height() as f32 * scale).round().max(1.0) as u32;
            image::imageops::resize(src, nw, nh, FilterType::Triangle)
        }
        None => make_fallback_dot(label_id, (icon_sz / 2).max(6)),
    };

    let ix = (frame_w as i64 - icon_img.width() as i64) / 2;
    let iy = (frame_h as f32 * icon_cy - icon_img.height() as f32 * 0.5).round() as i64;
    image::imageops::overlay(&mut canvas, &icon_img, ix, iy);

    ColorImage::from_rgba_unmultiplied([frame_w as usize, frame_h as usize], canvas.as_raw())
}

fn marker_icon_center_and_radius(
    marker_pos: Pos2,
    marker_size: Vec2,
    underground: bool,
) -> (Pos2, f32) {
    let (tip_y, icon_center_y, icon_scale) = if underground {
        (
            1.0,
            UNDERGROUND_MARKER_ICON_CENTER_Y,
            UNDERGROUND_MARKER_ICON_SCALE,
        )
    } else {
        (
            MARKER_PIN_TIP_Y,
            MARKER_PIN_ICON_CENTER_Y,
            MARKER_PIN_ICON_SCALE,
        )
    };
    let center = Pos2::new(
        marker_pos.x,
        marker_pos.y - marker_size.y * (tip_y - icon_center_y),
    );
    (center, marker_size.x * icon_scale * 0.5)
}

pub struct TeyvatMapApp {
    base_dir: PathBuf,
    explicit_index_dir: Option<PathBuf>,
    settings: UserSettings,

    meta: MapMeta,
    meta_loaded: bool,
    spots_loaded: bool,
    anchors_loaded: bool,
    initial_fit_done: bool,

    zoom: f64,
    min_zoom_ui: f64,
    max_zoom_ui: f64,
    center: [f64; 2],
    follow_player: bool,

    show_markers: bool,
    show_underground: bool,
    underground_depth: u8,
    underground_data: Arc<UndergroundData>,
    auto_layer_pending: Option<(Option<(i64, u8)>, u8)>,
    show_anchors: bool,
    show_pinned_markers: bool,
    pinned_marker_ids: HashSet<i64>,
    hoyolab_cookie: String,
    hoyomap_cookie_input: String,
    hoyomap_cookie_editor_open: bool,
    hoyomap_sync_busy: bool,
    hoyomap_marks: HashMap<i64, HoyomapMarkRecord>,
    hoyomap_status_text: String,
    hoyomap_error_text: Option<String>,
    hoyomap_sync_tx: Sender<Result<HoyomapMarksCache, HoyomapSyncError>>,
    hoyomap_sync_rx: Receiver<Result<HoyomapMarksCache, HoyomapSyncError>>,
    hovered_marker_idx: Option<usize>,
    selected_marker_idx: Option<usize>,
    selected_marker_id: Option<i64>,
    lightbox_open: bool,
    visible_marker_count: usize,

    point_info_cache: HashMap<i64, PointInfo>,
    point_info_loading: HashSet<i64>,
    point_info_errors: HashMap<i64, String>,
    point_image_textures: LruCache<String, TextureHandle>,
    point_image_loading: HashSet<String>,
    point_image_errors: HashMap<String, String>,
    point_detail_tx: Sender<PointDetailEvent>,
    point_detail_rx: Receiver<PointDetailEvent>,

    markers: Arc<Vec<Marker>>,
    marker_index: Option<Arc<MarkerIndex>>,
    sidebar_stats: SidebarStatsCache,
    label_map: HashMap<i64, LabelInfo>,
    visible_label_ids: HashSet<i64>,
    all_marker_label_ids: HashSet<i64>,
    visible_area_ids: HashSet<i64>,
    all_area_ids: HashSet<i64>,
    area_items: Vec<SidebarAreaItem>,
    filter_groups: Vec<SidebarFilterGroup>,
    filter_search: String,
    route_search: String,
    sidebar_open: bool,
    sidebar_tab: SidebarTab,
    collapsed_groups: HashSet<String>,
    route_collapsed_groups: HashSet<String>,
    route_only_visible_on_map: bool,
    route_node_count: usize,
    route_label_ids: HashSet<i64>,
    route_use_teleports: bool,
    route_use_statues: bool,
    route_teleport_cost: f64,
    active_route: Option<ActiveRoute>,
    route_notice: Option<String>,
    regions_expanded: bool,
    region_dropdown_open: bool,
    active_category_key: Option<String>,
    scroll_to_category: Option<String>,
    active_pins_bar_collapsed: bool,
    altitude_menu_open: bool,
    more_menu_open: bool,
    settings_modal_open: bool,
    hoyomap_modal_open: bool,
    show_debug_hud: bool,
    overlay_pointer_hit: bool,

    anchors_parent: Vec<Anchor>,
    anchors_child: Vec<Anchor>,
    anchors_leaf_boxes: Vec<(f64, f64, f64, f64)>,
    locator_underground_data: Option<UndergroundData>,

    // Assets & textures
    assets: AssetWorkerPool,
    ui_assets: UiAssets,
    pin_rgba: RgbaImage,
    underground_rgba: Option<RgbaImage>,
    icon_rgba_cache: HashMap<i64, RgbaImage>,
    sidebar_icon_textures: HashMap<i64, TextureHandle>,
    shared: Arc<Mutex<SharedMapView>>,

    // Locator & Live tracker
    locator: Option<Arc<Mutex<TeyvatMinimapLocator>>>,
    locator_state: LocatorState,
    locator_status_text: String,
    scan_hz: f32,
    scan_hz_bits: Arc<AtomicU32>,
    live_tracker: Option<LiveTracker>,
    live_tx: Sender<TrackerEvent>,
    live_rx: Receiver<TrackerEvent>,
    startup_tx: Sender<StartupEvent>,
    startup_rx: Receiver<StartupEvent>,
    icon_preload_tx: Sender<(i64, ColorImage, RgbaImage)>,
    icon_preload_rx: Receiver<(i64, ColorImage, RgbaImage)>,
    single_locate_busy: bool,

    // Bubble / Focus management
    auto_bubble_enabled: bool,
    bubble_size: f32,
    suppress_auto_bubble: bool,
    restore_grace_until: Option<Instant>,
    prev_focused: Option<bool>,
    is_closing: bool,
    last_retry_clear: Instant,
    hotkey_rx: Receiver<GlobalHotkeyEvent>,
    hotkey_thread_id: Arc<AtomicU32>,
    tray_rx: Receiver<TrayEvent>,
    tray_handle: TrayHandle,
    pending_bring_to_front: u8,
}

const WHEEL_ZOOM_STEP_PER_NOTCH: f64 = 0.25;

fn compute_wheel_zoom_step(
    scroll_y: f32,
    zoom_delta: f32,
    line_scroll_speed: f32,
    step_per_notch: f64,
) -> f64 {
    let line_speed = (line_scroll_speed as f64).max(1.0);
    let mut step = 0.0f64;
    if scroll_y.is_finite() && scroll_y.abs() > 0.0 {
        step += (scroll_y as f64 / line_speed) * step_per_notch;
    }
    if zoom_delta.is_finite() && zoom_delta > 0.0 && (zoom_delta - 1.0).abs() > 1e-6 {
        step += (zoom_delta as f64).log2();
    }
    step.clamp(-1.5, 1.5)
}

impl TeyvatMapApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        force_refresh: bool,
        index_dir: Option<PathBuf>,
    ) -> Self {
        theme::setup_genshin_fonts(&cc.egui_ctx);
        theme::apply_genshin_theme(&cc.egui_ctx);

        let base = base_dir();
        let settings = load_user_settings();
        let scan_hz = settings.scan_hz.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
        let scan_hz_bits = Arc::new(AtomicU32::new(scan_hz.to_bits()));

        let pin_path = base.join("icons_data").join("marker_pin.png");
        let pin_rgba = load_color_image_from_path(&pin_path)
            .map(|ci| color_image_to_rgba(&ci))
            .unwrap_or_else(|| make_fallback_dot(1, 48));

        let pinned_set: HashSet<i64> = settings.pinned_marker_ids.iter().copied().collect();
        let route_label_set: HashSet<i64> = settings.route_label_ids.iter().copied().collect();
        let route_node_count = settings
            .route_node_count
            .clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT);
        let route_use_teleports = settings.route_use_teleports;
        let route_use_statues = settings.route_use_statues;
        let route_teleport_cost = settings.route_teleport_cost.clamp(0.0, MAX_TELEPORT_COST);
        let mut shared_view =
            SharedMapView::new(settings.bubble_size, settings.bubble_pos, scan_hz);
        shared_view.show_markers = settings.show_markers;
        shared_view.show_underground = settings.show_underground;
        shared_view.underground_depth = settings.underground_depth;
        shared_view.show_pinned_markers = settings.show_pinned_markers;
        shared_view.pinned_marker_ids = pinned_set.clone();
        shared_view.marker_pin_aspect = pin_rgba.width() as f32 / pin_rgba.height().max(1) as f32;
        let shared = Arc::new(Mutex::new(shared_view));

        let (startup_tx, startup_rx) = crossbeam_channel::unbounded::<StartupEvent>();
        let (live_tx, live_rx) = crossbeam_channel::unbounded::<TrackerEvent>();
        let (icon_preload_tx, icon_preload_rx) =
            crossbeam_channel::unbounded::<(i64, ColorImage, RgbaImage)>();
        let (point_detail_tx, point_detail_rx) =
            crossbeam_channel::unbounded::<PointDetailEvent>();
        let (hoyomap_sync_tx, hoyomap_sync_rx) =
            crossbeam_channel::unbounded::<Result<HoyomapMarksCache, HoyomapSyncError>>();
        let hoyolab_cookie = load_hoyolab_auth().cookie;
        let cached_hoyomap = load_hoyomap_marks_cache();
        let hoyomap_marks: HashMap<i64, HoyomapMarkRecord> = cached_hoyomap
            .as_ref()
            .map(|c| {
                c.records
                    .iter()
                    .map(|r| (r.point_id, r.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let hoyomap_status_text = if !hoyolab_cookie.trim().is_empty() {
            if let Some(ref c) = cached_hoyomap {
                format!("Cache HoYoMap: {} điểm · {}", c.records.len(), mask_cookie_summary(&hoyolab_cookie))
            } else {
                mask_cookie_summary(&hoyolab_cookie)
            }
        } else if let Some(ref c) = cached_hoyomap {
            format!("Cache HoYoMap: {} điểm (chưa gắn Cookie)", c.records.len())
        } else {
            "Chưa gắn Cookie HoYoLAB".to_string()
        };
        let assets = AssetWorkerPool::start(cc.egui_ctx.clone(), 3);
        let ui_assets = UiAssets::load(&cc.egui_ctx, &base);

        // Spawn startup background tasks
        {
            let tx = startup_tx.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(StartupEvent::Meta(fetch_map_meta()));
                ctx.request_repaint();
            });
        }
        {
            let tx = startup_tx.clone();
            let ctx = cc.egui_ctx.clone();
            let b = base.clone();
            std::thread::spawn(move || {
                let _ = tx.send(StartupEvent::Spots(load_spot_kinds(&b)));
                ctx.request_repaint();
            });
        }
        {
            let tx = startup_tx.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(StartupEvent::Anchors(fetch_anchors(force_refresh)));
                ctx.request_repaint();
            });
        }
        {
            let tx = startup_tx.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(StartupEvent::UndergroundPin(load_or_fetch_underground_marker()));
                ctx.request_repaint();
            });
        }
        {
            let tx = startup_tx.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(StartupEvent::UndergroundData(fetch_underground_data(force_refresh)));
                ctx.request_repaint();
            });
        }

        let (hotkey_tx, hotkey_rx) = crossbeam_channel::unbounded();
        let hotkey_thread_id = Arc::new(AtomicU32::new(0));
        spawn_global_hotkey_listener(
            cc.egui_ctx.clone(),
            hotkey_tx,
            Arc::clone(&hotkey_thread_id),
        );

        let (tray_tx, tray_rx) = crossbeam_channel::unbounded();
        let tray_handle = spawn_tray_icon(cc.egui_ctx.clone(), tray_tx);

        let zoom = settings.zoom.unwrap_or(-3.0);
        let center = settings.center.unwrap_or([8192.0, 8192.0]);

        let mut app = Self {
            base_dir: base,
            explicit_index_dir: index_dir,
            auto_bubble_enabled: settings.auto_bubble,
            bubble_size: settings.bubble_size,
            show_markers: settings.show_markers,
            show_underground: settings.show_underground,
            underground_depth: settings.underground_depth,
            underground_data: Arc::new(UndergroundData::default()),
            auto_layer_pending: None,
            show_anchors: settings.show_anchors,
            show_pinned_markers: settings.show_pinned_markers,
            pinned_marker_ids: pinned_set,
            hoyolab_cookie,
            hoyomap_cookie_input: String::new(),
            hoyomap_cookie_editor_open: false,
            hoyomap_sync_busy: false,
            hoyomap_marks,
            hoyomap_status_text,
            hoyomap_error_text: None,
            hoyomap_sync_tx,
            hoyomap_sync_rx,
            follow_player: settings.follow_player,
            filter_search: settings.filter_search.clone(),
            route_search: String::new(),
            sidebar_open: settings.sidebar_open,
            sidebar_tab: SidebarTab::Markers,
            collapsed_groups: HashSet::new(),
            route_collapsed_groups: HashSet::new(),
            route_only_visible_on_map: true,
            route_node_count,
            route_label_ids: route_label_set,
            route_use_teleports,
            route_use_statues,
            route_teleport_cost,
            active_route: None,
            route_notice: None,
            regions_expanded: true,
            region_dropdown_open: false,
            active_category_key: None,
            scroll_to_category: None,
            active_pins_bar_collapsed: false,
            altitude_menu_open: false,
            more_menu_open: false,
            settings_modal_open: false,
            hoyomap_modal_open: false,
            show_debug_hud: settings.show_debug_hud,
            overlay_pointer_hit: false,
            settings,
            meta: MapMeta::default(),
            meta_loaded: false,
            spots_loaded: false,
            anchors_loaded: false,
            initial_fit_done: false,
            zoom,
            min_zoom_ui: -10.0,
            max_zoom_ui: 4.0,
            center,
            hovered_marker_idx: None,
            selected_marker_idx: None,
            selected_marker_id: None,
            lightbox_open: false,
            visible_marker_count: 0,
            point_info_cache: HashMap::new(),
            point_info_loading: HashSet::new(),
            point_info_errors: HashMap::new(),
            point_image_textures: LruCache::new(NonZeroUsize::new(12).unwrap()),
            point_image_loading: HashSet::new(),
            point_image_errors: HashMap::new(),
            point_detail_tx,
            point_detail_rx,
            markers: Arc::new(Vec::new()),
            marker_index: None,
            sidebar_stats: SidebarStatsCache::default(),
            label_map: HashMap::new(),
            visible_label_ids: HashSet::new(),
            all_marker_label_ids: HashSet::new(),
            visible_area_ids: HashSet::new(),
            all_area_ids: HashSet::new(),
            area_items: Vec::new(),
            filter_groups: Vec::new(),
            anchors_parent: Vec::new(),
            anchors_child: Vec::new(),
            anchors_leaf_boxes: Vec::new(),
            locator_underground_data: None,
            assets,
            ui_assets,
            pin_rgba,
            underground_rgba: None,
            icon_rgba_cache: HashMap::new(),
            sidebar_icon_textures: HashMap::new(),
            shared,
            locator: None,
            locator_state: LocatorState::Loading,
            locator_status_text: "Đang nạp FLANN index...".to_string(),
            scan_hz,
            scan_hz_bits,
            live_tracker: None,
            live_tx,
            live_rx,
            startup_tx,
            startup_rx,
            icon_preload_tx,
            icon_preload_rx,
            single_locate_busy: false,
            suppress_auto_bubble: false,
            restore_grace_until: None,
            prev_focused: None,
            is_closing: false,
            last_retry_clear: Instant::now(),
            hotkey_rx,
            hotkey_thread_id,
            tray_rx,
            tray_handle,
            pending_bring_to_front: 0,
        };
        app.start_locator_init(cc.egui_ctx.clone());
        app
    }

    fn start_locator_init(&mut self, ctx: egui::Context) {
        self.locator_state = LocatorState::Loading;
        self.locator_status_text = "Đang nạp FLANN index...".to_string();
        let tx = self.startup_tx.clone();
        let explicit = self.explicit_index_dir.clone();
        let base = self.base_dir.clone();
        std::thread::spawn(move || {
            let Some(idx_dir) = resolve_index_dir(explicit.as_deref(), Some(&base)) else {
                let _ = tx.send(StartupEvent::LocatorMissing);
                ctx.request_repaint();
                return;
            };
            match TeyvatMinimapLocator::load(&idx_dir) {
                Ok(loc) => {
                    let kp = loc.keypoint_count();
                    let _ = tx.send(StartupEvent::LocatorReady {
                        locator: Arc::new(Mutex::new(loc)),
                        index_dir: idx_dir,
                        keypoints: kp,
                    });
                }
                Err(e) => {
                    let _ = tx.send(StartupEvent::LocatorFailed(e));
                }
            }
            ctx.request_repaint();
        });
    }

    fn start_build_index(&mut self, ctx: egui::Context) {
        if self.locator_state == LocatorState::Building {
            return;
        }
        self.locator_state = LocatorState::Building;
        self.locator_status_text = "Đang khởi tạo index từ tile cache...".to_string();
        let tx = self.startup_tx.clone();
        let tile_dir = tile_cache_dir();
        let out_dir = default_cache_index_dir();
        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            let ctx_prog = ctx.clone();
            match build_index_from_tiles(&tile_dir, &out_dir, move |msg| {
                let _ = tx_prog.send(StartupEvent::IndexBuildProgress(msg));
                ctx_prog.request_repaint();
            }) {
                Ok(dir) => {
                    let _ = tx.send(StartupEvent::IndexBuildDone(dir));
                }
                Err(e) => {
                    let _ = tx.send(StartupEvent::IndexBuildFailed(e));
                }
            }
            ctx.request_repaint();
        });
    }

    fn save_current_settings(&mut self, ctx: &egui::Context) {
        self.settings.show_markers = self.show_markers;
        self.settings.show_underground = self.show_underground;
        self.settings.underground_depth = self.underground_depth;
        self.settings.show_anchors = self.show_anchors;
        self.settings.follow_player = self.follow_player;
        self.settings.auto_bubble = self.auto_bubble_enabled;
        self.settings.bubble_size = self.bubble_size;
        self.settings.scan_hz = self.scan_hz;
        self.settings.zoom = Some(self.zoom);
        self.settings.center = Some(self.center);
        self.settings.filter_search = self.filter_search.clone();
        self.settings.sidebar_open = self.sidebar_open;
        self.settings.show_debug_hud = self.show_debug_hud;
        self.settings.show_pinned_markers = self.show_pinned_markers;
        let mut pinned_vec: Vec<i64> = self.pinned_marker_ids.iter().copied().collect();
        pinned_vec.sort_unstable();
        self.settings.pinned_marker_ids = pinned_vec;
        self.settings.route_node_count = self
            .route_node_count
            .clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT);
        let mut route_labels_vec: Vec<i64> = self.route_label_ids.iter().copied().collect();
        route_labels_vec.sort_unstable();
        self.settings.route_label_ids = route_labels_vec;
        self.settings.route_use_teleports = self.route_use_teleports;
        self.settings.route_use_statues = self.route_use_statues;
        self.settings.route_teleport_cost = self.route_teleport_cost.clamp(0.0, MAX_TELEPORT_COST);
        let mut vis: Vec<i64> = self.visible_label_ids.iter().copied().collect();
        vis.sort_unstable();
        self.settings.visible_label_ids = Some(vis);
        if self.spots_loaded {
            if self.visible_area_ids.len() == self.all_area_ids.len() {
                self.settings.visible_area_ids = None;
            } else {
                let mut vis_areas: Vec<i64> = self.visible_area_ids.iter().copied().collect();
                vis_areas.sort_unstable();
                self.settings.visible_area_ids = Some(vis_areas);
            }
        }

        if let Ok(st) = self.shared.lock() {
            if let Some(pos) = st.bubble_pos {
                self.settings.bubble_pos = Some(pos);
            }
        }

        let visible = !self.shared.lock().map(|g| g.bubble_active).unwrap_or(false);
        let (minimized, outer) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.minimized == Some(true), vp.outer_rect)
        });
        if visible && !minimized {
            if let Some(r) = outer {
                self.settings.window = Some([r.min.x, r.min.y, r.width(), r.height()]);
            }
        }
        save_user_settings(&self.settings);
    }

    fn process_background_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.startup_rx.try_recv() {
            match ev {
                StartupEvent::Meta(mut meta) => {
                    self.meta = meta.clone();
                    self.meta_loaded = true;
                    self.max_zoom_ui = meta.max_zoom as f64 + 4.0;
                    if let Ok(mut st) = self.shared.lock() {
                        st.total_size = meta.total_size;
                        st.origin = meta.origin;
                        st.tile_min_z = APPSAMPLE_MIN_Z;
                        st.tile_max_z = APPSAMPLE_MAX_Z;
                    }
                    // If spot_kinds already loaded and origin was [0,0], compute auto-origin
                    if self.spots_loaded && meta.origin == [0.0, 0.0] && !self.markers.is_empty() {
                        self.apply_auto_origin();
                    }
                    self.sync_locator_anchors();
                    self.sync_locator_underground();
                    let _ = &mut meta;
                }
                StartupEvent::Spots(Ok((mut markers, labels))) => {
                    for m in &mut markers {
                        let [dx, dy] = hoyolab_xy_to_display_xy([m.x, m.y]);
                        m.x = dx;
                        m.y = dy;
                    }
                    let markers_arc = Arc::new(markers);
                    self.markers = Arc::clone(&markers_arc);
                    self.label_map = labels;
                    self.spots_loaded = true;
                    self.all_marker_label_ids = self.markers.iter().map(|m| m.label_id).collect();
                    if let Some(saved) = &self.settings.visible_label_ids {
                        let saved_set: HashSet<i64> = saved.iter().copied().collect();
                        self.visible_label_ids = saved_set
                            .intersection(&self.all_marker_label_ids)
                            .copied()
                            .collect();
                    } else {
                        self.visible_label_ids = self.all_marker_label_ids.clone();
                    }
                    self.route_label_ids
                        .retain(|lid| self.all_marker_label_ids.contains(lid));
                    let mut area_counts: HashMap<i64, usize> = HashMap::new();
                    for m in self.markers.iter() {
                        *area_counts.entry(m.area_id).or_default() += 1;
                    }
                    self.all_area_ids = area_counts.keys().copied().collect();
                    let mut areas: Vec<SidebarAreaItem> = area_counts
                        .into_iter()
                        .map(|(area_id, count)| SidebarAreaItem {
                            area_id,
                            name: area_name(area_id),
                            count,
                        })
                        .collect();
                    areas.sort_by_key(|a| area_sort_key(a.area_id));
                    self.area_items = areas;
                    if let Some(saved_areas) = &self.settings.visible_area_ids {
                        let saved_set: HashSet<i64> = saved_areas.iter().copied().collect();
                        self.visible_area_ids = saved_set
                            .intersection(&self.all_area_ids)
                            .copied()
                            .collect();
                    } else {
                        self.visible_area_ids = self.all_area_ids.clone();
                    }
                    if self.meta_loaded && self.meta.origin == [0.0, 0.0] && !self.markers.is_empty()
                    {
                        self.apply_auto_origin();
                    }
                    let idx = Arc::new(MarkerIndex::new(&self.markers, 500.0));
                    self.marker_index = Some(Arc::clone(&idx));
                    if let Some(sel_id) = self.selected_marker_id {
                        self.selected_marker_idx = self.markers.iter().position(|m| m.id == sel_id);
                        if self.selected_marker_idx.is_none() {
                            self.selected_marker_id = None;
                            self.lightbox_open = false;
                        }
                    }
                    self.rebuild_filter_groups();
                    self.sidebar_stats.dirty = true;
                    self.sidebar_stats.route_dirty = true;

                    // Offload local icon decoding & downscaling (max 36px) to a background thread
                    let mut to_preload: Vec<(i64, PathBuf)> = self
                        .label_map
                        .iter()
                        .filter_map(|(&lid, info)| {
                            if self.icon_rgba_cache.contains_key(&lid) {
                                return None;
                            }
                            info.local_file.as_ref().map(|p| (lid, p.clone()))
                        })
                        .collect();
                    to_preload.sort_by_key(|(lid, _)| (!self.visible_label_ids.contains(lid), *lid));
                    if !to_preload.is_empty() {
                        let tx = self.icon_preload_tx.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            let mut sent = 0usize;
                            for (lid, path) in to_preload {
                                if let Some((small_ci, small_rgba)) =
                                    load_downscaled_icon_from_path(&path, 36)
                                {
                                    if tx.send((lid, small_ci, small_rgba)).is_err() {
                                        break;
                                    }
                                    sent += 1;
                                    if sent % 16 == 0 {
                                        ctx_c.request_repaint();
                                    }
                                }
                            }
                            ctx_c.request_repaint();
                        });
                    }

                    if let Ok(mut st) = self.shared.lock() {
                        st.markers = markers_arc;
                        st.marker_index = Some(idx);
                        st.visible_label_ids = self.visible_label_ids.clone();
                        st.visible_area_ids = self.visible_area_ids.clone();
                        st.filter_active = true;
                        st.area_filter_active = true;
                        st.marker_textures.clear();
                    }
                }
                StartupEvent::Spots(Err(err)) => {
                    self.spots_loaded = true;
                    crate::log_error!("startup", "Lỗi tải spot_kinds.json: {err}");
                }
                StartupEvent::Anchors(anchors) => {
                    self.anchors_loaded = true;
                    // Locator patches must stay in raw HoYoLab coordinates to match map_z1_gray.npy
                    self.anchors_leaf_boxes = collect_leaf_anchor_boxes(&anchors);
                    let mut parents = Vec::new();
                    let mut children = Vec::new();
                    fn walk(a: &Anchor, top: bool, p: &mut Vec<Anchor>, c: &mut Vec<Anchor>) {
                        let mut display_anchor = a.clone();
                        let (l_x, l_y, r_x, r_y) =
                            hoyolab_box_to_display_box(a.l_x, a.l_y, a.r_x, a.r_y);
                        display_anchor.l_x = l_x;
                        display_anchor.l_y = l_y;
                        display_anchor.r_x = r_x;
                        display_anchor.r_y = r_y;
                        if top {
                            p.push(display_anchor);
                        } else {
                            c.push(display_anchor);
                        }
                        for ch in &a.children {
                            walk(ch, false, p, c);
                        }
                    }
                    for a in &anchors {
                        walk(a, true, &mut parents, &mut children);
                    }
                    self.anchors_parent = parents;
                    self.anchors_child = children;
                    self.sync_locator_anchors();
                }
                StartupEvent::UndergroundPin(opt_ci) => {
                    self.underground_rgba = opt_ci.map(|ci| color_image_to_rgba(&ci));
                    if let Ok(mut st) = self.shared.lock() {
                        st.marker_textures.clear();
                    }
                }
                StartupEvent::UndergroundData(mut ug) => {
                    self.locator_underground_data = Some(ug.clone());
                    for fl in &mut ug.floors {
                        let (l_x, l_y, r_x, r_y) =
                            hoyolab_box_to_display_box(fl.l_x, fl.l_y, fl.r_x, fl.r_y);
                        fl.l_x = l_x;
                        fl.l_y = l_y;
                        fl.r_x = r_x;
                        fl.r_y = r_y;
                    }
                    let ug_arc = Arc::new(ug);
                    self.underground_data = Arc::clone(&ug_arc);
                    self.sidebar_stats.route_dirty = true;
                    if let Ok(mut st) = self.shared.lock() {
                        st.underground_data = ug_arc;
                    }
                    self.sync_locator_underground();
                }
                StartupEvent::LocatorReady {
                    locator,
                    index_dir,
                    keypoints,
                } => {
                    self.locator = Some(locator);
                    self.explicit_index_dir = Some(index_dir);
                    self.locator_state = LocatorState::Ready;
                    self.locator_status_text = format!(
                        "Sẵn sàng ({keypoints} keypoints) · Ctrl+V hoặc [L] để theo dõi"
                    );
                    self.sync_locator_anchors();
                    self.sync_locator_underground();
                }
                StartupEvent::LocatorMissing => {
                    self.locator = None;
                    self.locator_state = LocatorState::Missing;
                    crate::log_warn!("locator", "Không tìm thấy SIFT+FLANN index");
                    self.locator_status_text =
                        "Chưa có SIFT+FLANN index. Bấm 'Tạo index từ tile cache' hoặc truyền --index-dir."
                            .to_string();
                }
                StartupEvent::LocatorFailed(err) => {
                    self.locator = None;
                    self.locator_state = LocatorState::Error;
                    crate::log_error!("locator", "Nạp locator thất bại: {err}");
                    self.locator_status_text = format!("Lỗi locator: {err}");
                }
                StartupEvent::IndexBuildProgress(msg) => {
                    self.locator_status_text = msg;
                }
                StartupEvent::IndexBuildDone(dir) => {
                    crate::log_info!("locator", "Đã tạo xong index tại {}", dir.display());
                    self.explicit_index_dir = Some(dir);
                    self.start_locator_init(ctx.clone());
                }
                StartupEvent::IndexBuildFailed(err) => {
                    self.locator_state = LocatorState::Error;
                    crate::log_error!("locator", "Tạo index thất bại: {err}");
                    self.locator_status_text = format!("Lỗi tạo index: {err}");
                }
                StartupEvent::SingleLocateDone {
                    result,
                    source_label,
                } => {
                    self.single_locate_busy = false;
                    match result {
                        Some(res) => {
                            self.apply_locate_result(&res, &source_label, true, Some(-1.5), ctx);
                        }
                        None => {
                            crate::log_warn!(
                                "locator",
                                "Định vị ảnh đơn ({source_label}) không tìm thấy vị trí khớp"
                            );
                            self.locator_status_text =
                                format!("Không tìm thấy vị trí khớp trên bản đồ ({source_label}).");
                        }
                    }
                }
                StartupEvent::SingleLocateFailed(err) => {
                    self.single_locate_busy = false;
                    crate::log_error!("locator", "Lỗi định vị ảnh đơn: {err}");
                    self.locator_status_text = format!("Lỗi định vị ảnh: {err}");
                }
            }
        }

        // Drain live tracker events
        while let Ok(ev) = self.live_rx.try_recv() {
            match ev {
                TrackerEvent::Located {
                    result,
                    source_label,
                } => {
                    self.apply_locate_result(&result, &source_label, false, None, ctx);
                }
                TrackerEvent::Status(msg) => {
                    self.locator_status_text = msg;
                }
            }
        }

        // Drain decoded tile / icon assets
        let mut tiles_updated = false;
        while let Ok(res) = self.assets.res_rx.try_recv() {
            match res {
                AssetResult::Tile { tx, ty, tz, image } => {
                    let key = (tx, ty, tz);
                    self.assets.pending_tiles.remove(&key);
                    if let Some(ci) = image {
                        let tex = ctx.load_texture(
                            format!("tile_{tz}_{tx}_{ty}"),
                            ci,
                            TextureOptions {
                                magnification: egui::TextureFilter::Linear,
                                minification: egui::TextureFilter::Linear,
                                mipmap_mode: Some(egui::TextureFilter::Linear),
                                ..Default::default()
                            },
                        );
                        if let Ok(mut st) = self.shared.lock() {
                            st.tile_textures.put(key, tex);
                        }
                        tiles_updated = true;
                    } else {
                        self.assets.failed_tiles.insert(key);
                    }
                }
                AssetResult::Icon {
                    label_id,
                    save_path,
                    image,
                } => {
                    self.assets.pending_icons.remove(&label_id);
                    if let Some(ci) = image {
                        let (small_ci, small_rgba) = downscale_icon_ci(&ci, 36);
                        self.sidebar_icon_textures.insert(
                            label_id,
                            ctx.load_texture(
                                format!("sb_{label_id}"),
                                small_ci,
                                TextureOptions::LINEAR,
                            ),
                        );
                        self.icon_rgba_cache.insert(label_id, small_rgba);
                        if let Some(info) = self.label_map.get_mut(&label_id) {
                            info.local_file = Some(save_path);
                        }
                        if let Ok(mut st) = self.shared.lock() {
                            st.marker_textures.pop(&(label_id, false));
                            st.marker_textures.pop(&(label_id, true));
                        }
                        tiles_updated = true;
                    } else {
                        self.assets.failed_icons.insert(label_id);
                    }
                }
                AssetResult::UndergroundOverlay { floor_id, image } => {
                    self.assets.pending_overlays.remove(&floor_id);
                    if let Some(ci) = image {
                        let tex = ctx.load_texture(
                            format!("ug_ov_{floor_id}"),
                            ci,
                            TextureOptions::LINEAR,
                        );
                        if let Ok(mut st) = self.shared.lock() {
                            st.underground_textures.put(floor_id, tex);
                        }
                        tiles_updated = true;
                    } else {
                        self.assets.failed_overlays.insert(floor_id);
                    }
                }
            }
        }

        // Incrementally upload preloaded local icons so startup stays responsive
        const MAX_PRELOAD_ICONS_PER_FRAME: usize = 24;
        let mut preloaded_this_frame = 0usize;
        let mut preloaded_label_ids = Vec::new();
        while preloaded_this_frame < MAX_PRELOAD_ICONS_PER_FRAME {
            let Ok((lid, small_ci, small_rgba)) = self.icon_preload_rx.try_recv() else {
                break;
            };
            self.sidebar_icon_textures.insert(
                lid,
                ctx.load_texture(format!("sb_{lid}"), small_ci, TextureOptions::LINEAR),
            );
            self.icon_rgba_cache.insert(lid, small_rgba);
            preloaded_label_ids.push(lid);
            preloaded_this_frame += 1;
        }
        if !preloaded_label_ids.is_empty() {
            if let Ok(mut st) = self.shared.lock() {
                for lid in preloaded_label_ids {
                    st.marker_textures.pop(&(lid, false));
                    st.marker_textures.pop(&(lid, true));
                }
            }
            tiles_updated = true;
            if preloaded_this_frame == MAX_PRELOAD_ICONS_PER_FRAME {
                ctx.request_repaint();
            }
        }

        if tiles_updated && self.shared.lock().map(|g| g.bubble_active).unwrap_or(false) {
            ctx.request_repaint_of(bubble_viewport_id());
        }

        // Drain global hotkeys (Ctrl+M toggle map/bubble, Ctrl+G pin next route node)
        while let Ok(ev) = self.hotkey_rx.try_recv() {
            match ev {
                GlobalHotkeyEvent::ToggleMap => {
                    let bubble_active = self.shared.lock().map(|g| g.bubble_active).unwrap_or(false);
                    let (cur_focused, cur_minimized) = ctx.input(|i| {
                        let vp = i.viewport();
                        (vp.focused, vp.minimized)
                    });
                    if bubble_active || cur_minimized == Some(true) || cur_focused != Some(true) {
                        self.restore_from_bubble(ctx);
                    } else {
                        self.enter_bubble_mode(ctx);
                    }
                }
                GlobalHotkeyEvent::PinNextNode => {
                    self.pin_next_route_node(ctx);
                }
            }
        }

        // Drain system tray icon events
        while let Ok(ev) = self.tray_rx.try_recv() {
            match ev {
                TrayEvent::ToggleOrRestore => {
                    let bubble_active = self.shared.lock().map(|g| g.bubble_active).unwrap_or(false);
                    let (cur_focused, cur_minimized) = ctx.input(|i| {
                        let vp = i.viewport();
                        (vp.focused, vp.minimized)
                    });
                    if bubble_active || cur_minimized == Some(true) || cur_focused != Some(true) {
                        self.restore_from_bubble(ctx);
                    } else {
                        self.enter_bubble_mode(ctx);
                    }
                }
                TrayEvent::ShowMap => {
                    self.restore_from_bubble(ctx);
                }
                TrayEvent::HideToBubble => {
                    self.enter_bubble_mode(ctx);
                }
                TrayEvent::Quit => {
                    self.shutdown(ctx);
                    return;
                }
            }
        }

        if self.pending_bring_to_front > 0 {
            self.pending_bring_to_front -= 1;
            bring_main_window_to_front();
            if self.pending_bring_to_front > 0 {
                ctx.request_repaint();
            }
        }

        // Drain commands sent from bubble context menu / interaction
        let cmds: Vec<AppCommand> = if let Ok(mut st) = self.shared.lock() {
            std::mem::take(&mut st.commands)
        } else {
            Vec::new()
        };
        for cmd in cmds {
            match cmd {
                AppCommand::RestoreFromBubble => self.restore_from_bubble(ctx),
                AppCommand::ToggleLive => self.toggle_live_tracking(ctx),
                AppCommand::SetScanHz(hz) => self.set_scan_hz(hz, ctx),
                AppCommand::SetBubbleSize(sz) => {
                    self.bubble_size = sz.clamp(140.0, 360.0);
                    if let Ok(mut st) = self.shared.lock() {
                        st.bubble_diameter = self.bubble_size;
                    }
                    self.save_current_settings(ctx);
                    ctx.request_repaint_of(bubble_viewport_id());
                }
                AppCommand::BubbleMoved(pos) => {
                    self.settings.bubble_pos = Some(pos);
                    save_user_settings(&self.settings);
                }
                AppCommand::DisableAutoBubble => {
                    self.auto_bubble_enabled = false;
                    self.restore_from_bubble(ctx);
                    self.save_current_settings(ctx);
                }
                AppCommand::RequestTile { tx, ty, tz } => {
                    let tile_base = self.meta.tile_base();
                    self.assets.request_tile(tx, ty, tz, &tile_base);
                }
                AppCommand::RequestMarkerTexture {
                    label_id,
                    underground,
                } => {
                    if self
                        .ensure_marker_texture(ctx, label_id, underground)
                        .is_some()
                        && self.shared.lock().map(|g| g.bubble_active).unwrap_or(false)
                    {
                        ctx.request_repaint_of(bubble_viewport_id());
                    }
                }
                AppCommand::RequestUndergroundOverlay { floor_id, url } => {
                    self.assets.request_underground_overlay(floor_id, &url);
                }
                AppCommand::PinNextRouteNode => {
                    self.pin_next_route_node(ctx);
                }
                AppCommand::ClearRoute => {
                    self.clear_navigation_route(ctx);
                }
                AppCommand::QuitApp => {
                    self.shutdown(ctx);
                }
            }
        }

        // Drain point detail / point image results
        while let Ok(ev) = self.point_detail_rx.try_recv() {
            match ev {
                PointDetailEvent::InfoLoaded { point_id, result } => {
                    self.point_info_loading.remove(&point_id);
                    match result {
                        Ok(info) => {
                            if !info.img_url.is_empty() {
                                self.request_point_image(&info.img_url, ctx, false);
                            }
                            self.point_info_errors.remove(&point_id);
                            self.point_info_cache.insert(point_id, info);
                        }
                        Err(err) => {
                            crate::log_warn!(
                                "point_info",
                                "Lỗi tải thông tin điểm #{point_id}: {err}"
                            );
                            self.point_info_errors.insert(point_id, err);
                        }
                    }
                }
                PointDetailEvent::ImageLoaded { url, result } => {
                    self.point_image_loading.remove(&url);
                    match result {
                        Ok(ci) => {
                            let tex = ctx.load_texture(
                                format!("pt_img_{url}"),
                                ci,
                                TextureOptions::LINEAR,
                            );
                            self.point_image_textures.put(url.clone(), tex);
                            self.point_image_errors.remove(&url);
                        }
                        Err(err) => {
                            crate::log_warn!("point_image", "Lỗi tải ảnh {url}: {err}");
                            self.point_image_errors.insert(url, err);
                        }
                    }
                }
            }
        }

        // Drain HoYoMap sync results
        while let Ok(res) = self.hoyomap_sync_rx.try_recv() {
            self.hoyomap_sync_busy = false;
            match res {
                Ok(cache) => {
                    let web_total = cache.records.len();
                    let newly_added =
                        merge_hoyomap_marks(&mut self.pinned_marker_ids, &cache.records);
                    self.hoyomap_marks = cache
                        .records
                        .iter()
                        .map(|r| (r.point_id, r.clone()))
                        .collect();
                    if let Err(err) = save_hoyomap_marks_cache(&cache) {
                        crate::log_warn!("hoyomap", "Không lưu được cache HoYoMap: {err}");
                    }
                    if !self.show_pinned_markers {
                        if let Some(sel_id) = self.selected_marker_id {
                            if self.pinned_marker_ids.contains(&sel_id) {
                                self.clear_selected_marker();
                            }
                        }
                    }
                    self.check_route_completion(ctx);
                    self.sync_pinned_to_shared(ctx);
                    self.save_current_settings(ctx);
                    self.hoyomap_error_text = None;
                    self.hoyomap_status_text = format!(
                        "Đã sync {web_total} điểm HoYoMap (+{newly_added} mới, tổng app: {})",
                        self.pinned_marker_ids.len()
                    );
                    crate::log_info!(
                        "hoyomap",
                        "Sync thành công: {web_total} điểm web (+{newly_added} mới, tổng local={})",
                        self.pinned_marker_ids.len()
                    );
                }
                Err(err) => {
                    let msg = err.to_string();
                    crate::log_warn!("hoyomap", "Sync thất bại: {msg}");
                    if matches!(err, HoyomapSyncError::AuthExpired(_)) {
                        self.hoyomap_cookie_editor_open = true;
                    }
                    self.hoyomap_error_text = Some(msg);
                }
            }
        }

        if self.last_retry_clear.elapsed() >= Duration::from_secs(30) {
            self.assets.failed_tiles.clear();
            self.assets.failed_icons.clear();
            self.last_retry_clear = Instant::now();
        }
    }

    fn sync_pinned_to_shared(&mut self, ctx: &egui::Context) {
        self.sidebar_stats.route_dirty = true;
        let mut repaint_bubble = false;
        if let Ok(mut st) = self.shared.lock() {
            st.show_pinned_markers = self.show_pinned_markers;
            st.pinned_marker_ids = self.pinned_marker_ids.clone();
            repaint_bubble = st.bubble_active;
        }
        if repaint_bubble {
            ctx.request_repaint_of(bubble_viewport_id());
        }
    }

    fn sync_route_to_shared(&self, ctx: &egui::Context) {
        let mut repaint_bubble = false;
        if let Ok(mut st) = self.shared.lock() {
            st.active_route = self.active_route.clone();
            repaint_bubble = st.bubble_active;
        }
        if repaint_bubble {
            ctx.request_repaint_of(bubble_viewport_id());
        }
    }

    fn check_route_completion(&mut self, ctx: &egui::Context) {
        if let Some(route) = &self.active_route {
            if route.is_completed(&self.pinned_marker_ids) {
                let total_items = route.item_count();
                self.active_route = None;
                self.route_notice = Some(format!(
                    "Hoàn thành route! Đã nhặt đủ {total_items}/{total_items} vật phẩm."
                ));
                self.sync_route_to_shared(ctx);
            }
        }
    }

    fn build_navigation_route(&mut self, ctx: &egui::Context) {
        let player_pos = self.shared.lock().ok().and_then(|s| s.player_pos);
        let Some(player_pos) = player_pos else {
            self.route_notice = Some(
                "Chưa xác định được vị trí nhân vật — không thể khởi tạo route.".to_owned(),
            );
            return;
        };

        let candidates = collect_route_candidates(
            &self.markers,
            self.show_markers,
            &self.route_label_ids,
            &self.visible_label_ids,
            &self.visible_area_ids,
            &self.pinned_marker_ids,
            self.show_underground,
            self.underground_depth,
            &self.underground_data.floor_depth_by_id,
        );
        if candidates.is_empty() {
            self.route_notice = Some(
                "Không có vật phẩm nào hợp lệ đang hiện trên map để tạo route.".to_owned(),
            );
            return;
        }

        let teleports = collect_route_teleports(
            &self.markers,
            self.route_use_teleports,
            self.route_use_statues,
            &self.visible_area_ids,
            self.show_underground,
            self.underground_depth,
            &self.underground_data.floor_depth_by_id,
        );

        let target = self
            .route_node_count
            .clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT);
        if let Some(route) = build_shortest_route_with_teleports(
            player_pos,
            &candidates,
            &teleports,
            target,
            self.route_teleport_cost,
        ) {
            let built_items = route.item_count();
            let tp_steps = route.teleport_count();
            self.active_route = Some(route);
            self.route_notice = if built_items < target {
                if tp_steps > 0 {
                    Some(format!(
                        "Đã tạo route {built_items} vật phẩm + {tp_steps} điểm dịch chuyển (chỉ có {built_items} vật phẩm hợp lệ)."
                    ))
                } else {
                    Some(format!(
                        "Đã tạo route {built_items} điểm (chỉ có {built_items} vật phẩm hợp lệ trên map)."
                    ))
                }
            } else if tp_steps > 0 {
                Some(format!(
                    "Đã tạo route {built_items} vật phẩm (kèm {tp_steps} điểm tele rút ngắn)."
                ))
            } else {
                None
            };
            self.sync_route_to_shared(ctx);
        }
    }

    fn clear_navigation_route(&mut self, ctx: &egui::Context) {
        self.active_route = None;
        self.route_notice = None;
        self.sync_route_to_shared(ctx);
    }

    fn focus_next_route_node(&mut self) {
        if let Some((_, node)) = self
            .active_route
            .as_ref()
            .and_then(|r| r.next_target(&self.pinned_marker_ids))
        {
            self.center = [node.x, node.y];
            self.zoom = self.zoom.max(-1.0);
            self.follow_player = false;
        }
    }

    fn pin_next_route_node(&mut self, ctx: &egui::Context) {
        let next_info = self
            .active_route
            .as_ref()
            .and_then(|r| r.next_target(&self.pinned_marker_ids))
            .map(|(_, node)| (node.marker_id, node.is_teleport));
        if let Some((mid, is_tp)) = next_info {
            if is_tp {
                if let Some(route) = &mut self.active_route {
                    if route.complete_next_teleport(&self.pinned_marker_ids) {
                        self.check_route_completion(ctx);
                        self.sync_route_to_shared(ctx);
                    }
                }
            } else if !self.pinned_marker_ids.contains(&mid) {
                self.toggle_pin_marker(mid, ctx);
            }
        }
    }

    fn toggle_show_pinned_markers(&mut self, ctx: &egui::Context) {
        self.show_pinned_markers = !self.show_pinned_markers;
        if !self.show_pinned_markers {
            if let Some(sel_id) = self.selected_marker_id {
                if self.pinned_marker_ids.contains(&sel_id) {
                    self.clear_selected_marker();
                }
            }
        }
        self.sync_pinned_to_shared(ctx);
        self.save_current_settings(ctx);
    }

    fn toggle_pin_marker(&mut self, marker_id: i64, ctx: &egui::Context) {
        if !self.pinned_marker_ids.remove(&marker_id) {
            self.pinned_marker_ids.insert(marker_id);
        }
        if !self.show_pinned_markers && self.pinned_marker_ids.contains(&marker_id) {
            self.clear_selected_marker();
        }
        self.check_route_completion(ctx);
        self.sync_pinned_to_shared(ctx);
        self.save_current_settings(ctx);
    }

    fn start_hoyomap_sync(&mut self, ctx: &egui::Context) {
        if self.hoyomap_sync_busy {
            return;
        }
        let cookie = self.hoyolab_cookie.trim().to_string();
        if cookie.is_empty() {
            self.hoyomap_cookie_editor_open = true;
            self.hoyomap_error_text = Some("Chưa cấu hình Cookie HoYoLAB.".to_string());
            return;
        }
        self.hoyomap_sync_busy = true;
        self.hoyomap_error_text = None;
        self.hoyomap_status_text = "Đang tải điểm đã mark từ HoYoMap...".to_string();
        let tx = self.hoyomap_sync_tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            let res = fetch_hoyomap_marks(&cookie);
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
    }

    fn save_hoyomap_cookie_and_sync(&mut self, ctx: &egui::Context) {
        match extract_cookie_from_input(&self.hoyomap_cookie_input) {
            Ok(cookie) => {
                if let Err(err) = save_hoyolab_auth(&HoyolabAuthConfig {
                    cookie: cookie.clone(),
                }) {
                    self.hoyomap_error_text = Some(err);
                    return;
                }
                self.hoyolab_cookie = cookie;
                self.hoyomap_cookie_input.clear();
                self.hoyomap_cookie_editor_open = false;
                self.hoyomap_error_text = None;
                self.start_hoyomap_sync(ctx);
            }
            Err(err) => {
                self.hoyomap_error_text = Some(err);
            }
        }
    }

    fn clear_hoyomap_cookie(&mut self) {
        clear_hoyolab_auth();
        self.hoyolab_cookie.clear();
        self.hoyomap_cookie_input.clear();
        self.hoyomap_error_text = None;
        self.hoyomap_status_text = if self.hoyomap_marks.is_empty() {
            "Chưa gắn Cookie HoYoLAB".to_string()
        } else {
            format!(
                "Đã xóa Cookie · còn cache {} điểm HoYoMap",
                self.hoyomap_marks.len()
            )
        };
    }

    fn request_point_info(&mut self, point_id: i64, ctx: &egui::Context, force: bool) {
        if !force {
            if let Some(existing) = self.point_info_cache.get(&point_id) {
                let url = existing.img_url.clone();
                if !url.is_empty() {
                    self.request_point_image(&url, ctx, false);
                }
                return;
            }
        }
        if self.point_info_loading.contains(&point_id) {
            return;
        }
        if force {
            self.point_info_cache.remove(&point_id);
            self.point_info_errors.remove(&point_id);
        }
        self.point_info_loading.insert(point_id);
        let tx = self.point_detail_tx.clone();
        let ctx_c = ctx.clone();
        std::thread::spawn(move || {
            let result = fetch_point_info(point_id);
            let _ = tx.send(PointDetailEvent::InfoLoaded { point_id, result });
            ctx_c.request_repaint();
        });
    }

    fn request_point_image(&mut self, url: &str, ctx: &egui::Context, force: bool) {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return;
        }
        if !force && self.point_image_textures.contains(trimmed) {
            return;
        }
        if self.point_image_loading.contains(trimmed) {
            return;
        }
        let url_owned = trimmed.to_string();
        if force {
            self.point_image_errors.remove(&url_owned);
        }
        self.point_image_loading.insert(url_owned.clone());
        let tx = self.point_detail_tx.clone();
        let ctx_c = ctx.clone();
        std::thread::spawn(move || {
            let result = fetch_or_load_point_image(&url_owned);
            let _ = tx.send(PointDetailEvent::ImageLoaded {
                url: url_owned,
                result,
            });
            ctx_c.request_repaint();
        });
    }

    fn select_marker(&mut self, idx: usize, ctx: &egui::Context) {
        let point_id = self.markers[idx].id;
        self.selected_marker_idx = Some(idx);
        self.selected_marker_id = Some(point_id);
        self.lightbox_open = false;
        self.request_point_info(point_id, ctx, false);
    }

    fn clear_selected_marker(&mut self) {
        self.selected_marker_idx = None;
        self.selected_marker_id = None;
        self.lightbox_open = false;
    }

    fn sync_locator_anchors(&self) {
        if let Some(loc) = &self.locator {
            if !self.anchors_leaf_boxes.is_empty()
                && self.meta_loaded
                && self.meta.origin != [0.0, 0.0]
            {
                if let Ok(mut guard) = loc.lock() {
                    guard.set_anchor_boxes(&self.anchors_leaf_boxes, self.meta.origin);
                }
            }
        }
    }

    fn sync_locator_underground(&self) {
        if let Some(loc) = &self.locator {
            let Some(ug_raw) = self.locator_underground_data.as_ref() else {
                return;
            };
            if !ug_raw.floors.is_empty()
                && self.meta_loaded
                && self.meta.origin != [0.0, 0.0]
            {
                let needs_rebuild = if let Ok(mut guard) = loc.try_lock() {
                    if !guard.needs_underground_rebuild(ug_raw.floors.len()) {
                        guard.set_underground_origin(self.meta.origin);
                        false
                    } else {
                        true
                    }
                } else {
                    true
                };
                if needs_rebuild {
                    let loc_c = loc.clone();
                    let ug_c = ug_raw.clone();
                    let origin = self.meta.origin;
                    std::thread::spawn(move || {
                        if let Ok(mut guard) = loc_c.lock() {
                            guard.set_underground_data(&ug_c, origin);
                        }
                    });
                }
            }
        }
    }

    fn apply_auto_origin(&mut self) {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for m in self.markers.iter() {
            min_x = min_x.min(m.x);
            min_y = min_y.min(m.y);
            max_x = max_x.max(m.x);
            max_y = max_y.max(m.y);
        }
        if min_x < 0.0 || min_y < 0.0 {
            let ox = (-min_x / 256.0).ceil() * 256.0;
            let oy = (-min_y / 256.0).ceil() * 256.0;
            self.meta.origin = [ox, oy];
            self.meta.total_size = [
                self.meta.total_size[0].max(((max_x + ox) / 256.0).ceil() * 256.0),
                self.meta.total_size[1].max(((max_y + oy) / 256.0).ceil() * 256.0),
            ];
            if let Ok(mut st) = self.shared.lock() {
                st.origin = self.meta.origin;
                st.total_size = self.meta.total_size;
            }
        }
    }

    fn sync_visible_areas(&mut self, ctx: &egui::Context) {
        self.sidebar_stats.dirty = true;
        self.sidebar_stats.route_dirty = true;
        if let Ok(mut st) = self.shared.lock() {
            st.visible_area_ids = self.visible_area_ids.clone();
        }
        self.rebuild_filter_groups();
        self.save_current_settings(ctx);
    }

    fn rebuild_filter_groups(&mut self) {
        let mut counts: HashMap<i64, usize> = HashMap::new();
        for m in self.markers.iter() {
            if self.visible_area_ids.contains(&m.area_id) {
                *counts.entry(m.label_id).or_default() += 1;
            }
        }
        let mut groups: BTreeMap<((u8, i64), &'static str), (String, Vec<SidebarFilterItem>)> =
            BTreeMap::new();
        for (&lid, info) in &self.label_map {
            let count = *counts.get(&lid).unwrap_or(&0);
            if count == 0 {
                continue;
            }
            let title = parent_category_name(info.parent_id);
            let sort_key = parent_category_sort_key(info.parent_id);
            let group_key = match info.parent_id {
                Some(pid) => pid.to_string(),
                None => "none".to_string(),
            };
            let name = if info.name.is_empty() {
                format!("ID {lid}")
            } else {
                info.name.clone()
            };
            let entry = groups
                .entry((sort_key, title))
                .or_insert_with(|| (group_key, Vec::new()));
            entry.1.push(SidebarFilterItem {
                label_id: lid,
                search_name: name.to_lowercase(),
                name,
                count,
                parent_key: title.to_string(),
            });
        }
        self.filter_groups = groups
            .into_iter()
            .map(|((_, title), (group_key, mut items))| {
                items.sort_by_key(|it| it.label_id);
                SidebarFilterGroup {
                    group_key,
                    title: title.to_string(),
                    items,
                }
            })
            .collect();
    }

    fn apply_locate_result(
        &mut self,
        res: &LocateResult,
        source_label: &str,
        center_on_player: bool,
        ensure_min_zoom: Option<f64>,
        ctx: &egui::Context,
    ) {
        let [map_x, map_y] = hoyolab_xy_to_display_xy(locator_z0_to_map_xy(
            res.x_z0,
            res.y_z0,
            self.meta.origin,
        ));
        if let Some(min_z) = ensure_min_zoom {
            if self.zoom < min_z {
                self.zoom = min_z.clamp(self.min_zoom_ui, self.max_zoom_ui);
            }
        }
        if center_on_player || self.follow_player {
            self.center = [map_x, map_y];
        }
        let floor_suffix = match &res.underground_floor {
            Some(ug) if !ug.floor_name.is_empty() => format!(" · B{} {}", ug.depth, ug.floor_name),
            Some(ug) => format!(" · B{}", ug.depth),
            None => String::new(),
        };
        self.locator_status_text = if res.stage == "odometry"
            || res.stage.starts_with("local_template")
            || res.stage == "global_city_template"
            || res.stage.starts_with("local_underground")
        {
            format!(
                "Pos: ({:.0}, {:.0}) · {:.1} ms · {}% [{}]{} · {}",
                map_x, map_y, res.elapsed_ms, res.inliers, res.stage, floor_suffix, source_label
            )
        } else {
            format!(
                "Pos: ({:.0}, {:.0}) · {:.1} ms · {} inliers [{}]{} · {}",
                map_x, map_y, res.elapsed_ms, res.inliers, res.stage, floor_suffix, source_label
            )
        };

        // Automatic underground / surface layer switching with hysteresis
        let target_layer = res
            .underground_floor
            .as_ref()
            .map(|ug| (ug.floor_id, ug.depth));
        let already_matches = match target_layer {
            Some((_, d)) => self.show_underground && self.underground_depth == d,
            None => !self.show_underground,
        };
        let mut layer_switched = false;
        if already_matches {
            self.auto_layer_pending = None;
        } else {
            let threshold = if center_on_player
                || matches!(
                    res.stage.as_str(),
                    "global_underground_sift"
                        | "local_underground_enter"
                        | "local_underground_switch"
                ) {
                1u8
            } else {
                2u8
            };
            let count = match self.auto_layer_pending {
                Some((prev_target, prev_cnt)) if prev_target == target_layer => {
                    prev_cnt.saturating_add(1)
                }
                _ => 1,
            };
            if count >= threshold {
                self.auto_layer_pending = None;
                match target_layer {
                    Some((fid, d)) => {
                        self.show_underground = true;
                        self.underground_depth = d;
                        let has_tex = self
                            .shared
                            .lock()
                            .map(|st| st.underground_textures.contains(&fid))
                            .unwrap_or(false);
                        if !has_tex {
                            if let Some(fl) = self
                                .underground_data
                                .floors
                                .iter()
                                .find(|f| f.floor_id == fid)
                            {
                                self.assets
                                    .request_underground_overlay(fid, &fl.overlay_url);
                            }
                        }
                    }
                    None => {
                        self.show_underground = false;
                    }
                }
                layer_switched = true;
            } else {
                self.auto_layer_pending = Some((target_layer, count));
            }
        }

        let bubble_active = if let Ok(mut st) = self.shared.lock() {
            st.player_pos = Some([map_x, map_y]);
            st.player_footprint_r = res.footprint_radius_z0.max(0.0);
            st.center = self.center;
            if layer_switched {
                st.show_underground = self.show_underground;
                st.underground_depth = self.underground_depth;
            }
            st.bubble_active
        } else {
            false
        };
        if layer_switched {
            self.sidebar_stats.route_dirty = true;
            ctx.request_repaint();
            ctx.request_repaint_of(bubble_viewport_id());
        }
        let teleport_auto_done = self
            .active_route
            .as_mut()
            .map(|route| {
                route.auto_complete_teleport_at(
                    [map_x, map_y],
                    &self.pinned_marker_ids,
                    TELEPORT_ARRIVAL_RADIUS,
                )
            })
            .unwrap_or(false);
        if teleport_auto_done {
            self.check_route_completion(ctx);
            self.sync_route_to_shared(ctx);
        } else if bubble_active {
            ctx.request_repaint_of(bubble_viewport_id());
        }
    }

    fn set_scan_hz(&mut self, hz: f32, ctx: &egui::Context) {
        let clamped = (hz.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ) * 2.0).round() * 0.5;
        self.scan_hz = clamped.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
        self.scan_hz_bits
            .store(self.scan_hz.to_bits(), Ordering::Relaxed);
        if let Some(ref tracker) = self.live_tracker {
            tracker.notify_hz_changed();
        }
        if let Ok(mut st) = self.shared.lock() {
            st.scan_hz = self.scan_hz;
        }
        self.save_current_settings(ctx);
    }

    fn toggle_live_tracking(&mut self, ctx: &egui::Context) {
        if let Some(mut tracker) = self.live_tracker.take() {
            tracker.stop();
            self.locator_status_text = "Đã dừng theo dõi live.".to_string();
            if let Ok(mut st) = self.shared.lock() {
                st.is_live = false;
            }
            ctx.request_repaint_of(bubble_viewport_id());
            return;
        }
        let Some(loc) = self.locator.clone() else {
            return;
        };
        self.live_tracker = Some(LiveTracker::start(
            loc,
            self.shared.clone(),
            self.scan_hz_bits.clone(),
            self.live_tx.clone(),
            ctx.clone(),
        ));
        self.locator_status_text = format!(
            "Đang dò minimap trên màn hình ({:.1} Hz)...",
            self.scan_hz
        );
        if let Ok(mut st) = self.shared.lock() {
            st.is_live = true;
        }
        ctx.request_repaint_of(bubble_viewport_id());
    }

    fn focus_player(&mut self) {
        let pos = self.shared.lock().ok().and_then(|st| st.player_pos);
        if let Some(p) = pos {
            self.center = p;
            if self.zoom < -1.5 {
                self.zoom = (-1.5f64).clamp(self.min_zoom_ui, self.max_zoom_ui);
            }
            if let Ok(mut st) = self.shared.lock() {
                st.center = self.center;
            }
        }
    }

    fn pick_and_locate_image(&mut self, ctx: &egui::Context) {
        if self.locator.is_none() || self.single_locate_busy {
            return;
        }
        self.suppress_auto_bubble = true;
        let picked = rfd::FileDialog::new()
            .set_title("Chọn ảnh chụp màn hình hoặc minimap")
            .add_filter("Hình ảnh", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file();
        self.restore_grace_until = Some(Instant::now() + Duration::from_millis(350));
        self.suppress_auto_bubble = false;

        let Some(path) = picked else {
            return;
        };
        let label = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Ảnh")
            .to_string();
        match read_image_unicode(&path) {
            Ok(mat) => self.start_single_locate(mat, label, ctx),
            Err(e) => {
                crate::log_error!("locator", "Không đọc được ảnh {}: {e}", path.display());
                self.locator_status_text = e;
            }
        }
    }

    fn try_locate_from_clipboard(&mut self, ctx: &egui::Context) -> bool {
        let mut cb = match arboard::Clipboard::new() {
            Ok(cb) => cb,
            Err(e) => {
                crate::log_warn!("clipboard", "Không mở được clipboard: {e}");
                return false;
            }
        };
        let Ok(img) = cb.get_image() else {
            return false;
        };
        let w = img.width as i32;
        let h = img.height as i32;
        if w <= 0 || h <= 0 {
            return false;
        }
        let rgba = img.bytes.as_ref();
        let mut bgr = Vec::with_capacity((w * h * 3) as usize);
        for px in rgba.chunks_exact(4) {
            bgr.push(px[2]);
            bgr.push(px[1]);
            bgr.push(px[0]);
        }
        match mat_from_bgr_bytes(&bgr, w, h) {
            Ok(mat) => {
                self.start_single_locate(mat, "Clipboard".to_string(), ctx);
                return true;
            }
            Err(e) => {
                crate::log_error!("clipboard", "Lỗi tạo Mat từ ảnh clipboard ({w}x{h}): {e}");
            }
        }
        false
    }

    fn start_single_locate(
        &mut self,
        img_bgr: opencv::core::Mat,
        source_label: String,
        ctx: &egui::Context,
    ) {
        let Some(loc) = self.locator.clone() else {
            return;
        };
        if self.single_locate_busy {
            return;
        }
        self.single_locate_busy = true;
        self.locator_status_text = format!("Đang định vị từ {source_label}...");
        let tx = self.startup_tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            let res = match loc.lock() {
                Ok(mut guard) => guard.locate_global(&img_bgr, 96, None),
                Err(_) => {
                    crate::log_error!("locator", "Locator mutex bị poisoned trong start_single_locate");
                    Err("Locator mutex bị khóa.".to_string())
                }
            };
            match res {
                Ok(opt) => {
                    let _ = tx.send(StartupEvent::SingleLocateDone {
                        result: opt,
                        source_label,
                    });
                }
                Err(e) => {
                    let _ = tx.send(StartupEvent::SingleLocateFailed(e));
                }
            }
            ctx_clone.request_repaint();
        });
    }

    fn enter_bubble_mode(&mut self, ctx: &egui::Context) {
        if self.is_closing {
            return;
        }
        self.pending_bring_to_front = 0;
        self.save_current_settings(ctx);
        let monitor_size = ctx.input(|i| i.viewport().monitor_size);
        if let Ok(mut st) = self.shared.lock() {
            if st.bubble_pos.is_none() {
                if let Some(mon) = monitor_size {
                    st.bubble_pos = Some([(mon.x - st.bubble_diameter - 24.0).max(20.0), 24.0]);
                }
            }
            st.bubble_active = true;
            st.center = self.center;
            st.show_markers = self.show_markers;
            st.show_underground = self.show_underground;
            st.is_live = self.live_tracker.is_some();
            st.tile_textures.resize(NonZeroUsize::new(64).unwrap());
            st.underground_textures.resize(
                NonZeroUsize::new(crate::bubble::BUBBLE_UNDERGROUND_TEXTURE_CAP).unwrap(),
            );
        }
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        ctx.request_repaint_of(bubble_viewport_id());
    }

    fn restore_from_bubble(&mut self, ctx: &egui::Context) {
        self.restore_grace_until = Some(Instant::now() + Duration::from_millis(500));
        self.pending_bring_to_front = 2;
        if let Ok(mut st) = self.shared.lock() {
            st.bubble_active = false;
            st.bubble_screen_rect_px = None;
            st.tile_textures.resize(NonZeroUsize::new(200).unwrap());
            st.underground_textures.resize(
                NonZeroUsize::new(crate::bubble::MAIN_UNDERGROUND_TEXTURE_CAP).unwrap(),
            );
        }
        ctx.send_viewport_cmd_to(bubble_viewport_id(), ViewportCommand::Close);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        bring_main_window_to_front();
        ctx.request_repaint();
    }

    fn shutdown(&mut self, ctx: &egui::Context) {
        self.is_closing = true;
        self.tray_handle.stop();
        let tid = self.hotkey_thread_id.load(Ordering::Relaxed);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(mut tracker) = self.live_tracker.take() {
            tracker.stop();
        }
        self.save_current_settings(ctx);
        if let Ok(mut st) = self.shared.lock() {
            st.bubble_active = false;
        }
        ctx.send_viewport_cmd_to(bubble_viewport_id(), ViewportCommand::Close);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn ensure_marker_texture(
        &mut self,
        ctx: &egui::Context,
        label_id: i64,
        underground: bool,
    ) -> Option<TextureHandle> {
        let key = (label_id, underground);
        if let Ok(mut st) = self.shared.lock() {
            if let Some(tex) = st.marker_textures.get(&key) {
                return Some(tex.clone());
            }
        }

        // Request icon download if missing
        if !self.icon_rgba_cache.contains_key(&label_id) {
            if let Some(info) = self.label_map.get(&label_id) {
                if !info.icon_url.is_empty() {
                    let fname = info.icon_url.rsplit('/').next().unwrap_or("icon.png");
                    let save_path = self.base_dir.join("icons_data").join("icons").join(fname);
                    self.assets
                        .request_icon(label_id, info.icon_url.clone(), save_path);
                }
            }
        }

        let pin = if underground {
            self.underground_rgba.as_ref()?
        } else {
            &self.pin_rgba
        };
        let icon_opt = self.icon_rgba_cache.get(&label_id);
        let ci = compose_marker_rgba(pin, icon_opt, label_id, 64, underground);
        let tex = ctx.load_texture(
            format!("mk_{label_id}_{underground}"),
            ci,
            TextureOptions::LINEAR,
        );
        if let Ok(mut st) = self.shared.lock() {
            st.marker_textures.put(key, tex.clone());
        }
        Some(tex)
    }

    fn draw_sidebar_overlay(
        &mut self,
        ui: &mut egui::Ui,
        canvas_rect: Rect,
    ) -> (bool, Option<Rect>) {
        let ctx = &ui.ctx().clone();
        let is_live = self.live_tracker.is_some();
        let locator_ready = self.locator.is_some() && self.locator_state == LocatorState::Ready;
        let badge_state = if is_live {
            LocatorBadgeState::Live
        } else {
            match self.locator_state {
                LocatorState::Loading => LocatorBadgeState::Loading,
                LocatorState::Ready => LocatorBadgeState::Ready,
                LocatorState::Missing => LocatorBadgeState::Missing,
                LocatorState::Building => LocatorBadgeState::Building,
                LocatorState::Error => LocatorBadgeState::Error,
            }
        };
        let player_pos = self.shared.lock().ok().and_then(|s| s.player_pos);
        let has_player = player_pos.is_some();
        if self.sidebar_stats.dirty {
            self.sidebar_stats.visible_markers_count = self
                .markers
                .iter()
                .filter(|m| {
                    self.visible_label_ids.contains(&m.label_id)
                        && self.visible_area_ids.contains(&m.area_id)
                })
                .count();
            self.sidebar_stats.selected_labels_count = self
                .filter_groups
                .iter()
                .flat_map(|g| g.items.iter())
                .filter(|it| self.visible_label_ids.contains(&it.label_id))
                .count();
            self.sidebar_stats.total_labels_count =
                self.filter_groups.iter().map(|g| g.items.len()).sum();
            self.sidebar_stats.dirty = false;
        }
        let visible_markers_count = self.sidebar_stats.visible_markers_count;
        let selected_labels_count = self.sidebar_stats.selected_labels_count;
        let total_labels_count = self.sidebar_stats.total_labels_count;

        if self.sidebar_tab == SidebarTab::Route && self.sidebar_stats.route_dirty {
            self.sidebar_stats.route_eligible_by_label = count_visible_unpinned_by_label(
                &self.markers,
                self.show_markers,
                &self.visible_label_ids,
                &self.visible_area_ids,
                &self.pinned_marker_ids,
                self.show_underground,
                self.underground_depth,
                &self.underground_data.floor_depth_by_id,
            );
            let (tp, st) = count_route_teleports(
                &self.markers,
                &self.visible_area_ids,
                self.show_underground,
                self.underground_depth,
                &self.underground_data.floor_depth_by_id,
            );
            self.sidebar_stats.route_available_teleports = tp;
            self.sidebar_stats.route_available_statues = st;
            self.sidebar_stats.route_dirty = false;
        }
        let route_eligible_total: usize = self
            .route_label_ids
            .iter()
            .filter_map(|lid| self.sidebar_stats.route_eligible_by_label.get(lid))
            .sum();
        let route_available_teleports = self.sidebar_stats.route_available_teleports;
        let route_available_statues = self.sidebar_stats.route_available_statues;
        let active_route_summary = self.active_route.as_ref().map(|route| {
            let next = route.next_target(&self.pinned_marker_ids);
            let (next_order, next_label_name, next_is_teleport) = match next {
                Some((ord, node)) => {
                    let name = self
                        .label_map
                        .get(&node.label_id)
                        .map(|l| l.name.clone())
                        .unwrap_or_else(|| format!("Điểm #{}", node.label_id));
                    (Some(ord), name, node.is_special_teleport_target())
                }
                None => (None, String::new(), false),
            };
            SidebarRouteSummary {
                completed: route.completed_count(&self.pinned_marker_ids),
                total: route.total_initial_nodes,
                item_completed: route.completed_item_count(&self.pinned_marker_ids),
                item_total: route.item_count(),
                teleport_steps: route.teleport_count(),
                next_order,
                next_label_name,
                next_is_teleport,
                dist_to_next: route.distance_to_next(player_pos, &self.pinned_marker_ids),
                remaining_dist: route.remaining_path_length(player_pos, &self.pinned_marker_ids),
            }
        });

        let sidebar_out = {
            let mut state = SidebarState {
                canvas_rect,
                sidebar_open: self.sidebar_open,
                region_dropdown_open: &mut self.region_dropdown_open,
                active_category_key: &mut self.active_category_key,
                scroll_to_category: &mut self.scroll_to_category,
                active_pins_bar_collapsed: &mut self.active_pins_bar_collapsed,
                ui_assets: &self.ui_assets,
                active_tab: &mut self.sidebar_tab,
                filter_search: &mut self.filter_search,
                route_search: &mut self.route_search,
                collapsed_groups: &mut self.collapsed_groups,
                route_collapsed_groups: &mut self.route_collapsed_groups,
                route_only_visible_on_map: &mut self.route_only_visible_on_map,
                regions_expanded: &mut self.regions_expanded,
                badge_state,
                locator_ready,
                is_live,
                follow_player: self.follow_player,
                has_player,
                show_markers: self.show_markers,
                single_locate_busy: self.single_locate_busy,
                auto_bubble_enabled: self.auto_bubble_enabled,
                scan_hz: self.scan_hz,
                locator_status_text: &self.locator_status_text,
                visible_markers_count,
                selected_labels_count,
                total_labels_count,
                show_pinned_markers: self.show_pinned_markers,
                pinned_markers_count: self.pinned_marker_ids.len(),
                hoyomap_has_cookie: !self.hoyolab_cookie.trim().is_empty(),
                hoyomap_sync_busy: self.hoyomap_sync_busy,
                hoyomap_cookie_editor_open: &mut self.hoyomap_cookie_editor_open,
                hoyomap_cookie_input: &mut self.hoyomap_cookie_input,
                hoyomap_status_text: &self.hoyomap_status_text,
                hoyomap_error_text: self.hoyomap_error_text.as_deref(),
                area_items: &self.area_items,
                visible_area_ids: &self.visible_area_ids,
                filter_groups: &self.filter_groups,
                visible_label_ids: &self.visible_label_ids,
                route_node_count: self.route_node_count,
                route_label_ids: &self.route_label_ids,
                route_use_teleports: self.route_use_teleports,
                route_use_statues: self.route_use_statues,
                route_teleport_cost: self.route_teleport_cost,
                route_available_teleports,
                route_available_statues,
                route_eligible_by_label: &self.sidebar_stats.route_eligible_by_label,
                route_eligible_total,
                active_route: active_route_summary,
                route_notice: self.route_notice.as_deref(),
                sidebar_icon_textures: &self.sidebar_icon_textures,
            };
            draw_genshin_sidebar_overlay(ui, &mut state)
        };

        for action in sidebar_out.actions {
            match action {
                SidebarAction::OpenSidebar => {
                    self.sidebar_open = true;
                    self.save_current_settings(ctx);
                }
                SidebarAction::CollapseSidebar => {
                    self.sidebar_open = false;
                    self.region_dropdown_open = false;
                    self.save_current_settings(ctx);
                }
                SidebarAction::ToggleLive => {
                    self.toggle_live_tracking(ctx);
                }
                SidebarAction::ToggleFollow => {
                    self.follow_player = !self.follow_player;
                    if self.follow_player {
                        self.focus_player();
                    }
                    self.save_current_settings(ctx);
                }
                SidebarAction::PickImage => {
                    self.pick_and_locate_image(ctx);
                }
                SidebarAction::FocusPlayer => {
                    self.focus_player();
                }
                SidebarAction::ToggleAutoBubble => {
                    self.auto_bubble_enabled = !self.auto_bubble_enabled;
                    self.save_current_settings(ctx);
                }
                SidebarAction::EnterBubble => {
                    self.enter_bubble_mode(ctx);
                }
                SidebarAction::SetScanHz(hz) => {
                    self.set_scan_hz(hz, ctx);
                }
                SidebarAction::BuildIndex => {
                    self.start_build_index(ctx.clone());
                }
                SidebarAction::SelectAllAreas => {
                    self.visible_area_ids = self.all_area_ids.clone();
                    self.sync_visible_areas(ctx);
                }
                SidebarAction::ClearAreas => {
                    self.visible_area_ids.clear();
                    self.sync_visible_areas(ctx);
                }
                SidebarAction::ToggleArea(aid) => {
                    if !self.visible_area_ids.remove(&aid) {
                        self.visible_area_ids.insert(aid);
                    }
                    self.sync_visible_areas(ctx);
                }
                SidebarAction::SoloArea(aid) => {
                    self.visible_area_ids.clear();
                    self.visible_area_ids.insert(aid);
                    self.sync_visible_areas(ctx);
                }
                SidebarAction::ShowAllLabels => {
                    self.visible_label_ids = self.all_marker_label_ids.clone();
                    self.sidebar_stats.dirty = true;
                    self.sidebar_stats.route_dirty = true;
                    if let Ok(mut st) = self.shared.lock() {
                        st.visible_label_ids = self.visible_label_ids.clone();
                    }
                    self.save_current_settings(ctx);
                }
                SidebarAction::HideAllLabels => {
                    self.visible_label_ids.clear();
                    self.sidebar_stats.dirty = true;
                    self.sidebar_stats.route_dirty = true;
                    if let Ok(mut st) = self.shared.lock() {
                        st.visible_label_ids.clear();
                    }
                    self.save_current_settings(ctx);
                }
                SidebarAction::ToggleLabel(lid) => {
                    if !self.visible_label_ids.remove(&lid) {
                        self.visible_label_ids.insert(lid);
                    }
                    self.sidebar_stats.dirty = true;
                    self.sidebar_stats.route_dirty = true;
                    if let Ok(mut st) = self.shared.lock() {
                        st.visible_label_ids = self.visible_label_ids.clone();
                    }
                    self.save_current_settings(ctx);
                }
                SidebarAction::ToggleGroupLabels(gkey) => {
                    if let Some(group) = self.filter_groups.iter().find(|g| g.group_key == gkey) {
                        let all_on = group
                            .items
                            .iter()
                            .all(|it| self.visible_label_ids.contains(&it.label_id));
                        if all_on {
                            for it in &group.items {
                                self.visible_label_ids.remove(&it.label_id);
                            }
                        } else {
                            for it in &group.items {
                                self.visible_label_ids.insert(it.label_id);
                            }
                        }
                        self.sidebar_stats.dirty = true;
                        self.sidebar_stats.route_dirty = true;
                        if let Ok(mut st) = self.shared.lock() {
                            st.visible_label_ids = self.visible_label_ids.clone();
                        }
                        self.save_current_settings(ctx);
                    }
                }
                SidebarAction::TogglePinnedMarkers => {
                    self.toggle_show_pinned_markers(ctx);
                }
                SidebarAction::SyncHoyomap => {
                    self.start_hoyomap_sync(ctx);
                }
                SidebarAction::SaveHoyomapCookieAndSync => {
                    self.save_hoyomap_cookie_and_sync(ctx);
                }
                SidebarAction::ClearHoyomapCookie => {
                    self.clear_hoyomap_cookie();
                }
                SidebarAction::SearchChanged => {
                    self.settings.filter_search = self.filter_search.clone();
                    save_user_settings(&self.settings);
                }
                SidebarAction::SetRouteNodeCount(count) => {
                    self.route_node_count =
                        count.clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT);
                    self.save_current_settings(ctx);
                }
                SidebarAction::ToggleRouteUseTeleports => {
                    self.route_use_teleports = !self.route_use_teleports;
                    self.save_current_settings(ctx);
                }
                SidebarAction::ToggleRouteUseStatues => {
                    self.route_use_statues = !self.route_use_statues;
                    self.save_current_settings(ctx);
                }
                SidebarAction::SetRouteTeleportCost(cost) => {
                    if cost.is_finite() {
                        self.route_teleport_cost = cost.clamp(0.0, MAX_TELEPORT_COST);
                        self.save_current_settings(ctx);
                    }
                }
                SidebarAction::ToggleRouteLabel(lid) => {
                    if !self.route_label_ids.remove(&lid) {
                        self.route_label_ids.insert(lid);
                    }
                    self.save_current_settings(ctx);
                }
                SidebarAction::ToggleRouteGroupLabels(gkey) => {
                    if let Some(group) = self.filter_groups.iter().find(|g| g.group_key == gkey) {
                        let group_items: Vec<i64> = group
                            .items
                            .iter()
                            .filter(|it| {
                                !self.route_only_visible_on_map
                                    || self.visible_label_ids.contains(&it.label_id)
                                    || self.route_label_ids.contains(&it.label_id)
                            })
                            .map(|it| it.label_id)
                            .collect();
                        let all_on = !group_items.is_empty()
                            && group_items
                                .iter()
                                .all(|lid| self.route_label_ids.contains(lid));
                        if all_on {
                            for lid in group_items {
                                self.route_label_ids.remove(&lid);
                            }
                        } else {
                            for lid in group_items {
                                self.route_label_ids.insert(lid);
                            }
                        }
                        self.save_current_settings(ctx);
                    }
                }
                SidebarAction::SyncRouteLabelsFromVisible => {
                    self.route_label_ids = self.visible_label_ids.clone();
                    self.save_current_settings(ctx);
                }
                SidebarAction::ClearRouteLabels => {
                    self.route_label_ids.clear();
                    self.save_current_settings(ctx);
                }
                SidebarAction::BuildRoute => {
                    self.build_navigation_route(ctx);
                }
                SidebarAction::ClearRoute => {
                    self.clear_navigation_route(ctx);
                }
                SidebarAction::FocusNextRouteNode => {
                    self.focus_next_route_node();
                }
                SidebarAction::PinNextRouteNode => {
                    self.pin_next_route_node(ctx);
                }
            }
        }
        (sidebar_out.pointer_over_sidebar, sidebar_out.panel_rect)
    }

    fn draw_map_canvas(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::BG_VOID))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let resp = ui.allocate_rect(rect, Sense::click_and_drag());

                let pointer_on_foreground = is_pointer_on_foreground(ctx);
                let block_canvas_pointer = self.overlay_pointer_hit || pointer_on_foreground;

                // Update min_zoom_ui & initial fit_to_window
                if rect.width() > 10.0 && rect.height() > 10.0 && self.meta.total_size[0] > 0.0 {
                    let fit = (rect.width() as f64 / self.meta.total_size[0])
                        .log2()
                        .min((rect.height() as f64 / self.meta.total_size[1]).log2());
                    self.min_zoom_ui = fit;
                    if !self.initial_fit_done && self.meta_loaded {
                        self.initial_fit_done = true;
                        if self.settings.zoom.is_none() || self.settings.center.is_none() {
                            self.zoom = fit;
                            self.center = [
                                self.meta.total_size[0] * 0.5 - self.meta.origin[0],
                                self.meta.total_size[1] * 0.5 - self.meta.origin[1],
                            ];
                        }
                    }
                    if self.zoom < self.min_zoom_ui {
                        self.zoom = self.min_zoom_ui;
                    }
                }

                // Drag pan (suppressed when pointer is over HUD overlays)
                if !block_canvas_pointer && resp.dragged_by(egui::PointerButton::Primary) {
                    let delta = resp.drag_delta();
                    if delta != Vec2::ZERO {
                        if self.follow_player {
                            self.follow_player = false;
                        }
                        let s = 2.0f64.powf(self.zoom);
                        self.center[0] -= delta.x as f64 / s;
                        self.center[1] -= delta.y as f64 / s;
                        if let Ok(mut st) = self.shared.lock() {
                            st.center = self.center;
                        }
                    }
                }

                // Wheel / pinch zoom anchored at cursor (suppressed over HUD overlays)
                if !block_canvas_pointer && resp.hovered() {
                    let (scroll_y, zoom_delta, pointer_pos) = ctx.input(|i| {
                        (
                            i.smooth_scroll_delta.y,
                            i.zoom_delta(),
                            i.pointer.hover_pos(),
                        )
                    });
                    let line_speed = ctx.options(|opt| opt.input_options.line_scroll_speed);
                    let step = compute_wheel_zoom_step(
                        scroll_y,
                        zoom_delta,
                        line_speed,
                        WHEEL_ZOOM_STEP_PER_NOTCH,
                    );
                    if step.abs() > 1e-6 {
                        let anchor = pointer_pos.unwrap_or_else(|| rect.center());
                        self.zoom_at(rect, anchor, step);
                    }
                }

                // Keyboard shortcuts when text box is not focused
                if !ctx.egui_wants_keyboard_input() {
                    let mut save_needed = false;
                    ctx.input(|i| {
                        if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
                            self.zoom_at(rect, rect.center(), 0.5);
                        }
                        if i.key_pressed(Key::Minus) {
                            self.zoom_at(rect, rect.center(), -0.5);
                        }
                        if i.key_pressed(Key::Home) {
                            self.zoom = self.min_zoom_ui;
                            self.center = [
                                self.meta.total_size[0] * 0.5 - self.meta.origin[0],
                                self.meta.total_size[1] * 0.5 - self.meta.origin[1],
                            ];
                        }
                        if i.key_pressed(Key::H) {
                            self.show_markers = !self.show_markers;
                            save_needed = true;
                        }
                        if i.key_pressed(Key::U) {
                            self.show_underground = !self.show_underground;
                            save_needed = true;
                        }
                        if self.show_underground {
                            let max_d = self.underground_data.max_depth.clamp(1, 6);
                            let mut picked_depth: Option<u8> = None;
                            if i.key_pressed(Key::Num0) {
                                picked_depth = Some(0);
                            } else if i.key_pressed(Key::Num1) && max_d >= 1 {
                                picked_depth = Some(1);
                            } else if i.key_pressed(Key::Num2) && max_d >= 2 {
                                picked_depth = Some(2);
                            } else if i.key_pressed(Key::Num3) && max_d >= 3 {
                                picked_depth = Some(3);
                            } else if i.key_pressed(Key::Num4) && max_d >= 4 {
                                picked_depth = Some(4);
                            } else if i.key_pressed(Key::Num5) && max_d >= 5 {
                                picked_depth = Some(5);
                            } else if i.key_pressed(Key::Num6) && max_d >= 6 {
                                picked_depth = Some(6);
                            }
                            if let Some(d) = picked_depth {
                                self.underground_depth = d;
                                save_needed = true;
                            }
                        }
                        if i.key_pressed(Key::K) {
                            self.show_anchors = !self.show_anchors;
                            save_needed = true;
                        }
                    });

                    let toggle_pinned = ctx.input(|i| i.key_pressed(Key::P));
                    let esc_pressed = ctx.input(|i| i.key_pressed(Key::Escape));
                    let toggle_live = ctx.input(|i| i.key_pressed(Key::L));
                    let toggle_follow = ctx.input(|i| i.key_pressed(Key::F));
                    let enter_bubble = ctx.input(|i| i.key_pressed(Key::B));
                    let refresh_pressed = ctx.input(|i| i.key_pressed(Key::R));
                    let paste_pressed =
                        ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V));

                    if esc_pressed {
                        if self.lightbox_open {
                            self.lightbox_open = false;
                        } else if self.settings_modal_open {
                            self.settings_modal_open = false;
                        } else if self.hoyomap_modal_open {
                            self.hoyomap_modal_open = false;
                        } else if self.more_menu_open {
                            self.more_menu_open = false;
                        } else if self.altitude_menu_open {
                            self.altitude_menu_open = false;
                        } else if self.region_dropdown_open {
                            self.region_dropdown_open = false;
                        } else if self.selected_marker_id.is_some() {
                            self.clear_selected_marker();
                        } else {
                            self.enter_bubble_mode(ctx);
                        }
                    }
                    if save_needed {
                        self.sidebar_stats.route_dirty = true;
                        if let Ok(mut st) = self.shared.lock() {
                            st.show_markers = self.show_markers;
                            st.show_underground = self.show_underground;
                            st.underground_depth = self.underground_depth;
                            if !self.show_underground {
                                st.underground_textures.clear();
                            }
                        }
                        self.save_current_settings(ctx);
                    }
                    if toggle_pinned {
                        self.toggle_show_pinned_markers(ctx);
                    }
                    if toggle_live {
                        self.toggle_live_tracking(ctx);
                    }
                    if toggle_follow {
                        self.follow_player = !self.follow_player;
                        if self.follow_player {
                            self.focus_player();
                        }
                        self.save_current_settings(ctx);
                    }
                    if enter_bubble {
                        self.enter_bubble_mode(ctx);
                    }
                    if refresh_pressed {
                        let tx = self.startup_tx.clone();
                        let b = self.base_dir.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(StartupEvent::Spots(load_spot_kinds(&b)));
                            let _ = tx.send(StartupEvent::Anchors(fetch_anchors(true)));
                            ctx_c.request_repaint();
                        });
                    }
                    if paste_pressed {
                        self.try_locate_from_clipboard(ctx);
                    }
                } else {
                    // Even if search input has focus, allow Ctrl+V image paste if clipboard holds an image
                    if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V)) {
                        self.try_locate_from_clipboard(ctx);
                    }
                }

                // Render tiles
                let painter = ui.painter_at(rect);
                let s = 2.0f64.powf(self.zoom);
                let ppp = ctx.pixels_per_point() as f64;
                let tz = (14.0 + (s * ppp).max(1e-4).log2() + 0.5)
                    .floor()
                    .clamp(APPSAMPLE_MIN_Z as f64, APPSAMPLE_MAX_Z as f64)
                    as i32;
                let scale_pow = 2.0f64.powi(APPSAMPLE_MAX_Z - tz);
                let tile_w = TILE_SIZE as f64 * scale_pow * APPSAMPLE_Z15_SCALE_X;
                let tile_h = TILE_SIZE as f64 * scale_pow * APPSAMPLE_Z15_SCALE_Y;
                let draw_w = (tile_w * s) as f32;
                let draw_h = (tile_h * s) as f32;
                let [ox, oy] = self.meta.origin;
                let hw = rect.width() as f64 / (2.0 * s);
                let hh = rect.height() as f64 / (2.0 * s);
                let left = self.center[0] - hw;
                let top = self.center[1] - hh;
                let right = self.center[0] + hw;
                let bottom = self.center[1] + hh;

                let vis_left = left.max(-ox);
                let vis_right = right.min(self.meta.total_size[0] - ox);
                let vis_top = top.max(-oy);
                let vis_bottom = bottom.min(self.meta.total_size[1] - oy);

                let mut drawn = 0usize;
                let mut missing = 0usize;
                let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                let tile_base = self.meta.tile_base();
                let tile_tint = if self.show_underground {
                    Color32::from_gray(125)
                } else {
                    Color32::WHITE
                };

                if vis_left < vis_right && vis_top < vis_bottom {
                    let tx_min = ((vis_left - APPSAMPLE_ORIGIN_MX) / tile_w).floor() as i32;
                    let tx_max = ((vis_right - APPSAMPLE_ORIGIN_MX) / tile_w).floor() as i32;
                    let ty_min = ((APPSAMPLE_ORIGIN_MY - vis_bottom) / tile_h).floor() as i32;
                    let ty_max = ((APPSAMPLE_ORIGIN_MY - vis_top) / tile_h).floor() as i32;

                    let count =
                        ((tx_max - tx_min + 1).max(0) * (ty_max - ty_min + 1).max(0)) as usize;
                    if count <= 600 {
                        let mut missing_tile_reqs: Vec<(i32, i32, i32)> = Vec::new();
                        if let Ok(mut st) = self.shared.lock() {
                            for tx in tx_min..=tx_max {
                                for ty in ty_min..=ty_max {
                                    let tile_mx = APPSAMPLE_ORIGIN_MX + tx as f64 * tile_w;
                                    let tile_my_top =
                                        APPSAMPLE_ORIGIN_MY - (ty + 1) as f64 * tile_h;
                                    let sx = rect.left() + ((tile_mx - left) * s) as f32;
                                    let sy = rect.top() + ((tile_my_top - top) * s) as f32;
                                    let tile_rect = Rect::from_min_size(
                                        Pos2::new(sx, sy),
                                        Vec2::new(draw_w + 0.75, draw_h + 0.75),
                                    );

                                    if let Some(tex) = st.tile_textures.get(&(tx, ty, tz)) {
                                        painter.image(tex.id(), tile_rect, full_uv, tile_tint);
                                        drawn += 1;
                                    } else {
                                        let fb = st
                                            .load_tile_fallback(tx, ty, tz)
                                            .map(|(tex, uv)| (tex.id(), uv));
                                        if let Some((tex_id, uv)) = fb {
                                            painter.image(tex_id, tile_rect, uv, tile_tint);
                                            drawn += 1;
                                        } else {
                                            painter.rect_filled(
                                                tile_rect,
                                                CornerRadius::ZERO,
                                                theme::BG_PANEL,
                                            );
                                            missing += 1;
                                        }
                                        missing_tile_reqs.push((tx, ty, tz));
                                    }
                                }
                            }
                        }
                        for (tx, ty, tz) in missing_tile_reqs {
                            self.assets.request_tile(tx, ty, tz, &tile_base);
                        }
                    }
                }

                // Render underground floor overlays
                if self.show_underground && !self.underground_data.floors.is_empty() {
                    let mut missing_ov_reqs: Vec<(i64, String)> = Vec::new();
                    if let Ok(mut st) = self.shared.lock() {
                        for fl in &self.underground_data.floors {
                            if self.underground_depth != 0 && fl.depth != self.underground_depth {
                                continue;
                            }
                            if fl.r_x < left || fl.l_x > right || fl.r_y < top || fl.l_y > bottom {
                                continue;
                            }
                            if let Some(tex) = st.underground_textures.get(&fl.floor_id) {
                                let sx0 = rect.left() + ((fl.l_x - left) * s) as f32;
                                let sy0 = rect.top() + ((fl.l_y - top) * s) as f32;
                                let sx1 = rect.left() + ((fl.r_x - left) * s) as f32;
                                let sy1 = rect.top() + ((fl.r_y - top) * s) as f32;
                                let ov_rect =
                                    Rect::from_min_max(Pos2::new(sx0, sy0), Pos2::new(sx1, sy1));
                                painter.image(tex.id(), ov_rect, full_uv, Color32::WHITE);
                            } else {
                                missing_ov_reqs.push((fl.floor_id, fl.overlay_url.clone()));
                            }
                        }
                    }
                    for (fid, url) in missing_ov_reqs {
                        self.assets.request_underground_overlay(fid, &url);
                    }
                }

                // Render anchors
                if self.show_anchors {
                    for a in &self.anchors_parent {
                        paint_genshin_anchor(&painter, rect, a, left, top, s, true);
                    }
                    for a in &self.anchors_child {
                        paint_genshin_anchor(&painter, rect, a, left, top, s, false);
                    }
                }

                // Render markers
                let mut hover_idx: Option<usize> = None;
                let mut hover_geometry: Option<(Pos2, f32)> = None;
                let mut click_hit_idx: Option<usize> = None;
                let canvas_clicked = !block_canvas_pointer && resp.clicked();
                let hover_pos = if block_canvas_pointer {
                    None
                } else {
                    ctx.input(|i| i.pointer.hover_pos())
                };
                let click_pos = if canvas_clicked {
                    resp.interact_pointer_pos().or(hover_pos)
                } else {
                    None
                };
                if self.show_markers {
                    let mut indices = Vec::new();
                    if let Some(index) = &self.marker_index {
                        index.query(left, top, right, bottom, &mut indices);
                    }
                    let mut filtered_indices = Vec::new();
                    for idx in indices {
                        let m = &self.markers[idx];
                        if !marker_matches_underground_filter(
                            m,
                            self.show_underground,
                            self.underground_depth,
                            &self.underground_data.floor_depth_by_id,
                        ) {
                            continue;
                        }
                        if !self.visible_label_ids.contains(&m.label_id) {
                            continue;
                        }
                        if !self.visible_area_ids.contains(&m.area_id) {
                            continue;
                        }
                        if !self.show_pinned_markers && self.pinned_marker_ids.contains(&m.id) {
                            continue;
                        }
                        filtered_indices.push(idx);
                    }

                    self.visible_marker_count = filtered_indices.len();
                    let mut icon_size = if self.zoom <= -4.0 {
                        32.0
                    } else if self.zoom <= -2.0 {
                        48.0
                    } else if self.zoom <= 0.0 {
                        64.0
                    } else {
                        96.0
                    };
                    icon_size = (icon_size * MARKER_SCALE).round().max(1.0);
                    let n = filtered_indices.len();
                    if n > 3000 {
                        icon_size = icon_size.min((24.0 * MARKER_SCALE).round());
                    } else if n > 1500 {
                        icon_size = icon_size.min((32.0 * MARKER_SCALE).round());
                    } else if n > 600 {
                        icon_size = icon_size.min((40.0 * MARKER_SCALE).round());
                    }
                    let icon_sz_i = icon_size as i32;
                    let should_render_markers = filtered_indices.len() <= 8000;
                    let mut best_d2 = f32::INFINITY;
                    let mut best_click_d2 = f32::INFINITY;

                    for idx in filtered_indices {
                        let (mid, lid, mx, my, ug) = {
                            let m = &self.markers[idx];
                            (m.id, m.label_id, m.x, m.y, m.underground)
                        };
                        let sx = rect.left() + ((mx - left) * s) as f32;
                        let sy = rect.top() + ((my - top) * s) as f32;
                        let in_render_bounds = sx >= rect.left() - 60.0
                            && sx <= rect.right() + 60.0
                            && sy >= rect.top() - 80.0
                            && sy <= rect.bottom() + 40.0;
                        let tex = if should_render_markers && in_render_bounds {
                            self.ensure_marker_texture(ctx, lid, ug)
                        } else {
                            None
                        };
                        let marker_size = tex
                            .as_ref()
                            .map(|t| {
                                let raw_sz = t.resolution_vec2();
                                let scale = if raw_sz.y > 0.0 {
                                    icon_sz_i as f32 / raw_sz.y
                                } else {
                                    1.0
                                };
                                raw_sz * scale
                            })
                            .unwrap_or_else(|| {
                                let pin = if ug {
                                    self.underground_rgba.as_ref().unwrap_or(&self.pin_rgba)
                                } else {
                                    &self.pin_rgba
                                };
                                let size = icon_sz_i.max(12) as f32;
                                Vec2::new(
                                    (size * pin.width() as f32 / pin.height().max(1) as f32)
                                        .round()
                                        .max(1.0),
                                    size,
                                )
                            });
                        let marker_pos = Pos2::new(sx, sy);
                        let (icon_center, icon_radius) =
                            marker_icon_center_and_radius(marker_pos, marker_size, ug);
                        if let Some(hp) = hover_pos {
                            let d2 = (icon_center.x - hp.x).powi(2)
                                + (icon_center.y - hp.y).powi(2);
                            if d2 <= icon_radius * icon_radius && d2 < best_d2 {
                                best_d2 = d2;
                                hover_idx = Some(idx);
                                hover_geometry = Some((icon_center, icon_radius));
                            }
                        }
                        if let Some(cp) = click_pos {
                            let click_r = icon_radius.max(10.0);
                            let d2 = (icon_center.x - cp.x).powi(2)
                                + (icon_center.y - cp.y).powi(2);
                            if d2 <= click_r * click_r && d2 < best_click_d2 {
                                best_click_d2 = d2;
                                click_hit_idx = Some(idx);
                            }
                        }
                        let is_pinned = self.pinned_marker_ids.contains(&mid);
                        let marker_tint = if is_pinned {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 95)
                        } else {
                            Color32::WHITE
                        };
                        if let Some(tex) = tex {
                            let tip_y = if ug { 1.0 } else { MARKER_PIN_TIP_Y };
                            let m_rect = Rect::from_min_size(
                                Pos2::new(sx - marker_size.x * 0.5, sy - marker_size.y * tip_y),
                                marker_size,
                            );
                            painter.image(tex.id(), m_rect, full_uv, marker_tint);
                        }
                        if self.selected_marker_id == Some(mid) && in_render_bounds {
                            painter.circle_stroke(
                                icon_center,
                                icon_radius + 1.5,
                                Stroke::new(4.0, Color32::from_rgba_unmultiplied(16, 18, 26, 225)),
                            );
                            painter.circle_stroke(
                                icon_center,
                                icon_radius + 1.5,
                                Stroke::new(2.4, theme::GOLD_BRIGHT),
                            );
                        }
                    }
                } else {
                    self.visible_marker_count = 0;
                }
                self.hovered_marker_idx = hover_idx;
                if hover_idx.is_some() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                if canvas_clicked {
                    if let Some(hit_idx) = click_hit_idx {
                        self.select_marker(hit_idx, ctx);
                    } else {
                        self.clear_selected_marker();
                    }
                }

                // Render active navigation route + player beacon + yellow footprint ring
                let (player_draw, cached_tiles) = self
                    .shared
                    .lock()
                    .map(|st| {
                        (
                            st.player_pos.map(|p| (p, st.player_footprint_r)),
                            st.tile_textures.len(),
                        )
                    })
                    .unwrap_or((None, 0));
                let player_pos = player_draw.map(|(p, _)| p);
                if let Some(route) = &self.active_route {
                    let style = RoutePaintStyle {
                        clip_circle: None,
                        show_node_badges: true,
                        show_offscreen_rim_pointer: false,
                        line_width: 2.8,
                        active_line_width: 3.2,
                    };
                    paint_route_overlay(
                        &painter,
                        route,
                        &self.pinned_marker_ids,
                        player_pos,
                        |wx, wy| {
                            Pos2::new(
                                rect.left() + ((wx - left) * s) as f32,
                                rect.top() + ((wy - top) * s) as f32,
                            )
                        },
                        &style,
                    );
                }
                if let Some(([px, py], footprint_r)) = player_draw {
                    let sx = rect.left() + ((px - left) * s) as f32;
                    let sy = rect.top() + ((py - top) * s) as f32;
                    let pos_ui = Pos2::new(sx, sy);
                    let r_fp = (footprint_r * s) as f32;
                    if r_fp >= 8.0 {
                        painter.circle(
                            pos_ui,
                            r_fp,
                            Color32::from_rgba_unmultiplied(56, 189, 248, 28),
                            Stroke::new(2.0, Color32::from_rgba_unmultiplied(250, 204, 21, 210)),
                        );
                    }
                    painter.circle_filled(
                        pos_ui,
                        14.0,
                        Color32::from_rgba_unmultiplied(34, 197, 94, 70),
                    );
                    let tick_stroke =
                        Stroke::new(1.5, Color32::from_rgba_unmultiplied(248, 250, 252, 220));
                    painter.line_segment(
                        [pos_ui + Vec2::new(-12.0, 0.0), pos_ui + Vec2::new(-7.0, 0.0)],
                        tick_stroke,
                    );
                    painter.line_segment(
                        [pos_ui + Vec2::new(7.0, 0.0), pos_ui + Vec2::new(12.0, 0.0)],
                        tick_stroke,
                    );
                    painter.line_segment(
                        [pos_ui + Vec2::new(0.0, -12.0), pos_ui + Vec2::new(0.0, -7.0)],
                        tick_stroke,
                    );
                    painter.line_segment(
                        [pos_ui + Vec2::new(0.0, 7.0), pos_ui + Vec2::new(0.0, 12.0)],
                        tick_stroke,
                    );
                    painter.circle(
                        pos_ui,
                        6.5,
                        Color32::from_rgb(34, 197, 94),
                        Stroke::new(2.4, Color32::from_rgba_unmultiplied(15, 23, 42, 240)),
                    );
                    painter.circle_stroke(
                        pos_ui,
                        5.0,
                        Stroke::new(1.3, Color32::from_rgba_unmultiplied(255, 255, 255, 235)),
                    );
                }

                // Floating HoYoLAB sidebar + HUD overlays
                let (pointer_over_sidebar, sidebar_panel_rect) = self.draw_sidebar_overlay(ui, rect);
                let waypoints_quick_on = self
                    .visible_label_ids
                    .contains(&TELEPORT_WAYPOINT_LABEL_ID)
                    && self.visible_label_ids.contains(&STATUE_OF_SEVEN_LABEL_ID);

                let overlay_out = {
                    let is_live = self.live_tracker.is_some();
                    let locator_ready =
                        self.locator.is_some() && self.locator_state == LocatorState::Ready;
                    let mut overlay_state = MapOverlayState {
                        canvas_rect: rect,
                        sidebar_open: self.sidebar_open,
                        sidebar_right_x: sidebar_panel_rect.map(|r| r.right()),
                        ui_assets: &self.ui_assets,
                        zoom: self.zoom,
                        min_zoom: self.min_zoom_ui,
                        max_zoom: self.max_zoom_ui,
                        tile_z: tz,
                        tile_min_z: APPSAMPLE_MIN_Z,
                        tile_max_z: APPSAMPLE_MAX_Z,
                        drawn_tiles: drawn,
                        missing_tiles: missing,
                        cached_tiles,
                        pending_tiles: self.assets.pending_tiles.len(),
                        scan_hz: self.scan_hz,
                        visible_markers: self.visible_marker_count,
                        total_markers: self.markers.len(),
                        show_markers: self.show_markers,
                        show_underground: self.show_underground,
                        underground_depth: self.underground_depth,
                        max_underground_depth: self.underground_data.max_depth.max(1),
                        show_anchors: self.show_anchors,
                        show_pinned_markers: self.show_pinned_markers,
                        pinned_markers_count: self.pinned_marker_ids.len(),
                        waypoints_quick_on,
                        route_drawer_open: self.sidebar_open && self.sidebar_tab == SidebarTab::Route,
                        locator_drawer_open: self.sidebar_open
                            && self.sidebar_tab == SidebarTab::Locator,
                        has_active_route: self.active_route.is_some(),
                        auto_bubble_enabled: self.auto_bubble_enabled,
                        hoyomap_has_cookie: !self.hoyolab_cookie.trim().is_empty(),
                        hoyomap_sync_busy: self.hoyomap_sync_busy,
                        hoyomap_status_text: &self.hoyomap_status_text,
                        hoyomap_error_text: self.hoyomap_error_text.as_deref(),
                        hoyomap_cookie_input: &mut self.hoyomap_cookie_input,
                        altitude_menu_open: &mut self.altitude_menu_open,
                        more_menu_open: &mut self.more_menu_open,
                        settings_modal_open: &mut self.settings_modal_open,
                        hoyomap_modal_open: &mut self.hoyomap_modal_open,
                        is_live,
                        locator_ready,
                        player_pos,
                        center: self.center,
                        show_debug_hud: &mut self.show_debug_hud,
                    };
                    draw_map_overlays(ui, &mut overlay_state)
                };
                self.overlay_pointer_hit =
                    pointer_over_sidebar || overlay_out.pointer_over_overlay;

                if self.overlay_pointer_hit || block_canvas_pointer {
                    self.hovered_marker_idx = None;
                } else if let Some(idx) = self.hovered_marker_idx {
                    let m = &self.markers[idx];
                    if self.selected_marker_id != Some(m.id) && !self.lightbox_open {
                        let sx = rect.left() + ((m.x - left) * s) as f32;
                        let sy = rect.top() + ((m.y - top) * s) as f32;
                        if let Some((center, radius)) = hover_geometry {
                            painter.circle_stroke(
                                center,
                                radius,
                                Stroke::new(3.6, Color32::from_rgba_unmultiplied(16, 18, 26, 220)),
                            );
                            painter.circle_stroke(center, radius, Stroke::new(2.2, theme::GOLD_BRIGHT));
                        }
                        let name = self
                            .label_map
                            .get(&m.label_id)
                            .map(|i| i.name.as_str())
                            .unwrap_or("Không rõ");
                        let region_name = area_name(m.area_id);
                        let floor_fallback = m.floor_id_num.map(|n| n.to_string());
                        let floor_display = m
                            .floor_id_num
                            .and_then(|fid| self.underground_data.floor_name_by_id.get(&fid))
                            .map(String::as_str)
                            .or(floor_fallback.as_deref());
                        draw_genshin_tooltip(
                            &painter,
                            rect,
                            Pos2::new(sx, sy),
                            &MarkerTooltipInfo {
                                name,
                                region_name: &region_name,
                                marker_id: m.id,
                                label_id: m.label_id,
                                x: m.x,
                                y: m.y,
                                underground: m.underground,
                                floor_id: floor_display,
                                icon: self.sidebar_icon_textures.get(&m.label_id),
                            },
                        );
                    }
                }

                // Selected marker detail popup & image lightbox
                if let Some(sel_idx) = self.selected_marker_idx {
                    if let Some(m) = self.markers.get(sel_idx).cloned() {
                        let sx = rect.left() + ((m.x - left) * s) as f32;
                        let sy = rect.top() + ((m.y - top) * s) as f32;
                        let name = self
                            .label_map
                            .get(&m.label_id)
                            .map(|i| i.name.clone())
                            .unwrap_or_else(|| "Không rõ".to_string());
                        let region_name = area_name(m.area_id);
                        let info_opt = self.point_info_cache.get(&m.id);
                        let img_url_opt = info_opt
                            .map(|i| i.img_url.clone())
                            .filter(|u| !u.is_empty());
                        let img_tex_opt = img_url_opt
                            .as_deref()
                            .and_then(|u| self.point_image_textures.peek(u).cloned());
                        let img_loading = img_url_opt
                            .as_deref()
                            .is_some_and(|u| self.point_image_loading.contains(u));
                        let img_error = img_url_opt
                            .as_deref()
                            .and_then(|u| self.point_image_errors.get(u).map(String::as_str));

                        let floor_fallback = m.floor_id_num.map(|n| n.to_string());
                        let floor_display = m
                            .floor_id_num
                            .and_then(|fid| self.underground_data.floor_name_by_id.get(&fid))
                            .map(String::as_str)
                            .or(floor_fallback.as_deref());
                        let popup_out = draw_marker_detail_popup(
                            ui,
                            &MarkerDetailState {
                                canvas_rect: rect,
                                anchor_pos: Pos2::new(sx, sy),
                                marker_id: m.id,
                                label_id: m.label_id,
                                name: &name,
                                region_name: &region_name,
                                x: m.x,
                                y: m.y,
                                underground: m.underground,
                                floor_id: floor_display,
                                elevation: m.elevation,
                                icon: self.sidebar_icon_textures.get(&m.label_id),
                                is_pinned: self.pinned_marker_ids.contains(&m.id),
                                info_loading: self.point_info_loading.contains(&m.id),
                                info_error: self.point_info_errors.get(&m.id).map(String::as_str),
                                info: info_opt,
                                image_loading: img_loading,
                                image_error: img_error,
                                image_texture: img_tex_opt.as_ref(),
                            },
                        );
                        self.overlay_pointer_hit |= popup_out.pointer_over_popup;

                        for p_act in popup_out.actions {
                            match p_act {
                                MarkerPopupAction::Close => self.clear_selected_marker(),
                                MarkerPopupAction::TogglePin => self.toggle_pin_marker(m.id, ctx),
                                MarkerPopupAction::RetryInfo => {
                                    self.request_point_info(m.id, ctx, true)
                                }
                                MarkerPopupAction::RetryImage => {
                                    if let Some(ref url) = img_url_opt {
                                        self.request_point_image(url, ctx, true);
                                    }
                                }
                                MarkerPopupAction::OpenImageLightbox => {
                                    self.lightbox_open = true;
                                }
                                MarkerPopupAction::OpenApiLink => {
                                    ctx.open_url(egui::OpenUrl::new_tab(point_info_url(m.id)));
                                }
                            }
                        }

                        if self.lightbox_open {
                            if let (Some(ref url), Some(ref tex)) = (img_url_opt, img_tex_opt) {
                                let (lb_act, lb_over) =
                                    draw_point_image_lightbox(ui, rect, &name, tex);
                                self.overlay_pointer_hit |= lb_over;
                                match lb_act {
                                    Some(LightboxAction::Close) => self.lightbox_open = false,
                                    Some(LightboxAction::OpenImageInBrowser) => {
                                        ctx.open_url(egui::OpenUrl::new_tab(url.clone()));
                                    }
                                    None => {}
                                }
                            } else {
                                self.lightbox_open = false;
                            }
                        }
                    } else {
                        self.clear_selected_marker();
                    }
                }

                let has_overlay_actions = !overlay_out.actions.is_empty();
                for action in overlay_out.actions {
                    match action {
                        OverlayAction::OpenSidebar => {
                            self.sidebar_open = true;
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::ZoomIn => {
                            self.zoom_at(rect, rect.center(), 0.5);
                        }
                        OverlayAction::ZoomOut => {
                            self.zoom_at(rect, rect.center(), -0.5);
                        }
                        OverlayAction::SetZoom(z) => {
                            let step = z - self.zoom;
                            self.zoom_at(rect, rect.center(), step);
                        }
                        OverlayAction::FitMap => {
                            self.zoom = self.min_zoom_ui;
                            self.center = [
                                self.meta.total_size[0] * 0.5 - self.meta.origin[0],
                                self.meta.total_size[1] * 0.5 - self.meta.origin[1],
                            ];
                            if let Ok(mut st) = self.shared.lock() {
                                st.center = self.center;
                            }
                        }
                        OverlayAction::ToggleMarkers => {
                            self.show_markers = !self.show_markers;
                            self.sidebar_stats.route_dirty = true;
                            if let Ok(mut st) = self.shared.lock() {
                                st.show_markers = self.show_markers;
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::ToggleUnderground => {
                            self.show_underground = !self.show_underground;
                            self.sidebar_stats.route_dirty = true;
                            if let Ok(mut st) = self.shared.lock() {
                                st.show_underground = self.show_underground;
                                if !self.show_underground {
                                    st.underground_textures.clear();
                                }
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::SetUndergroundDepth(depth) => {
                            self.underground_depth = depth;
                            self.sidebar_stats.route_dirty = true;
                            if let Ok(mut st) = self.shared.lock() {
                                st.underground_depth = depth;
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::SetSurfaceMode => {
                            self.show_underground = false;
                            self.sidebar_stats.route_dirty = true;
                            if let Ok(mut st) = self.shared.lock() {
                                st.show_underground = false;
                                st.underground_textures.clear();
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::SetUndergroundMode(depth) => {
                            self.show_underground = true;
                            self.underground_depth = depth;
                            self.sidebar_stats.route_dirty = true;
                            if let Ok(mut st) = self.shared.lock() {
                                st.show_underground = true;
                                st.underground_depth = depth;
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::ToggleWaypointsQuick => {
                            let both_on = self
                                .visible_label_ids
                                .contains(&TELEPORT_WAYPOINT_LABEL_ID)
                                && self.visible_label_ids.contains(&STATUE_OF_SEVEN_LABEL_ID);
                            if both_on {
                                self.visible_label_ids.remove(&TELEPORT_WAYPOINT_LABEL_ID);
                                self.visible_label_ids.remove(&STATUE_OF_SEVEN_LABEL_ID);
                            } else {
                                self.visible_label_ids.insert(TELEPORT_WAYPOINT_LABEL_ID);
                                self.visible_label_ids.insert(STATUE_OF_SEVEN_LABEL_ID);
                                self.show_markers = true;
                            }
                            self.sidebar_stats.dirty = true;
                            self.sidebar_stats.route_dirty = true;
                            if let Ok(mut st) = self.shared.lock() {
                                st.visible_label_ids = self.visible_label_ids.clone();
                                st.show_markers = self.show_markers;
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::ToggleRouteDrawer => {
                            if self.sidebar_open && self.sidebar_tab == SidebarTab::Route {
                                self.sidebar_tab = SidebarTab::Markers;
                            } else {
                                self.sidebar_open = true;
                                self.sidebar_tab = SidebarTab::Route;
                                self.region_dropdown_open = false;
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::ToggleLocatorDrawer => {
                            if self.sidebar_open && self.sidebar_tab == SidebarTab::Locator {
                                self.sidebar_tab = SidebarTab::Markers;
                            } else {
                                self.sidebar_open = true;
                                self.sidebar_tab = SidebarTab::Locator;
                                self.region_dropdown_open = false;
                            }
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::ToggleAutoBubble => {
                            self.auto_bubble_enabled = !self.auto_bubble_enabled;
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::SyncHoyomap => {
                            self.start_hoyomap_sync(ctx);
                        }
                        OverlayAction::SaveHoyomapCookieAndSync => {
                            self.save_hoyomap_cookie_and_sync(ctx);
                        }
                        OverlayAction::ClearHoyomapCookie => {
                            self.clear_hoyomap_cookie();
                        }
                        OverlayAction::ToggleAnchors => {
                            self.show_anchors = !self.show_anchors;
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::TogglePinnedMarkers => {
                            self.toggle_show_pinned_markers(ctx);
                        }
                        OverlayAction::FocusPlayer => {
                            self.focus_player();
                        }
                        OverlayAction::ToggleLive => {
                            self.toggle_live_tracking(ctx);
                        }
                        OverlayAction::EnterBubble => {
                            self.enter_bubble_mode(ctx);
                        }
                        OverlayAction::ToggleDebugHud => {
                            self.show_debug_hud = !self.show_debug_hud;
                            self.save_current_settings(ctx);
                        }
                        OverlayAction::OpenLogFolder => {
                            if let Err(err) = crate::logger::open_log_folder() {
                                crate::log_error!("app", "{err}");
                                self.locator_status_text = err;
                            }
                        }
                    }
                }
                if has_overlay_actions {
                    ctx.request_repaint();
                }
            });
    }

    fn zoom_at(&mut self, rect: Rect, cursor: Pos2, step: f64) {
        let new_zoom = (self.zoom + step).clamp(self.min_zoom_ui, self.max_zoom_ui);
        if (new_zoom - self.zoom).abs() < 1e-9 {
            return;
        }
        let s_old = 2.0f64.powf(self.zoom);
        let left = self.center[0] - rect.width() as f64 / (2.0 * s_old);
        let top = self.center[1] - rect.height() as f64 / (2.0 * s_old);
        let mx = (cursor.x - rect.left()) as f64;
        let my = (cursor.y - rect.top()) as f64;
        let map_x = left + mx / s_old;
        let map_y = top + my / s_old;
        let s_new = 2.0f64.powf(new_zoom);
        self.center = [
            map_x + (rect.width() as f64 * 0.5 - mx) / s_new,
            map_y + (rect.height() as f64 * 0.5 - my) / s_new,
        ];
        self.zoom = new_zoom;
        if let Ok(mut st) = self.shared.lock() {
            st.center = self.center;
        }
    }
}

impl eframe::App for TeyvatMapApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_background_events(ctx);

        // Close requested on main viewport
        if ctx.input(|i| i.viewport().close_requested()) && !self.is_closing {
            self.shutdown(ctx);
            return;
        }

        // Auto-hide into floating circular bubble when clicking outside or minimizing
        let (cur_focused, cur_minimized) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.focused, vp.minimized)
        });
        let bubble_active = self.shared.lock().map(|g| g.bubble_active).unwrap_or(false);
        let in_grace = self
            .restore_grace_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);
        if self.auto_bubble_enabled
            && !self.suppress_auto_bubble
            && !bubble_active
            && !self.is_closing
            && !in_grace
        {
            let lost_focus = self.prev_focused == Some(true) && cur_focused == Some(false);
            let minimized = cur_minimized == Some(true);
            if lost_focus || minimized {
                self.enter_bubble_mode(ctx);
            }
        }
        if cur_focused.is_some() {
            self.prev_focused = cur_focused;
        }
        if bubble_active {
            render_bubble_viewport(ctx, &self.shared);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let bubble_active = self.shared.lock().map(|g| g.bubble_active).unwrap_or(false);
        if !bubble_active {
            self.draw_map_canvas(ui);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(mut tracker) = self.live_tracker.take() {
            tracker.stop();
        }
        save_user_settings(&self.settings);
    }
}

pub fn run_self_check(explicit_index: Option<&PathBuf>) -> Result<(), String> {
    let base = base_dir();
    println!("Base dir: {}", base.display());

    // 1. spot_kinds.json
    let (markers, labels) = load_spot_kinds(&base)?;
    println!("spot_kinds: {} markers, {} labels", markers.len(), labels.len());
    if markers.is_empty() || labels.is_empty() {
        return Err("spot_kinds.json rỗng.".to_string());
    }

    // 2. anchors_cache.json.gz
    let anchors = fetch_anchors(false);
    println!("anchors: {} parents", anchors.len());
    if anchors.is_empty() {
        return Err("Không đọc được anchors.".to_string());
    }

    // 3. TeyvatMinimapLocator
    let idx_dir = resolve_index_dir(explicit_index.map(|p| p.as_path()), Some(&base))
        .ok_or_else(|| "Không tìm thấy SIFT+FLANN index.".to_string())?;
    let mut loc = TeyvatMinimapLocator::load(&idx_dir)?;
    println!("Locator loaded ({} keypoints) from {}", loc.keypoint_count(), idx_dir.display());

    // 4. All sample screenshots in D:\Img_test
    let img_dir = PathBuf::from(r"D:\Img_test");
    let mut sample_paths: Vec<PathBuf> = std::fs::read_dir(&img_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
        })
        .collect();
    sample_paths.sort();

    for sp in &sample_paths {
        let img = read_image_unicode(sp)?;
        let fname = sp.file_name().and_then(|n| n.to_str()).unwrap_or("");
        match loc.locate_global(&img, 96, None)? {
            Some(res) => {
                println!(
                    "Sample {}: z0=({:.1}, {:.1}), scale_z1={:.3}, inliers={}, {:.1} ms [{}]",
                    fname, res.x_z0, res.y_z0, res.scale_z1, res.inliers, res.elapsed_ms, res.stage
                );
                let expected: Option<(f64, f64)> = if fname.contains("04.25.48.59") {
                    Some((9874.0, 12980.0))
                } else if fname.contains("13.09.02.72") {
                    Some((9826.0, 12998.0))
                } else if fname.contains("13.09.10.43") {
                    Some((9906.0, 12974.0))
                } else {
                    None
                };
                if let Some((ex, ey)) = expected {
                    if (res.x_z0 - ex).abs() >= 10.0 || (res.y_z0 - ey).abs() >= 10.0 {
                        return Err(format!(
                            "Sample {fname} sai tọa độ: z0=({:.1}, {:.1}), expected=({ex:.1}, {ey:.1})",
                            res.x_z0, res.y_z0
                        ));
                    }
                }
            }
            None => {
                return Err(format!("locate_global không khớp {}!", sp.display()));
            }
        }
    }

    if let Some(first_sample) = sample_paths.first() {
        let img = read_image_unicode(first_sample)?;
        let fake_roi = opencv::core::Mat::roi(&img, opencv::core::Rect::new(800, 400, 170, 170))
            .map_err(|e| format!("fake_roi error: {e}"))?;
        let fake_owned = fake_roi.try_clone().map_err(|e| format!("fake_roi clone: {e}"))?;
        if let Some(res) = loc.locate_global(&fake_owned, 96, None)? {
            return Err(format!(
                "False positive trên crop 3D scene: z0=({:.1}, {:.1}) [{}]",
                res.x_z0, res.y_z0, res.stage
            ));
        }
        println!("False-positive rejection (3D scene crop) OK");
    }

    let dornman1 = PathBuf::from(r"D:\Img_test\Genshin Impact Screenshot 2026.12.05 - 04.12.25.84.png");
    if dornman1.is_file() {
        let img_d1 = read_image_unicode(&dornman1)?;
        let res_d1 = loc
            .locate_global(&img_d1, 96, None)?
            .ok_or_else(|| "locate_global không khớp Cảng Dornman 1!".to_string())?;
        if (res_d1.x_z0 - 19586.7).abs() >= 10.0
            || (res_d1.y_z0 - 11167.0).abs() >= 10.0
            || !(0.24..=0.32).contains(&res_d1.scale_z1)
        {
            return Err(format!(
                "Dornman 1 sai lệch: z0=({:.1}, {:.1}), scale_z1={:.3}",
                res_d1.x_z0, res_d1.y_z0, res_d1.scale_z1
            ));
        }

        let mut transition_sess = Some(TrackingSession {
            last_z0: (19586.7 + 40.0, 11167.0 - 30.0),
            last_scale_z1: 0.833,
            last_crop_gray: None,
            last_crop_small: None,
            last_anchor_ts: Instant::now(),
            odometry_streak: 0,
            lost_frames: 0,
            active_floor_id: None,
            active_floor_hit: None,
        });
        let res_tr = loc
            .track_frame(&img_d1, &mut transition_sess, None, 96)?
            .ok_or_else(|| "track_frame không chuyển được sang city zoom ở Dornman!".to_string())?;
        if res_tr.stage != "local_template_city" || !(0.24..=0.34).contains(&res_tr.scale_z1) {
            return Err(format!(
                "track_frame Dornman transition sai stage={} scale={:.3}",
                res_tr.stage, res_tr.scale_z1
            ));
        }
        println!(
            "City Dornman 1 OK: z0=({:.1}, {:.1}), scale_z1={:.3}, transition=[{}]",
            res_d1.x_z0, res_d1.y_z0, res_d1.scale_z1, res_tr.stage
        );
    }

    let dornman2 = PathBuf::from(r"D:\Img_test\Genshin Impact Screenshot 2026.12.05 - 04.26.25.08.png");
    if dornman2.is_file() {
        let img_d2 = read_image_unicode(&dornman2)?;
        let res_d2 = loc
            .locate_global(&img_d2, 96, None)?
            .ok_or_else(|| "locate_global không khớp Cảng Dornman 2!".to_string())?;
        if (res_d2.x_z0 - 19665.8).abs() >= 10.0 || (res_d2.y_z0 - 11090.9).abs() >= 10.0 {
            return Err(format!(
                "Dornman 2 sai lệch: z0=({:.1}, {:.1})",
                res_d2.x_z0, res_d2.y_z0
            ));
        }
        println!(
            "City Dornman 2 OK: z0=({:.1}, {:.1}), scale_z1={:.3} [{}]",
            res_d2.x_z0, res_d2.y_z0, res_d2.scale_z1, res_d2.stage
        );
    }

    let nasha_path = PathBuf::from(r"D:\Img_test\Genshin Impact Screenshot 2026.12.05 - 04.25.48.59.png");
    if nasha_path.is_file() {
        let img_n = read_image_unicode(&nasha_path)?;
        let (res_n, score_n) = loc
            .locate_local_template(
                &img_n,
                (9874.0 + 50.0, 12980.0 - 40.0),
                &[0.24, 0.28, 0.32, 0.45, 0.833],
                120,
                0.64,
                None,
            )?
            .ok_or_else(|| "locate_local_template không khớp Thị Trấn Nasha!".to_string())?;
        if score_n < 0.70
            || (res_n.x_z0 - 9874.0).abs() >= 8.0
            || (res_n.y_z0 - 12980.0).abs() >= 8.0
            || !(0.24..=0.34).contains(&res_n.scale_z1)
        {
            return Err(format!(
                "Nasha local_template sai lệch: z0=({:.1}, {:.1}), score={score_n:.3}, scale={:.3}",
                res_n.x_z0, res_n.y_z0, res_n.scale_z1
            ));
        }
        println!(
            "City Nasha local_template OK: z0=({:.1}, {:.1}), score={score_n:.4}, {:.1} ms [{}]",
            res_n.x_z0, res_n.y_z0, res_n.elapsed_ms, res_n.stage
        );

        let ex_n = TeyvatMinimapLocator::extract_minimap(&img_n, None)?;
        let warp_m = opencv::core::Mat::from_slice_2d(&[
            [1.0f32, 0.0, -10.0],
            [0.0, 1.0, 7.0],
        ])
        .map_err(|e| format!("warp mat: {e}"))?;
        let mut shifted_crop = opencv::core::Mat::default();
        opencv::imgproc::warp_affine(
            &ex_n.crop_gray,
            &mut shifted_crop,
            &warp_m,
            ex_n.crop_gray.size().map_err(|e| format!("size: {e}"))?,
            opencv::imgproc::INTER_LINEAR,
            opencv::core::BORDER_REFLECT,
            opencv::core::Scalar::all(0.0),
            opencv::core::AlgorithmHint::ALGO_HINT_DEFAULT,
        )
        .map_err(|e| format!("warp_affine: {e}"))?;
        let (mx, my, odom_sc) = TeyvatMinimapLocator::estimate_minimap_odometry(
            &ex_n.crop_gray,
            &shifted_crop,
        )?
        .ok_or_else(|| "Odometry trên ảnh Nasha thất bại!".to_string())?;
        if (mx - 10.0).abs() >= 0.6 || (my - (-7.0)).abs() >= 0.6 {
            return Err(format!("Odometry Nasha lệch: ({mx:.2}, {my:.2})"));
        }
        println!("City Nasha odometry shift OK: ({mx:.2}, {my:.2}) px, score={odom_sc:.4}");

        if dornman1.is_file() {
            let img_d1 = read_image_unicode(&dornman1)?;
            let ex_d1 = TeyvatMinimapLocator::extract_minimap(&img_d1, None)?;
            if TeyvatMinimapLocator::estimate_minimap_odometry(&ex_n.crop_gray, &ex_d1.crop_gray)?
                .is_some()
            {
                return Err("Odometry không loại bỏ teleport Nasha -> Dornman!".to_string());
            }
            let mut tp_sess = Some(TrackingSession {
                last_z0: (9874.0, 12980.0),
                last_scale_z1: 0.28,
                last_crop_gray: Some(ex_n.crop_gray),
                last_crop_small: None,
                last_anchor_ts: Instant::now(),
                odometry_streak: 0,
                lost_frames: 0,
                active_floor_id: None,
                active_floor_hit: None,
            });
            let res_tp = loc
                .track_frame(&img_d1, &mut tp_sess, None, 96)?
                .ok_or_else(|| "track_frame không re-lock sau teleport Nasha -> Dornman!".to_string())?;
            if (res_tp.x_z0 - 19586.7).abs() >= 10.0 || (res_tp.y_z0 - 11167.0).abs() >= 10.0 {
                return Err(format!(
                    "Teleport re-lock sai tọa độ: ({:.1}, {:.1})",
                    res_tp.x_z0, res_tp.y_z0
                ));
            }
            println!(
                "Teleport recovery (Nasha -> Dornman) OK: z0=({:.1}, {:.1}) [{}]",
                res_tp.x_z0, res_tp.y_z0, res_tp.stage
            );
        }
    }

    let sample_path = PathBuf::from(r"D:\Img_test\Genshin Impact Screenshot 2026.12.05 - 02.15.52.81.png");
    if sample_path.is_file() {
        let sample = read_image_unicode(&sample_path)?;
        let res = loc
            .locate_global(&sample, 96, None)?
            .ok_or_else(|| "locate_global không khớp ảnh mẫu!".to_string())?;
        if (res.x_z0 - 19312.5).abs() >= 8.0 || (res.y_z0 - 11376.2).abs() >= 8.0 {
            return Err(format!("Tọa độ lệch: ({:.2}, {:.2})", res.x_z0, res.y_z0));
        }

        let mut times = Vec::with_capacity(5);
        for _ in 0..5 {
            let r = loc.locate_global(&sample, 96, None)?.unwrap();
            times.push(r.elapsed_ms);
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = times[times.len() / 2];
        println!(
            "Sample global: z0=({:.2}, {:.2}), warm median={:.2} ms, inliers={}",
            res.x_z0, res.y_z0, med, res.inliers
        );

        let roi = opencv::core::Mat::roi(&sample, opencv::core::Rect::new(0, 0, 300, 260))
            .map_err(|e| format!("ROI error: {e}"))?;
        let roi_owned = roi.try_clone().map_err(|e| format!("ROI clone: {e}"))?;
        let res_roi = loc
            .locate_global(&roi_owned, 96, Some((1920, 1080)))?
            .ok_or_else(|| "ROI locate_global thất bại!".to_string())?;
        let dx = (res_roi.x_z0 - res.x_z0).abs();
        let dy = (res_roi.y_z0 - res.y_z0).abs();
        if dx >= 2.0 || dy >= 2.0 {
            return Err(format!("ROI delta quá lớn: ({dx:.2}, {dy:.2})"));
        }
        println!("Sample ROI (300x260): delta=({dx:.2}, {dy:.2}) px OK");

        let res_local = loc
            .locate_local_sift(&sample, (res.x_z0 + 40.0, res.y_z0 - 30.0), 180, None)?
            .ok_or_else(|| "locate_local_sift thất bại!".to_string())?;
        if (res_local.x_z0 - res.x_z0).abs() >= 5.0 || (res_local.y_z0 - res.y_z0).abs() >= 5.0 {
            return Err("locate_local_sift tọa độ lệch!".to_string());
        }
        println!(
            "Sample local_sift: {:.2} ms, inliers={} OK",
            res_local.elapsed_ms, res_local.inliers
        );

        let [mx, my] = locator_z0_to_map_xy(res.x_z0, res.y_z0, [24207.0, 16411.0]);
        if !(-812.0..=129.0).contains(&mx) || !(-2068.0..=-680.0).contains(&my) {
            return Err(format!("map_xy=({mx:.2}, {my:.2}) nằm ngoài Núi Gió Lặng!"));
        }
        println!("Coordinate conversion OK: map_xy=({mx:.2}, {my:.2}) in Núi Gió Lặng");
    }

    // 4b. Underground Case 1 (Global SIFT+FLANN) & Case 2 (Local Cave Entry / Floor Switch)
    let ug_cases: [(&str, i64, u8, f64, f64); 5] = [
        (
            r"D:\Img_test\Genshin Impact Screenshot 2026.12.06 - 12.49.56.14.png",
            332,
            2,
            -7657.4,
            -6977.1,
        ),
        (
            r"D:\Img_test\Genshin Impact Screenshot 2026.12.06 - 12.51.00.54.png",
            335,
            1,
            -7356.7,
            -6352.2,
        ),
        (
            r"D:\Img_test\Genshin Impact Screenshot 2026.12.06 - 12.51.13.24.png",
            339,
            4,
            -6916.9,
            -5903.6,
        ),
        (
            r"D:\Img_test\Genshin Impact Screenshot 2026.12.06 - 15.09.46.97.png",
            78,
            1,
            -4942.0,
            -1468.0,
        ),
        (
            r"D:\Img_test\Genshin Impact Screenshot 2026.12.06 - 15.10.06.81.png",
            78,
            1,
            -5227.0,
            -458.5,
        ),
    ];
    for (path_str, exp_fid, exp_depth, exp_mx, exp_my) in ug_cases {
        let p = PathBuf::from(path_str);
        if !p.is_file() {
            continue;
        }
        let img = read_image_unicode(&p)?;
        let res = loc
            .locate_global(&img, 96, None)?
            .ok_or_else(|| format!("Underground global không khớp {path_str}!"))?;
        let ug_hit = res
            .underground_floor
            .as_ref()
            .ok_or_else(|| format!("Underground global thiếu underground_floor cho {path_str} [{}]", res.stage))?;
        let [mx, my] = locator_z0_to_map_xy(res.x_z0, res.y_z0, crate::config::DEFAULT_MAP_ORIGIN);
        if ug_hit.floor_id != exp_fid
            || ug_hit.depth != exp_depth
            || (mx - exp_mx).abs() >= 12.0
            || (my - exp_my).abs() >= 12.0
        {
            return Err(format!(
                "Underground global sai lệch cho {path_str}: got fid={} B{} ({mx:.1}, {my:.1}), expected fid={exp_fid} B{exp_depth} ({exp_mx:.1}, {exp_my:.1})",
                ug_hit.floor_id, ug_hit.depth
            ));
        }
        println!(
            "Underground Case 1 OK: fid={} B{} '{}' map=({mx:.1}, {my:.1}) inliers={} {:.1} ms [{}]",
            ug_hit.floor_id, ug_hit.depth, ug_hit.floor_name, res.inliers, res.elapsed_ms, res.stage
        );
    }

    let icecave_path = PathBuf::from(r"D:\Img_test\Genshin Impact Screenshot 2026.12.06 - 12.51.00.54.png");
    if icecave_path.is_file() {
        let img = read_image_unicode(&icecave_path)?;
        let (seed_xz0, seed_yz0) = crate::locator::map_xy_to_locator_z0(
            -7356.7 + 30.0,
            -6352.2 - 20.0,
            crate::config::DEFAULT_MAP_ORIGIN,
        );
        let mut cave_sess = Some(TrackingSession {
            last_z0: (seed_xz0, seed_yz0),
            last_scale_z1: 0.416,
            last_crop_gray: None,
            last_crop_small: None,
            last_anchor_ts: Instant::now(),
            odometry_streak: 0,
            lost_frames: 0,
            active_floor_id: None,
            active_floor_hit: None,
        });
        let res_enter = loc
            .track_frame(&img, &mut cave_sess, None, 96)?
            .ok_or_else(|| "Case 2a (surface -> cave) track_frame thất bại!".to_string())?;
        let ug_hit = res_enter
            .underground_floor
            .as_ref()
            .ok_or_else(|| "Case 2a thiếu underground_floor!".to_string())?;
        if res_enter.stage != "local_underground_enter" || ug_hit.floor_id != 335 {
            return Err(format!(
                "Case 2a sai stage={} fid={}",
                res_enter.stage, ug_hit.floor_id
            ));
        }
        println!(
            "Underground Case 2a (surface -> cave) OK: fid=335 {:.1} ms [{}]",
            res_enter.elapsed_ms, res_enter.stage
        );
    }

    let mansion_path = PathBuf::from(r"D:\Img_test\Genshin Impact Screenshot 2026.12.06 - 12.51.13.24.png");
    if mansion_path.is_file() {
        let img = read_image_unicode(&mansion_path)?;
        let (seed_xz0, seed_yz0) = crate::locator::map_xy_to_locator_z0(
            -6916.9 + 20.0,
            -5903.6 - 15.0,
            crate::config::DEFAULT_MAP_ORIGIN,
        );
        let mut switch_sess = Some(TrackingSession {
            last_z0: (seed_xz0, seed_yz0),
            last_scale_z1: 0.416,
            last_crop_gray: None,
            last_crop_small: None,
            last_anchor_ts: Instant::now(),
            odometry_streak: 0,
            lost_frames: 0,
            active_floor_id: Some(340),
            active_floor_hit: None,
        });
        let res_sw = loc
            .track_frame(&img, &mut switch_sess, None, 96)?
            .ok_or_else(|| "Case 2b (floor switch 340 -> 339) track_frame thất bại!".to_string())?;
        let ug_hit = res_sw
            .underground_floor
            .as_ref()
            .ok_or_else(|| "Case 2b thiếu underground_floor!".to_string())?;
        if res_sw.stage != "local_underground_switch" || ug_hit.floor_id != 339 {
            return Err(format!(
                "Case 2b sai stage={} fid={}",
                res_sw.stage, ug_hit.floor_id
            ));
        }
        println!(
            "Underground Case 2b (floor switch 340 -> 339) OK: fid=339 {:.1} ms [{}]",
            res_sw.elapsed_ms, res_sw.stage
        );
    }

    // 5. UserSettings roundtrip check (temp path)
    let tmp_path = std::env::temp_dir().join("teyvat_map_settings_roundtrip.json");
    let mut s = UserSettings::default();
    s.scan_hz = 8.5;
    s.auto_bubble = true;
    s.bubble_size = 280.0;
    s.bubble_pos = Some([420.0, 180.0]);
    crate::config::save_user_settings_to(&tmp_path, &s);
    let loaded = crate::config::load_user_settings_from(&tmp_path);
    let _ = std::fs::remove_file(&tmp_path);
    if (loaded.scan_hz - 8.5).abs() > 1e-4
        || !loaded.auto_bubble
        || (loaded.bubble_size - 280.0).abs() > 1e-4
        || loaded.bubble_pos != Some([420.0, 180.0])
    {
        return Err("UserSettings roundtrip failed!".to_string());
    }
    println!("UserSettings roundtrip OK (scan_hz={:.1} Hz)", loaded.scan_hz);
    println!("SELF_CHECK_PASSED");
    Ok(())
}

pub fn run_capture_test(explicit_index: Option<&PathBuf>) -> Result<(), String> {
    let base = base_dir();
    let idx_dir = resolve_index_dir(explicit_index.map(|p| p.as_path()), Some(&base))
        .ok_or_else(|| "Không tìm thấy SIFT+FLANN index.".to_string())?;
    let mut loc = TeyvatMinimapLocator::load(&idx_dir)?;
    let target = find_genshin_target();
    println!(
        "Target window: hwnd=0x{:X}, rect=({}, {}, {}x{}), label='{}'",
        target.hwnd_raw, target.left, target.top, target.width, target.height, target.label
    );

    let mut capturer = ScreenCapturer::new();
    let debug_path = cache_root().join("debug_last_roi.png");
    if let Some(parent) = debug_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut session: Option<TrackingSession> = None;
    for attempt in 1..=3 {
        match capturer.capture_hud_roi() {
            Ok(cap) => {
                let _ = opencv::imgcodecs::imwrite(
                    &*debug_path.to_string_lossy(),
                    &cap.mat,
                    &opencv::core::Vector::new(),
                );
                let l_res = loc.track_frame(&cap.mat, &mut session, Some(cap.full_size), 96);
                match l_res {
                    Ok(Some(res)) => {
                        println!(
                            "Attempt #{attempt} [{} | {} | max={}]: MATCH z0=({:.1}, {:.1}), inliers={}, {:.1} ms [{}]",
                            cap.backend, cap.source_label, cap.max_luma,
                            res.x_z0, res.y_z0, res.inliers, res.elapsed_ms, res.stage
                        );
                    }
                    Ok(None) => {
                        println!(
                            "Attempt #{attempt} [{} | {} | max={}]: NO MATCH (saved ROI to {})",
                            cap.backend,
                            cap.source_label,
                            cap.max_luma,
                            debug_path.display()
                        );
                    }
                    Err(e) => {
                        println!(
                            "Attempt #{attempt} [{} | {} | max={}]: LOCATE ERR: {e}",
                            cap.backend, cap.source_label, cap.max_luma
                        );
                    }
                }
            }
            Err(e) => {
                println!("Attempt #{attempt}: CAPTURE ERR: {e}");
            }
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_zoom_step_scales_across_smooth_frames() {
        // Simulate 1 wheel notch (+40.0 points) drained over multiple frames
        let frames = [18.0f32, 10.0, 6.0, 3.5, 1.5, 1.0];
        let total_pos: f64 = frames
            .iter()
            .map(|&dy| compute_wheel_zoom_step(dy, 1.0, 40.0, WHEEL_ZOOM_STEP_PER_NOTCH))
            .sum();
        assert!((total_pos - 0.25).abs() < 1e-6, "got {total_pos}");

        let total_neg: f64 = frames
            .iter()
            .map(|&dy| compute_wheel_zoom_step(-dy, 1.0, 40.0, WHEEL_ZOOM_STEP_PER_NOTCH))
            .sum();
        assert!((total_neg + 0.25).abs() < 1e-6, "got {total_neg}");
    }

    #[test]
    fn wheel_zoom_step_handles_pinch_or_ctrl_zoom() {
        let step = compute_wheel_zoom_step(0.0, 2.0, 40.0, WHEEL_ZOOM_STEP_PER_NOTCH);
        assert!((step - 1.0).abs() < 1e-6, "got {step}");
    }

    #[test]
    fn marker_icon_geometry_uses_surface_icon_center_and_size() {
        let marker_pos = Pos2::new(100.0, 200.0);
        let marker_size = Vec2::new(80.0, 100.0);
        let (center, radius) = marker_icon_center_and_radius(marker_pos, marker_size, false);

        assert_eq!(
            center,
            Pos2::new(
                marker_pos.x,
                marker_pos.y - marker_size.y * (MARKER_PIN_TIP_Y - MARKER_PIN_ICON_CENTER_Y)
            )
        );
        assert_eq!(radius, marker_size.x * MARKER_PIN_ICON_SCALE * 0.5);
    }

    #[test]
    fn marker_icon_geometry_uses_underground_icon_center_and_size() {
        let marker_pos = Pos2::new(100.0, 200.0);
        let marker_size = Vec2::new(80.0, 100.0);
        let (center, radius) = marker_icon_center_and_radius(marker_pos, marker_size, true);

        assert_eq!(
            center,
            Pos2::new(
                marker_pos.x,
                marker_pos.y - marker_size.y * (1.0 - UNDERGROUND_MARKER_ICON_CENTER_Y)
            )
        );
        assert_eq!(
            radius,
            marker_size.x * UNDERGROUND_MARKER_ICON_SCALE * 0.5
        );
    }

    #[test]
    fn pointer_on_foreground_does_not_deadlock_and_detects_overlay() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0));
        let render_scene = |pos: Pos2| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(pos)],
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let max_rect = ui.max_rect();
                    ui.allocate_rect(max_rect, Sense::click_and_drag());
                });
                egui::Area::new(egui::Id::unique("test_fg"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(Pos2::new(10.0, 10.0))
                    .show(ui.ctx(), |ui| {
                        ui.allocate_exact_size(Vec2::new(80.0, 80.0), Sense::click());
                    });
            });
            out.textures_delta.clear();
        };

        // Run two frames so egui's layer memory records both Background and Foreground rects.
        render_scene(Pos2::new(30.0, 30.0));
        render_scene(Pos2::new(30.0, 30.0));
        assert!(is_pointer_on_foreground(&ctx));

        render_scene(Pos2::new(300.0, 300.0));
        assert!(!is_pointer_on_foreground(&ctx));
    }

    #[test]
    fn hsl_to_rgb_produces_expected_primaries_and_grays() {
        assert_eq!(hsl_to_rgb(0.0, 1.0, 0.5), [255, 0, 0]);
        assert_eq!(hsl_to_rgb(120.0, 1.0, 0.5), [0, 255, 0]);
        assert_eq!(hsl_to_rgb(240.0, 1.0, 0.5), [0, 0, 255]);
        assert_eq!(hsl_to_rgb(180.0, 0.0, 0.5), [128, 128, 128]);
    }

    #[test]
    fn icon_downscale_fallback_dot_and_compose_marker_work() {
        let small_ci = ColorImage::filled([16, 16], Color32::RED);
        let (kept_ci, kept_rgba) = downscale_icon_ci(&small_ci, 64);
        assert_eq!(kept_ci.resolution(), [16, 16]);
        assert_eq!(kept_rgba.dimensions(), (16, 16));

        let big_ci = ColorImage::filled([256, 128], Color32::GREEN);
        let (shrunk_ci, shrunk_rgba) = downscale_icon_ci(&big_ci, 64);
        assert_eq!(shrunk_ci.resolution(), [64, 32]);
        assert_eq!(shrunk_rgba.dimensions(), (64, 32));

        let dot = make_fallback_dot(29, 4);
        assert_eq!(dot.dimensions(), (6, 6));

        let pin = RgbaImage::from_pixel(32, 32, Rgba([20, 30, 40, 255]));
        let icon = RgbaImage::from_pixel(16, 16, Rgba([255, 255, 0, 255]));
        let surf = compose_marker_rgba(&pin, Some(&icon), 1, 8, false);
        assert_eq!(surf.resolution(), [12, 12]);
        let ug = compose_marker_rgba(&pin, None, 2, 24, true);
        assert_eq!(ug.resolution(), [24, 24]);
    }

    #[test]
    fn wheel_zoom_step_clamps_extremes_and_ignores_nan() {
        assert_eq!(
            compute_wheel_zoom_step(f32::NAN, 1.0, 40.0, WHEEL_ZOOM_STEP_PER_NOTCH),
            0.0
        );
        assert_eq!(
            compute_wheel_zoom_step(10000.0, 1.0, 40.0, WHEEL_ZOOM_STEP_PER_NOTCH),
            1.5
        );
        assert_eq!(
            compute_wheel_zoom_step(-10000.0, 1.0, 40.0, WHEEL_ZOOM_STEP_PER_NOTCH),
            -1.5
        );
    }
}
