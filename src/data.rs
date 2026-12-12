use crate::config::{
    anchors_cache_path, appsample_tile_cache_dir, point_group_cache_path, point_images_cache_dir,
    underground_marker_path, underground_overlays_cache_dir, API_ANCHORS, API_INFO,
    API_POINT_GROUP, API_POINT_INFO, APPSAMPLE_TILE_BASE, CACHE_TTL_SECS, FALLBACK_MAX_Z,
    FALLBACK_MIN_Z, FALLBACK_TOTAL, FALLBACK_VERSION, MAP_ID, REFERER, TILE_BASE_FMT_PREFIX,
    UNDERGROUND_MARKER_URL, USER_AGENT,
};
use crossbeam_channel::{Receiver, Sender};
use eframe::egui::{self, ColorImage};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone)]
pub struct MapMeta {
    pub total_size: [f64; 2],
    pub origin: [f64; 2],
    pub version: String,
    pub min_zoom: i32,
    pub max_zoom: i32,
}

impl Default for MapMeta {
    fn default() -> Self {
        Self {
            total_size: FALLBACK_TOTAL,
            origin: [0.0, 0.0],
            version: FALLBACK_VERSION.to_string(),
            min_zoom: FALLBACK_MIN_Z,
            max_zoom: FALLBACK_MAX_Z,
        }
    }
}

impl MapMeta {
    pub fn tile_base(&self) -> String {
        format!("{}{}/{}/", TILE_BASE_FMT_PREFIX, MAP_ID, self.version)
    }
}

