#![allow(dead_code)] // Contract skeleton for T-003.

use eframe::egui::{self, TextureHandle};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Markers,
    Locator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocatorBadgeState {
    Live,
    Ready,
    Building,
    Missing,
    Error,
    Loading,
}

#[derive(Clone)]
pub struct SidebarFilterItem {
    pub label_id: i64,
    pub name: String,
    pub search_name: String,
    pub count: usize,
    pub parent_key: String,
}

#[derive(Clone)]
pub struct SidebarFilterGroup {
    pub group_key: String,
    pub title: String,
    pub items: Vec<SidebarFilterItem>,
}

#[derive(Clone)]
pub struct SidebarAreaItem {
    pub area_id: i64,
    pub name: String,
    pub count: usize,
}

pub struct SidebarState<'a> {
    pub active_tab: &'a mut SidebarTab,
    pub filter_search: &'a mut String,
    pub collapsed_groups: &'a mut HashSet<String>,
    pub regions_expanded: &'a mut bool,
    pub badge_state: LocatorBadgeState,
    pub locator_ready: bool,
    pub is_live: bool,
    pub follow_player: bool,
    pub has_player: bool,
    pub single_locate_busy: bool,
    pub auto_bubble_enabled: bool,
    pub scan_hz: f32,
    pub locator_status_text: &'a str,
    pub visible_markers_count: usize,
    pub selected_labels_count: usize,
    pub total_labels_count: usize,
    pub area_items: &'a [SidebarAreaItem],
    pub visible_area_ids: &'a HashSet<i64>,
    pub filter_groups: &'a [SidebarFilterGroup],
    pub visible_label_ids: &'a HashSet<i64>,
    pub sidebar_icon_textures: &'a HashMap<i64, TextureHandle>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SidebarAction {
    CollapseSidebar,
    ToggleLive,
    ToggleFollow,
    PickImage,
    FocusPlayer,
    ToggleAutoBubble,
    EnterBubble,
    SetScanHz(f32),
    BuildIndex,
    SelectAllAreas,
    ClearAreas,
    ToggleArea(i64),
    SoloArea(i64),
    ShowAllLabels,
    HideAllLabels,
    ToggleLabel(i64),
    ToggleGroupLabels(String),
    SearchChanged,
}

pub fn draw_genshin_sidebar(
    _ui: &mut egui::Ui,
    _state: &mut SidebarState<'_>,
) -> Vec<SidebarAction> {
    Vec::new()
}
