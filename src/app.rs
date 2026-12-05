use crate::bubble::{
    bubble_viewport_id, draw_camera_fov_cone, render_bubble_viewport, step_heading_smooth,
    AppCommand, SharedMapView,
};
use crate::capture::{find_genshin_target, LiveTracker, ScreenCapturer, TrackerEvent};
use crate::config::{
    base_dir, cache_root, default_cache_index_dir, load_user_settings, resolve_index_dir,
    save_user_settings, tile_cache_dir, UserSettings, MARKER_PIN_ICON_CENTER_Y,
    MARKER_PIN_ICON_SCALE, MARKER_PIN_TIP_Y, MARKER_SCALE, MAX_SCAN_HZ, MIN_SCAN_HZ, TILE_SIZE,
    UNDERGROUND_MARKER_ICON_CENTER_Y, UNDERGROUND_MARKER_ICON_SCALE,
};
use crate::data::{
    area_name, area_sort_key, fetch_anchors, fetch_map_meta, load_color_image_from_path,
    load_or_fetch_underground_marker, load_spot_kinds, Anchor, AssetResult, AssetWorkerPool,
    LabelInfo, MapMeta, Marker, MarkerIndex,
};
use crate::locator::{
    build_index_from_tiles, collect_leaf_anchor_boxes, locator_z0_to_map_xy, mat_from_bgr_bytes,
    read_image_unicode, LocateResult, TeyvatMinimapLocator, TrackingSession,
};
use crossbeam_channel::{Receiver, Sender};
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Key, Margin, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
    ViewportCommand,
};
use image::{imageops::FilterType, Rgba, RgbaImage};
use opencv::prelude::MatTraitConst;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