#[derive(Debug, Clone)]
pub struct Marker {
    pub id: i64,
    pub label_id: i64,
    pub x: f64,
    pub y: f64,
    pub area_id: i64,
    pub underground: bool,
    pub floor_id_num: Option<i64>,
    pub elevation: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndergroundFloor {
    pub floor_id: i64,
    pub group_id: i64,
    pub depth: u8,
    pub floor_name: String,
    pub floor_name_short: String,
    pub overlay_url: String,
    pub l_x: f64,
    pub l_y: f64,
    pub r_x: f64,
    pub r_y: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UndergroundData {
    pub floors: Vec<UndergroundFloor>,
    pub floor_depth_by_id: HashMap<i64, u8>,
    pub floor_name_by_id: HashMap<i64, String>,
    pub max_depth: u8,
}

pub fn underground_depth_label(depth: u8) -> String {
    if depth == 0 {
        "Tất cả".to_string()
    } else {
        format!("B{depth}")
    }
}

pub fn marker_matches_underground_filter(
    marker: &Marker,
    show_underground: bool,
    underground_depth: u8,
    floor_depth_by_id: &HashMap<i64, u8>,
) -> bool {
    if !show_underground {
        return !marker.underground;
    }
    if !marker.underground {
        return false;
    }
    if underground_depth == 0 {
        return true;
    }
    match marker
        .floor_id_num
        .and_then(|fid| floor_depth_by_id.get(&fid).copied())
    {
        Some(depth) => depth == underground_depth,
        None => underground_depth == 1,
    }
}

#[derive(Debug, Clone)]
pub struct PointInfo {
    #[allow(dead_code)]
    pub point_id: i64,
    pub content: String,
    pub img_url: String,
    pub last_update_time: String,
    pub elevation: Option<u8>,
}

pub fn point_info_url(point_id: i64) -> String {
    format!("{API_POINT_INFO}?map_id={MAP_ID}&point_id={point_id}&app_sn=ys_obc&lang=vi-vn")
}

pub fn elevation_label(code: u8) -> Option<&'static str> {
    match code {
        65 => Some("Thấp"),
        66 => Some("Trung bình"),
        67 => Some("Cao"),
        _ => None,
    }
}

pub fn sanitize_point_content(raw: &str) -> String {
    let normalized = raw
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("</p>", "\n")
        .replace("<p>", "");
    let mut out = String::with_capacity(normalized.len());
    let mut in_tag = false;
    for ch in normalized.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn fetch_point_info(point_id: i64) -> Result<PointInfo, String> {
    let client = build_http_client();
    let url = point_info_url(point_id);
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("Lỗi mạng: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let json: Value = resp.json().map_err(|e| format!("Lỗi JSON: {e}"))?;
    let retcode = json.get("retcode").and_then(|v| v.as_i64()).unwrap_or(-1);
    if retcode != 0 {
        let msg = json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("API lỗi");
        return Err(format!("API retcode {retcode}: {msg}"));
    }
    let data = json
        .get("data")
        .ok_or_else(|| "Thiếu trường data".to_string())?;
    let info = data
        .get("info")
        .ok_or_else(|| "Thiếu trường data.info".to_string())?;

    let raw_content = info.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let content = sanitize_point_content(raw_content);
    let img_url = info
        .get("img")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let last_update = data
        .get("last_update_time")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| info.get("ctime").and_then(|v| v.as_str()))
        .unwrap_or("")
        .trim()
        .to_string();

    let elevation = info
        .get("ext_attrs")
        .and_then(|v| v.as_str())
        .and_then(|s| serde_json::from_str::<HashMap<String, Value>>(s).ok())
        .and_then(|m| m.get("6").and_then(|v| v.as_u64()))
        .map(|v| v as u8);

    Ok(PointInfo {
        point_id,
        content,
        img_url,
        last_update_time: last_update,
        elevation,
    })
}

fn point_image_cache_path(url: &str) -> Option<PathBuf> {
    let clean = url.split('?').next().unwrap_or(url);
    let fname = clean.rsplit('/').next()?.trim();
    if fname.is_empty() {
        return None;
    }
    let safe: String = fname
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    Some(point_images_cache_dir().join(safe))
}

fn decode_point_image_bytes(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let max_dim = 1280u32;
    let img = if img.width() > max_dim || img.height() > max_dim {
        img.resize(max_dim, max_dim, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

pub fn fetch_or_load_point_image(url: &str) -> Result<ColorImage, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("URL ảnh rỗng".to_string());
    }
    let cache_path = point_image_cache_path(trimmed);
    if let Some(ref p) = cache_path {
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(p) {
                if let Some(ci) = decode_point_image_bytes(&bytes) {
                    return Ok(ci);
                }
            }
        }
    }

    let client = build_http_client();
    let resp = client
        .get(trimmed)
        .send()
        .map_err(|e| format!("Lỗi tải ảnh: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP ảnh {}", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| format!("Lỗi đọc ảnh: {e}"))?;
    let ci = decode_point_image_bytes(&bytes)
        .ok_or_else(|| "Không giải mã được định dạng ảnh".to_string())?;
    if let Some(ref p) = cache_path {
        write_atomic(p, &bytes);
    }
    Ok(ci)
}

/// Maps `spot_kinds.json` `area_id` values to human-readable region names.
pub fn area_name(area_id: i64) -> String {
    match area_id {
        1 => "Mondstadt".to_string(),
        2 => "Liyue".to_string(),
        3 => "Inazuma".to_string(),
        4 => "Sumeru".to_string(),
        8 => "Fontaine".to_string(),
        11 => "Natlan".to_string(),
        13 => "Nod-Krai".to_string(),
        16 => "Snezhnaya".to_string(),
        0 => "Khác".to_string(),
        other => format!("Vùng #{other}"),
    }
}

/// Sort key placing known nations in release order and `0` ("Khác") last.
pub fn area_sort_key(area_id: i64) -> (u8, i64) {
    match area_id {
        0 => (2, 0),
        id if id > 0 => (0, id),
        id => (1, id),
    }
}

/// Maps `spot_kinds.json` label `parent_id` values to Vietnamese category group titles.
#[allow(dead_code)]
pub fn parent_category_name(parent_id: Option<i64>) -> &'static str {
    match parent_id {
        Some(1) => "Điểm Dịch Chuyển & Bí Cảnh",
        Some(4) => "Thần Đồng & Thu Thập",
        Some(13) => "Rương Báu",
        Some(186) => "Giải Đố & Khám Phá",
        Some(10) => "Đặc Sản Địa Phương",
        Some(11) => "Khoáng Sản",
        Some(60) => "Nguyên Liệu & Thực Phẩm",
        Some(173) => "Gỗ",
        Some(50) => "Quái Vật & Thủ Lĩnh",
        Some(51) => "Nhiệm Vụ & Tương Tác",
        Some(232) => "Điểm Câu Cá",
        Some(273) => "Sinh Vật Hoang Dã",
        Some(426) => "Lối Vào & Địa Hình",
        None | Some(_) => "Điểm Khác",
    }
}

/// Sort key placing known parent categories in canonical UI order, unknown `Some(id)` next, and `None` last.
#[allow(dead_code)]
pub fn parent_category_sort_key(parent_id: Option<i64>) -> (u8, i64) {
    match parent_id {
        Some(1) => (0, 0),
        Some(4) => (0, 1),
        Some(13) => (0, 2),
        Some(186) => (0, 3),
        Some(10) => (0, 4),
        Some(11) => (0, 5),
        Some(60) => (0, 6),
        Some(173) => (0, 7),
        Some(50) => (0, 8),
        Some(51) => (0, 9),
        Some(232) => (0, 10),
        Some(273) => (0, 11),
        Some(426) => (0, 12),
        Some(id) => (1, id),
        None => (2, 0),
    }
}

pub struct MarkerIndex {
    cell: f64,
    grid: HashMap<(i32, i32), Vec<usize>>,
}

impl MarkerIndex {
    pub fn new(markers: &[Marker], cell: f64) -> Self {
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (idx, m) in markers.iter().enumerate() {
            let cx = (m.x / cell).floor() as i32;
            let cy = (m.y / cell).floor() as i32;
            grid.entry((cx, cy)).or_default().push(idx);
        }
        Self { cell, grid }
    }

    pub fn query(&self, x0: f64, y0: f64, x1: f64, y1: f64, out: &mut Vec<usize>) {
        out.clear();
        let cx0 = (x0 / self.cell).floor() as i32;
        let cy0 = (y0 / self.cell).floor() as i32;
        let cx1 = (x1 / self.cell).floor() as i32;
        let cy1 = (y1 / self.cell).floor() as i32;
        for cx in cx0..=cx1 {
            for cy in cy0..=cy1 {
                if let Some(indices) = self.grid.get(&(cx, cy)) {
                    out.extend_from_slice(indices);
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct LabelInfo {
    pub id: i64,
    pub name: String,
    pub icon_url: String,
    pub local_file: Option<PathBuf>,
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Anchor {
    #[serde(default, deserialize_with = "de_id_str")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub l_x: f64,
    #[serde(default)]
    pub l_y: f64,
    #[serde(default)]
    pub r_x: f64,
    #[serde(default)]
    pub r_y: f64,
    #[serde(default, deserialize_with = "de_id_str")]
    pub parent_id: String,
    #[serde(default)]
    pub children: Vec<Anchor>,
}

fn de_id_str<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Value::deserialize(deserializer)?;
    Ok(match v {
        Value::String(s) => s,
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    })
}

fn build_http_client() -> Client {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::REFERER,
        reqwest::header::HeaderValue::from_static(REFERER),
    );
    headers.insert(
        reqwest::header::USER_AGENT,
        reqwest::header::HeaderValue::from_static(USER_AGENT),
    );
    Client::builder()
        .default_headers(headers)
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub fn fetch_map_meta() -> MapMeta {
    let client = build_http_client();
    let resp = client
        .get(API_INFO)
        .query(&[
            ("map_id", MAP_ID.to_string()),
            ("app_sn", "ys_obc".to_string()),
            ("lang", "vi-vn".to_string()),
        ])
        .send();

    let r = match resp {
        Ok(r) => r,
        Err(e) => {
            crate::log_warn!("data", "fetch_map_meta lỗi mạng: {e}");
            return MapMeta::default();
        }
    };
    if !r.status().is_success() {
        crate::log_warn!("data", "fetch_map_meta HTTP {}", r.status());
    }
    let json = match r.json::<Value>() {
        Ok(v) => v,
        Err(e) => {
            crate::log_warn!("data", "fetch_map_meta lỗi parse JSON: {e}");
            return MapMeta::default();
        }
    };
    let Some(detail) = json
        .get("data")
        .and_then(|d| d.get("info"))
        .and_then(|i| i.get("detail_v2"))
    else {
        crate::log_warn!("data", "fetch_map_meta thiếu data.info.detail_v2");
        return MapMeta::default();
    };

    let total_size = detail
        .get("total_size")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() >= 2)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(FALLBACK_TOTAL[0]),
                a[1].as_f64().unwrap_or(FALLBACK_TOTAL[1]),
            ]
        })
        .unwrap_or(FALLBACK_TOTAL);

    let origin = detail
        .get("origin")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() >= 2)
        .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0)])
        .unwrap_or([0.0, 0.0]);

    let version = detail
        .get("map_version")
        .and_then(|v| v.as_str())
        .unwrap_or(FALLBACK_VERSION)
        .to_string();
    let min_zoom = detail
        .get("min_zoom")
        .and_then(|v| v.as_i64())
        .unwrap_or(FALLBACK_MIN_Z as i64) as i32;
    let max_zoom = detail
        .get("max_zoom")
        .and_then(|v| v.as_i64())
        .unwrap_or(FALLBACK_MAX_Z as i64) as i32;

    MapMeta {
        total_size,
        origin,
        version,
        min_zoom,
        max_zoom,
    }
}

