use crate::config::{hoyolab_auth_path, hoyomap_marks_cache_path, USER_AGENT};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const HOYOLAB_MARK_LIST_URL: &str =
    "https://sg-public-api.hoyolab.com/common/map_user/ys_obc/v1/map/point/mark_map_point_list?map_id=2&app_sn=ys_obc&lang=vi-vn";
pub const HOYOLAB_ORIGIN: &str = "https://act.hoyolab.com";
pub const HOYOLAB_REFERER: &str = "https://act.hoyolab.com/";
pub const HOYOLAB_MAP_VERSION: &str = "4.5";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HoyomapMarkRecord {
    pub point_id: i64,
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub map_id: i64,
    #[serde(default)]
    pub label_id: i64,
    #[serde(default)]
    pub fresh_end_time: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HoyomapMarksCache {
    #[serde(default)]
    pub synced_at_unix: u64,
    #[serde(default)]
    pub records: Vec<HoyomapMarkRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HoyolabAuthConfig {
    #[serde(default)]
    pub cookie: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoyomapSyncError {
    MissingCookie,
    AuthExpired(String),
    Api { retcode: i64, message: String },
    Network(String),
    InvalidResponse(String),
}

impl std::fmt::Display for HoyomapSyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingCookie => write!(f, "Chưa cấu hình Cookie HoYoLAB."),
            Self::AuthExpired(msg) => write!(
                f,
                "Cookie HoYoLAB đã hết hạn hoặc không hợp lệ ({msg}). Hãy dán lại Cookie mới."
            ),
            Self::Api { retcode, message } => {
                write!(f, "HoYoMap API lỗi (retcode {retcode}): {message}")
            }
            Self::Network(msg) => write!(f, "Lỗi kết nối HoYoMap: {msg}"),
            Self::InvalidResponse(msg) => write!(f, "Phản hồi HoYoMap không hợp lệ: {msg}"),
        }
    }
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn strip_quotes(s: &str) -> &str {
    let trimmed = s.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('\'') && trimmed.ends_with('\''))
            || (trimmed.starts_with('"') && trimmed.ends_with('"')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

/// Extract quoted argument following a flag like `-b '...'`, `--cookie "..."`, or `-H 'cookie: ...'`.
fn extract_flag_arg(input: &str, flag: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(rel) = input[search_from..].find(flag) {
        let idx = search_from + rel;
        let before_ok = idx == 0
            || input[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace());
        let after_idx = idx + flag.len();
        let after_ok = input[after_idx..]
            .chars()
            .next()
            .is_some_and(|c| c.is_whitespace() || c == '=');
        if before_ok && after_ok {
            let mut rest = input[after_idx..].trim_start();
            if let Some(after_eq) = rest.strip_prefix('=') {
                rest = after_eq.trim_start();
            }
            if let Some(first) = rest.chars().next() {
                if first == '\'' || first == '"' {
                    let quote = first;
                    let inner = &rest[quote.len_utf8()..];
                    if let Some(end) = inner.find(quote) {
                        return Some(inner[..end].to_string());
                    }
                } else {
                    let token: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
                    if !token.is_empty() {
                        return Some(token);
                    }
                }
            }
        }
        search_from = after_idx;
    }
    None
}

fn extract_cookie_header_from_curl(input: &str) -> Option<String> {
    // Handle Chrome Copy as cURL (bash/cmd): `-b '...'`, `--cookie '...'`, `-H 'cookie: ...'`
    for flag in ["-b", "--cookie"] {
        if let Some(val) = extract_flag_arg(input, flag) {
            let cleaned = strip_cookie_prefix(&val);
            if cleaned.contains('=') {
                return Some(cleaned);
            }
        }
    }
    for flag in ["-H", "--header"] {
        let mut search_from = 0usize;
        while let Some(rel) = input[search_from..].find(flag) {
            let idx = search_from + rel;
            let after = idx + flag.len();
            if let Some(header_val) = extract_flag_arg(&input[idx..], flag) {
                if let Some((name, value)) = header_val.split_once(':') {
                    if name.trim().eq_ignore_ascii_case("cookie") {
                        let cleaned = value.trim().to_string();
                        if cleaned.contains('=') {
                            return Some(cleaned);
                        }
                    }
                }
            }
            search_from = after;
        }
    }
    None
}

fn strip_cookie_prefix(raw: &str) -> String {
    let trimmed = strip_quotes(raw).trim();
    if let Some((prefix, rest)) = trimmed.split_once(':') {
        if prefix.trim().eq_ignore_ascii_case("cookie") {
            return rest.trim().to_string();
        }
    }
    trimmed.to_string()
}

fn unescape_cmd_curl(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '^' {
            match chars.peek().copied() {
                Some('\r') => {
                    chars.next();
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    out.push(' ');
                }
                Some('\n') => {
                    chars.next();
                    out.push(' ');
                }
                Some(next) => {
                    chars.next();
                    out.push(next);
                }
                None => {}
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parses either a raw cookie string, a `Cookie: ...` header line, or Chrome `Copy as cURL` text.
pub fn extract_cookie_from_input(raw: &str) -> Result<String, String> {
    let pre = if raw.contains("^\"") || raw.contains("^\r\n") || raw.contains("^\n") {
        unescape_cmd_curl(raw)
    } else {
        raw.to_string()
    };
    let normalized = pre
        .replace("\\\r\n", " ")
        .replace("\\\n", " ")
        .replace('\r', " ")
        .replace('\n', " ");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Err("Chưa nhập chuỗi Cookie hoặc cURL.".to_string());
    }

    let candidate = if trimmed.starts_with("curl ")
        || trimmed.starts_with("curl.exe ")
        || trimmed.contains(" -b ")
        || trimmed.contains(" --cookie ")
        || trimmed.contains(" -H ")
        || trimmed.contains(" --header ")
    {
        extract_cookie_header_from_curl(trimmed).unwrap_or_else(|| strip_cookie_prefix(trimmed))
    } else {
        strip_cookie_prefix(trimmed)
    };

    let candidate = candidate.trim().trim_end_matches(';').trim().to_string();
    let has_valid_pair = candidate.split(';').any(|part| {
        if let Some((k, v)) = part.split_once('=') {
            let kt = k.trim();
            !kt.is_empty()
                && !kt.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '^')
                && !v.trim().is_empty()
        } else {
            false
        }
    });
    if !has_valid_pair {
        return Err(
            "Không tìm thấy cặp Cookie hợp lệ (dạng key=value; ... hoặc Copy as cURL).".to_string(),
        );
    }
    Ok(candidate)
}

/// Returns a safe summary listing only key count and presence of known auth keys (no values).
pub fn mask_cookie_summary(cookie: &str) -> String {
    let keys: Vec<&str> = cookie
        .split(';')
        .filter_map(|part| part.split_once('=').map(|(k, _)| k.trim()))
        .filter(|k| !k.is_empty())
        .collect();
    if keys.is_empty() {
        return "Cookie trống".to_string();
    }
    let has_token = keys
        .iter()
        .any(|k| matches!(*k, "ltoken_v2" | "cookie_token_v2" | "ltoken" | "cookie_token"));
    if has_token {
        format!("Đã lưu Cookie ({} khóa, có token đăng nhập)", keys.len())
    } else {
        format!("Đã lưu Cookie ({} khóa)", keys.len())
    }
}

pub fn load_hoyolab_auth_from(path: &Path) -> HoyolabAuthConfig {
    match std::fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<HoyolabAuthConfig>(&raw).unwrap_or_default(),
        Err(_) => HoyolabAuthConfig::default(),
    }
}

pub fn save_hoyolab_auth_to(path: &Path, auth: &HoyolabAuthConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Không tạo được thư mục lưu auth: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(auth).map_err(|e| format!("Lỗi serialize auth: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, json.as_bytes()).is_ok() && std::fs::rename(&tmp, path).is_ok() {
        return Ok(());
    }
    std::fs::write(path, json.as_bytes()).map_err(|e| format!("Không ghi được file auth: {e}"))
}

pub fn clear_hoyolab_auth_at(path: &Path) {
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
}

pub fn load_hoyolab_auth() -> HoyolabAuthConfig {
    load_hoyolab_auth_from(&hoyolab_auth_path())
}

pub fn save_hoyolab_auth(auth: &HoyolabAuthConfig) -> Result<(), String> {
    save_hoyolab_auth_to(&hoyolab_auth_path(), auth)
}

pub fn clear_hoyolab_auth() {
    clear_hoyolab_auth_at(&hoyolab_auth_path());
}

pub fn load_hoyomap_marks_cache_from(path: &Path) -> Option<HoyomapMarksCache> {
    let f = File::open(path).ok()?;
    let mut gz = GzDecoder::new(f);
    let mut raw = String::new();
    gz.read_to_string(&mut raw).ok()?;
    serde_json::from_str::<HoyomapMarksCache>(&raw).ok()
}

pub fn save_hoyomap_marks_cache_to(path: &Path, cache: &HoyomapMarksCache) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Không tạo được thư mục cache HoYoMap: {e}"))?;
    }
    let json = serde_json::to_vec(cache)
        .map_err(|e| format!("Lỗi serialize cache HoYoMap: {e}"))?;
    let tmp = path.with_extension("json.gz.tmp");
    let write_gz = |target: &Path| -> Result<(), String> {
        let f = File::create(target).map_err(|e| format!("Không tạo được file cache: {e}"))?;
        let mut gz = GzEncoder::new(f, Compression::fast());
        gz.write_all(&json)
            .map_err(|e| format!("Lỗi ghi nén cache HoYoMap: {e}"))?;
        gz.finish()
            .map_err(|e| format!("Lỗi hoàn tất nén cache HoYoMap: {e}"))?;
        Ok(())
    };
    if write_gz(&tmp).is_ok() && std::fs::rename(&tmp, path).is_ok() {
        return Ok(());
    }
    write_gz(path)
}

pub fn load_hoyomap_marks_cache() -> Option<HoyomapMarksCache> {
    load_hoyomap_marks_cache_from(&hoyomap_marks_cache_path())
}

pub fn save_hoyomap_marks_cache(cache: &HoyomapMarksCache) -> Result<(), String> {
    save_hoyomap_marks_cache_to(&hoyomap_marks_cache_path(), cache)
}

pub fn parse_hoyomap_marks_response(
    status: u16,
    body: &str,
    synced_at_unix: u64,
) -> Result<HoyomapMarksCache, HoyomapSyncError> {
    if status == 401 || status == 403 {
        return Err(HoyomapSyncError::AuthExpired(format!("HTTP {status}")));
    }
    if !(200..300).contains(&status) {
        return Err(HoyomapSyncError::Network(format!("HTTP {status}")));
    }
    let json: Value = serde_json::from_str(body)
        .map_err(|e| HoyomapSyncError::InvalidResponse(format!("JSON lỗi: {e}")))?;
    let retcode = json.get("retcode").and_then(|v| v.as_i64()).unwrap_or(-1);
    let message = json
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("API lỗi")
        .to_string();

    if retcode != 0 {
        if matches!(retcode, -100 | -2004 | -10001) {
            return Err(HoyomapSyncError::AuthExpired(format!(
                "retcode {retcode}: {message}"
            )));
        }
        return Err(HoyomapSyncError::Api { retcode, message });
    }

    let list_val = json
        .get("data")
        .and_then(|d| d.get("list"))
        .ok_or_else(|| HoyomapSyncError::InvalidResponse("Thiếu trường data.list".to_string()))?;

    let records: Vec<HoyomapMarkRecord> = serde_json::from_value(list_val.clone())
        .map_err(|e| HoyomapSyncError::InvalidResponse(format!("Lỗi parse data.list: {e}")))?;

    Ok(HoyomapMarksCache {
        synced_at_unix,
        records,
    })
}

pub fn fetch_hoyomap_marks(cookie: &str) -> Result<HoyomapMarksCache, HoyomapSyncError> {
    let trimmed = cookie.trim();
    if trimmed.is_empty() {
        return Err(HoyomapSyncError::MissingCookie);
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| HoyomapSyncError::Network(format!("Không khởi tạo được HTTP client: {e}")))?;

    let resp = client
        .get(HOYOLAB_MARK_LIST_URL)
        .header("Accept", "application/json, text/plain, */*")
        .header("Referer", HOYOLAB_REFERER)
        .header("Origin", HOYOLAB_ORIGIN)
        .header("x-rpc-map_version", HOYOLAB_MAP_VERSION)
        .header("x-rpc-lrsag", "")
        .header("Cookie", trimmed)
        .send()
        .map_err(|e| HoyomapSyncError::Network(e.to_string()))?;

    let status = resp.status().as_u16();
    let body = resp
        .text()
        .map_err(|e| HoyomapSyncError::Network(format!("Đọc phản hồi thất bại: {e}")))?;

    parse_hoyomap_marks_response(status, &body, unix_now_secs())
}

/// 1-way additive merge: preserves all existing local pins and adds every web `point_id`.
/// Returns how many new point IDs were added locally.
pub fn merge_hoyomap_marks(pinned: &mut HashSet<i64>, records: &[HoyomapMarkRecord]) -> usize {
    let mut newly_added = 0usize;
    for rec in records {
        if rec.point_id > 0 && pinned.insert(rec.point_id) {
            newly_added += 1;
        }
    }
    newly_added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_cookie_supports_raw_header_and_curl() {
        let raw = "ltuid_v2=12345; ltoken_v2=abcXYZ; cookie_token_v2=tok999";
        assert_eq!(extract_cookie_from_input(raw).unwrap(), raw);

        let with_prefix = "Cookie: ltuid_v2=12345; ltoken_v2=abcXYZ";
        assert_eq!(
            extract_cookie_from_input(with_prefix).unwrap(),
            "ltuid_v2=12345; ltoken_v2=abcXYZ"
        );

        let curl_bash = r#"curl 'https://sg-public-api.hoyolab.com/common/map_user/ys_obc/v1/map/point/mark_map_point_list?map_id=2' \
  -H 'accept: application/json' \
  -b 'ltuid_v2=12345; ltoken_v2=secret_tok; cookie_token_v2=ctok' \
  -H 'x-rpc-map_version: 4.5'"#;
        assert_eq!(
            extract_cookie_from_input(curl_bash).unwrap(),
            "ltuid_v2=12345; ltoken_v2=secret_tok; cookie_token_v2=ctok"
        );

        let curl_header = r#"curl "https://sg-public-api.hoyolab.com/..." -H "Cookie: ltuid_v2=99; ltoken_v2=xyz""#;
        assert_eq!(
            extract_cookie_from_input(curl_header).unwrap(),
            "ltuid_v2=99; ltoken_v2=xyz"
        );

        let curl_cmd = "curl ^\"https://sg-public-api.hoyolab.com/common/map_user/ys_obc/v1/map/point/mark_map_point_list?map_id=2^&app_sn=ys_obc^\" ^\r\n  -H ^\"accept: application/json^\" ^\r\n  -b ^\"ltuid_v2=777; ltoken_v2=cmd_secret; cookie_token_v2=ctok2^\"";
        assert_eq!(
            extract_cookie_from_input(curl_cmd).unwrap(),
            "ltuid_v2=777; ltoken_v2=cmd_secret; cookie_token_v2=ctok2"
        );

        assert!(extract_cookie_from_input("").is_err());
        assert!(extract_cookie_from_input("https://act.hoyolab.com/").is_err());
    }

    #[test]
    fn parse_response_handles_success_and_auth_errors() {
        let ok_body = r#"{
            "retcode": 0,
            "message": "OK",
            "data": {
                "list": [
                    {"point_id": 348, "map_id": 2, "id": 905121, "fresh_end_time": 2288912640, "label_id": 29},
                    {"point_id": 106308, "map_id": 2, "id": 46955298, "fresh_end_time": 2288912640, "label_id": 12}
                ]
            }
        }"#;
        let parsed = parse_hoyomap_marks_response(200, ok_body, 1700000000).unwrap();
        assert_eq!(parsed.synced_at_unix, 1700000000);
        assert_eq!(parsed.records.len(), 2);
        assert_eq!(parsed.records[0].point_id, 348);
        assert_eq!(parsed.records[1].id, 46955298);

        let expired_body = r#"{"retcode": -100, "message": "Please log in", "data": null}"#;
        let err = parse_hoyomap_marks_response(200, expired_body, 1700000000).unwrap_err();
        assert!(matches!(err, HoyomapSyncError::AuthExpired(_)));

        let need_login_body =
            r#"{"retcode": -2004, "message": "Cần đăng nhập trước", "data": null}"#;
        let err2 = parse_hoyomap_marks_response(200, need_login_body, 1700000000).unwrap_err();
        assert!(matches!(err2, HoyomapSyncError::AuthExpired(_)));

        let http_err = parse_hoyomap_marks_response(403, "", 1700000000).unwrap_err();
        assert!(matches!(http_err, HoyomapSyncError::AuthExpired(_)));
    }

    #[test]
    fn merge_preserves_existing_local_pins_and_adds_web_pins() {
        let mut local = HashSet::from([999999, 348]);
        let web = vec![
            HoyomapMarkRecord {
                point_id: 348,
                id: 1,
                map_id: 2,
                label_id: 29,
                fresh_end_time: 2288912640,
            },
            HoyomapMarkRecord {
                point_id: 106308,
                id: 2,
                map_id: 2,
                label_id: 12,
                fresh_end_time: 2288912640,
            },
        ];
        let added = merge_hoyomap_marks(&mut local, &web);
        assert_eq!(added, 1);
        assert!(local.contains(&999999));
        assert!(local.contains(&348));
        assert!(local.contains(&106308));
        assert_eq!(local.len(), 3);

        // Idempotent on second sync
        assert_eq!(merge_hoyomap_marks(&mut local, &web), 0);
    }

    #[test]
    fn auth_and_marks_cache_roundtrip() {
        let auth_path = std::env::temp_dir().join("teyvat_hoyolab_auth_test.json");
        let cache_path = std::env::temp_dir().join("teyvat_hoyomap_marks_test.json.gz");

        let auth = HoyolabAuthConfig {
            cookie: "ltuid_v2=1; ltoken_v2=secret".to_string(),
        };
        save_hoyolab_auth_to(&auth_path, &auth).unwrap();
        let loaded_auth = load_hoyolab_auth_from(&auth_path);
        assert_eq!(loaded_auth.cookie, auth.cookie);
        clear_hoyolab_auth_at(&auth_path);
        assert!(load_hoyolab_auth_from(&auth_path).cookie.is_empty());

        let cache = HoyomapMarksCache {
            synced_at_unix: 1700000123,
            records: vec![HoyomapMarkRecord {
                point_id: 348,
                id: 905121,
                map_id: 2,
                label_id: 29,
                fresh_end_time: 2288912640,
            }],
        };
        save_hoyomap_marks_cache_to(&cache_path, &cache).unwrap();
        let loaded_cache = load_hoyomap_marks_cache_from(&cache_path).unwrap();
        assert_eq!(loaded_cache, cache);
        let _ = std::fs::remove_file(&cache_path);
    }

    #[test]
    fn extract_cookie_handles_equals_flags_and_rejects_malformed() {
        let eq_flag = r#"curl --cookie="ltuid_v2=42; ltoken_v2=tok42""#;
        assert_eq!(
            extract_cookie_from_input(eq_flag).unwrap(),
            "ltuid_v2=42; ltoken_v2=tok42"
        );

        let long_hdr = r#"curl https://example.com --header "Cookie: a=1; b=2;""#;
        assert_eq!(extract_cookie_from_input(long_hdr).unwrap(), "a=1; b=2");

        assert!(extract_cookie_from_input("   \n\r  ").is_err());
        assert!(extract_cookie_from_input("bad key=value").is_err());
        assert!(extract_cookie_from_input("key_only=").is_err());
        assert!(extract_cookie_from_input("curl https://example.com -b").is_err());
    }

    #[test]
    fn mask_cookie_summary_redacts_secrets_and_detects_auth_tokens() {
        assert_eq!(mask_cookie_summary(""), "Cookie trống");
        assert_eq!(mask_cookie_summary("just_text"), "Cookie trống");

        let no_token = mask_cookie_summary("mi18nLang=vi-vn; DEVICEFP=12345secret");
        assert!(no_token.contains("2 khóa"));
        assert!(!no_token.contains("12345secret"));
        assert!(!no_token.contains("có token"));

        let with_token = mask_cookie_summary("ltuid_v2=999; ltoken_v2=SUPER_SECRET_TOKEN_XYZ");
        assert!(with_token.contains("2 khóa"));
        assert!(with_token.contains("có token đăng nhập"));
        assert!(!with_token.contains("SUPER_SECRET_TOKEN_XYZ"));
        assert!(!with_token.contains("999"));
    }

    #[test]
    fn parse_response_covers_http_api_and_malformed_cases() {
        assert!(matches!(
            parse_hoyomap_marks_response(401, "", 10),
            Err(HoyomapSyncError::AuthExpired(_))
        ));
        assert!(matches!(
            parse_hoyomap_marks_response(503, "unavailable", 10),
            Err(HoyomapSyncError::Network(_))
        ));
        assert!(matches!(
            parse_hoyomap_marks_response(200, "not-json", 10),
            Err(HoyomapSyncError::InvalidResponse(_))
        ));
        assert!(matches!(
            parse_hoyomap_marks_response(200, r#"{"retcode": -10001, "message": "expired"}"#, 10),
            Err(HoyomapSyncError::AuthExpired(_))
        ));
        assert!(matches!(
            parse_hoyomap_marks_response(200, r#"{"retcode": -500, "message": "bad"}"#, 10),
            Err(HoyomapSyncError::Api { retcode: -500, .. })
        ));
        assert!(matches!(
            parse_hoyomap_marks_response(200, r#"{"retcode": 0, "data": {}}"#, 10),
            Err(HoyomapSyncError::InvalidResponse(_))
        ));
    }

    #[test]
    fn merge_ignores_non_positive_point_ids_and_error_display_works() {
        let mut pinned = HashSet::from([10]);
        let records = vec![
            HoyomapMarkRecord {
                point_id: 0,
                id: 1,
                map_id: 2,
                label_id: 1,
                fresh_end_time: 0,
            },
            HoyomapMarkRecord {
                point_id: -5,
                id: 2,
                map_id: 2,
                label_id: 1,
                fresh_end_time: 0,
            },
            HoyomapMarkRecord {
                point_id: 25,
                id: 3,
                map_id: 2,
                label_id: 1,
                fresh_end_time: 0,
            },
        ];
        assert_eq!(merge_hoyomap_marks(&mut pinned, &records), 1);
        assert_eq!(pinned, HashSet::from([10, 25]));

        assert!(!HoyomapSyncError::MissingCookie.to_string().is_empty());
        assert!(HoyomapSyncError::Api {
            retcode: -42,
            message: "fail".to_string()
        }
        .to_string()
        .contains("-42"));
        assert!(HoyomapSyncError::Network("timeout".into())
            .to_string()
            .contains("timeout"));
        assert!(HoyomapSyncError::InvalidResponse("bad".into())
            .to_string()
            .contains("bad"));
    }
}
