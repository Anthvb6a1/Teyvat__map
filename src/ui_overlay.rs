#![allow(dead_code)] // Contract skeleton for T-004.

use crate::data::Anchor;
use eframe::egui::{self, Pos2, Rect, TextureHandle};

pub struct MapOverlayState<'a> {
    pub canvas_rect: Rect,
    pub sidebar_open: bool,
    pub zoom: f64,
    pub min_zoom: f64,
    pub max_zoom: f64,
    pub tile_z: i32,
    pub tile_min_z: i32,
    pub tile_max_z: i32,
    pub drawn_tiles: usize,
    pub missing_tiles: usize,
    pub cached_tiles: usize,
    pub pending_tiles: usize,
    pub scan_hz: f32,
    pub visible_markers: usize,
    pub total_markers: usize,
    pub show_markers: bool,
    pub show_underground: bool,
    pub show_anchors: bool,
    pub is_live: bool,
    pub locator_ready: bool,
    pub player_pos: Option<[f64; 2]>,
    pub center: [f64; 2],
    pub show_debug_hud: &'a mut bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverlayAction {
    OpenSidebar,
    ZoomIn,
    ZoomOut,
    SetZoom(f64),
    FitMap,
    ToggleMarkers,
    ToggleUnderground,
    ToggleAnchors,
    FocusPlayer,
    ToggleLive,
    EnterBubble,
    ToggleDebugHud,
}

pub struct OverlayOutput {
    pub actions: Vec<OverlayAction>,
    pub pointer_over_overlay: bool,
}

pub fn draw_map_overlays(
    _ui: &mut egui::Ui,
    _state: &mut MapOverlayState<'_>,
) -> OverlayOutput {
    OverlayOutput {
        actions: Vec::new(),
        pointer_over_overlay: false,
    }
}

pub struct MarkerTooltipInfo<'a> {
    pub name: &'a str,
    pub region_name: &'a str,
    pub marker_id: i64,
    pub label_id: i64,
    pub x: f64,
    pub y: f64,
    pub underground: bool,
    pub floor_id: Option<&'a str>,
    pub icon: Option<&'a TextureHandle>,
}

pub fn draw_genshin_tooltip(
    _painter: &egui::Painter,
    _canvas_rect: Rect,
    _anchor_pos: Pos2,
    _info: &MarkerTooltipInfo<'_>,
) {
}

pub fn paint_genshin_anchor(
    _painter: &egui::Painter,
    _rect: Rect,
    _a: &Anchor,
    _left: f64,
    _top: f64,
    _s: f64,
    _is_parent: bool,
) {
}