pub fn fetch_anchors(force: bool) -> Vec<Anchor> {
    let cache_path = anchors_cache_path();
    if !force && cache_path.is_file() {
        if let Ok(meta) = std::fs::metadata(&cache_path) {
            if let Ok(modified) = meta.modified() {
                let age = SystemTime::now()
                    .duration_since(modified)
                    .unwrap_or(Duration::from_secs(CACHE_TTL_SECS + 1));
                if age.as_secs() < CACHE_TTL_SECS {
                    if let Ok(f) = File::open(&cache_path) {
                        let mut dec = GzDecoder::new(f);
                        let mut s = String::new();
                        if dec.read_to_string(&mut s).is_ok() {
                            if let Ok(anchors) = serde_json::from_str::<Vec<Anchor>>(&s) {
                                return anchors;
                            }
                        }
                    }
                }
            }
        }
    }

    let client = build_http_client();
    let resp = client
        .get(API_ANCHORS)
        .query(&[
            ("map_id", MAP_ID.to_string()),
            ("app_sn", "ys_obc".to_string()),
            ("lang", "vi-vn".to_string()),
        ])
        .send();

    match resp {
        Ok(r) => {
            if !r.status().is_success() {
                crate::log_warn!("data", "fetch_anchors HTTP {}", r.status());
            }
            match r.json::<Value>() {
                Ok(v) => {
                    let retcode = v.get("retcode").and_then(|c| c.as_i64());
                    if retcode == Some(0) {
                        if let Some(list) = v.get("data").and_then(|d| d.get("list")) {
                            match serde_json::from_value::<Vec<Anchor>>(list.clone()) {
                                Ok(anchors) => {
                                    if let Some(parent) = cache_path.parent() {
                                        let _ = std::fs::create_dir_all(parent);
                                    }
                                    match File::create(&cache_path) {
                                        Ok(f) => {
                                            let mut enc = GzEncoder::new(f, Compression::default());
                                            if let Ok(json) = serde_json::to_string(&anchors) {
                                                if let Err(e) = enc.write_all(json.as_bytes()) {
                                                    crate::log_warn!("data", "Lỗi ghi anchors cache: {e}");
                                                }
                                            }
                                        }
                                        Err(e) => crate::log_warn!("data", "Không tạo được anchors cache: {e}"),
                                    }
                                    return anchors;
                                }
                                Err(e) => crate::log_warn!("data", "fetch_anchors lỗi decode Anchor: {e}"),
                            }
                        } else {
                            crate::log_warn!("data", "fetch_anchors thiếu data.list");
                        }
                    } else {
                        crate::log_warn!("data", "fetch_anchors API retcode={retcode:?}");
                    }
                }
                Err(e) => crate::log_warn!("data", "fetch_anchors lỗi JSON: {e}"),
            }
        }
        Err(e) => crate::log_warn!("data", "fetch_anchors lỗi mạng: {e}"),
    }

    // Fallback to stale cache if offline
    if cache_path.is_file() {
        if let Ok(f) = File::open(&cache_path) {
            let mut dec = GzDecoder::new(f);
            let mut s = String::new();
            if dec.read_to_string(&mut s).is_ok() {
                if let Ok(anchors) = serde_json::from_str::<Vec<Anchor>>(&s) {
                    return anchors;
                }
            }
        }
    }

    Vec::new()
}

pub fn parse_underground_data(list: &[Value]) -> UndergroundData {
    let mut data = UndergroundData::default();
    for group in list {
        let group_id = group.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let Some(floors) = group.get("floors").and_then(|v| v.as_array()) else {
            continue;
        };
        for (idx, fl) in floors.iter().enumerate() {
            let Some(floor_id) = fl.get("id").and_then(|v| v.as_i64()) else {
                continue;
            };
            let depth = (idx + 1).min(255) as u8;
            data.max_depth = data.max_depth.max(depth);
            data.floor_depth_by_id.insert(floor_id, depth);

            let floor_name = fl
                .get("floor_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if !floor_name.is_empty() {
                data.floor_name_by_id.insert(floor_id, floor_name.clone());
            }

            let floor_name_short = fl
                .get("floor_name_short")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            let Some(overlay) = fl.get("overlay").filter(|v| v.is_object()) else {
                continue;
            };
            let url = overlay
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if url.is_empty() {
                continue;
            }
            let (Some(l_x), Some(l_y), Some(r_x), Some(r_y)) = (
                overlay.get("l_x").and_then(|v| v.as_f64()),
                overlay.get("l_y").and_then(|v| v.as_f64()),
                overlay.get("r_x").and_then(|v| v.as_f64()),
                overlay.get("r_y").and_then(|v| v.as_f64()),
            ) else {
                continue;
            };
            if r_x <= l_x || r_y <= l_y {
                continue;
            }

            data.floors.push(UndergroundFloor {
                floor_id,
                group_id,
                depth,
                floor_name,
                floor_name_short,
                overlay_url: url.to_string(),
                l_x,
                l_y,
                r_x,
                r_y,
            });
        }
    }
    data
}

