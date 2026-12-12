use crate::route::{
    DEFAULT_ROUTE_NODE_COUNT, DEFAULT_TELEPORT_COST, MAX_ROUTE_NODE_COUNT, MAX_TELEPORT_COST,
    MIN_ROUTE_NODE_COUNT,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAP_ID: i32 = 2;
pub const TILE_SIZE: i32 = 256;
pub const TILE_FORMAT: &str = "webp";
pub const LOCATOR_Z0_TILE_OFFSET_PX: f64 = 16.0 * 256.0; // 4096.0 px
pub const DEFAULT_MAP_ORIGIN: [f64; 2] = [24207.0, 16411.0];

pub const API_BASE: &str = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc";
pub const API_INFO: &str = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v1/map/info";
pub const API_ANCHORS: &str = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v1/map/map_anchor/list";
pub const API_POINT_INFO: &str = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v1/map/point/info";
pub const API_POINT_GROUP: &str = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v2/map/point_group";
pub const TILE_BASE_FMT_PREFIX: &str = "https://act-webstatic.hoyoverse.com/map_manage/map/";
pub const APPSAMPLE_VERSION: &str = "v72-rc1";
pub const APPSAMPLE_TILE_BASE: &str = "https://game-cdn.appsample.com/gim/map-teyvat/v72-rc1/";
pub const APPSAMPLE_MIN_Z: i32 = 10;
pub const APPSAMPLE_MAX_Z: i32 = 15;
pub const APPSAMPLE_Z15_SCALE_X: f64 = 0.49981408;
pub const APPSAMPLE_Z15_SCALE_Y: f64 = 0.49977256;
pub const APPSAMPLE_ORIGIN_MX: f64 = -6087.4400;
pub const APPSAMPLE_ORIGIN_MY: f64 = 2320.8329;
struct RegionOffset {
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    dx: f64,
    dy: f64,
}

// AppSample v72-rc1 pulls outlying island regions closer to the mainland than HoYoLab coordinates.
pub const APPSAMPLE_INAZUMA_OFFSET_X: f64 = -2202.9;
pub const APPSAMPLE_INAZUMA_OFFSET_Y: f64 = 0.6;
pub const APPSAMPLE_EASYBREEZE_OFFSET_X: f64 = 2000.7;
pub const APPSAMPLE_EASYBREEZE_OFFSET_Y: f64 = 0.1;

const APPSAMPLE_REGION_OFFSETS: &[RegionOffset] = &[
    // Inazuma (Watatsumi, Yashiori, Kannazuka, Narukami, Seirai, Tsurumi)
    RegionOffset {
        min_x: -1200.0,
        max_x: 5500.0,
        min_y: 3600.0,
        max_y: 10500.0,
        dx: APPSAMPLE_INAZUMA_OFFSET_X,
        dy: APPSAMPLE_INAZUMA_OFFSET_Y,
    },
    // Khu Nghỉ Dưỡng Nhàn Nhã (Easybreeze Holiday Resort, Natlan 5.8)
    RegionOffset {
        min_x: -17500.0,
        max_x: -13200.0,
        min_y: -500.0,
        max_y: 3500.0,
        dx: APPSAMPLE_EASYBREEZE_OFFSET_X,
        dy: APPSAMPLE_EASYBREEZE_OFFSET_Y,
    },
];

#[inline]
fn region_offset_for_hoyolab_xy(x: f64, y: f64) -> (f64, f64) {
    for r in APPSAMPLE_REGION_OFFSETS {
        if (r.min_x..=r.max_x).contains(&x) && (r.min_y..=r.max_y).contains(&y) {
            return (r.dx, r.dy);
        }
    }
    (0.0, 0.0)
}

#[inline]
pub fn hoyolab_xy_to_display_xy(xy: [f64; 2]) -> [f64; 2] {
    let (dx, dy) = region_offset_for_hoyolab_xy(xy[0], xy[1]);
    [xy[0] + dx, xy[1] + dy]
}

#[inline]
pub fn hoyolab_box_to_display_box(l_x: f64, l_y: f64, r_x: f64, r_y: f64) -> (f64, f64, f64, f64) {
    let (dx, dy) = region_offset_for_hoyolab_xy((l_x + r_x) * 0.5, (l_y + r_y) * 0.5);
    (l_x + dx, l_y + dy, r_x + dx, r_y + dy)
}
pub const UNDERGROUND_MARKER_URL: &str =
    "https://webstatic.hoyoverse.com/upload/static-resource/2022/12/29/65eebf6b7a8b5f4a86302f4c0ac9deca_5775722703419134293.png";

pub const REFERER: &str = "https://act.hoyolab.com/";
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0 Safari/537.36";

pub const FALLBACK_VERSION: &str = "bd70cde160dbd523926208d9fa8961a1";
pub const FALLBACK_TOTAL: [f64; 2] = [16384.0, 16384.0];
pub const FALLBACK_MIN_Z: i32 = -6;
pub const FALLBACK_MAX_Z: i32 = 0;

pub const CACHE_TTL_SECS: u64 = 24 * 3600;
pub const MARKER_SCALE: f32 = 0.85;
pub const MARKER_PIN_TIP_Y: f32 = 0.97;
pub const MARKER_PIN_ICON_CENTER_Y: f32 = 0.38;
pub const MARKER_PIN_ICON_SCALE: f32 = 0.52;
pub const UNDERGROUND_MARKER_ICON_CENTER_Y: f32 = 0.45;
pub const UNDERGROUND_MARKER_ICON_SCALE: f32 = 0.50;

pub const DEFAULT_SCAN_HZ: f32 = 4.0;
pub const MIN_SCAN_HZ: f32 = 0.5;
pub const MAX_SCAN_HZ: f32 = 15.0;
pub const DEFAULT_BUBBLE_SIZE: f32 = 220.0;

fn default_true() -> bool {
    true
}

fn default_scan_hz() -> f32 {
    DEFAULT_SCAN_HZ
}

fn default_bubble_size() -> f32 {
    DEFAULT_BUBBLE_SIZE
}

fn default_underground_depth() -> u8 {
    1
}

fn default_route_node_count() -> usize {
    DEFAULT_ROUTE_NODE_COUNT
}

fn default_route_teleport_cost() -> f64 {
    DEFAULT_TELEPORT_COST
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSettings {
    #[serde(default = "default_true")]
    pub show_markers: bool,
    #[serde(default)]
    pub show_underground: bool,
    #[serde(default = "default_underground_depth")]
    pub underground_depth: u8,
    #[serde(default = "default_true")]
    pub show_anchors: bool,
    #[serde(default = "default_true")]
    pub follow_player: bool,
    #[serde(default = "default_true")]
    pub auto_bubble: bool,
    #[serde(default = "default_bubble_size")]
    pub bubble_size: f32,
    #[serde(default)]
    pub bubble_pos: Option<[f32; 2]>,
    #[serde(default = "default_scan_hz")]
    pub scan_hz: f32,
    #[serde(default)]
    pub zoom: Option<f64>,
    #[serde(default)]
    pub center: Option<[f64; 2]>,
    #[serde(default)]
    pub window: Option<[f32; 4]>,
    #[serde(default)]
    pub visible_label_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub visible_area_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub filter_search: String,
    #[serde(default = "default_true")]
    pub sidebar_open: bool,
    #[serde(default)]
    pub show_debug_hud: bool,
    #[serde(default = "default_true")]
    pub show_pinned_markers: bool,
    #[serde(default)]
    pub pinned_marker_ids: Vec<i64>,
    #[serde(default = "default_route_node_count")]
    pub route_node_count: usize,
    #[serde(default)]
    pub route_label_ids: Vec<i64>,
    #[serde(default = "default_true")]
    pub route_use_teleports: bool,
    #[serde(default = "default_true")]
    pub route_use_statues: bool,
    #[serde(default = "default_route_teleport_cost")]
    pub route_teleport_cost: f64,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            show_markers: true,
            show_underground: false,
            underground_depth: 1,
            show_anchors: true,
            follow_player: true,
            auto_bubble: true,
            bubble_size: DEFAULT_BUBBLE_SIZE,
            bubble_pos: None,
            scan_hz: DEFAULT_SCAN_HZ,
            zoom: None,
            center: None,
            window: None,
            visible_label_ids: None,
            visible_area_ids: None,
            filter_search: String::new(),
            sidebar_open: true,
            show_debug_hud: false,
            show_pinned_markers: true,
            pinned_marker_ids: Vec::new(),
            route_node_count: DEFAULT_ROUTE_NODE_COUNT,
            route_label_ids: Vec::new(),
            route_use_teleports: true,
            route_use_statues: true,
            route_teleport_cost: DEFAULT_TELEPORT_COST,
            extra: serde_json::Map::new(),
        }
    }
}