enum StartupEvent {
    Meta(MapMeta),
    Spots(Result<(Vec<Marker>, HashMap<i64, LabelInfo>), String>),
    Anchors(Vec<Anchor>),
    UndergroundPin(Option<ColorImage>),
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

#[derive(Clone)]
struct FilterItem {
    label_id: i64,
    name: String,
    search_name: String,
    count: usize,
    parent_key: String,
}

#[derive(Clone)]
struct AreaItem {
    area_id: i64,
    name: String,
    count: usize,
}

pub fn setup_vietnamese_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.insert(0, "win_ui".to_owned());
            }
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.push("win_ui".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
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
    force_refresh: bool,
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
    show_anchors: bool,
    hovered_marker_idx: Option<usize>,
    visible_marker_count: usize,

    markers: Vec<Marker>,
    marker_index: Option<MarkerIndex>,
    label_map: HashMap<i64, LabelInfo>,
    visible_label_ids: HashSet<i64>,
    all_marker_label_ids: HashSet<i64>,
    visible_area_ids: HashSet<i64>,
    all_area_ids: HashSet<i64>,
    area_items: Vec<AreaItem>,
    filter_groups: Vec<(String, Vec<FilterItem>)>,
    filter_search: String,

    anchors_parent: Vec<Anchor>,
    anchors_child: Vec<Anchor>,
    anchors_leaf_boxes: Vec<(f64, f64, f64, f64)>,

    // Assets & textures
    assets: AssetWorkerPool,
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
    single_locate_busy: bool,
    camera_heading_display: Option<f32>,

    // Bubble / Focus management
    auto_bubble_enabled: bool,
    bubble_size: f32,
    suppress_auto_bubble: bool,
    restore_grace_until: Option<Instant>,
    prev_focused: Option<bool>,
    is_closing: bool,
    last_retry_clear: Instant,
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
        setup_vietnamese_fonts(&cc.egui_ctx);
        let mut style = (*cc.egui_ctx.style_of(egui::Theme::Dark)).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = Color32::from_rgb(17, 24, 33);
        cc.egui_ctx.set_style_of(egui::Theme::Dark, style);
        cc.egui_ctx.set_theme(egui::Theme::Dark);

        let base = base_dir();
        let settings = load_user_settings();
        let scan_hz = settings.scan_hz.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
        let scan_hz_bits = Arc::new(AtomicU32::new(scan_hz.to_bits()));

        let pin_path = base.join("icons_data").join("marker_pin.png");
        let pin_rgba = load_color_image_from_path(&pin_path)
            .map(|ci| color_image_to_rgba(&ci))
            .unwrap_or_else(|| make_fallback_dot(1, 48));

        let mut shared_view =
            SharedMapView::new(settings.bubble_size, settings.bubble_pos, scan_hz);
        shared_view.show_markers = settings.show_markers;
        shared_view.show_underground = settings.show_underground;
        shared_view.marker_pin_aspect = pin_rgba.width() as f32 / pin_rgba.height().max(1) as f32;
        let shared = Arc::new(Mutex::new(shared_view));

        let (startup_tx, startup_rx) = crossbeam_channel::unbounded::<StartupEvent>();
        let (live_tx, live_rx) = crossbeam_channel::unbounded::<TrackerEvent>();
        let assets = AssetWorkerPool::start(cc.egui_ctx.clone(), 6);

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

        let zoom = settings.zoom.unwrap_or(-3.0);
        let center = settings.center.unwrap_or([8192.0, 8192.0]);

        let mut app = Self {
            base_dir: base,
            explicit_index_dir: index_dir,
            force_refresh,
            auto_bubble_enabled: settings.auto_bubble,
            bubble_size: settings.bubble_size,
            show_markers: settings.show_markers,
            show_underground: settings.show_underground,
            show_anchors: settings.show_anchors,
            follow_player: settings.follow_player,
            filter_search: settings.filter_search.clone(),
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
            visible_marker_count: 0,
            markers: Vec::new(),
            marker_index: None,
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
            assets,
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
            single_locate_busy: false,
            camera_heading_display: None,
            suppress_auto_bubble: false,
            restore_grace_until: None,
            prev_focused: None,
            is_closing: false,
            last_retry_clear: Instant::now(),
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
        self.settings.show_anchors = self.show_anchors;
        self.settings.follow_player = self.follow_player;
        self.settings.auto_bubble = self.auto_bubble_enabled;
        self.settings.bubble_size = self.bubble_size;
        self.settings.scan_hz = self.scan_hz;
        self.settings.zoom = Some(self.zoom);
        self.settings.center = Some(self.center);
        self.settings.filter_search = self.filter_search.clone();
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

        let (visible, minimized, outer) = ctx.input(|i| {
            let vp = i.viewport();
            (
                !self.shared.lock().map(|g| g.bubble_active).unwrap_or(false),
                vp.minimized == Some(true),
                vp.outer_rect,
            )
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
                        st.tile_min_z = meta.min_zoom;
                        st.tile_max_z = meta.max_zoom;
                    }
                    // If spot_kinds already loaded and origin was [0,0], compute auto-origin
                    if self.spots_loaded && meta.origin == [0.0, 0.0] && !self.markers.is_empty() {
                        self.apply_auto_origin();
                    }
                    self.sync_locator_anchors();
                    let _ = &mut meta;
                }
                StartupEvent::Spots(Ok((markers, labels))) => {
                    self.markers = markers;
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
                    let mut area_counts: HashMap<i64, usize> = HashMap::new();
                    for m in &self.markers {
                        *area_counts.entry(m.area_id).or_default() += 1;
                    }
                    self.all_area_ids = area_counts.keys().copied().collect();
                    let mut areas: Vec<AreaItem> = area_counts
                        .into_iter()
                        .map(|(area_id, count)| AreaItem {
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
                    let idx = MarkerIndex::new(&self.markers, 500.0);
                    self.marker_index = Some(MarkerIndex::new(&self.markers, 500.0));
                    self.rebuild_filter_groups();

                    // Preload local icons (downscaled to max 64px to avoid ~500MB RAM bloat)
                    for (&lid, info) in &self.label_map {
                        if let Some(p) = &info.local_file {
                            if let Some(ci) = load_color_image_from_path(p) {
                                let (small_ci, small_rgba) = downscale_icon_ci(&ci, 64);
                                self.sidebar_icon_textures.insert(
                                    lid,
                                    ctx.load_texture(
                                        format!("sb_{lid}"),
                                        small_ci,
                                        TextureOptions::LINEAR,
                                    ),
                                );
                                self.icon_rgba_cache.insert(lid, small_rgba);
                            }
                        }
                    }

                    if let Ok(mut st) = self.shared.lock() {
                        st.markers = self.markers.clone();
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
                    eprintln!("Spots load error: {err}");
                }
                StartupEvent::Anchors(anchors) => {
                    self.anchors_loaded = true;
                    let mut parents = Vec::new();
                    let mut children = Vec::new();
                    fn walk(a: &Anchor, top: bool, p: &mut Vec<Anchor>, c: &mut Vec<Anchor>) {
                        if top {
                            p.push(a.clone());
                        } else {
                            c.push(a.clone());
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
                    self.anchors_leaf_boxes = collect_leaf_anchor_boxes(&anchors);
                    self.sync_locator_anchors();
                }
                StartupEvent::UndergroundPin(opt_ci) => {
                    self.underground_rgba = opt_ci.map(|ci| color_image_to_rgba(&ci));
                    if let Ok(mut st) = self.shared.lock() {
                        st.marker_textures.clear();
                    }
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
                }
                StartupEvent::LocatorMissing => {
                    self.locator = None;
                    self.locator_state = LocatorState::Missing;
                    self.locator_status_text =
                        "Chưa có SIFT+FLANN index. Bấm 'Tạo index từ tile cache' hoặc truyền --index-dir."
                            .to_string();
                }
                StartupEvent::LocatorFailed(err) => {
                    self.locator = None;
                    self.locator_state = LocatorState::Error;
                    self.locator_status_text = format!("Lỗi locator: {err}");
                }
                StartupEvent::IndexBuildProgress(msg) => {
                    self.locator_status_text = msg;
                }
                StartupEvent::IndexBuildDone(dir) => {
                    self.explicit_index_dir = Some(dir);
                    self.start_locator_init(ctx.clone());
                }
                StartupEvent::IndexBuildFailed(err) => {
                    self.locator_state = LocatorState::Error;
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
                            self.locator_status_text =
                                format!("Không tìm thấy vị trí khớp trên bản đồ ({source_label}).");
                        }
                    }
                }
                StartupEvent::SingleLocateFailed(err) => {
                    self.single_locate_busy = false;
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
                            TextureOptions::LINEAR,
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
                        let (small_ci, small_rgba) = downscale_icon_ci(&ci, 64);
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
                            st.marker_textures.retain(|&(lid, _, _), _| lid != label_id);
                        }
                        tiles_updated = true;
                    } else {
                        self.assets.failed_icons.insert(label_id);
                    }
                }
            }
        }

        if tiles_updated && self.shared.lock().map(|g| g.bubble_active).unwrap_or(false) {
            ctx.request_repaint_of(bubble_viewport_id());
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
                    icon_size,
                    underground,
                } => {
                    if self
                        .ensure_marker_texture(ctx, label_id, icon_size, underground)
                        .is_some()
                        && self.shared.lock().map(|g| g.bubble_active).unwrap_or(false)
                    {
                        ctx.request_repaint_of(bubble_viewport_id());
                    }
                }
                AppCommand::QuitApp => {
                    self.shutdown(ctx);
                }
            }
        }

        if self.last_retry_clear.elapsed() >= Duration::from_secs(30) {
            self.assets.failed_tiles.clear();
            self.assets.failed_icons.clear();
            self.last_retry_clear = Instant::now();
        }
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

    fn apply_auto_origin(&mut self) {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for m in &self.markers {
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
        if let Ok(mut st) = self.shared.lock() {
            st.visible_area_ids = self.visible_area_ids.clone();
        }
        self.rebuild_filter_groups();
        self.save_current_settings(ctx);
    }

    fn rebuild_filter_groups(&mut self) {
        let mut counts: HashMap<i64, usize> = HashMap::new();
        for m in &self.markers {
            if self.visible_area_ids.contains(&m.area_id) {
                *counts.entry(m.label_id).or_default() += 1;
            }
        }
        let mut groups: BTreeMap<(u8, i64, String), Vec<FilterItem>> = BTreeMap::new();
        for (&lid, info) in &self.label_map {
            let count = *counts.get(&lid).unwrap_or(&0);
            if count == 0 {
                continue;
            }
            let key = match info.parent_id {
                Some(pid) => (0, pid, pid.to_string()),
                None => (1, 0, "Không rõ".to_string()),
            };
            let name = if info.name.is_empty() {
                format!("ID {lid}")
            } else {
                info.name.clone()
            };
            groups.entry(key).or_default().push(FilterItem {
                label_id: lid,
                search_name: name.to_lowercase(),
                name,
                count,
                parent_key: match info.parent_id {
                    Some(pid) => pid.to_string(),
                    None => "Không rõ".to_string(),
                },
            });
        }
        self.filter_groups = groups
            .into_iter()
            .map(|((_, _, pname), mut items)| {
                items.sort_by_key(|it| it.label_id);
                (pname, items)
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
        let [map_x, map_y] = locator_z0_to_map_xy(res.x_z0, res.y_z0, self.meta.origin);
        if let Some(min_z) = ensure_min_zoom {
            if self.zoom < min_z {
                self.zoom = min_z.clamp(self.min_zoom_ui, self.max_zoom_ui);
            }
        }
        if center_on_player || self.follow_player {
            self.center = [map_x, map_y];
        }
        self.locator_status_text = if res.stage == "odometry"
            || res.stage.starts_with("local_template")
            || res.stage == "global_city_template"
        {
            format!(
                "Pos: ({:.0}, {:.0}) · {:.1} ms · {}% [{}] · {}",
                map_x, map_y, res.elapsed_ms, res.inliers, res.stage, source_label
            )
        } else {
            format!(
                "Pos: ({:.0}, {:.0}) · {:.1} ms · {} inliers [{}] · {}",
                map_x, map_y, res.elapsed_ms, res.inliers, res.stage, source_label
            )
        };
        let bubble_active = if let Ok(mut st) = self.shared.lock() {
            st.player_pos = Some([map_x, map_y]);
            if let Some(ch) = res.camera_heading_rad {
                st.camera_heading_rad = Some(ch);
            }
            st.player_footprint_r = res.footprint_radius_z0.max(0.0);
            st.center = self.center;
            st.bubble_active
        } else {
            false
        };
        if bubble_active {
            ctx.request_repaint_of(bubble_viewport_id());
        }
    }

    fn set_scan_hz(&mut self, hz: f32, ctx: &egui::Context) {
        let clamped = (hz.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ) * 2.0).round() * 0.5;
        self.scan_hz = clamped.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
        self.scan_hz_bits
            .store(self.scan_hz.to_bits(), Ordering::Relaxed);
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
            Err(e) => self.locator_status_text = e,
        }
    }

    fn try_locate_from_clipboard(&mut self, ctx: &egui::Context) -> bool {
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return false;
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
        if let Ok(mat) = mat_from_bgr_bytes(&bgr, w, h) {
            self.start_single_locate(mat, "Clipboard".to_string(), ctx);
            return true;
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
            let res = {
                let mut guard = loc.lock().unwrap();
                guard.locate_global(&img_bgr, 96, None)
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
        self.save_current_settings(ctx);
        if let Ok(mut st) = self.shared.lock() {
            if st.bubble_pos.is_none() {
                if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
                    st.bubble_pos = Some([(mon.x - st.bubble_diameter - 24.0).max(20.0), 24.0]);
                }
            }
            st.bubble_active = true;
            st.center = self.center;
            st.show_markers = self.show_markers;
            st.show_underground = self.show_underground;
            st.is_live = self.live_tracker.is_some();
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        ctx.request_repaint_of(bubble_viewport_id());
    }

    fn restore_from_bubble(&mut self, ctx: &egui::Context) {
        self.restore_grace_until = Some(Instant::now() + Duration::from_millis(350));
        if let Ok(mut st) = self.shared.lock() {
            st.bubble_active = false;
        }
        ctx.send_viewport_cmd_to(bubble_viewport_id(), ViewportCommand::Close);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn shutdown(&mut self, ctx: &egui::Context) {
        self.is_closing = true;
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
        icon_size: i32,
        underground: bool,
    ) -> Option<TextureHandle> {
        let key = (label_id, icon_size, underground);
        if let Ok(st) = self.shared.lock() {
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
        let ci = compose_marker_rgba(pin, icon_opt, label_id, icon_size, underground);
        let tex = ctx.load_texture(
            format!("mk_{label_id}_{icon_size}_{underground}"),
            ci,
            TextureOptions::LINEAR,
        );
        if let Ok(mut st) = self.shared.lock() {
            st.marker_textures.insert(key, tex.clone());
        }
        Some(tex)
    }

    fn draw_sidebar(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        egui::Panel::left("sidebar")
            .exact_size(336.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(17, 24, 33))
                    .inner_margin(Margin::symmetric(12, 12)),
            )
            .show(ui, |ui| {
                // --- Locator section ---
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Định vị nhân vật")
                            .size(16.0)
                            .strong()
                            .color(Color32::from_rgb(243, 246, 251)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let is_live = self.live_tracker.is_some();
                        let (badge_text, bg, fg) = if is_live {
                            (
                                "LIVE",
                                Color32::from_rgb(20, 83, 45),
                                Color32::from_rgb(134, 239, 172),
                            )
                        } else {
                            match self.locator_state {
                                LocatorState::Ready => (
                                    "SẴN SÀNG",
                                    Color32::from_rgb(23, 75, 85),
                                    Color32::from_rgb(226, 251, 255),
                                ),
                                LocatorState::Building => (
                                    "ĐANG TẠO",
                                    Color32::from_rgb(66, 32, 6),
                                    Color32::from_rgb(253, 224, 71),
                                ),
                                LocatorState::Missing => (
                                    "THIẾU INDEX",
                                    Color32::from_rgb(69, 26, 3),
                                    Color32::from_rgb(253, 186, 116),
                                ),
                                LocatorState::Error => (
                                    "LỖI",
                                    Color32::from_rgb(69, 10, 10),
                                    Color32::from_rgb(252, 165, 165),
                                ),
                                LocatorState::Loading => (
                                    "ĐANG NẠP",
                                    Color32::from_rgb(27, 40, 53),
                                    Color32::from_rgb(147, 197, 253),
                                ),
                            }
                        };
                        egui::Frame::NONE
                            .fill(bg)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(badge_text).size(10.0).strong().color(fg));
                            });
                    });
                });

                ui.add_space(6.0);
                let is_ready = self.locator.is_some() && self.locator_state == LocatorState::Ready;
                let is_live = self.live_tracker.is_some();
                let has_player = self
                    .shared
                    .lock()
                    .ok()
                    .and_then(|s| s.player_pos)
                    .is_some();

                let half_w = (ui.available_width() - 6.0) * 0.5;
                ui.horizontal(|ui| {
                    let live_btn = egui::Button::new(if is_live {
                        "Dừng live [L]"
                    } else {
                        "Theo dõi live [L]"
                    })
                    .min_size(Vec2::new(half_w, 28.0))
                    .fill(if is_live {
                        Color32::from_rgb(20, 83, 45)
                    } else {
                        Color32::from_rgb(28, 39, 51)
                    });
                    if ui.add_enabled(is_ready, live_btn).clicked() {
                        self.toggle_live_tracking(ctx);
                    }

                    let follow_btn = egui::Button::new("Bám camera [F]")
                        .min_size(Vec2::new(half_w, 28.0))
                        .fill(if self.follow_player {
                            Color32::from_rgb(30, 58, 95)
                        } else {
                            Color32::from_rgb(28, 39, 51)
                        });
                    if ui.add(follow_btn).clicked() {
                        self.follow_player = !self.follow_player;
                        if self.follow_player {
                            self.focus_player();
                        }
                        self.save_current_settings(ctx);
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let img_btn =
                        egui::Button::new("Định vị ảnh...").min_size(Vec2::new(half_w, 28.0));
                    if ui
                        .add_enabled(is_ready && !self.single_locate_busy, img_btn)
                        .on_hover_text("Chọn ảnh chụp màn hình hoặc minimap (hoặc Ctrl+V)")
                        .clicked()
                    {
                        self.pick_and_locate_image(ctx);
                    }
                    let focus_btn =
                        egui::Button::new("Tới vị trí").min_size(Vec2::new(half_w, 28.0));
                    if ui.add_enabled(has_player, focus_btn).clicked() {
                        self.focus_player();
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let auto_btn = egui::Button::new("Tự ẩn bong bóng")
                        .min_size(Vec2::new(half_w, 28.0))
                        .fill(if self.auto_bubble_enabled {
                            Color32::from_rgb(30, 58, 95)
                        } else {
                            Color32::from_rgb(28, 39, 51)
                        });
                    if ui
                        .add(auto_btn)
                        .on_hover_text("Tự động ẩn bản đồ thành bong bóng nổi khi bấm ra ngoài")
                        .clicked()
                    {
                        self.auto_bubble_enabled = !self.auto_bubble_enabled;
                        self.save_current_settings(ctx);
                    }

                    let bubble_btn =
                        egui::Button::new("Bong bóng [B]").min_size(Vec2::new(half_w, 28.0));
                    if ui.add(bubble_btn).clicked() {
                        self.enter_bubble_mode(ctx);
                    }
                });

                // --- Manual Scan Frequency Setting ---
                ui.add_space(6.0);
                let interval_ms = (1000.0 / self.scan_hz.max(0.1)).round() as i32;
                egui::Frame::NONE
                    .fill(Color32::from_rgb(21, 30, 41))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(38, 53, 68)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Tần số quét: {:.1} Hz ({} ms)",
                                    self.scan_hz, interval_ms
                                ))
                                .size(11.5)
                                .strong()
                                .color(Color32::from_rgb(185, 216, 232)),
                            );
                        });
                        let mut hz_val = self.scan_hz;
                        let slider_resp = ui.add(
                            egui::Slider::new(&mut hz_val, MIN_SCAN_HZ..=MAX_SCAN_HZ)
                                .step_by(0.5)
                                .show_value(false),
                        );
                        if slider_resp.changed() {
                            self.set_scan_hz(hz_val, ctx);
                        }
                        ui.horizontal(|ui| {
                            for preset in [1.0f32, 2.0, 4.0, 8.0, 10.0] {
                                let selected = (self.scan_hz - preset).abs() < 0.1;
                                if ui
                                    .selectable_label(selected, format!("{preset:.0}Hz"))
                                    .clicked()
                                {
                                    self.set_scan_hz(preset, ctx);
                                }
                            }
                        });
                    });

                if self.locator_state == LocatorState::Missing {
                    ui.add_space(4.0);
                    if ui
                        .add(
                            egui::Button::new("Tạo index từ tile cache")
                                .min_size(Vec2::new(ui.available_width(), 28.0)),
                        )
                        .clicked()
                    {
                        self.start_build_index(ctx.clone());
                    }
                }

                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgb(21, 30, 41))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(38, 53, 68)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(&self.locator_status_text)
                                .size(11.0)
                                .color(Color32::from_rgb(185, 216, 232)),
                        );
                    });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // --- Filter section ---
                ui.label(
                    egui::RichText::new("Bộ lọc bản đồ")
                        .size(16.0)
                        .strong()
                        .color(Color32::from_rgb(243, 246, 251)),
                );
                ui.label(
                    egui::RichText::new("Chọn loại điểm muốn hiển thị")
                        .size(10.5)
                        .color(Color32::from_rgb(147, 162, 181)),
                );

                ui.add_space(4.0);
                let visible_markers: usize = self
                    .markers
                    .iter()
                    .filter(|m| {
                        self.visible_label_ids.contains(&m.label_id)
                            && self.visible_area_ids.contains(&m.area_id)
                    })
                    .count();
                let selected_labels = self
                    .filter_groups
                    .iter()
                    .flat_map(|(_, items)| items.iter())
                    .filter(|it| self.visible_label_ids.contains(&it.label_id))
                    .count();
                let total_labels: usize = self.filter_groups.iter().map(|(_, items)| items.len()).sum();

                egui::Frame::NONE
                    .fill(Color32::from_rgb(27, 40, 53))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(42, 64, 80)))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!(
                                "{selected_labels}/{total_labels} loại đang bật  ·  {visible_markers} điểm"
                            ))
                            .strong()
                            .color(Color32::from_rgb(185, 216, 232)),
                        );
                    });

                ui.add_space(6.0);
                let selected_areas = self.visible_area_ids.len();
                let total_areas = self.area_items.len();
                let all_areas_selected = total_areas > 0 && selected_areas == total_areas;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Vùng hiển thị ({selected_areas}/{total_areas})"
                        ))
                        .size(11.5)
                        .strong()
                        .color(Color32::from_rgb(200, 218, 232)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .selectable_label(self.visible_area_ids.is_empty(), "Bỏ chọn")
                            .clicked()
                        {
                            self.visible_area_ids.clear();
                            self.sync_visible_areas(ctx);
                        }
                        if ui
                            .selectable_label(all_areas_selected, "Tất cả")
                            .clicked()
                        {
                            self.visible_area_ids = self.all_area_ids.clone();
                            self.sync_visible_areas(ctx);
                        }
                    });
                });
                if !self.area_items.is_empty() {
                    let mut area_action: Option<(i64, bool)> = None;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for area in &self.area_items {
                            let active = self.visible_area_ids.contains(&area.area_id);
                            let resp = ui
                                .selectable_label(active, &area.name)
                                .on_hover_text(format!(
                                    "{} ({} điểm)\nClick: bật/tắt · Chuột phải: chỉ hiện vùng này",
                                    area.name, area.count
                                ));
                            if resp.clicked() {
                                area_action = Some((area.area_id, false));
                            } else if resp.secondary_clicked() {
                                area_action = Some((area.area_id, true));
                            }
                        }
                    });
                    if let Some((aid, solo)) = area_action {
                        if solo {
                            self.visible_area_ids.clear();
                            self.visible_area_ids.insert(aid);
                        } else if !self.visible_area_ids.remove(&aid) {
                            self.visible_area_ids.insert(aid);
                        }
                        self.sync_visible_areas(ctx);
                    }
                }

                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let show_all_btn = egui::Button::new("Hiện tất cả")
                        .min_size(Vec2::new(half_w, 28.0))
                        .fill(Color32::from_rgb(23, 75, 85));
                    if ui.add(show_all_btn).clicked() {
                        self.visible_label_ids = self.all_marker_label_ids.clone();
                        if let Ok(mut st) = self.shared.lock() {
                            st.visible_label_ids = self.visible_label_ids.clone();
                        }
                        self.save_current_settings(ctx);
                    }
                    let hide_all_btn =
                        egui::Button::new("Ẩn tất cả").min_size(Vec2::new(half_w, 28.0));
                    if ui.add(hide_all_btn).clicked() {
                        self.visible_label_ids.clear();
                        if let Ok(mut st) = self.shared.lock() {
                            st.visible_label_ids.clear();
                        }
                        self.save_current_settings(ctx);
                    }
                });

                ui.add_space(5.0);
                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.filter_search)
                        .desired_width(f32::INFINITY)
                        .hint_text("Tìm tên hoặc mã loại điểm..."),
                );
                if search_resp.changed() {
                    self.settings.filter_search = self.filter_search.clone();
                    save_user_settings(&self.settings);
                }

                ui.add_space(6.0);
                let query = self.filter_search.trim().to_lowercase();
                let mut toggled: Option<i64> = None;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (parent_name, items) in &self.filter_groups {
                            let filtered: Vec<&FilterItem> = items
                                .iter()
                                .filter(|it| {
                                    query.is_empty()
                                        || it.search_name.contains(&query)
                                        || it.label_id.to_string().contains(&query)
                                })
                                .collect();
                            if filtered.is_empty() {
                                continue;
                            }
                            ui.label(
                                egui::RichText::new(format!("NHÓM  {parent_name}"))
                                    .size(10.0)
                                    .strong()
                                    .color(Color32::from_rgb(158, 175, 193)),
                            );
                            for row_items in filtered.chunks(4) {
                                ui.horizontal(|ui| {
                                    for item in row_items {
                                        let active = self.visible_label_ids.contains(&item.label_id);
                                        let bg = if active {
                                            Color32::from_rgb(32, 59, 71)
                                        } else {
                                            Color32::from_rgb(26, 35, 46)
                                        };
                                        let border = if active {
                                            Color32::from_rgb(88, 189, 204)
                                        } else {
                                            Color32::from_rgb(44, 57, 71)
                                        };
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(71.0, 80.0),
                                            Sense::click(),
                                        );
                                        let p = ui.painter_at(rect);
                                        p.rect(
                                            rect,
                                            CornerRadius::same(7),
                                            bg,
                                            Stroke::new(1.0, border),
                                            egui::StrokeKind::Inside,
                                        );
                                        if let Some(tex) =
                                            self.sidebar_icon_textures.get(&item.label_id)
                                        {
                                            let sz = tex.resolution_vec2();
                                            let scale = (34.0 / sz.x).min(34.0 / sz.y).min(1.0);
                                            let ds = sz * scale;
                                            let icon_rect = Rect::from_center_size(
                                                Pos2::new(rect.center().x, rect.top() + 22.0),
                                                ds,
                                            );
                                            p.image(
                                                tex.id(),
                                                icon_rect,
                                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                Color32::WHITE,
                                            );
                                        }
                                        let short_name: String = if item.name.chars().count() <= 8 {
                                            item.name.clone()
                                        } else {
                                            let s: String = item.name.chars().take(7).collect();
                                            format!("{s}…")
                                        };
                                        p.text(
                                            Pos2::new(rect.center().x, rect.top() + 50.0),
                                            Align2::CENTER_CENTER,
                                            &short_name,
                                            FontId::proportional(11.0),
                                            Color32::from_rgb(220, 229, 239),
                                        );
                                        p.text(
                                            Pos2::new(rect.center().x, rect.top() + 66.0),
                                            Align2::CENTER_CENTER,
                                            format!("{}", item.count),
                                            FontId::proportional(10.5),
                                            Color32::from_rgb(147, 162, 181),
                                        );
                                        if resp
                                            .on_hover_text(format!(
                                                "{}\nĐiểm trên bản đồ: {}\nID: {}\nParent ID: {}",
                                                item.name,
                                                item.count,
                                                item.label_id,
                                                item.parent_key
                                            ))
                                            .clicked()
                                        {
                                            toggled = Some(item.label_id);
                                        }
                                    }
                                });
                            }
                            ui.add_space(4.0);
                        }
                    });
                if let Some(lid) = toggled {
                    if !self.visible_label_ids.remove(&lid) {
                        self.visible_label_ids.insert(lid);
                    }
                    if let Ok(mut st) = self.shared.lock() {
                        st.visible_label_ids = self.visible_label_ids.clone();
                    }
                    self.save_current_settings(ctx);
                }
            });
    }

    fn draw_map_canvas(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(15, 18, 25)))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let resp = ui.allocate_rect(rect, Sense::click_and_drag());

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

                // Drag pan
                if resp.dragged_by(egui::PointerButton::Primary) {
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

                // Wheel / pinch zoom anchored at cursor
                if resp.hovered() {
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
                        if i.key_pressed(Key::K) {
                            self.show_anchors = !self.show_anchors;
                            save_needed = true;
                        }
                    });

                    let toggle_live = ctx.input(|i| i.key_pressed(Key::L));
                    let toggle_follow = ctx.input(|i| i.key_pressed(Key::F));
                    let enter_bubble = ctx.input(|i| i.key_pressed(Key::B));
                    let refresh_pressed = ctx.input(|i| i.key_pressed(Key::R));
                    let paste_pressed =
                        ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V));

                    if save_needed {
                        if let Ok(mut st) = self.shared.lock() {
                            st.show_markers = self.show_markers;
                            st.show_underground = self.show_underground;
                        }
                        self.save_current_settings(ctx);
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
                let tz = (self.zoom + 0.5)
                    .floor()
                    .clamp(self.meta.min_zoom as f64, self.meta.max_zoom as f64)
                    as i32;
                let tile_map_size = TILE_SIZE as f64 / 2.0f64.powi(tz);
                let draw_size = (TILE_SIZE as f64 * 2.0f64.powf(self.zoom - tz as f64)) as f32;
                let [ox, oy] = self.meta.origin;
                let hw = rect.width() as f64 / (2.0 * s);
                let hh = rect.height() as f64 / (2.0 * s);
                let left = self.center[0] - hw;
                let top = self.center[1] - hh;
                let right = self.center[0] + hw;
                let bottom = self.center[1] + hh;

                let tx_min = ((left + ox) / tile_map_size).floor().max(0.0) as i32;
                let tx_max = ((right + ox) / tile_map_size).floor().max(0.0) as i32;
                let ty_min = ((top + oy) / tile_map_size).floor().max(0.0) as i32;
                let ty_max = ((bottom + oy) / tile_map_size).floor().max(0.0) as i32;
                let max_tx = (self.meta.total_size[0] / TILE_SIZE as f64 * 2.0f64.powi(tz)).ceil() as i32;
                let max_ty = (self.meta.total_size[1] / TILE_SIZE as f64 * 2.0f64.powi(tz)).ceil() as i32;
                let tx_max = tx_max.min(max_tx);
                let ty_max = ty_max.min(max_ty);

                let count = ((tx_max - tx_min + 1).max(0) * (ty_max - ty_min + 1).max(0)) as usize;
                let mut drawn = 0usize;
                let mut missing = 0usize;
                let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                let tile_base = self.meta.tile_base();

                if count <= 600 {
                    for tx in tx_min..=tx_max {
                        for ty in ty_min..=ty_max {
                            let tile_mx = tx as f64 * tile_map_size - ox;
                            let tile_my = ty as f64 * tile_map_size - oy;
                            let sx = rect.left() + ((tile_mx - left) * s) as f32;
                            let sy = rect.top() + ((tile_my - top) * s) as f32;
                            let tile_rect =
                                Rect::from_min_size(Pos2::new(sx, sy), Vec2::splat(draw_size + 0.75));

                            let direct = self
                                .shared
                                .lock()
                                .ok()
                                .and_then(|mut st| st.tile_textures.get(&(tx, ty, tz)).cloned());
                            if let Some(tex) = direct {
                                painter.image(tex.id(), tile_rect, full_uv, Color32::WHITE);
                                drawn += 1;
                            } else {
                                let fb = self.shared.lock().ok().and_then(|mut st| {
                                    st.load_tile_fallback(tx, ty, tz)
                                        .map(|(tex, uv)| (tex.id(), uv))
                                });
                                if let Some((tex_id, uv)) = fb {
                                    painter.image(tex_id, tile_rect, uv, Color32::WHITE);
                                    drawn += 1;
                                } else {
                                    painter.rect_filled(
                                        tile_rect,
                                        CornerRadius::ZERO,
                                        Color32::from_rgb(25, 30, 40),
                                    );
                                    missing += 1;
                                }
                                self.assets.request_tile(tx, ty, tz, &tile_base);
                            }
                        }
                    }
                }

                // Render anchors
                if self.show_anchors {
                    for a in &self.anchors_parent {
                        Self::paint_anchor(&painter, rect, a, left, top, s, true);
                    }
                    for a in &self.anchors_child {
                        Self::paint_anchor(&painter, rect, a, left, top, s, false);
                    }
                }

                // Render markers
                let mut hover_idx: Option<usize> = None;
                let mut hover_geometry: Option<(Pos2, f32)> = None;
                let hover_pos = ctx.input(|i| i.pointer.hover_pos());
                if self.show_markers {
                    let mut indices = Vec::new();
                    if let Some(index) = &self.marker_index {
                        index.query(left, top, right, bottom, &mut indices);
                    }
                    let mut filtered_indices = Vec::new();
                    for idx in indices {
                        let m = &self.markers[idx];
                        if !self.show_underground && m.underground {
                            continue;
                        }
                        if !self.visible_label_ids.contains(&m.label_id) {
                            continue;
                        }
                        if !self.visible_area_ids.contains(&m.area_id) {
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

                    for idx in filtered_indices {
                        let (lid, mx, my, ug) = {
                            let m = &self.markers[idx];
                            (m.label_id, m.x, m.y, m.underground)
                        };
                        let sx = rect.left() + ((mx - left) * s) as f32;
                        let sy = rect.top() + ((my - top) * s) as f32;
                        let in_render_bounds = sx >= rect.left() - 60.0
                            && sx <= rect.right() + 60.0
                            && sy >= rect.top() - 80.0
                            && sy <= rect.bottom() + 40.0;
                        let tex = if should_render_markers && in_render_bounds {
                            self.ensure_marker_texture(ctx, lid, icon_sz_i, ug)
                        } else {
                            None
                        };
                        let marker_size = tex
                            .as_ref()
                            .map(TextureHandle::resolution_vec2)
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
                        if let Some(tex) = tex {
                            let sz = tex.resolution_vec2();
                            let tip_y = if ug { 1.0 } else { MARKER_PIN_TIP_Y };
                            let m_rect = Rect::from_min_size(
                                Pos2::new(sx - sz.x * 0.5, sy - sz.y * tip_y),
                                sz,
                            );
                            painter.image(tex.id(), m_rect, full_uv, Color32::WHITE);
                        }
                    }
                } else {
                    self.visible_marker_count = 0;
                }
                self.hovered_marker_idx = hover_idx;

                if let Some(idx) = self.hovered_marker_idx {
                    let m = &self.markers[idx];
                    let sx = rect.left() + ((m.x - left) * s) as f32;
                    let sy = rect.top() + ((m.y - top) * s) as f32;
                    if let Some((center, radius)) = hover_geometry {
                        painter.circle_stroke(
                            center,
                            radius,
                            Stroke::new(2.0, Color32::WHITE),
                        );
                    }
                    let name = self
                        .label_map
                        .get(&m.label_id)
                        .map(|i| i.name.as_str())
                        .unwrap_or("Không rõ");
                    let mut tip = format!(
                        "Tên: {name}\nID: {}  ·  Label: {}\nPos: ({:.0}, {:.0})",
                        m.id, m.label_id, m.x, m.y
                    );
                    if m.underground {
                        tip.push_str("\nUnderground: True");
                    }
                    if let Some(fl) = &m.floor_id {
                        tip.push_str(&format!("\nFloor: {fl}"));
                    }
                    let tip_pos = Pos2::new(
                        (sx + 18.0).min(rect.right() - 210.0),
                        (sy - 30.0).max(rect.top() + 8.0),
                    );
                    let galley = painter.layout_no_wrap(
                        tip,
                        FontId::proportional(11.5),
                        Color32::WHITE,
                    );
                    let box_rect = Rect::from_min_size(tip_pos, galley.size() + Vec2::new(14.0, 10.0));
                    painter.rect(
                        box_rect,
                        CornerRadius::same(4),
                        Color32::from_rgba_unmultiplied(0, 0, 0, 225),
                        Stroke::new(1.0, Color32::from_rgb(120, 160, 220)),
                        egui::StrokeKind::Inside,
                    );
                    painter.galley(tip_pos + Vec2::new(7.0, 5.0), galley, Color32::WHITE);
                }

                // Render camera FOV cone + player beacon + yellow footprint ring
                let player_draw = self.shared.lock().ok().and_then(|st| {
                    st.player_pos
                        .map(|p| (p, st.player_footprint_r, st.camera_heading_rad))
                });
                if let Some(([px, py], footprint_r, target_cam_heading)) = player_draw {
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
                    let dt = ctx.input(|i| i.stable_dt);
                    let (cam_heading_rad, animating_cam) = step_heading_smooth(
                        &mut self.camera_heading_display,
                        target_cam_heading,
                        dt,
                    );
                    if target_cam_heading.is_some() || self.camera_heading_display.is_some() {
                        let fov_r = if r_fp >= 20.0 {
                            (r_fp * 0.86).clamp(36.0, 120.0)
                        } else {
                            36.0
                        };
                        draw_camera_fov_cone(&painter, pos_ui, cam_heading_rad, fov_r);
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
                    if animating_cam {
                        ctx.request_repaint();
                    }
                }

                // Bottom info bar
                let bar_rect = Rect::from_min_max(
                    Pos2::new(rect.left(), rect.bottom() - 44.0),
                    rect.max,
                );
                painter.rect_filled(
                    bar_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 190),
                );
                let mut l1 = format!(
                    "zoom {:.2} | tile_z {} [{}..{}] | drawn {} | missing {} | cache {} | pending {} | scan {:.1} Hz",
                    self.zoom,
                    tz,
                    self.meta.min_zoom,
                    self.meta.max_zoom,
                    drawn,
                    missing,
                    self.shared.lock().map(|g| g.tile_textures.len()).unwrap_or(0),
                    self.assets.pending_tiles.len(),
                    self.scan_hz,
                );
                if let Ok(st) = self.shared.lock() {
                    if let Some([px, py]) = st.player_pos {
                        l1.push_str(&format!(" | player ({px:.0}, {py:.0})"));
                    }
                }
                let l2 = format!(
                    "markers: {}/{} [H:{}]  anchors [K:{}]  [U:{}]  | R:refresh  Home:fit  L:live  F:follow  B:bong bóng  Ctrl+V:ảnh",
                    self.visible_marker_count,
                    self.markers.len(),
                    if self.show_markers { "ON" } else { "OFF" },
                    if self.show_anchors { "ON" } else { "OFF" },
                    if self.show_underground { "under" } else { "surface" },
                );
                painter.text(
                    Pos2::new(bar_rect.left() + 8.0, bar_rect.top() + 12.0),
                    Align2::LEFT_CENTER,
                    l1,
                    FontId::proportional(11.0),
                    Color32::WHITE,
                );
                painter.text(
                    Pos2::new(bar_rect.left() + 8.0, bar_rect.top() + 30.0),
                    Align2::LEFT_CENTER,
                    l2,
                    FontId::proportional(11.0),
                    Color32::from_rgb(160, 200, 255),
                );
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

    fn paint_anchor(
        painter: &egui::Painter,
        rect: Rect,
        a: &Anchor,
        left: f64,
        top: f64,
        s: f64,
        is_parent: bool,
    ) {
        let sx1 = rect.left() + ((a.l_x - left) * s) as f32;
        let sy1 = rect.top() + ((a.l_y - top) * s) as f32;
        let sx2 = rect.left() + ((a.r_x - left) * s) as f32;
        let sy2 = rect.top() + ((a.r_y - top) * s) as f32;
        if sx2 < rect.left() || sy2 < rect.top() || sx1 > rect.right() || sy1 > rect.bottom() {
            return;
        }
        let w_px = (sx2 - sx1).abs();
        let h_px = (sy2 - sy1).abs();
        let (size, color) = if is_parent {
            if w_px < 50.0 || h_px < 25.0 {
                return;
            }
            (
                (w_px.min(h_px) * 0.12).clamp(11.0, 28.0),
                Color32::from_rgba_unmultiplied(255, 235, 180, 245),
            )
        } else {
            if w_px < 70.0 || h_px < 30.0 {
                return;
            }
            (
                (w_px.min(h_px) * 0.18).clamp(9.0, 18.0),
                Color32::from_rgba_unmultiplied(215, 225, 250, 235),
            )
        };
        let center = Pos2::new((sx1 + sx2) * 0.5, (sy1 + sy2) * 0.5);
        let font = FontId::proportional(size);
        let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 220);
        for (dx, dy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5)] {
            painter.text(
                center + Vec2::new(dx, dy),
                Align2::CENTER_CENTER,
                &a.name,
                font.clone(),
                shadow,
            );
        }
        painter.text(center, Align2::CENTER_CENTER, &a.name, font, color);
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
            self.draw_sidebar(ui);
            self.draw_map_canvas(ui);
        }
        render_bubble_viewport(ui.ctx(), &self.shared);
    }

    fn on_exit(&mut self) {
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
            last_camera_heading_rad: None,
            last_anchor_ts: Instant::now(),
            odometry_streak: 0,
            lost_frames: 0,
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
                last_camera_heading_rad: None,
                last_anchor_ts: Instant::now(),
                odometry_streak: 0,
                lost_frames: 0,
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
        let fov_str = res
            .camera_heading_rad
            .map(|h| format!("{:.1}°", h.to_degrees()))
            .unwrap_or_else(|| "None".to_string());
        println!(
            "Sample global: z0=({:.2}, {:.2}), fov={}, warm median={:.2} ms, inliers={}",
            res.x_z0, res.y_z0, fov_str, med, res.inliers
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
}