pub fn fetch_underground_data(force: bool) -> UndergroundData {
    let cache_path = point_group_cache_path();
    if !force && cache_path.is_file() {
        if let Ok(meta) = std::fs::metadata(&cache_path) {
            if let Ok(modified) = meta.modified() {
                let age = SystemTime::now()
                    .duration_since(modified)
                    .unwrap_or(Duration::from_secs(CACHE_TTL_SECS + 1));
                if age.as_secs() < CACHE_TTL_SECS {
                    if let Ok(f) = File::open(&cache_path) {
                        let mut dec = GzDecoder::new(f);
                        let mut s = String::new();
                        if dec.read_to_string(&mut s).is_ok() {
                            if let Ok(ug) = serde_json::from_str::<UndergroundData>(&s) {
                                return ug;
                            }
                        }
                    }
                }
            }
        }
    }

    let client = build_http_client();
    let resp = client
        .get(API_POINT_GROUP)
        .query(&[
            ("map_id", MAP_ID.to_string()),
            ("app_sn", "ys_obc".to_string()),
            ("lang", "vi-vn".to_string()),
        ])
        .send();

    match resp {
        Ok(r) => {
            if !r.status().is_success() {
                crate::log_warn!("data", "fetch_underground_data HTTP {}", r.status());
            }
            match r.json::<Value>() {
                Ok(v) => {
                    let retcode = v.get("retcode").and_then(|c| c.as_i64());
                    if retcode == Some(0) {
                        if let Some(list) = v.get("data").and_then(|d| d.get("list")).and_then(|l| l.as_array()) {
                            let ug = parse_underground_data(list);
                            if let Some(parent) = cache_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            match File::create(&cache_path) {
                                Ok(f) => {
                                    let mut enc = GzEncoder::new(f, Compression::default());
                                    if let Ok(json) = serde_json::to_string(&ug) {
                                        if let Err(e) = enc.write_all(json.as_bytes()) {
                                            crate::log_warn!("data", "Lỗi ghi point_group cache: {e}");
                                        }
                                    }
                                }
                                Err(e) => crate::log_warn!("data", "Không tạo được point_group cache: {e}"),
                            }
                            return ug;
                        } else {
                            crate::log_warn!("data", "fetch_underground_data thiếu data.list");
                        }
                    } else {
                        crate::log_warn!("data", "fetch_underground_data API retcode={retcode:?}");
                    }
                }
                Err(e) => crate::log_warn!("data", "fetch_underground_data lỗi JSON: {e}"),
            }
        }
        Err(e) => crate::log_warn!("data", "fetch_underground_data lỗi mạng: {e}"),
    }

    if cache_path.is_file() {
        if let Ok(f) = File::open(&cache_path) {
            let mut dec = GzDecoder::new(f);
            let mut s = String::new();
            if dec.read_to_string(&mut s).is_ok() {
                if let Ok(ug) = serde_json::from_str::<UndergroundData>(&s) {
                    return ug;
                }
            }
        }
    }

    UndergroundData::default()
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SpotKindsRoot {
    Wrapped { data: SpotKindsData },
    Direct(SpotKindsData),
}

#[derive(Deserialize)]
struct SpotKindsData {
    #[serde(default)]
    label_list: Vec<RawLabel>,
    #[serde(default)]
    point_list: Vec<RawPoint>,
}

#[derive(Deserialize)]
struct RawLabel {
    id: Option<i64>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    parent_id: Option<i64>,
}

#[derive(Deserialize)]
struct RawPointGroup {
    #[serde(default, deserialize_with = "de_opt_i64_or_str")]
    floor_id: Option<i64>,
}

#[derive(Deserialize, Default)]
struct RawExtAttrsMap {
    #[serde(default, rename = "6")]
    elev: Option<u64>,
    #[serde(default, rename = "Underground", deserialize_with = "de_ug_flag")]
    underground_upper: bool,
    #[serde(default, deserialize_with = "de_ug_flag")]
    underground: bool,
}

#[derive(Deserialize)]
struct RawPoint {
    #[serde(default)]
    id: Option<i64>,
    label_id: Option<i64>,
    x_pos: Option<f64>,
    y_pos: Option<f64>,
    #[serde(default)]
    area_id: Option<i64>,
    #[serde(default)]
    display_state: Option<i64>,
    #[serde(default)]
    point_group: Option<RawPointGroup>,
    #[serde(default)]
    ext_attrs_map: Option<RawExtAttrsMap>,
    #[serde(default, rename = "Underground", deserialize_with = "de_ug_flag")]
    underground_upper: bool,
    #[serde(default, deserialize_with = "de_ug_flag")]
    underground: bool,
}

fn de_opt_i64_or_str<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Vis;
    impl<'de> serde::de::Visitor<'de> for Vis {
        type Value = Option<i64>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an optional integer or numeric string")
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: serde::Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(i64::try_from(v).ok())
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(v.trim().parse::<i64>().ok())
        }
    }
    deserializer.deserialize_option(Vis)
}

fn de_ug_flag<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Vis;
    impl<'de> serde::de::Visitor<'de> for Vis {
        type Value = bool;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a boolean or string flag")
        }
        fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
            Ok(v)
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(v.trim().eq_ignore_ascii_case("true"))
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(false)
        }
    }
    deserializer.deserialize_any(Vis)
}

pub fn load_spot_kinds(base_dir: &Path) -> Result<(Vec<Marker>, HashMap<i64, LabelInfo>), String> {
    let spot_path = base_dir.join("spot_kinds.json");
    let raw_bytes =
        std::fs::read(&spot_path).map_err(|e| format!("Không đọc được {}: {e}", spot_path.display()))?;
    let trimmed = if raw_bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &raw_bytes[3..]
    } else {
        &raw_bytes[..]
    };
    let parsed: SpotKindsRoot =
        serde_json::from_slice(trimmed).map_err(|e| format!("Lỗi parse spot_kinds.json: {e}"))?;
    drop(raw_bytes);
    let root = match parsed {
        SpotKindsRoot::Wrapped { data } | SpotKindsRoot::Direct(data) => data,
    };

    let icons_folder = base_dir.join("icons_data").join("icons");
    let mut local_files: HashMap<String, PathBuf> = HashMap::new();
    if let Ok(entries) = std::fs::read_dir(&icons_folder) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    let ext_low = ext.to_ascii_lowercase();
                    if matches!(ext_low.as_str(), "png" | "webp" | "jpg" | "jpeg") {
                        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                            local_files.insert(name.to_string(), p);
                        }
                    }
                }
            }
        }
    }

    let mut label_map: HashMap<i64, LabelInfo> = HashMap::with_capacity(root.label_list.len());
    for item in root.label_list {
        let Some(lid) = item.id else {
            continue;
        };
        let raw_url = item
            .icon
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(item.icon_url.as_deref())
            .unwrap_or("");
        if raw_url.is_empty() {
            continue;
        }
        let clean_url = raw_url.split('?').next().unwrap_or(raw_url).to_string();
        let filename = clean_url.rsplit('/').next().unwrap_or("");
        let local_file = local_files.get(filename).cloned();
        label_map.insert(
            lid,
            LabelInfo {
                id: lid,
                name: item.name,
                icon_url: clean_url,
                local_file,
                parent_id: item.parent_id,
            },
        );
    }

    let mut markers = Vec::with_capacity(root.point_list.len());
    for pt in root.point_list {
        if pt.display_state.unwrap_or(1) != 1 {
            continue;
        }
        let (Some(x), Some(y), Some(label_id)) = (pt.x_pos, pt.y_pos, pt.label_id) else {
            continue;
        };
        let floor_id_num = pt.point_group.as_ref().and_then(|pg| pg.floor_id);
        let ext_ug = pt
            .ext_attrs_map
            .as_ref()
            .is_some_and(|m| m.underground_upper || m.underground);
        let ug_flag = pt.underground_upper || pt.underground || ext_ug;
        let underground = ug_flag || pt.point_group.is_some();
        let elevation = pt
            .ext_attrs_map
            .as_ref()
            .and_then(|m| m.elev)
            .map(|v| v as u8);

        markers.push(Marker {
            id: pt.id.unwrap_or(0),
            label_id,
            x,
            y,
            area_id: pt.area_id.unwrap_or(0),
            underground,
            floor_id_num,
            elevation,
        });
    }

    Ok((markers, label_map))
}

