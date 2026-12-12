use crate::config::log_file_path;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
const MAX_THROTTLE_KEYS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    Fatal,
}

impl LogLevel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
        }
    }
}

struct ThrottleEntry {
    last_logged: Instant,
    suppressed: u64,
}

struct LoggerInner {
    path: PathBuf,
    max_bytes: u64,
    throttles: HashMap<(String, String), ThrottleEntry>,
}

impl LoggerInner {
    fn new(path: PathBuf, max_bytes: u64) -> Self {
        Self {
            path,
            max_bytes,
            throttles: HashMap::new(),
        }
    }

    fn rotate_if_needed(&self) {
        let Ok(meta) = fs::metadata(&self.path) else {
            return;
        };
        if meta.len() < self.max_bytes {
            return;
        }
        let backup = backup_log_path(&self.path);
        let _ = fs::remove_file(&backup);
        let _ = fs::rename(&self.path, &backup);
    }

    fn write_line(&mut self, level: LogLevel, target: &str, msg: &str) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        self.rotate_if_needed();

        let ts = local_timestamp();
        let clean_msg = msg.replace('\r', "");
        let line = format!("[{ts}] [{}] [{target}] {clean_msg}\n", level.as_str());

        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }

        #[cfg(debug_assertions)]
        if matches!(level, LogLevel::Warn | LogLevel::Error | LogLevel::Fatal) {
            eprint!("{line}");
        }
    }

    fn write_throttled(
        &mut self,
        level: LogLevel,
        target: &str,
        key: &str,
        interval: Duration,
        msg: &str,
    ) {
        let now = Instant::now();
        if self.throttles.len() >= MAX_THROTTLE_KEYS {
            self.throttles
                .retain(|_, v| now.duration_since(v.last_logged) < Duration::from_secs(600));
        }
        let map_key = (target.to_string(), key.to_string());
        if let Some(entry) = self.throttles.get_mut(&map_key) {
            if now.duration_since(entry.last_logged) < interval {
                entry.suppressed = entry.suppressed.saturating_add(1);
                return;
            }
            let suppressed = entry.suppressed;
            entry.last_logged = now;
            entry.suppressed = 0;
            if suppressed > 0 {
                let full = format!("{msg} [repeated {suppressed}x suppressed]");
                self.write_line(level, target, &full);
            } else {
                self.write_line(level, target, msg);
            }
        } else {
            self.throttles.insert(
                map_key,
                ThrottleEntry {
                    last_logged: now,
                    suppressed: 0,
                },
            );
            self.write_line(level, target, msg);
        }
    }
}

fn backup_log_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".1");
    PathBuf::from(os)
}

fn local_timestamp() -> String {
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
    )
}

static LOGGER: OnceLock<Mutex<LoggerInner>> = OnceLock::new();
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();

fn global_logger() -> &'static Mutex<LoggerInner> {
    LOGGER.get_or_init(|| Mutex::new(LoggerInner::new(log_file_path(), MAX_LOG_BYTES)))
}

pub fn init(mode: &str) {
    let path = log_file_path();
    let _ = LOGGER.get_or_init(|| Mutex::new(LoggerInner::new(path.clone(), MAX_LOG_BYTES)));
    install_panic_hook();

    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let build_kind = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    log(
        LogLevel::Info,
        "app",
        &format!(
            "=== Session start ({mode}, {build_kind}, v{}) exe={exe} log={} ===",
            env!("CARGO_PKG_VERSION"),
            path.display()
        ),
    );
}

pub fn install_panic_hook() {
    PANIC_HOOK_INSTALLED.get_or_init(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown location".to_string());
            let current = std::thread::current();
            let thread_name = current.name().unwrap_or("unnamed");
            let bt = std::backtrace::Backtrace::force_capture();
            let msg = format!(
                "PANIC on thread '{thread_name}' at {loc}: {payload}\nBacktrace:\n{bt}"
            );
            log(LogLevel::Fatal, "panic", &msg);
            prev(info);
        }));
    });
}

pub fn log(level: LogLevel, target: &str, msg: &str) {
    if let Ok(mut guard) = global_logger().lock() {
        guard.write_line(level, target, msg);
    }
}

pub fn log_throttled(level: LogLevel, target: &str, key: &str, interval: Duration, msg: &str) {
    if let Ok(mut guard) = global_logger().lock() {
        guard.write_throttled(level, target, key, interval, msg);
    }
}

