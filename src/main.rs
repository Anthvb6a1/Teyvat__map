#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bubble;
mod capture;
mod config;
mod data;
mod hoyomap;
mod locator;
mod logger;
mod route;
mod theme;
mod tray;
mod ui_assets;
mod ui_overlay;
mod ui_sidebar;
mod underground_locator;

use app::{run_capture_test, run_self_check, TeyvatMapApp};
use config::{base_dir, default_cache_index_dir, load_user_settings, tile_cache_dir};
use eframe::egui;
use locator::build_index_from_tiles;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let mut no_cache = false;
    let mut self_check = false;
    let mut test_capture = false;
    let mut rebuild_index = false;
    let mut index_dir: Option<PathBuf> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-cache" => no_cache = true,
            "--self-check" => self_check = true,
            "--test-capture" => test_capture = true,
            "--rebuild-index" => rebuild_index = true,
            "--index-dir" => {
                if let Some(val) = args.next() {
                    index_dir = Some(PathBuf::from(val));
                }
            }
            _ => {}
        }
    }

    let mode = if rebuild_index {
        "rebuild-index"
    } else if test_capture {
        "test-capture"
    } else if self_check {
        "self-check"
    } else {
        "gui"
    };
    logger::init(mode);

    if self_check || test_capture || rebuild_index {
        #[cfg(not(debug_assertions))]
        unsafe {
            use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let res = if rebuild_index {
            let out_dir = index_dir.clone().unwrap_or_else(|| {
                let bundled = base_dir().join("locator_index");
                if bundled.is_dir() {
                    bundled
                } else {
                    default_cache_index_dir()
                }
            });
            build_index_from_tiles(&tile_cache_dir(), &out_dir, |msg| println!("{msg}"))
                .map(|_| ())
        } else if test_capture {
            run_capture_test(index_dir.as_ref())
        } else {
            run_self_check(index_dir.as_ref())
        };
        if let Err(err) = res {
            log_error!("cli", "Mode '{mode}' failed: {err}");
            eprintln!("CHECK_FAILED: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let _ = opencv::core::set_num_threads(2);

    let settings = load_user_settings();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Teyvat Interactive Map Viewer")
        .with_decorations(false)
        .with_min_inner_size([960.0, 600.0]);

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icons/app_icon.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    if let Some([wx, wy, ww, wh]) = settings.window {
        viewport = viewport
            .with_inner_size([ww.max(960.0), wh.max(600.0)])
            .with_position([wx, wy]);
    } else {
        viewport = viewport.with_inner_size([1440.0, 900.0]);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    let res = eframe::run_native(
        "Teyvat Interactive Map Viewer",
        options,
        Box::new(move |cc| Ok(Box::new(TeyvatMapApp::new(cc, no_cache, index_dir)))),
    );
    if let Err(ref err) = res {
        log_error!("app", "eframe::run_native exited with error: {err}");
    }
    res
}