pub fn decode_rgba_bytes(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

pub fn load_color_image_from_path(path: &Path) -> Option<ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    decode_rgba_bytes(&bytes)
}

pub fn load_or_fetch_underground_marker() -> Option<ColorImage> {
    let p = underground_marker_path();
    if p.is_file() {
        if let Some(img) = load_color_image_from_path(&p) {
            return Some(img);
        }
        crate::log_warn!("data", "File cache underground_marker.png lỗi decode, tải lại");
    }
    let client = build_http_client();
    match client.get(UNDERGROUND_MARKER_URL).send() {
        Ok(r) if r.status().is_success() => match r.bytes() {
            Ok(bytes) if bytes.len() > 50 => {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(&p, &bytes) {
                    crate::log_warn!("data", "Không lưu được underground_marker.png: {e}");
                }
                let decoded = decode_rgba_bytes(&bytes);
                if decoded.is_none() {
                    crate::log_warn!("data", "Không giải mã được underground_marker.png");
                }
                return decoded;
            }
            Ok(bytes) => {
                crate::log_warn!("data", "underground_marker.png quá nhỏ ({} bytes)", bytes.len());
            }
            Err(e) => crate::log_warn!("data", "Lỗi đọc bytes underground_marker: {e}"),
        },
        Ok(r) => crate::log_warn!("data", "Tải underground_marker HTTP {}", r.status()),
        Err(e) => crate::log_warn!("data", "Tải underground_marker lỗi mạng: {e}"),
    }
    None
}

pub fn tile_cache_path(tx: i32, ty: i32, tz: i32) -> PathBuf {
    appsample_tile_cache_dir()
        .join(tz.to_string())
        .join(format!("tile-{tx}_{ty}.jpg"))
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn write_atomic(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            crate::log_warn_throttled!("data", "mkdir_atomic", 10, "Không tạo được thư mục {}: {e}", parent.display());
            return;
        }
    }
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{n}.tmp"));
    match std::fs::write(&tmp, data) {
        Ok(()) => {
            if let Err(e) = std::fs::rename(&tmp, path) {
                let _ = std::fs::remove_file(&tmp);
                crate::log_warn_throttled!(
                    "data",
                    "rename_atomic",
                    10,
                    "Không đổi tên cache {} -> {}: {e}",
                    tmp.display(),
                    path.display()
                );
            }
        }
        Err(e) => {
            crate::log_warn_throttled!(
                "data",
                "write_atomic",
                10,
                "Không ghi được file tạm {}: {e}",
                tmp.display()
            );
        }
    }
}

fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn underground_overlay_cache_path(floor_id: i64, url: &str) -> PathBuf {
    underground_overlays_cache_dir().join(format!("{floor_id}_{:016x}.png", fnv1a_64(url)))
}

#[derive(Debug)]
pub enum AssetJob {
    Tile {
        tx: i32,
        ty: i32,
        tz: i32,
        url: String,
    },
    Icon {
        label_id: i64,
        url: String,
        save_path: PathBuf,
    },
    UndergroundOverlay {
        floor_id: i64,
        url: String,
    },
}

pub enum AssetResult {
    Tile {
        tx: i32,
        ty: i32,
        tz: i32,
        image: Option<ColorImage>,
    },
    Icon {
        label_id: i64,
        save_path: PathBuf,
        image: Option<ColorImage>,
    },
    UndergroundOverlay {
        floor_id: i64,
        image: Option<ColorImage>,
    },
}

pub struct AssetWorkerPool {
    job_tx: Sender<AssetJob>,
    pub res_rx: Receiver<AssetResult>,
    pub pending_tiles: HashSet<(i32, i32, i32)>,
    pub failed_tiles: HashSet<(i32, i32, i32)>,
    pub pending_icons: HashSet<i64>,
    pub failed_icons: HashSet<i64>,
    pub pending_overlays: HashSet<i64>,
    pub failed_overlays: HashSet<i64>,
}

