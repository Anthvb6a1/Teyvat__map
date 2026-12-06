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
}