impl UserSettings {
    pub fn normalized(mut self) -> Self {
        if !self.scan_hz.is_finite() {
            self.scan_hz = DEFAULT_SCAN_HZ;
        }
        self.scan_hz = self.scan_hz.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
        if !self.bubble_size.is_finite() {
            self.bubble_size = DEFAULT_BUBBLE_SIZE;
        }
        self.bubble_size = self.bubble_size.clamp(140.0, 360.0);
        if self.underground_depth > 6 {
            self.underground_depth = 1;
        }
        self.route_node_count = self
            .route_node_count
            .clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT);
        if !self.route_teleport_cost.is_finite() {
            self.route_teleport_cost = DEFAULT_TELEPORT_COST;
        }
        self.route_teleport_cost = self.route_teleport_cost.clamp(0.0, MAX_TELEPORT_COST);
        self
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn cache_root() -> PathBuf {
    home_dir().join(".cache").join("teyvat_map")
}

pub fn tile_cache_dir() -> PathBuf {
    cache_root().join(MAP_ID.to_string())
}

pub fn appsample_tile_cache_dir() -> PathBuf {
    cache_root().join("tiles_appsample").join(APPSAMPLE_VERSION)
}

pub fn anchors_cache_path() -> PathBuf {
    cache_root().join("anchors_cache.json.gz")
}

pub fn underground_marker_path() -> PathBuf {
    cache_root().join("underground_marker.png")
}

pub fn user_settings_path() -> PathBuf {
    cache_root().join("user_settings.json")
}

pub fn hoyolab_auth_path() -> PathBuf {
    cache_root().join("hoyolab_auth.json")
}

pub fn hoyomap_marks_cache_path() -> PathBuf {
    cache_root().join("hoyomap_marks.json.gz")
}

pub fn point_images_cache_dir() -> PathBuf {
    cache_root().join("point_images")
}

pub fn point_group_cache_path() -> PathBuf {
    cache_root().join("point_group_cache.json.gz")
}

pub fn underground_overlays_cache_dir() -> PathBuf {
    cache_root().join("underground_overlays")
}

pub fn default_cache_index_dir() -> PathBuf {
    cache_root().join("locator_index")
}

pub fn log_dir() -> PathBuf {
    cache_root().join("logs")
}

pub fn log_file_path() -> PathBuf {
    log_dir().join("teyvat_map.log")
}

pub fn base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..4 {
            if let Some(dir) = cur {
                if dir.join("spot_kinds.json").is_file() || dir.join("icons_data").is_dir() {
                    return dir;
                }
                cur = dir.parent().map(|p| p.to_path_buf());
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("spot_kinds.json").is_file() || cwd.join("icons_data").is_dir() {
            return cwd;
        }
    }
    let fallback = PathBuf::from(r"D:\Teyvat__map");
    if fallback.exists() {
        return fallback;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn has_valid_index(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let has_meta = dir.join("index_meta.npz").is_file();
    let has_map = dir.join("map_z1_gray.npy").is_file();
    let has_flann = dir.join("flann_rs.index").is_file() || dir.join("flann.index").is_file();
    has_meta && has_map && has_flann
}

pub fn resolve_index_dir(explicit: Option<&Path>, app_base: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = explicit {
        candidates.push(dir.to_path_buf());
    }
    if let Some(env_dir) = std::env::var_os("TEYVAT_LOCATOR_INDEX_DIR") {
        candidates.push(PathBuf::from(env_dir));
    }
    if let Some(base) = app_base {
        candidates.push(base.join("locator_index"));
    }
    candidates.push(default_cache_index_dir());

    candidates.into_iter().find(|p| has_valid_index(p))
}

pub fn load_user_settings_from(path: &Path) -> UserSettings {
    match std::fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<UserSettings>(&raw) {
            Ok(s) => s.normalized(),
            Err(e) => {
                crate::log_warn!(
                    "config",
                    "Không parse được settings tại {}: {e} (dùng mặc định)",
                    path.display()
                );
                UserSettings::default()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => UserSettings::default(),
        Err(e) => {
            crate::log_warn!(
                "config",
                "Không đọc được settings tại {}: {e}",
                path.display()
            );
            UserSettings::default()
        }
    }
}

pub fn save_user_settings_to(path: &Path, settings: &UserSettings) {
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            crate::log_error!(
                "config",
                "Không tạo được thư mục settings {}: {e}",
                parent.display()
            );
            return;
        }
    }
    let normalized = settings.clone().normalized();
    match serde_json::to_string_pretty(&normalized) {
        Ok(json) => {
            let tmp = path.with_extension("json.tmp");
            if let Err(e) = std::fs::write(&tmp, json.as_bytes()) {
                crate::log_warn!(
                    "config",
                    "Ghi file tạm settings {} thất bại: {e}, thử ghi trực tiếp",
                    tmp.display()
                );
                if let Err(e2) = std::fs::write(path, json.as_bytes()) {
                    crate::log_error!(
                        "config",
                        "Ghi settings {} thất bại: {e2}",
                        path.display()
                    );
                }
            } else if let Err(e) = std::fs::rename(&tmp, path) {
                crate::log_warn!(
                    "config",
                    "Đổi tên {} -> {} thất bại: {e}",
                    tmp.display(),
                    path.display()
                );
                if let Err(e2) = std::fs::write(path, json.as_bytes()) {
                    crate::log_error!(
                        "config",
                        "Fallback ghi settings {} thất bại: {e2}",
                        path.display()
                    );
                }
            }
        }
        Err(e) => {
            crate::log_error!("config", "Lỗi serialize settings: {e}");
        }
    }
}

pub fn load_user_settings() -> UserSettings {
    load_user_settings_from(&user_settings_path())
}

pub fn save_user_settings(settings: &UserSettings) {
    save_user_settings_to(&user_settings_path(), settings);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_preserves_scan_hz_and_extra() {
        let tmp = std::env::temp_dir().join("teyvat_cfg_unit_test.json");
        let raw = r#"{"scan_hz": 12.5, "auto_bubble": false, "bubble_size": 280, "custom_key": "keep_me"}"#;
        std::fs::write(&tmp, raw).unwrap();
        let loaded = load_user_settings_from(&tmp);
        assert!((loaded.scan_hz - 12.5).abs() < 1e-4);
        assert!(!loaded.auto_bubble);
        assert!((loaded.bubble_size - 280.0).abs() < 1e-4);
        assert_eq!(loaded.extra.get("custom_key").and_then(|v| v.as_str()), Some("keep_me"));

        save_user_settings_to(&tmp, &loaded);
        let reloaded = load_user_settings_from(&tmp);
        assert_eq!(reloaded.extra.get("custom_key").and_then(|v| v.as_str()), Some("keep_me"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn settings_clamps_scan_hz() {
        let mut s = UserSettings::default();
        s.scan_hz = 999.0;
        assert!((s.clone().normalized().scan_hz - MAX_SCAN_HZ).abs() < 1e-4);
        s.scan_hz = 0.01;
        assert!((s.normalized().scan_hz - MIN_SCAN_HZ).abs() < 1e-4);
    }

    #[test]
    fn old_json_defaults_sidebar_open_and_debug_hud() {
        let legacy_json = r#"{"show_markers": true, "scan_hz": 4.0}"#;
        let parsed: UserSettings = serde_json::from_str(legacy_json).unwrap();
        assert!(parsed.sidebar_open);
        assert!(!parsed.show_debug_hud);
        assert!(parsed.show_pinned_markers);
        assert!(parsed.pinned_marker_ids.is_empty());
        assert!(parsed.route_use_teleports);
        assert!(parsed.route_use_statues);
        assert!((parsed.route_teleport_cost - DEFAULT_TELEPORT_COST).abs() < 1e-6);

        let tmp = std::env::temp_dir().join("teyvat_pinned_roundtrip_test.json");
        let mut with_pins = UserSettings::default();
        with_pins.show_pinned_markers = false;
        with_pins.pinned_marker_ids = vec![163, 100810];
        with_pins.route_use_teleports = false;
        with_pins.route_use_statues = true;
        with_pins.route_teleport_cost = 95.0;
        save_user_settings_to(&tmp, &with_pins);
        let reloaded = load_user_settings_from(&tmp);
        let _ = std::fs::remove_file(&tmp);
        assert!(!reloaded.show_pinned_markers);
        assert_eq!(reloaded.pinned_marker_ids, vec![163, 100810]);
        assert!(!reloaded.route_use_teleports);
        assert!(reloaded.route_use_statues);
        assert!((reloaded.route_teleport_cost - 95.0).abs() < 1e-6);
    }

    #[test]
    fn region_offsets_apply_only_to_shifted_island_regions() {
        // Inazuma islands shift west to match AppSample v72-rc1
        let narukami = hoyolab_xy_to_display_xy([3512.0, 4935.0]);
        assert!((narukami[0] - (3512.0 + APPSAMPLE_INAZUMA_OFFSET_X)).abs() < 1e-6);
        assert!((narukami[1] - (4935.0 + APPSAMPLE_INAZUMA_OFFSET_Y)).abs() < 1e-6);

        let watatsumi = hoyolab_xy_to_display_xy([71.0, 6124.0]);
        assert!((watatsumi[0] - (71.0 + APPSAMPLE_INAZUMA_OFFSET_X)).abs() < 1e-6);

        let (lx, ly, rx, ry) = hoyolab_box_to_display_box(2630.0, 4043.0, 4394.0, 5827.0);
        assert!((rx - lx - (4394.0 - 2630.0)).abs() < 1e-6);
        assert!((ry - ly - (5827.0 - 4043.0)).abs() < 1e-6);
        assert!((lx - (2630.0 + APPSAMPLE_INAZUMA_OFFSET_X)).abs() < 1e-6);

        // Easybreeze Holiday Resort (Natlan 5.8) shifts east to match AppSample v72-rc1
        let resort = hoyolab_xy_to_display_xy([-15214.0, 1517.0]);
        assert!((resort[0] - (-15214.0 + APPSAMPLE_EASYBREEZE_OFFSET_X)).abs() < 1e-6);
        assert!((resort[1] - (1517.0 + APPSAMPLE_EASYBREEZE_OFFSET_Y)).abs() < 1e-6);

        let (elx, ely, erx, ery) = hoyolab_box_to_display_box(-16094.0, 572.0, -14334.0, 2462.0);
        assert!((erx - elx - (-14334.0 - -16094.0)).abs() < 1e-6);
        assert!((ery - ely - (2462.0 - 572.0)).abs() < 1e-6);
        assert!((elx - (-16094.0 + APPSAMPLE_EASYBREEZE_OFFSET_X)).abs() < 1e-6);

        // Mainland (Liyue / Chasm / Sumeru / Mondstadt / Nod-Krai / Natlan mainland) stays untouched
        assert_eq!(hoyolab_xy_to_display_xy([-521.0, 2822.0]), [-521.0, 2822.0]);
        assert_eq!(hoyolab_xy_to_display_xy([-2963.0, 3788.0]), [-2963.0, 3788.0]);
        assert_eq!(hoyolab_xy_to_display_xy([1400.0, -800.0]), [1400.0, -800.0]);
        assert_eq!(hoyolab_xy_to_display_xy([-11490.0, 355.0]), [-11490.0, 355.0]);
        assert_eq!(hoyolab_xy_to_display_xy([-12715.5, 6044.0]), [-12715.5, 6044.0]);
        assert_eq!(
            hoyolab_box_to_display_box(-1384.0, 2359.0, 342.0, 3285.0),
            (-1384.0, 2359.0, 342.0, 3285.0)
        );
    }

    #[test]
    fn region_offset_boundaries_are_inclusive_and_exact() {
        // Inazuma box edges: x in [-1200, 5500], y in [3600, 10500]
        let edge_in = hoyolab_xy_to_display_xy([-1200.0, 3600.0]);
        assert!((edge_in[0] - (-1200.0 + APPSAMPLE_INAZUMA_OFFSET_X)).abs() < 1e-6);
        let edge_out = hoyolab_xy_to_display_xy([-1200.1, 3600.0]);
        assert_eq!(edge_out, [-1200.1, 3600.0]);

        // Easybreeze box edges: x in [-17500, -13200], y in [-500, 3500]
        let eb_in = hoyolab_xy_to_display_xy([-13200.0, 3500.0]);
        assert!((eb_in[0] - (-13200.0 + APPSAMPLE_EASYBREEZE_OFFSET_X)).abs() < 1e-6);
        let eb_out = hoyolab_xy_to_display_xy([-13199.9, 3500.0]);
        assert_eq!(eb_out, [-13199.9, 3500.0]);
    }

    #[test]
    fn settings_normalized_clamps_all_fields_and_sanitizes_nan() {
        let s = UserSettings {
            scan_hz: f32::NAN,
            bubble_size: f32::INFINITY,
            underground_depth: 99,
            route_node_count: 0,
            route_teleport_cost: f64::NAN,
            ..Default::default()
        }
        .normalized();
        assert!((s.scan_hz - DEFAULT_SCAN_HZ).abs() < 1e-6);
        assert!((s.bubble_size - DEFAULT_BUBBLE_SIZE).abs() < 1e-6);
        assert_eq!(s.underground_depth, 1);
        assert_eq!(s.route_node_count, MIN_ROUTE_NODE_COUNT);
        assert!((s.route_teleport_cost - DEFAULT_TELEPORT_COST).abs() < 1e-6);

        let clamped = UserSettings {
            scan_hz: -10.0,
            bubble_size: 999.0,
            underground_depth: 6,
            route_node_count: 9999,
            route_teleport_cost: 9999.0,
            ..Default::default()
        }
        .normalized();
        assert!((clamped.scan_hz - MIN_SCAN_HZ).abs() < 1e-6);
        assert!((clamped.bubble_size - 360.0).abs() < 1e-6);
        assert_eq!(clamped.underground_depth, 6);
        assert_eq!(clamped.route_node_count, MAX_ROUTE_NODE_COUNT);
        assert!((clamped.route_teleport_cost - MAX_TELEPORT_COST).abs() < 1e-6);
    }

    #[test]
    fn load_user_settings_handles_missing_and_corrupt_files() {
        let base = std::env::temp_dir().join(format!("teyvat_cfg_err_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let missing = base.join("does_not_exist.json");
        let def = load_user_settings_from(&missing);
        assert!((def.scan_hz - DEFAULT_SCAN_HZ).abs() < 1e-6);
        assert!(def.show_markers);

        let corrupt = base.join("corrupt.json");
        std::fs::write(&corrupt, b"{not valid json!!!").unwrap();
        let fallback = load_user_settings_from(&corrupt);
        assert!((fallback.scan_hz - DEFAULT_SCAN_HZ).abs() < 1e-6);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn has_valid_index_and_resolve_index_dir_prioritize_explicit() {
        let base = std::env::temp_dir().join(format!("teyvat_idx_resolve_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let explicit = base.join("explicit_idx");
        let app_base = base.join("app_base");
        let app_idx = app_base.join("locator_index");
        std::fs::create_dir_all(&explicit).unwrap();
        std::fs::create_dir_all(&app_idx).unwrap();

        assert!(!has_valid_index(&explicit));
        std::fs::write(explicit.join("index_meta.npz"), b"x").unwrap();
        std::fs::write(explicit.join("map_z1_gray.npy"), b"y").unwrap();
        assert!(!has_valid_index(&explicit));
        std::fs::write(explicit.join("flann_rs.index"), b"z").unwrap();
        assert!(has_valid_index(&explicit));

        std::fs::write(app_idx.join("index_meta.npz"), b"x").unwrap();
        std::fs::write(app_idx.join("map_z1_gray.npy"), b"y").unwrap();
        std::fs::write(app_idx.join("flann.index"), b"z").unwrap();
        assert!(has_valid_index(&app_idx));

        assert_eq!(
            resolve_index_dir(Some(&explicit), Some(&app_base)),
            Some(explicit.clone())
        );
        let invalid = base.join("missing");
        assert_eq!(
            resolve_index_dir(Some(&invalid), Some(&app_base)),
            Some(app_idx)
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