impl AssetWorkerPool {
    pub fn start(ctx: egui::Context, workers: usize) -> Self {
        let (job_tx, job_rx) = crossbeam_channel::unbounded::<AssetJob>();
        let (res_tx, res_rx) = crossbeam_channel::unbounded::<AssetResult>();
        let shared_client = build_http_client();

        for _ in 0..workers.max(2) {
            let rx = job_rx.clone();
            let tx_out = res_tx.clone();
            let ctx_clone = ctx.clone();
            let client = shared_client.clone();
            std::thread::spawn(move || {
                while let Ok(job) = rx.recv() {
                    match job {
                        AssetJob::Tile { tx, ty, tz, url } => {
                            let cache_p = tile_cache_path(tx, ty, tz);
                            let mut image = if cache_p.is_file() {
                                load_color_image_from_path(&cache_p)
                            } else {
                                None
                            };
                            if image.is_none() {
                                match client.get(&url).send() {
                                    Ok(r) if r.status().is_success() => match r.bytes() {
                                        Ok(bytes) if bytes.len() > 100 => {
                                            if let Some(decoded) = decode_rgba_bytes(&bytes) {
                                                write_atomic(&cache_p, &bytes);
                                                image = Some(decoded);
                                            } else {
                                                crate::log_warn_throttled!(
                                                    "assets",
                                                    "tile_decode",
                                                    10,
                                                    "Lỗi giải mã tile z={tz} ({tx},{ty})"
                                                );
                                            }
                                        }
                                        Ok(bytes) => crate::log_warn_throttled!(
                                            "assets",
                                            "tile_size",
                                            10,
                                            "Tile z={tz} ({tx},{ty}) quá nhỏ ({} bytes)",
                                            bytes.len()
                                        ),
                                        Err(e) => crate::log_warn_throttled!(
                                            "assets",
                                            "tile_read",
                                            10,
                                            "Lỗi đọc tile z={tz} ({tx},{ty}): {e}"
                                        ),
                                    },
                                    Ok(r) if r.status().as_u16() != 404 => crate::log_warn_throttled!(
                                        "assets",
                                        "tile_http",
                                        10,
                                        "Tile z={tz} ({tx},{ty}) HTTP {}",
                                        r.status()
                                    ),
                                    Ok(_) => {}
                                    Err(e) => crate::log_warn_throttled!(
                                        "assets",
                                        "tile_net",
                                        10,
                                        "Lỗi tải tile z={tz} ({tx},{ty}): {e}"
                                    ),
                                }
                            }
                            let _ = tx_out.send(AssetResult::Tile { tx, ty, tz, image });
                            ctx_clone.request_repaint();
                        }
                        AssetJob::Icon {
                            label_id,
                            url,
                            save_path,
                        } => {
                            let mut image = if save_path.is_file() {
                                load_color_image_from_path(&save_path)
                            } else {
                                None
                            };
                            if image.is_none() && !url.is_empty() {
                                match client.get(&url).send() {
                                    Ok(r) if r.status().is_success() => match r.bytes() {
                                        Ok(bytes) if bytes.len() > 50 => {
                                            if let Some(decoded) = decode_rgba_bytes(&bytes) {
                                                write_atomic(&save_path, &bytes);
                                                image = Some(decoded);
                                            } else {
                                                crate::log_warn_throttled!(
                                                    "assets",
                                                    "icon_decode",
                                                    10,
                                                    "Lỗi giải mã icon label_id={label_id}"
                                                );
                                            }
                                        }
                                        Ok(_) => {}
                                        Err(e) => crate::log_warn_throttled!(
                                            "assets",
                                            "icon_read",
                                            10,
                                            "Lỗi đọc icon label_id={label_id}: {e}"
                                        ),
                                    },
                                    Ok(r) => crate::log_warn_throttled!(
                                        "assets",
                                        "icon_http",
                                        10,
                                        "Icon label_id={label_id} HTTP {}",
                                        r.status()
                                    ),
                                    Err(e) => crate::log_warn_throttled!(
                                        "assets",
                                        "icon_net",
                                        10,
                                        "Lỗi tải icon label_id={label_id}: {e}"
                                    ),
                                }
                            }
                            let _ = tx_out.send(AssetResult::Icon {
                                label_id,
                                save_path,
                                image,
                            });
                            ctx_clone.request_repaint();
                        }
                        AssetJob::UndergroundOverlay { floor_id, url } => {
                            let cache_p = underground_overlay_cache_path(floor_id, &url);
                            let mut image = if cache_p.is_file() {
                                load_color_image_from_path(&cache_p)
                            } else {
                                None
                            };
                            if image.is_none() && !url.is_empty() {
                                match client.get(&url).send() {
                                    Ok(r) if r.status().is_success() => match r.bytes() {
                                        Ok(bytes) if bytes.len() > 100 => {
                                            if let Some(decoded) = decode_rgba_bytes(&bytes) {
                                                write_atomic(&cache_p, &bytes);
                                                image = Some(decoded);
                                            } else {
                                                crate::log_warn_throttled!(
                                                    "assets",
                                                    "ug_decode",
                                                    10,
                                                    "Lỗi giải mã overlay floor_id={floor_id}"
                                                );
                                            }
                                        }
                                        Ok(_) => {}
                                        Err(e) => crate::log_warn_throttled!(
                                            "assets",
                                            "ug_read",
                                            10,
                                            "Lỗi đọc overlay floor_id={floor_id}: {e}"
                                        ),
                                    },
                                    Ok(r) => crate::log_warn_throttled!(
                                        "assets",
                                        "ug_http",
                                        10,
                                        "Overlay floor_id={floor_id} HTTP {}",
                                        r.status()
                                    ),
                                    Err(e) => crate::log_warn_throttled!(
                                        "assets",
                                        "ug_net",
                                        10,
                                        "Lỗi tải overlay floor_id={floor_id}: {e}"
                                    ),
                                }
                            }
                            let _ = tx_out.send(AssetResult::UndergroundOverlay { floor_id, image });
                            ctx_clone.request_repaint();
                        }
                    }
                }
            });
        }

        Self {
            job_tx,
            res_rx,
            pending_tiles: HashSet::new(),
            failed_tiles: HashSet::new(),
            pending_icons: HashSet::new(),
            failed_icons: HashSet::new(),
            pending_overlays: HashSet::new(),
            failed_overlays: HashSet::new(),
        }
    }

    pub fn request_tile(&mut self, tx: i32, ty: i32, tz: i32, _tile_base: &str) {
        let key = (tx, ty, tz);
        if self.pending_tiles.contains(&key) || self.failed_tiles.contains(&key) {
            return;
        }
        let url = format!("{APPSAMPLE_TILE_BASE}{tz}/tile-{tx}_{ty}.jpg");
        self.pending_tiles.insert(key);
        let _ = self.job_tx.send(AssetJob::Tile { tx, ty, tz, url });
    }

    pub fn request_icon(&mut self, label_id: i64, url: String, save_path: PathBuf) {
        if self.pending_icons.contains(&label_id) || self.failed_icons.contains(&label_id) {
            return;
        }
        self.pending_icons.insert(label_id);
        let _ = self.job_tx.send(AssetJob::Icon {
            label_id,
            url,
            save_path,
        });
    }

