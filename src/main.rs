#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bubble;
mod capture;
mod config;
mod data;
mod locator;
mod route;
mod theme;
mod tray;
mod ui_overlay;
mod ui_sidebar;

use app::{run_capture_test, run_self_check, TeyvatMapApp};
use config::load_user_settings;
use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let mut no_cache = false;
    let mut self_check = false;
    let mut test_capture = false;
    let mut index_dir: Option<PathBuf> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-cache" => no_cache = true,
            "--self-check" => self_check = true,
            "--test-capture" => test_capture = true,
            "--index-dir" => {
                if let Some(val) = args.next() {
                    index_dir = Some(PathBuf::from(val));
                }
            }
            _ => {}
        }
    }

    if self_check || test_capture {
        #[cfg(not(debug_assertions))]
        unsafe {
            use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let res = if test_capture {
            run_capture_test(index_dir.as_ref())
        } else {
            run_self_check(index_dir.as_ref())
        };
        if let Err(err) = res {
            eprintln!("CHECK_FAILED: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let settings = load_user_settings();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Teyvat Interactive Map Viewer")
        .with_min_inner_size([960.0, 600.0])
        .with_transparent(true);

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
        ..Default::default()
    };

    eframe::run_native(
        "Teyvat Interactive Map Viewer",
        options,
        Box::new(move |cc| Ok(Box::new(TeyvatMapApp::new(cc, no_cache, index_dir)))),
    )
}