pub fn open_log_folder() -> Result<(), String> {
    let dir = crate::config::log_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục log: {e}"))?;
    let log_path = log_file_path();
    if !log_path.exists() {
        let _ = File::create(&log_path);
    }
    std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Không mở được Explorer: {e}"))?;
    Ok(())
}

#[macro_export]
macro_rules! log_info {
    ($target:expr, $($arg:tt)*) => {
        $crate::logger::log($crate::logger::LogLevel::Info, $target, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_warn {
    ($target:expr, $($arg:tt)*) => {
        $crate::logger::log($crate::logger::LogLevel::Warn, $target, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_error {
    ($target:expr, $($arg:tt)*) => {
        $crate::logger::log($crate::logger::LogLevel::Error, $target, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_warn_throttled {
    ($target:expr, $key:expr, $secs:expr, $($arg:tt)*) => {
        $crate::logger::log_throttled(
            $crate::logger::LogLevel::Warn,
            $target,
            $key,
            std::time::Duration::from_secs($secs),
            &format!($($arg)*),
        )
    };
}

#[macro_export]
macro_rules! log_error_throttled {
    ($target:expr, $key:expr, $secs:expr, $($arg:tt)*) => {
        $crate::logger::log_throttled(
            $crate::logger::LogLevel::Error,
            $target,
            $key,
            std::time::Duration::from_secs($secs),
            &format!($($arg)*),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logger_writes_and_rotates_cleanly() {
        let tmp_dir = std::env::temp_dir().join("teyvat_logger_unit_test");
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let path = tmp_dir.join("test.log");

        let mut inner = LoggerInner::new(path.clone(), 120);
        inner.write_line(LogLevel::Error, "capture", "first failure");
        inner.write_line(LogLevel::Error, "capture", "second failure line that exceeds limit");
        inner.write_line(LogLevel::Warn, "data", "rotated line");

        let cur = fs::read_to_string(&path).unwrap();
        let bak = fs::read_to_string(backup_log_path(&path)).unwrap();
        assert!(cur.contains("[WARN] [data] rotated line"));
        assert!(bak.contains("[ERROR] [capture] first failure"));

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn logger_throttles_duplicate_keys() {
        let tmp_dir = std::env::temp_dir().join("teyvat_logger_throttle_test");
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let path = tmp_dir.join("throttle.log");

        let mut inner = LoggerInner::new(path.clone(), 1024 * 1024);
        inner.write_throttled(
            LogLevel::Error,
            "capture",
            "dxgi",
            Duration::from_secs(60),
            "dxgi failed",
        );
        inner.write_throttled(
            LogLevel::Error,
            "capture",
            "dxgi",
            Duration::from_secs(60),
            "dxgi failed",
        );
        inner.write_throttled(
            LogLevel::Error,
            "capture",
            "dxgi",
            Duration::from_secs(0),
            "dxgi failed again",
        );

        let content = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("[repeated 1x suppressed]"));

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn log_level_labels_and_backup_path_are_consistent() {
        assert_eq!(LogLevel::Info.as_str(), "INFO");
        assert_eq!(LogLevel::Warn.as_str(), "WARN");
        assert_eq!(LogLevel::Error.as_str(), "ERROR");
        assert_eq!(LogLevel::Fatal.as_str(), "FATAL");
        assert_eq!(
            backup_log_path(Path::new("logs/teyvat_map.log")),
            PathBuf::from("logs/teyvat_map.log.1")
        );
    }

    #[test]
    fn logger_strips_carriage_returns_and_creates_nested_dirs() {
        let tmp_dir = std::env::temp_dir().join(format!("teyvat_logger_cr_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        let path = tmp_dir.join("nested").join("deep").join("app.log");

        let mut inner = LoggerInner::new(path.clone(), 4096);
        inner.write_line(LogLevel::Info, "cli", "line1\r\nline2");

        let content = fs::read_to_string(&path).unwrap();
        assert!(!content.contains('\r'));
        assert!(content.contains("[INFO] [cli] line1\nline2"));

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn logger_throttle_separates_keys_and_evicts_old_entries() {
        let tmp_dir = std::env::temp_dir().join(format!("teyvat_logger_keys_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let path = tmp_dir.join("keys.log");

        let mut inner = LoggerInner::new(path.clone(), 1024 * 1024);
        for i in 0..(MAX_THROTTLE_KEYS + 10) {
            inner.write_throttled(
                LogLevel::Warn,
                "net",
                &format!("k_{i}"),
                Duration::from_secs(60),
                "msg",
            );
        }
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content.lines().count(), MAX_THROTTLE_KEYS + 10);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