    pub fn request_underground_overlay(&mut self, floor_id: i64, url: &str) {
        if self.pending_overlays.contains(&floor_id) || self.failed_overlays.contains(&floor_id) {
            return;
        }
        self.pending_overlays.insert(floor_id);
        let _ = self.job_tx.send(AssetJob::UndergroundOverlay {
            floor_id,
            url: url.to_string(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_category_names_match_spec() {
        assert_eq!(parent_category_name(Some(1)), "Điểm Dịch Chuyển & Bí Cảnh");
        assert_eq!(parent_category_name(Some(4)), "Thần Đồng & Thu Thập");
        assert_eq!(parent_category_name(Some(13)), "Rương Báu");
        assert_eq!(parent_category_name(Some(186)), "Giải Đố & Khám Phá");
        assert_eq!(parent_category_name(Some(10)), "Đặc Sản Địa Phương");
        assert_eq!(parent_category_name(Some(11)), "Khoáng Sản");
        assert_eq!(parent_category_name(Some(60)), "Nguyên Liệu & Thực Phẩm");
        assert_eq!(parent_category_name(Some(173)), "Gỗ");
        assert_eq!(parent_category_name(Some(50)), "Quái Vật & Thủ Lĩnh");
        assert_eq!(parent_category_name(Some(51)), "Nhiệm Vụ & Tương Tác");
        assert_eq!(parent_category_name(Some(232)), "Điểm Câu Cá");
        assert_eq!(parent_category_name(Some(273)), "Sinh Vật Hoang Dã");
        assert_eq!(parent_category_name(Some(426)), "Lối Vào & Địa Hình");
        assert_eq!(parent_category_name(Some(9999)), "Điểm Khác");
        assert_eq!(parent_category_name(None), "Điểm Khác");
    }

    #[test]
    fn parent_category_sort_key_orders_known_then_unknown_then_none() {
        let mut keys = vec![
            None,
            Some(999),
            Some(426),
            Some(1),
            Some(50),
            Some(10),
            Some(4),
            Some(186),
            Some(13),
            Some(11),
            Some(60),
            Some(173),
            Some(51),
            Some(232),
            Some(273),
            Some(500),
        ];
        keys.sort_by_key(|id| parent_category_sort_key(*id));
        assert_eq!(
            keys,
            vec![
                Some(1),
                Some(4),
                Some(13),
                Some(186),
                Some(10),
                Some(11),
                Some(60),
                Some(173),
                Some(50),
                Some(51),
                Some(232),
                Some(273),
                Some(426),
                Some(500),
                Some(999),
                None,
            ]
        );
    }

    #[test]
    fn point_info_helpers_format_url_elevation_and_content() {
        assert_eq!(
            point_info_url(163),
            "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc/v1/map/point/info?map_id=2&point_id=163&app_sn=ys_obc&lang=vi-vn"
        );
        assert_eq!(elevation_label(65), Some("Thấp"));
        assert_eq!(elevation_label(66), Some("Trung bình"));
        assert_eq!(elevation_label(67), Some("Cao"));
        assert_eq!(elevation_label(99), None);
        assert_eq!(
            sanitize_point_content("<p>Dòng 1<br/>Dòng 2</p><p><b>Dòng 3</b></p>"),
            "Dòng 1\nDòng 2\nDòng 3"
        );
    }

    #[test]
    fn underground_data_parses_depths_and_filters_markers() {
        let raw: Vec<Value> = serde_json::from_str(
            r#"[
                {
                    "id": 248,
                    "floors": [
                        {
                            "id": 372,
                            "floor_name": "Ga Tàu Bỏ Hoang_B1",
                            "floor_name_short": "",
                            "overlay": {
                                "url": "https://example.com/b1.png",
                                "l_x": -3944.5, "l_y": -7382.0,
                                "r_x": -3195.5, "r_y": -6774.0
                            }
                        },
                        {
                            "id": 373,
                            "floor_name": "Ga Tàu Bỏ Hoang_B2",
                            "floor_name_short": "B2",
                            "overlay": {
                                "url": "https://example.com/b2.png",
                                "l_x": -3722.0, "l_y": -7240.0,
                                "r_x": -3324.0, "r_y": -6858.0
                            }
                        }
                    ]
                }
            ]"#,
        )
        .unwrap();
        let ug = parse_underground_data(&raw);
        assert_eq!(ug.max_depth, 2);
        assert_eq!(ug.floors.len(), 2);
        assert_eq!(ug.floor_depth_by_id.get(&372), Some(&1));
        assert_eq!(ug.floor_depth_by_id.get(&373), Some(&2));
        assert_eq!(
            ug.floor_name_by_id.get(&373).map(String::as_str),
            Some("Ga Tàu Bỏ Hoang_B2")
        );

        let surface = Marker {
            id: 1,
            label_id: 1,
            x: 0.0,
            y: 0.0,
            area_id: 1,
            underground: false,
            floor_id_num: None,
            elevation: None,
        };
        let b1 = Marker {
            id: 2,
            underground: true,
            floor_id_num: Some(372),
            ..surface.clone()
        };
        let b2 = Marker {
            id: 3,
            underground: true,
            floor_id_num: Some(373),
            ..surface.clone()
        };

        // Underground OFF: only surface
        assert!(marker_matches_underground_filter(&surface, false, 1, &ug.floor_depth_by_id));
        assert!(!marker_matches_underground_filter(&b1, false, 1, &ug.floor_depth_by_id));
        assert!(!marker_matches_underground_filter(&b2, false, 1, &ug.floor_depth_by_id));

        // Underground ON, depth 1: only b1 (surface hidden)
        assert!(!marker_matches_underground_filter(&surface, true, 1, &ug.floor_depth_by_id));
        assert!(marker_matches_underground_filter(&b1, true, 1, &ug.floor_depth_by_id));
        assert!(!marker_matches_underground_filter(&b2, true, 1, &ug.floor_depth_by_id));

        // Underground ON, depth 2: only b2 (surface hidden)
        assert!(!marker_matches_underground_filter(&surface, true, 2, &ug.floor_depth_by_id));
        assert!(!marker_matches_underground_filter(&b1, true, 2, &ug.floor_depth_by_id));
        assert!(marker_matches_underground_filter(&b2, true, 2, &ug.floor_depth_by_id));

        // Underground ON, depth 0 (All): b1 + b2 (surface hidden)
        assert!(!marker_matches_underground_filter(&surface, true, 0, &ug.floor_depth_by_id));
        assert!(marker_matches_underground_filter(&b1, true, 0, &ug.floor_depth_by_id));
        assert!(marker_matches_underground_filter(&b2, true, 0, &ug.floor_depth_by_id));
    }

    #[test]
    fn map_meta_and_area_helpers_work_across_all_nations() {
        let meta = MapMeta::default();
        assert!(meta.tile_base().contains(&meta.version));
        assert_eq!(area_name(1), "Mondstadt");
        assert_eq!(area_name(2), "Liyue");
        assert_eq!(area_name(3), "Inazuma");
        assert_eq!(area_name(4), "Sumeru");
        assert_eq!(area_name(8), "Fontaine");
        assert_eq!(area_name(11), "Natlan");
        assert_eq!(area_name(13), "Nod-Krai");
        assert_eq!(area_name(16), "Snezhnaya");
        assert_eq!(area_name(0), "Khác");
        assert_eq!(area_name(999), "Vùng #999");

        assert!(area_sort_key(1) < area_sort_key(16));
        assert!(area_sort_key(16) < area_sort_key(-1));
        assert!(area_sort_key(-1) < area_sort_key(0));
    }

    #[test]
    fn marker_index_queries_boundaries_negative_coords_and_clears_out() {
        let markers = vec![
            Marker {
                id: 1,
                label_id: 10,
                x: -600.0,
                y: -100.0,
                area_id: 1,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
            Marker {
                id: 2,
                label_id: 10,
                x: 512.0,
                y: 512.0,
                area_id: 1,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
        ];
        let idx = MarkerIndex::new(&markers, 512.0);
        let mut out = vec![999];
        idx.query(-700.0, -200.0, -500.0, 0.0, &mut out);
        assert_eq!(out, vec![0]);

        idx.query(512.0, 512.0, 512.0, 512.0, &mut out);
        assert_eq!(out, vec![1]);

        idx.query(5000.0, 5000.0, 6000.0, 6000.0, &mut out);
        assert!(out.is_empty());

        let empty_idx = MarkerIndex::new(&[], 512.0);
        empty_idx.query(-1000.0, -1000.0, 1000.0, 1000.0, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn load_spot_kinds_parses_bom_wrapped_direct_and_icons() {
        let base = std::env::temp_dir().join(format!("teyvat_spot_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let icons_dir = base.join("icons_data").join("icons");
        std::fs::create_dir_all(&icons_dir).unwrap();
        std::fs::write(icons_dir.join("icon_a.png"), b"fake_png").unwrap();

        let wrapped_json = r#"{
            "data": {
                "label_list": [
                    {"id": 10, "name": "Hạt giống", "icon": "https://cdn.example.com/icon_a.png?v=1", "parent_id": 4},
                    {"id": 11, "name": "Bỏ qua không icon", "icon": ""},
                    {"id": 12, "name": "Icon URL", "icon_url": "https://cdn.example.com/icon_b.webp"}
                ],
                "point_list": [
                    {"id": 101, "label_id": 10, "x_pos": 100.5, "y_pos": -20.5, "area_id": 1, "display_state": 1, "point_group": {"floor_id": "332"}, "ext_attrs_map": {"6": 67}},
                    {"id": 102, "label_id": 12, "x_pos": 200.0, "y_pos": 300.0, "area_id": 2, "display_state": 1, "Underground": "true"},
                    {"id": 103, "label_id": 10, "x_pos": 50.0, "y_pos": 60.0, "display_state": 0},
                    {"id": 104, "label_id": 10, "y_pos": 60.0}
                ]
            }
        }"#;
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice(wrapped_json.as_bytes());
        std::fs::write(base.join("spot_kinds.json"), &with_bom).unwrap();

        let (markers, labels) = load_spot_kinds(&base).unwrap();
        assert_eq!(labels.len(), 2);
        assert!(labels[&10].local_file.is_some());
        assert!(labels[&12].local_file.is_none());
        assert_eq!(markers.len(), 2);
        assert_eq!(markers[0].id, 101);
        assert!(markers[0].underground);
        assert_eq!(markers[0].floor_id_num, Some(332));
        assert_eq!(markers[0].elevation, Some(67));
        assert!(markers[1].underground);
        assert_eq!(markers[1].floor_id_num, None);

        // Direct format + invalid JSON error
        let direct_json = r#"{"label_list": [], "point_list": [{"id": 1, "label_id": 1, "x_pos": 1.0, "y_pos": 2.0}]}"#;
        std::fs::write(base.join("spot_kinds.json"), direct_json).unwrap();
        let (dm, dl) = load_spot_kinds(&base).unwrap();
        assert_eq!(dm.len(), 1);
        assert!(dl.is_empty());

        std::fs::write(base.join("spot_kinds.json"), b"{bad").unwrap();
        assert!(load_spot_kinds(&base).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn decode_image_helpers_and_cache_paths_handle_valid_and_invalid() {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
        let mut png_bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();

        let decoded = decode_rgba_bytes(&png_bytes).expect("valid png");
        assert_eq!(decoded.resolution(), [4, 4]);
        let pt_decoded = decode_point_image_bytes(&png_bytes).expect("valid point png");
        assert_eq!(pt_decoded.resolution(), [4, 4]);

        assert!(decode_rgba_bytes(b"corrupt").is_none());
        assert!(decode_point_image_bytes(b"").is_none());

        assert!(point_image_cache_path("").is_none());
        let p = point_image_cache_path("https://cdn.example.com/a/b/img 1.png?token=xyz").unwrap();
        assert_eq!(p.file_name().unwrap().to_str().unwrap(), "img_1.png");

        assert_eq!(
            underground_overlay_cache_path(78, "https://a.com/x.png"),
            underground_overlay_cache_path(78, "https://a.com/x.png")
        );
        assert_ne!(
            underground_overlay_cache_path(78, "https://a.com/x.png"),
            underground_overlay_cache_path(78, "https://a.com/y.png")
        );
        assert!(tile_cache_path(16, 16, 12)
            .to_string_lossy()
            .ends_with("tile-16_16.jpg"));
    }

    #[test]
    fn parse_underground_data_skips_invalid_overlays_and_bounds() {
        let list = vec![serde_json::json!({
            "id": 10,
            "floors": [
                {"floor_name": "Missing id"},
                {"id": 1, "floor_name": "No overlay"},
                {"id": 2, "floor_name": "Empty url", "overlay": {"url": "  ", "l_x": 0.0, "l_y": 0.0, "r_x": 10.0, "r_y": 10.0}},
                {"id": 3, "floor_name": "Inverted", "overlay": {"url": "https://x.png", "l_x": 10.0, "l_y": 0.0, "r_x": 5.0, "r_y": 10.0}},
                {"id": 4, "floor_name": "Valid", "overlay": {"url": "https://ok.png", "l_x": 0.0, "l_y": 0.0, "r_x": 100.0, "r_y": 100.0}}
            ]
        })];
        let ug = parse_underground_data(&list);
        assert_eq!(ug.floors.len(), 1);
        assert_eq!(ug.floors[0].floor_id, 4);
        assert_eq!(ug.max_depth, 5);
    }
}
