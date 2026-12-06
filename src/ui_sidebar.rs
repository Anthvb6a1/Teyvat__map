use crate::config::{MAX_SCAN_HZ, MIN_SCAN_HZ};
use crate::route::{MAX_ROUTE_NODE_COUNT, MAX_TELEPORT_COST, MIN_ROUTE_NODE_COUNT};
use crate::theme::{
    self, VectorIcon, ANEMO_ACCENT, BG_PANEL, BG_SURFACE, BG_SURFACE_ACTIVE, BG_SURFACE_HOVER,
    BG_VOID, BORDER_SUBTLE, GOLD_BRIGHT, GOLD_MUTED, GOLD_PRIMARY, STATUS_ERR_BG, STATUS_ERR_FG,
    STATUS_INFO_BG, STATUS_INFO_FG, STATUS_LIVE_BG, STATUS_LIVE_FG, STATUS_WARN_BG, STATUS_WARN_FG,
    TELEPORT_ACCENT, TELEPORT_TEXT_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2,
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Markers,
    Route,
    Locator,
}

#[derive(Debug, Clone)]
pub struct SidebarRouteSummary {
    pub completed: usize,
    pub total: usize,
    pub item_completed: usize,
    pub item_total: usize,
    pub teleport_steps: usize,
    pub next_order: Option<usize>,
    pub next_label_name: String,
    pub next_is_teleport: bool,
    pub dist_to_next: Option<f64>,
    pub remaining_dist: f64,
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
    pub route_search: &'a mut String,
    pub collapsed_groups: &'a mut HashSet<String>,
    pub route_collapsed_groups: &'a mut HashSet<String>,
    pub route_only_visible_on_map: &'a mut bool,
    pub regions_expanded: &'a mut bool,
    pub badge_state: LocatorBadgeState,
    pub locator_ready: bool,
    pub is_live: bool,
    pub follow_player: bool,
    pub has_player: bool,
    pub show_markers: bool,
    pub single_locate_busy: bool,
    pub auto_bubble_enabled: bool,
    pub scan_hz: f32,
    pub locator_status_text: &'a str,
    pub visible_markers_count: usize,
    pub selected_labels_count: usize,
    pub total_labels_count: usize,
    pub show_pinned_markers: bool,
    pub pinned_markers_count: usize,
    pub hoyomap_has_cookie: bool,
    pub hoyomap_sync_busy: bool,
    pub hoyomap_cookie_editor_open: &'a mut bool,
    pub hoyomap_cookie_input: &'a mut String,
    pub hoyomap_status_text: &'a str,
    pub hoyomap_error_text: Option<&'a str>,
    pub area_items: &'a [SidebarAreaItem],
    pub visible_area_ids: &'a HashSet<i64>,
    pub filter_groups: &'a [SidebarFilterGroup],
    pub visible_label_ids: &'a HashSet<i64>,
    pub route_node_count: usize,
    pub route_label_ids: &'a HashSet<i64>,
    pub route_use_teleports: bool,
    pub route_use_statues: bool,
    pub route_teleport_cost: f64,
    pub route_available_teleports: usize,
    pub route_available_statues: usize,
    pub route_eligible_by_label: &'a HashMap<i64, usize>,
    pub route_eligible_total: usize,
    pub active_route: Option<SidebarRouteSummary>,
    pub route_notice: Option<&'a str>,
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
    TogglePinnedMarkers,
    SyncHoyomap,
    SaveHoyomapCookieAndSync,
    ClearHoyomapCookie,
    SearchChanged,
    SetRouteNodeCount(usize),
    ToggleRouteUseTeleports,
    ToggleRouteUseStatues,
    SetRouteTeleportCost(f64),
    ToggleRouteLabel(i64),
    ToggleRouteGroupLabels(String),
    SyncRouteLabelsFromVisible,
    ClearRouteLabels,
    BuildRoute,
    ClearRoute,
    FocusNextRouteNode,
    PinNextRouteNode,
}

pub fn draw_genshin_sidebar(ui: &mut egui::Ui, state: &mut SidebarState<'_>) -> Vec<SidebarAction> {
    let mut actions = Vec::new();
    let panel = egui::Panel::left("genshin_sidebar")
        .exact_size(344.0)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(BG_PANEL)
                .inner_margin(egui::Margin::symmetric(12, 10)),
        )
        .show(ui, |ui| {
            ui.set_min_width(320.0);
            ui.set_max_width(320.0);

            draw_header(ui, state, &mut actions);
            theme::draw_ornate_divider(ui);
            draw_tabs(ui, state, &mut actions);

            if *state.active_tab != SidebarTab::Locator && state.is_live {
                draw_live_strip(ui, state, &mut actions);
            }

            match *state.active_tab {
                SidebarTab::Markers => draw_markers_tab(ui, state, &mut actions),
                SidebarTab::Route => draw_route_tab(ui, state, &mut actions),
                SidebarTab::Locator => draw_locator_tab(ui, state, &mut actions),
            }
        });

    let rect = panel.response.rect;
    ui.painter().line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0, BORDER_SUBTLE),
    );
    actions
}

fn draw_header(ui: &mut egui::Ui, state: &SidebarState<'_>, actions: &mut Vec<SidebarAction>) {
    ui.horizontal(|ui| {
        let (medallion, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
        ui.painter()
            .circle_filled(medallion.center(), 14.0, BG_VOID);
        ui.painter()
            .circle_stroke(medallion.center(), 13.5, Stroke::new(1.0, GOLD_MUTED));
        theme::draw_vector_icon(
            ui.painter(),
            medallion.center(),
            19.0,
            VectorIcon::Compass,
            GOLD_BRIGHT,
        );
        ui.label(
            egui::RichText::new("Bản Đồ Teyvat")
                .font(theme::serif_font(17.5))
                .color(GOLD_PRIMARY),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let collapse = icon_button(ui, VectorIcon::ChevronLeft, "Thu gọn thanh bên");
            if collapse.clicked() {
                actions.push(SidebarAction::CollapseSidebar);
            }
            draw_status_badge(ui, state.badge_state);
        });
    });
}

fn draw_status_badge(ui: &mut egui::Ui, status: LocatorBadgeState) {
    let (label, fill, foreground) = match status {
        LocatorBadgeState::Live => ("LIVE", STATUS_LIVE_BG, STATUS_LIVE_FG),
        LocatorBadgeState::Ready => ("SẴN SÀNG", STATUS_INFO_BG, STATUS_INFO_FG),
        LocatorBadgeState::Building => ("ĐANG TẠO", STATUS_WARN_BG, STATUS_WARN_FG),
        LocatorBadgeState::Missing => ("THIẾU INDEX", STATUS_WARN_BG, STATUS_WARN_FG),
        LocatorBadgeState::Error => ("LỖI", STATUS_ERR_BG, STATUS_ERR_FG),
        LocatorBadgeState::Loading => ("ĐANG NẠP", STATUS_INFO_BG, STATUS_INFO_FG),
    };
    let text = egui::RichText::new(label)
        .size(10.0)
        .strong()
        .color(foreground);
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, foreground.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(text);
        });
}

fn icon_button(ui: &mut egui::Ui, icon: VectorIcon, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::RADIUS_SM),
        if hovered {
            BG_SURFACE_HOVER
        } else {
            BG_SURFACE
        },
        Stroke::new(1.0, if hovered { GOLD_PRIMARY } else { BORDER_SUBTLE }),
        StrokeKind::Inside,
    );
    theme::draw_vector_icon(
        ui.painter(),
        rect.center(),
        theme::ICON_SM,
        icon,
        if hovered { GOLD_BRIGHT } else { TEXT_SECONDARY },
    );
    response.on_hover_text(tooltip)
}

fn draw_tabs(ui: &mut egui::Ui, state: &mut SidebarState<'_>, actions: &mut Vec<SidebarAction>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let width = ((ui.available_width() - 12.0) / 3.0).max(60.0);
        let has_route = state.active_route.is_some();
        draw_tab_button(
            ui,
            width,
            SidebarTab::Markers,
            *state.active_tab == SidebarTab::Markers,
            VectorIcon::Pin,
            "Đánh Dấu",
            false,
            state.active_tab,
        );
        draw_tab_button(
            ui,
            width,
            SidebarTab::Route,
            *state.active_tab == SidebarTab::Route,
            VectorIcon::Route,
            "Điều Hướng",
            has_route,
            state.active_tab,
        );
        draw_tab_button(
            ui,
            width,
            SidebarTab::Locator,
            *state.active_tab == SidebarTab::Locator,
            VectorIcon::Compass,
            "La Bàn",
            false,
            state.active_tab,
        );
    });
    if *state.active_tab != SidebarTab::Markers {
        actions.retain(|action| !matches!(action, SidebarAction::SearchChanged));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tab_button(
    ui: &mut egui::Ui,
    width: f32,
    tab: SidebarTab,
    active: bool,
    icon: VectorIcon,
    label: &str,
    show_active_dot: bool,
    active_tab: &mut SidebarTab,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::RADIUS_SM),
        if active {
            BG_SURFACE_ACTIVE
        } else if hovered {
            BG_SURFACE_HOVER
        } else {
            BG_SURFACE
        },
        Stroke::new(1.0, if active { GOLD_PRIMARY } else { BORDER_SUBTLE }),
        StrokeKind::Inside,
    );
    let color = if active { GOLD_BRIGHT } else { TEXT_SECONDARY };
    let icon_pos = Pos2::new(rect.left() + 14.0, rect.center().y);
    theme::draw_vector_icon(ui.painter(), icon_pos, 13.0, icon, color);
    ui.painter().text(
        Pos2::new(rect.left() + 25.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.0),
        color,
    );
    if show_active_dot {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 7.0, rect.top() + 7.0),
            3.2,
            ANEMO_ACCENT,
        );
    }
    if active {
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + 8.0, rect.bottom() - 2.0),
                Vec2::new(rect.width() - 16.0, 2.0),
            ),
            CornerRadius::ZERO,
            GOLD_PRIMARY,
        );
    }
    if response.clicked() {
        *active_tab = tab;
    }
}

fn draw_live_strip(ui: &mut egui::Ui, state: &SidebarState<'_>, actions: &mut Vec<SidebarAction>) {
    egui::Frame::NONE
        .fill(STATUS_LIVE_BG)
        .stroke(Stroke::new(1.0, STATUS_LIVE_FG))
        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.0, STATUS_LIVE_FG);
                ui.label(
                    egui::RichText::new(format!("LIVE · {:.1} Hz", state.scan_hz))
                        .size(11.0)
                        .strong()
                        .color(STATUS_LIVE_FG),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(
                        ui,
                        "Tới vị trí",
                        false,
                        false,
                        Vec2::new(82.0, 24.0),
                        state.has_player,
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::FocusPlayer);
                    }
                    if action_button(ui, "Dừng", false, false, Vec2::new(48.0, 24.0), true)
                        .clicked()
                    {
                        actions.push(SidebarAction::ToggleLive);
                    }
                });
            });
        });
    ui.add_space(6.0);
}

fn draw_markers_tab(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    draw_search_bar(ui, state, actions);
    ui.add_space(6.0);

    egui::Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(egui::Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{}/{} loại đang bật  ·  {} điểm",
                    state.selected_labels_count,
                    state.total_labels_count,
                    state.visible_markers_count
                ))
                .size(12.0)
                .color(GOLD_PRIMARY),
            );
            ui.horizontal(|ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
                if action_button(ui, "Hiện tất cả", false, true, Vec2::new(width, 28.0), true)
                    .clicked()
                {
                    actions.push(SidebarAction::ShowAllLabels);
                }
                if action_button(ui, "Ẩn tất cả", false, false, Vec2::new(width, 28.0), true)
                    .clicked()
                {
                    actions.push(SidebarAction::HideAllLabels);
                }
            });
            ui.add_space(4.0);
            let pinned_label = if state.show_pinned_markers {
                format!("Điểm đã ghim ({}): Đang hiện [P]", state.pinned_markers_count)
            } else {
                format!("Điểm đã ghim ({}): Đang ẩn [P]", state.pinned_markers_count)
            };
            if action_button(
                ui,
                &pinned_label,
                state.show_pinned_markers,
                false,
                Vec2::new(ui.available_width(), 26.0),
                true,
            )
            .on_hover_text("Bật hoặc tắt hiển thị các điểm đã ghim (hiển thị mờ khi bật)")
            .clicked()
            {
                actions.push(SidebarAction::TogglePinnedMarkers);
            }
            ui.add_space(5.0);
            draw_hoyomap_sync_controls(ui, state, actions);
        });

    draw_regions(ui, state, actions);
    ui.add_space(4.0);
    draw_category_grid(ui, state, actions);
}

fn draw_hoyomap_sync_controls(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let total_w = ui.available_width();
        let cookie_w = 64.0;
        let clear_w = 88.0;
        let sync_w = if state.hoyomap_has_cookie {
            (total_w - cookie_w - clear_w - 2.0 * gap).max(108.0)
        } else {
            (total_w - cookie_w - gap).max(120.0)
        };
        let sync_label = if state.hoyomap_sync_busy {
            "Đang sync..."
        } else {
            "Sync HoYoMap"
        };
        if action_button(
            ui,
            sync_label,
            false,
            true,
            Vec2::new(sync_w, 26.0),
            !state.hoyomap_sync_busy,
        )
        .on_hover_text(
            "Kéo toàn bộ điểm đã mark trên HoYoMap về local (1 chiều, giữ nguyên ghim đã có trong app)",
        )
        .clicked()
        {
            if state.hoyomap_has_cookie {
                actions.push(SidebarAction::SyncHoyomap);
            } else {
                *state.hoyomap_cookie_editor_open = true;
            }
        }

        let cookie_btn_label = if *state.hoyomap_cookie_editor_open {
            "Đóng"
        } else {
            "Cookie"
        };
        if action_button(
            ui,
            cookie_btn_label,
            state.hoyomap_has_cookie,
            false,
            Vec2::new(cookie_w, 26.0),
            !state.hoyomap_sync_busy,
        )
        .on_hover_text("Dán hoặc cập nhật Cookie HoYoLAB (hỗ trợ dán Cookie hoặc Copy as cURL)")
        .clicked()
        {
            *state.hoyomap_cookie_editor_open = !*state.hoyomap_cookie_editor_open;
        }

        if state.hoyomap_has_cookie
            && action_button(
                ui,
                "Xóa Cookie",
                false,
                false,
                Vec2::new(clear_w, 26.0),
                !state.hoyomap_sync_busy,
            )
            .on_hover_text(
                "Xóa file Cookie HoYoLAB đã lưu trên máy (giữ nguyên các điểm đã sync về app)",
            )
            .clicked()
        {
            actions.push(SidebarAction::ClearHoyomapCookie);
        }
    });

    if let Some(err) = state.hoyomap_error_text {
        ui.add_space(3.0);
        ui.label(egui::RichText::new(err).size(11.0).color(STATUS_ERR_FG));
    } else if !state.hoyomap_status_text.is_empty() {
        ui.add_space(3.0);
        let color = if state.hoyomap_has_cookie {
            STATUS_LIVE_FG
        } else {
            TEXT_MUTED
        };
        ui.label(egui::RichText::new(state.hoyomap_status_text).size(11.0).color(color));
    }

    if *state.hoyomap_cookie_editor_open {
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(BG_VOID)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(theme::RADIUS_SM))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Dán Cookie hoặc 'Copy as cURL' từ F12 HoYoMap:")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(3.0);
                ui.add(
                    egui::TextEdit::singleline(state.hoyomap_cookie_input)
                        .password(true)
                        .hint_text("Cookie: ltuid_v2=... hoặc curl '...'")
                        .desired_width(ui.available_width())
                        .text_color(TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let gap = ui.spacing().item_spacing.x;
                    let total_w = ui.available_width();
                    let clear_w = 88.0;
                    let save_w = (total_w - clear_w - gap).max(100.0);
                    if action_button(
                        ui,
                        "Lưu & Sync",
                        false,
                        true,
                        Vec2::new(save_w, 24.0),
                        !state.hoyomap_sync_busy,
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::SaveHoyomapCookieAndSync);
                    }
                    if action_button(
                        ui,
                        "Xóa Cookie",
                        false,
                        false,
                        Vec2::new(clear_w, 24.0),
                        state.hoyomap_has_cookie && !state.hoyomap_sync_busy,
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::ClearHoyomapCookie);
                    }
                });
            });
    }
}

fn draw_search_bar(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let output = egui::Frame::NONE
        .fill(BG_VOID)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
        .inner_margin(egui::Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                theme::draw_vector_icon(
                    ui.painter(),
                    Pos2::new(ui.cursor().left() + 8.0, ui.cursor().center().y),
                    theme::ICON_SM,
                    VectorIcon::Search,
                    TEXT_SECONDARY,
                );
                ui.add_space(15.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(state.filter_search)
                        .frame(egui::Frame::NONE)
                        .hint_text("Tìm tên hoặc mã loại điểm...")
                        .desired_width((ui.available_width() - 36.0).max(40.0))
                        .text_color(TEXT_PRIMARY),
                );
                if edit.changed() {
                    actions.push(SidebarAction::SearchChanged);
                }
                if !state.filter_search.is_empty()
                    && icon_button(ui, VectorIcon::Close, "Xóa tìm kiếm").clicked()
                {
                    state.filter_search.clear();
                    actions.push(SidebarAction::SearchChanged);
                }
                edit.has_focus()
            })
            .inner
        });
    if output.inner {
        ui.painter().rect_stroke(
            output.response.rect,
            CornerRadius::same(theme::RADIUS_PILL),
            Stroke::new(1.0, GOLD_PRIMARY),
            StrokeKind::Inside,
        );
    }
}

fn draw_regions(ui: &mut egui::Ui, state: &mut SidebarState<'_>, actions: &mut Vec<SidebarAction>) {
    let selected = state
        .area_items
        .iter()
        .filter(|area| state.visible_area_ids.contains(&area.area_id))
        .count();

    ui.horizontal(|ui| {
        let toggle = disclosure_button(ui, *state.regions_expanded, "Thu gọn hoặc mở rộng khu vực");
        if toggle.clicked() {
            *state.regions_expanded = !*state.regions_expanded;
        }
        ui.label(
            egui::RichText::new(format!(
                "Khu Vực Teyvat ({}/{})",
                selected,
                state.area_items.len()
            ))
            .size(12.5)
            .strong()
            .color(GOLD_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if compact_link(ui, "Bỏ chọn").clicked() {
                actions.push(SidebarAction::ClearAreas);
            }
            if compact_link(ui, "Tất cả").clicked() {
                actions.push(SidebarAction::SelectAllAreas);
            }
        });
    });

    if *state.regions_expanded && !state.area_items.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for area in state.area_items {
                let active = state.visible_area_ids.contains(&area.area_id);
                let response = region_chip(ui, area, active);
                if response.clicked() {
                    actions.push(SidebarAction::ToggleArea(area.area_id));
                }
                if response.secondary_clicked() {
                    actions.push(SidebarAction::SoloArea(area.area_id));
                }
            }
        });
    }
}

fn region_chip(ui: &mut egui::Ui, area: &SidebarAreaItem, active: bool) -> egui::Response {
    let label = format!("{} ({})", area.name, area.count);
    let galley = ui.painter().layout_no_wrap(
        label.clone(),
        egui::FontId::proportional(11.0),
        if active { GOLD_BRIGHT } else { TEXT_SECONDARY },
    );
    let size = galley.size() + Vec2::new(16.0, 8.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::RADIUS_PILL),
        if active {
            BG_SURFACE_ACTIVE
        } else {
            BG_SURFACE
        },
        Stroke::new(
            1.0,
            if active || hovered {
                GOLD_PRIMARY
            } else {
                BORDER_SUBTLE
            },
        ),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.center() - galley.size() * 0.5,
        galley,
        if active { GOLD_BRIGHT } else { TEXT_SECONDARY },
    );
    response.on_hover_text(format!(
        "{} ({} điểm)\nClick: bật/tắt · Chuột phải: chỉ hiện vùng này",
        area.name, area.count
    ))
}

fn compact_link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let response = ui.add(
        egui::Button::new(egui::RichText::new(text).size(10.5).color(GOLD_PRIMARY)).frame(false),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn disclosure_button(ui: &mut egui::Ui, expanded: bool, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let center = rect.center();
    let color = if response.hovered() {
        GOLD_BRIGHT
    } else {
        TEXT_SECONDARY
    };
    let points = if expanded {
        [
            Pos2::new(center.x - 4.0, center.y - 2.0),
            Pos2::new(center.x, center.y + 2.0),
            Pos2::new(center.x + 4.0, center.y - 2.0),
        ]
    } else {
        [
            Pos2::new(center.x - 2.0, center.y - 4.0),
            Pos2::new(center.x + 2.0, center.y),
            Pos2::new(center.x - 2.0, center.y + 4.0),
        ]
    };
    ui.painter()
        .line_segment([points[0], points[1]], Stroke::new(1.8, color));
    ui.painter()
        .line_segment([points[1], points[2]], Stroke::new(1.8, color));
    response.on_hover_text(tooltip)
}

fn draw_category_grid(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let query = state.filter_search.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for group in state.filter_groups {
                let filtered: Vec<&SidebarFilterItem> = group
                    .items
                    .iter()
                    .filter(|item| {
                        query.is_empty()
                            || item.search_name.to_lowercase().contains(&query)
                            || item.label_id.to_string().contains(&query)
                    })
                    .collect();
                if filtered.is_empty() {
                    continue;
                }
                let expanded =
                    !query.is_empty() || !state.collapsed_groups.contains(&group.group_key);
                let active_count = count_active_in_group(&filtered, state.visible_label_ids);

                ui.horizontal(|ui| {
                    let chevron = disclosure_button(
                        ui,
                        expanded,
                        if expanded {
                            "Thu gọn nhóm"
                        } else {
                            "Mở rộng nhóm"
                        },
                    );
                    if chevron.clicked() && query.is_empty() {
                        if expanded {
                            state.collapsed_groups.insert(group.group_key.clone());
                        } else {
                            state.collapsed_groups.remove(&group.group_key);
                        }
                    }
                    ui.label(
                        egui::RichText::new(&group.title)
                            .strong()
                            .size(12.5)
                            .color(GOLD_PRIMARY),
                    );
                    egui::Frame::NONE
                        .fill(BG_VOID)
                        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format!("{active_count}/{}", filtered.len()))
                                    .size(10.0)
                                    .color(TEXT_SECONDARY),
                            );
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if compact_link(ui, "Bật/Tắt").clicked() {
                            actions.push(SidebarAction::ToggleGroupLabels(group.group_key.clone()));
                        }
                    });
                });

                if expanded {
                    let card_width = ((ui.available_width() - 6.0) * 0.5).max(0.0);
                    for row in filtered.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for item in row {
                                draw_label_card(ui, card_width, item, state, actions);
                            }
                            if row.len() == 1 {
                                ui.allocate_exact_size(Vec2::new(card_width, 46.0), Sense::hover());
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
                ui.add_space(4.0);
            }
        });
}

fn draw_label_card(
    ui: &mut egui::Ui,
    width: f32,
    item: &SidebarFilterItem,
    state: &SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let active = state.visible_label_ids.contains(&item.label_id);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::RADIUS_MD),
        if hovered {
            BG_SURFACE_HOVER
        } else if active {
            BG_SURFACE_ACTIVE
        } else {
            BG_SURFACE
        },
        Stroke::new(
            if active || hovered { 1.2 } else { 1.0 },
            if active || hovered {
                GOLD_PRIMARY
            } else {
                BORDER_SUBTLE
            },
        ),
        StrokeKind::Inside,
    );
    if active {
        ui.painter().rect_filled(
            Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 3.0, rect.bottom())),
            CornerRadius::same(theme::RADIUS_MD),
            GOLD_PRIMARY,
        );
    }

    let medallion = Rect::from_center_size(
        Pos2::new(rect.left() + 24.0, rect.center().y),
        Vec2::splat(30.0),
    );
    ui.painter()
        .circle_filled(medallion.center(), 15.0, BG_VOID);
    ui.painter().circle_stroke(
        medallion.center(),
        14.5,
        Stroke::new(1.0, if active { GOLD_PRIMARY } else { GOLD_MUTED }),
    );
    if let Some(texture) = state.sidebar_icon_textures.get(&item.label_id) {
        let texture_size = texture.resolution_vec2();
        let image_size = texture_size * (22.0 / texture_size.x.max(texture_size.y).max(1.0));
        let image_rect = Rect::from_center_size(medallion.center(), image_size);
        ui.painter().image(
            texture.id(),
            image_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter().circle_filled(
            medallion.center(),
            4.0,
            if active { GOLD_BRIGHT } else { ANEMO_ACCENT },
        );
    }

    let name = truncate_chars(&item.name, 14);
    let text_left = rect.left() + 45.0;
    let text_right = rect.right() - 6.0;
    let name_galley = ui.painter().layout(
        name,
        egui::FontId::proportional(11.0),
        if active { GOLD_BRIGHT } else { TEXT_PRIMARY },
        (text_right - text_left).max(10.0),
    );
    ui.painter().galley(
        Pos2::new(text_left, rect.top() + 6.0),
        name_galley,
        if active { GOLD_BRIGHT } else { TEXT_PRIMARY },
    );
    ui.painter().text(
        Pos2::new(text_left, rect.bottom() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        item.count.to_string(),
        egui::FontId::proportional(10.0),
        if active { GOLD_PRIMARY } else { TEXT_SECONDARY },
    );
    if response.clicked() {
        actions.push(SidebarAction::ToggleLabel(item.label_id));
    }
    response.on_hover_text(format!(
        "{}\n{} điểm · ID: {}\n{}",
        item.name, item.count, item.label_id, item.parent_key
    ));
}

fn draw_route_tab(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    ui.add_space(6.0);

    // 1. Active Route Status Card
    if let Some(summary) = state.active_route.clone() {
        let ratio = if summary.total > 0 {
            (summary.completed as f32 / summary.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let card_bg = if summary.next_is_teleport {
            Color32::from_rgb(48, 24, 30)
        } else {
            Color32::from_rgb(24, 42, 46)
        };
        let card_accent = if summary.next_is_teleport {
            TELEPORT_ACCENT
        } else {
            ANEMO_ACCENT
        };
        egui::Frame::NONE
            .fill(card_bg)
            .stroke(Stroke::new(1.2, card_accent))
            .corner_radius(CornerRadius::same(theme::RADIUS_MD))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Route Đang Hoạt Động")
                            .size(12.5)
                            .strong()
                            .color(if summary.next_is_teleport {
                                TELEPORT_TEXT_FG
                            } else {
                                ANEMO_ACCENT
                            }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let badge_text = if summary.teleport_steps > 0 {
                            format!(
                                "{}/{} (+{} tele)",
                                summary.item_completed, summary.item_total, summary.teleport_steps
                            )
                        } else {
                            format!("{} / {}", summary.completed, summary.total)
                        };
                        egui::Frame::NONE
                            .fill(BG_VOID)
                            .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
                            .inner_margin(egui::Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(badge_text)
                                        .size(11.0)
                                        .strong()
                                        .color(GOLD_BRIGHT),
                                );
                            });
                    });
                });

                ui.add_space(4.0);
                // Progress bar
                let bar_w = ui.available_width();
                let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 5.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(3), BG_VOID);
                if ratio > 0.0 {
                    let fill_rect = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new((bar_rect.width() * ratio).max(4.0), bar_rect.height()),
                    );
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(3), card_accent);
                }

                ui.add_space(5.0);
                if let Some(order) = summary.next_order {
                    ui.horizontal(|ui| {
                        if summary.next_is_teleport {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(92, 26, 32))
                                .stroke(Stroke::new(1.0, TELEPORT_ACCENT))
                                .corner_radius(CornerRadius::same(theme::RADIUS_SM))
                                .inner_margin(egui::Margin::symmetric(5, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("TELE")
                                            .size(9.5)
                                            .strong()
                                            .color(TELEPORT_TEXT_FG),
                                    );
                                });
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "Kế tiếp #{order}: {}",
                                truncate_chars(&summary.next_label_name, 22)
                            ))
                            .size(11.5)
                            .strong()
                            .color(if summary.next_is_teleport {
                                TELEPORT_TEXT_FG
                            } else {
                                TEXT_PRIMARY
                            }),
                        );
                    });
                    let dist_text = match (summary.next_is_teleport, summary.dist_to_next) {
                        (true, Some(d)) => format!(
                            "Dịch chuyển tới đây (cách ~{:.0}) · Đi bộ còn lại: {:.0}",
                            d, summary.remaining_dist
                        ),
                        (true, None) => {
                            format!("Dịch chuyển tới điểm này · Đi bộ còn lại: {:.0}", summary.remaining_dist)
                        }
                        (false, Some(d)) => format!(
                            "Cách nhân vật: {:.0} · Quãng còn lại: {:.0}",
                            d, summary.remaining_dist
                        ),
                        (false, None) => format!("Quãng đường còn lại: {:.0}", summary.remaining_dist),
                    };
                    ui.label(
                        egui::RichText::new(dist_text)
                            .size(10.5)
                            .color(TEXT_SECONDARY),
                    );
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let w_third = ((ui.available_width() - 10.0) / 3.0).max(60.0);
                    if action_button(
                        ui,
                        "Tới điểm",
                        false,
                        false,
                        Vec2::new(w_third, 26.0),
                        summary.next_order.is_some(),
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::FocusNextRouteNode);
                    }
                    let done_btn_label = if summary.next_is_teleport {
                        "Đã tele (Ctrl+G)"
                    } else {
                        "Đã nhặt (Ctrl+G)"
                    };
                    if action_button(
                        ui,
                        done_btn_label,
                        true,
                        false,
                        Vec2::new(w_third, 26.0),
                        summary.next_order.is_some(),
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::PinNextRouteNode);
                    }
                    if action_button(
                        ui,
                        "Hủy route",
                        false,
                        false,
                        Vec2::new(w_third, 26.0),
                        true,
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::ClearRoute);
                    }
                });
            });
        ui.add_space(6.0);
    }

    if let Some(notice) = state.route_notice {
        egui::Frame::NONE
            .fill(STATUS_INFO_BG)
            .stroke(Stroke::new(1.0, STATUS_INFO_FG.gamma_multiply(0.6)))
            .corner_radius(CornerRadius::same(theme::RADIUS_SM))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(notice)
                        .size(11.0)
                        .color(STATUS_INFO_FG),
                );
            });
        ui.add_space(6.0);
    }

    // 2. Settings & Launch Card
    egui::Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Số vật phẩm muốn nhặt")
                        .size(12.0)
                        .strong()
                        .color(GOLD_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut count_val = state.route_node_count;
                    if action_button(
                        ui,
                        "+",
                        false,
                        false,
                        Vec2::new(26.0, 24.0),
                        count_val < MAX_ROUTE_NODE_COUNT,
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::SetRouteNodeCount(
                            (count_val + 1).min(MAX_ROUTE_NODE_COUNT),
                        ));
                    }
                    let drag = ui.add(
                        egui::DragValue::new(&mut count_val)
                            .range(MIN_ROUTE_NODE_COUNT..=MAX_ROUTE_NODE_COUNT)
                            .speed(0.4)
                            .suffix(" node"),
                    );
                    if drag.changed() {
                        actions.push(SidebarAction::SetRouteNodeCount(
                            count_val.clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT),
                        ));
                    }
                    if action_button(
                        ui,
                        "−",
                        false,
                        false,
                        Vec2::new(26.0, 24.0),
                        count_val > MIN_ROUTE_NODE_COUNT,
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::SetRouteNodeCount(
                            count_val.saturating_sub(1).max(MIN_ROUTE_NODE_COUNT),
                        ));
                    }
                });
            });

            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let preset_w = ((ui.available_width() - 20.0) / 5.0).max(40.0);
                for preset in [5usize, 10, 15, 25, 50] {
                    let selected = state.route_node_count == preset;
                    if action_button(
                        ui,
                        &preset.to_string(),
                        selected,
                        false,
                        Vec2::new(preset_w, 22.0),
                        true,
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::SetRouteNodeCount(preset));
                    }
                }
            });

            ui.add_space(7.0);
            ui.label(
                egui::RichText::new("Điểm dịch chuyển hỗ trợ rút ngắn đường")
                    .size(11.5)
                    .strong()
                    .color(GOLD_PRIMARY),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let half_w = ((ui.available_width() - 6.0) * 0.5).max(100.0);
                let tp_label = if state.route_available_teleports > 0 {
                    format!("Điểm dịch chuyển ({})", state.route_available_teleports)
                } else {
                    "Điểm dịch chuyển".to_owned()
                };
                if action_button(
                    ui,
                    &tp_label,
                    state.route_use_teleports,
                    false,
                    Vec2::new(half_w, 25.0),
                    true,
                )
                .on_hover_text("Cho phép tele tới Điểm dịch chuyển gần vật phẩm để rút ngắn lộ trình")
                .clicked()
                {
                    actions.push(SidebarAction::ToggleRouteUseTeleports);
                }
                let st_label = if state.route_available_statues > 0 {
                    format!("Thất Thiên Tượng ({})", state.route_available_statues)
                } else {
                    "Thất Thiên Tượng".to_owned()
                };
                if action_button(
                    ui,
                    &st_label,
                    state.route_use_statues,
                    false,
                    Vec2::new(half_w, 25.0),
                    true,
                )
                .on_hover_text("Cho phép tele tới Thất Thiên Thần Tượng để rút ngắn lộ trình")
                .clicked()
                {
                    actions.push(SidebarAction::ToggleRouteUseStatues);
                }
            });

            if state.route_use_teleports || state.route_use_statues {
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Phạt tele:")
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    )
                    .on_hover_text(
                        "Khoảng cách quy đổi cho 1 lần dịch chuyển (giá trị nhỏ = ưu tiên tele nhiều hơn, 0 = bỏ qua thời gian loading)",
                    );
                    let mut cost_val = state.route_teleport_cost;
                    let drag = ui.add(
                        egui::DragValue::new(&mut cost_val)
                            .range(0.0..=MAX_TELEPORT_COST)
                            .speed(2.0)
                            .fixed_decimals(0),
                    );
                    if drag.changed() {
                        actions.push(SidebarAction::SetRouteTeleportCost(
                            cost_val.clamp(0.0, MAX_TELEPORT_COST),
                        ));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (lbl, val) in [("Xa", 140.0f64), ("Chuẩn", 60.0), ("Gần", 0.0)] {
                            let selected = (state.route_teleport_cost - val).abs() < 1.0;
                            if action_button(
                                ui,
                                lbl,
                                selected,
                                false,
                                Vec2::new(44.0, 22.0),
                                true,
                            )
                            .clicked()
                            {
                                actions.push(SidebarAction::SetRouteTeleportCost(val));
                            }
                        }
                    });
                });
            }

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!(
                    "{} loại đã chọn  ·  {} điểm hợp lệ trên map",
                    state.route_label_ids.len(),
                    state.route_eligible_total
                ))
                .size(11.0)
                .color(if state.route_eligible_total > 0 {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                }),
            );

            if !state.has_player {
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(STATUS_WARN_BG)
                    .stroke(Stroke::new(1.0, STATUS_WARN_FG.gamma_multiply(0.6)))
                    .corner_radius(CornerRadius::same(theme::RADIUS_SM))
                    .inner_margin(egui::Margin::symmetric(7, 4))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(
                                "Chưa có vị trí nhân vật — hãy định vị hoặc bật Live trước.",
                            )
                            .size(10.5)
                            .color(STATUS_WARN_FG),
                        );
                    });
            } else if !state.show_markers {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Đang tắt hiển thị marker trên bản đồ.")
                        .size(10.5)
                        .color(STATUS_WARN_FG),
                );
            }

            ui.add_space(7.0);
            let can_build = state.has_player && state.route_eligible_total > 0;
            let cta_label = if state.active_route.is_some() {
                "Khởi Tạo Lại Route Ngắn Nhất"
            } else {
                "Tạo Route Ngắn Nhất"
            };
            if action_button(
                ui,
                cta_label,
                false,
                true,
                Vec2::new(ui.available_width(), 34.0),
                can_build,
            )
            .clicked()
            {
                actions.push(SidebarAction::BuildRoute);
            }
        });

    ui.add_space(8.0);

    // 3. Dedicated Marker Category Selector for Navigation
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Loại Vật Phẩm Điều Hướng")
                .size(12.0)
                .strong()
                .color(GOLD_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if compact_link(ui, "Bỏ chọn").clicked() {
                actions.push(SidebarAction::ClearRouteLabels);
            }
            if compact_link(ui, "Đang hiện").clicked() {
                actions.push(SidebarAction::SyncRouteLabelsFromVisible);
            }
        });
    });
    ui.add_space(4.0);

    draw_route_search_bar(ui, state);
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        let only_vis = *state.route_only_visible_on_map;
        if action_button(
            ui,
            if only_vis {
                "Đang lọc: Loại bật trên map"
            } else {
                "Hiện tất cả loại vật phẩm"
            },
            only_vis,
            false,
            Vec2::new(ui.available_width(), 24.0),
            true,
        )
        .clicked()
        {
            *state.route_only_visible_on_map = !only_vis;
        }
    });

    ui.add_space(6.0);
    draw_route_category_grid(ui, state, actions);
}

fn draw_route_search_bar(ui: &mut egui::Ui, state: &mut SidebarState<'_>) {
    let output = egui::Frame::NONE
        .fill(BG_VOID)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                theme::draw_vector_icon(
                    ui.painter(),
                    icon_rect.center(),
                    theme::ICON_SM,
                    VectorIcon::Search,
                    TEXT_SECONDARY,
                );
                let edit = ui.add(
                    egui::TextEdit::singleline(state.route_search)
                        .frame(egui::Frame::NONE)
                        .hint_text("Tìm vật phẩm đưa vào route...")
                        .desired_width((ui.available_width() - 36.0).max(40.0))
                        .text_color(TEXT_PRIMARY),
                );
                if !state.route_search.is_empty()
                    && icon_button(ui, VectorIcon::Close, "Xóa tìm kiếm").clicked()
                {
                    state.route_search.clear();
                }
                edit.has_focus()
            })
            .inner
        });
    if output.inner {
        ui.painter().rect_stroke(
            output.response.rect,
            CornerRadius::same(theme::RADIUS_PILL),
            Stroke::new(1.0, ANEMO_ACCENT),
            StrokeKind::Inside,
        );
    }
}

fn draw_route_category_grid(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let query = state.route_search.trim().to_lowercase();
    let only_vis = *state.route_only_visible_on_map;
    egui::ScrollArea::vertical()
        .id_salt("route_category_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut any_shown = false;
            for group in state.filter_groups {
                let filtered: Vec<&SidebarFilterItem> = group
                    .items
                    .iter()
                    .filter(|item| {
                        let matches_query = query.is_empty()
                            || item.search_name.to_lowercase().contains(&query)
                            || item.label_id.to_string().contains(&query);
                        if !matches_query {
                            return false;
                        }
                        if only_vis {
                            state.visible_label_ids.contains(&item.label_id)
                                || state.route_label_ids.contains(&item.label_id)
                        } else {
                            true
                        }
                    })
                    .collect();
                if filtered.is_empty() {
                    continue;
                }
                any_shown = true;
                let expanded = !query.is_empty()
                    || !state.route_collapsed_groups.contains(&group.group_key);
                let selected_count = count_active_in_group(&filtered, state.route_label_ids);

                ui.horizontal(|ui| {
                    let chevron = disclosure_button(
                        ui,
                        expanded,
                        if expanded {
                            "Thu gọn nhóm"
                        } else {
                            "Mở rộng nhóm"
                        },
                    );
                    if chevron.clicked() && query.is_empty() {
                        if expanded {
                            state
                                .route_collapsed_groups
                                .insert(group.group_key.clone());
                        } else {
                            state.route_collapsed_groups.remove(&group.group_key);
                        }
                    }
                    ui.label(
                        egui::RichText::new(&group.title)
                            .strong()
                            .size(12.0)
                            .color(GOLD_PRIMARY),
                    );
                    egui::Frame::NONE
                        .fill(BG_VOID)
                        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format!("{selected_count}/{}", filtered.len()))
                                    .size(10.0)
                                    .color(if selected_count > 0 {
                                        ANEMO_ACCENT
                                    } else {
                                        TEXT_SECONDARY
                                    }),
                            );
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if compact_link(ui, "Chọn/Bỏ").clicked() {
                            actions.push(SidebarAction::ToggleRouteGroupLabels(
                                group.group_key.clone(),
                            ));
                        }
                    });
                });

                if expanded {
                    let card_width = ((ui.available_width() - 6.0) * 0.5).max(0.0);
                    for row in filtered.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for item in row {
                                draw_route_label_card(ui, card_width, item, state, actions);
                            }
                            if row.len() == 1 {
                                ui.allocate_exact_size(Vec2::new(card_width, 46.0), Sense::hover());
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
                ui.add_space(4.0);
            }

            if !any_shown {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(
                        "Không có loại vật phẩm nào khớp bộ lọc. Hãy bật loại điểm ở tab Đánh Dấu hoặc tắt lọc 'Loại bật trên map'.",
                    )
                    .size(11.0)
                    .color(TEXT_SECONDARY),
                );
            }
        });
}

fn draw_route_label_card(
    ui: &mut egui::Ui,
    width: f32,
    item: &SidebarFilterItem,
    state: &SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let selected = state.route_label_ids.contains(&item.label_id);
    let visible_on_map = state.visible_label_ids.contains(&item.label_id);
    let eligible = state
        .route_eligible_by_label
        .get(&item.label_id)
        .copied()
        .unwrap_or(0);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if hovered {
        BG_SURFACE_HOVER
    } else if selected {
        Color32::from_rgb(27, 46, 52)
    } else {
        BG_SURFACE
    };
    let border = if selected {
        ANEMO_ACCENT
    } else if hovered {
        GOLD_PRIMARY
    } else {
        BORDER_SUBTLE
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::RADIUS_MD),
        fill,
        Stroke::new(if selected || hovered { 1.2 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 3.0, rect.bottom())),
            CornerRadius::same(theme::RADIUS_MD),
            ANEMO_ACCENT,
        );
    }

    let medallion = Rect::from_center_size(
        Pos2::new(rect.left() + 24.0, rect.center().y),
        Vec2::splat(30.0),
    );
    ui.painter()
        .circle_filled(medallion.center(), 15.0, BG_VOID);
    ui.painter().circle_stroke(
        medallion.center(),
        14.5,
        Stroke::new(1.0, if selected { ANEMO_ACCENT } else { GOLD_MUTED }),
    );
    if let Some(texture) = state.sidebar_icon_textures.get(&item.label_id) {
        let texture_size = texture.resolution_vec2();
        let image_size = texture_size * (22.0 / texture_size.x.max(texture_size.y).max(1.0));
        let image_rect = Rect::from_center_size(medallion.center(), image_size);
        let tint = if visible_on_map {
            Color32::WHITE
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 110)
        };
        ui.painter().image(
            texture.id(),
            image_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    } else {
        ui.painter().circle_filled(
            medallion.center(),
            4.0,
            if selected { ANEMO_ACCENT } else { GOLD_MUTED },
        );
    }

    let name = truncate_chars(&item.name, 14);
    let text_left = rect.left() + 45.0;
    let text_right = rect.right() - 6.0;
    let name_color = if selected {
        TEXT_PRIMARY
    } else if visible_on_map {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    };
    let name_galley = ui.painter().layout(
        name,
        egui::FontId::proportional(11.0),
        name_color,
        (text_right - text_left).max(10.0),
    );
    ui.painter().galley(
        Pos2::new(text_left, rect.top() + 6.0),
        name_galley,
        name_color,
    );

    let sub_text = if !visible_on_map {
        "Ẩn trên map".to_owned()
    } else {
        format!("{eligible} hợp lệ")
    };
    let sub_color = if !visible_on_map {
        TEXT_MUTED
    } else if selected && eligible > 0 {
        ANEMO_ACCENT
    } else if eligible > 0 {
        GOLD_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    ui.painter().text(
        Pos2::new(text_left, rect.bottom() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        sub_text,
        egui::FontId::proportional(10.0),
        sub_color,
    );
    if response.clicked() {
        actions.push(SidebarAction::ToggleRouteLabel(item.label_id));
    }
    response.on_hover_text(format!(
        "{}\nHợp lệ trên map (chưa ghim): {} / {} tổng\n{}",
        item.name,
        eligible,
        item.count,
        if visible_on_map {
            "Click để thêm/bỏ khỏi danh sách điều hướng"
        } else {
            "Loại này đang tắt ở tab Đánh Dấu (sẽ không được đưa vào route khi đang tắt)"
        }
    ));
}

fn draw_locator_tab(ui: &mut egui::Ui, state: &SidebarState<'_>, actions: &mut Vec<SidebarAction>) {
    ui.add_space(8.0);
    let live_label = if state.is_live {
        "Dừng theo dõi Live [L]"
    } else {
        "Theo dõi Live [L]"
    };
    let live_response = if state.is_live {
        status_button(
            ui,
            live_label,
            STATUS_LIVE_BG,
            STATUS_LIVE_FG,
            state.locator_ready,
        )
    } else {
        ui.add_enabled_ui(state.locator_ready, |ui| {
            theme::genshin_pill_button(
                ui,
                live_label,
                false,
                true,
                Vec2::new(ui.available_width(), 36.0),
            )
        })
        .inner
    };
    if live_response.clicked() {
        actions.push(SidebarAction::ToggleLive);
    }
    ui.add_space(8.0);

    let action_width = ((ui.available_width() - 8.0) * 0.5).max(0.0);
    for (left, right) in [
        ("Bám Camera [F]", "Định vị ảnh..."),
        ("Tới vị trí", "Tự ẩn bong bóng"),
    ] {
        ui.horizontal(|ui| {
            let response = action_button(
                ui,
                left,
                state.follow_player && left.starts_with("Bám Camera"),
                false,
                Vec2::new(action_width, 32.0),
                if left.starts_with("Bám Camera") {
                    state.locator_ready
                } else {
                    state.has_player
                },
            );
            if response.clicked() {
                actions.push(if left.starts_with("Bám Camera") {
                    SidebarAction::ToggleFollow
                } else {
                    SidebarAction::FocusPlayer
                });
            }

            let enabled = if right.starts_with("Định vị ảnh") {
                state.locator_ready && !state.single_locate_busy
            } else {
                true
            };
            let response = action_button(
                ui,
                right,
                right.starts_with("Tự ẩn") && state.auto_bubble_enabled,
                false,
                Vec2::new(action_width, 32.0),
                enabled,
            );
            let response = if right.starts_with("Định vị ảnh") {
                response.on_hover_text("Chọn ảnh chụp màn hình hoặc minimap (hoặc Ctrl+V)")
            } else {
                response
            };
            if response.clicked() {
                actions.push(if right.starts_with("Định vị ảnh") {
                    SidebarAction::PickImage
                } else {
                    SidebarAction::ToggleAutoBubble
                });
            }
        });
        ui.add_space(4.0);
    }
    if action_button(
        ui,
        "Bong bóng nổi [B]",
        false,
        false,
        Vec2::new(ui.available_width(), 32.0),
        true,
    )
    .clicked()
    {
        actions.push(SidebarAction::EnterBubble);
    }

    if state.badge_state == LocatorBadgeState::Missing {
        ui.add_space(8.0);
        if status_button(
            ui,
            "Tạo index từ tile cache",
            STATUS_WARN_BG,
            STATUS_WARN_FG,
            true,
        )
        .clicked()
        {
            actions.push(SidebarAction::BuildIndex);
        }
    }

    let hz = state.scan_hz.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ);
    let interval_ms = (1000.0 / hz).round() as u32;
    ui.add_space(8.0);
    theme::genshin_card_frame(false).show(ui, |ui| {
        ui.label(
            egui::RichText::new(format!("Tần số quét: {:.1} Hz ({} ms)", hz, interval_ms))
                .size(12.0)
                .strong()
                .color(GOLD_PRIMARY),
        );
        let mut slider_hz = hz;
        if ui
            .add(
                egui::Slider::new(&mut slider_hz, MIN_SCAN_HZ..=MAX_SCAN_HZ)
                    .step_by(0.5)
                    .show_value(false),
            )
            .changed()
        {
            actions.push(SidebarAction::SetScanHz(slider_hz));
        }
        ui.horizontal(|ui| {
            for preset in [1.0_f32, 2.0, 4.0, 8.0, 10.0] {
                if theme::genshin_pill_button(
                    ui,
                    &format!("{}Hz", preset as u32),
                    (hz - preset).abs() < 0.01,
                    false,
                    Vec2::new(46.0, 25.0),
                )
                .clicked()
                {
                    actions.push(SidebarAction::SetScanHz(preset));
                }
            }
        });
    });

    ui.add_space(8.0);
    let status_card = theme::genshin_card_frame(false).show(ui, |ui| {
        ui.label(
            egui::RichText::new(state.locator_status_text)
                .size(12.0)
                .color(TEXT_SECONDARY),
        );
    });
    ui.painter().line_segment(
        [
            status_card.response.rect.left_top(),
            status_card.response.rect.left_bottom(),
        ],
        Stroke::new(2.0, GOLD_PRIMARY),
    );
}

fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    primary: bool,
    size: Vec2,
    enabled: bool,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        theme::genshin_pill_button(ui, label, active, primary, size)
    })
    .inner
}

fn status_button(
    ui: &mut egui::Ui,
    label: &str,
    fill: Color32,
    foreground: Color32,
    enabled: bool,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
        let hovered = response.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().rect(
            rect,
            CornerRadius::same(theme::RADIUS_PILL),
            if hovered {
                fill.gamma_multiply(1.25)
            } else {
                fill
            },
            Stroke::new(1.0, foreground),
            StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.0),
            foreground,
        );
        response
    })
    .inner
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

fn count_active_in_group(items: &[&SidebarFilterItem], visible_ids: &HashSet<i64>) -> usize {
    items
        .iter()
        .filter(|item| visible_ids.contains(&item.label_id))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_preserves_multibyte_vietnamese() {
        assert_eq!(truncate_chars("Định vị nhân vật", 7), "Định vị…");
        assert_eq!(truncate_chars("Bản đồ", 20), "Bản đồ");
    }

    #[test]
    fn counts_visible_labels_in_filtered_group() {
        let items = vec![
            SidebarFilterItem {
                label_id: 1,
                name: "Một".to_owned(),
                search_name: "mot".to_owned(),
                count: 2,
                parent_key: "group".to_owned(),
            },
            SidebarFilterItem {
                label_id: 2,
                name: "Hai".to_owned(),
                search_name: "hai".to_owned(),
                count: 3,
                parent_key: "group".to_owned(),
            },
        ];
        let visible = HashSet::from([2]);
        assert_eq!(
            count_active_in_group(&items.iter().collect::<Vec<_>>(), &visible),
            1
        );
    }

    #[test]
    fn sidebar_renders_all_tabs_headlessly() {
        let context = egui::Context::default();
        let mut filter_search = String::new();
        let mut route_search = String::new();
        let mut collapsed_groups = HashSet::new();
        let mut route_collapsed_groups = HashSet::new();
        let mut route_only_visible_on_map = true;
        let mut regions_expanded = true;
        let mut hoyomap_cookie_editor_open = true;
        let mut hoyomap_cookie_input = String::new();
        let areas = vec![SidebarAreaItem {
            area_id: 1,
            name: "Mondstadt".to_owned(),
            count: 5,
        }];
        let groups = vec![SidebarFilterGroup {
            group_key: "resources".to_owned(),
            title: "Tài nguyên".to_owned(),
            items: vec![SidebarFilterItem {
                label_id: 1,
                name: "Hoa Cecilia".to_owned(),
                search_name: "hoa cecilia".to_owned(),
                count: 5,
                parent_key: "resources".to_owned(),
            }],
        }];
        let visible_areas = HashSet::from([1]);
        let visible_labels = HashSet::from([1]);
        let route_labels = HashSet::from([1]);
        let route_eligible = HashMap::from([(1, 3)]);
        let textures = HashMap::new();

        for (tab, badge_state) in [
            (SidebarTab::Markers, LocatorBadgeState::Live),
            (SidebarTab::Markers, LocatorBadgeState::Ready),
            (SidebarTab::Route, LocatorBadgeState::Live),
            (SidebarTab::Locator, LocatorBadgeState::Building),
            (SidebarTab::Locator, LocatorBadgeState::Missing),
            (SidebarTab::Locator, LocatorBadgeState::Error),
            (SidebarTab::Locator, LocatorBadgeState::Loading),
        ] {
            let mut active_tab = tab;
            let _ = context.run_ui(egui::RawInput::default(), |ui| {
                let mut state = SidebarState {
                    active_tab: &mut active_tab,
                    filter_search: &mut filter_search,
                    route_search: &mut route_search,
                    collapsed_groups: &mut collapsed_groups,
                    route_collapsed_groups: &mut route_collapsed_groups,
                    route_only_visible_on_map: &mut route_only_visible_on_map,
                    regions_expanded: &mut regions_expanded,
                    badge_state,
                    locator_ready: true,
                    is_live: false,
                    follow_player: false,
                    has_player: true,
                    show_markers: true,
                    single_locate_busy: false,
                    auto_bubble_enabled: false,
                    scan_hz: 4.0,
                    locator_status_text: "Định vị sẵn sàng",
                    visible_markers_count: 5,
                    selected_labels_count: 1,
                    total_labels_count: 1,
                    show_pinned_markers: true,
                    pinned_markers_count: 2,
                    hoyomap_has_cookie: badge_state == LocatorBadgeState::Live,
                    hoyomap_sync_busy: false,
                    hoyomap_cookie_editor_open: &mut hoyomap_cookie_editor_open,
                    hoyomap_cookie_input: &mut hoyomap_cookie_input,
                    hoyomap_status_text: "Chưa gắn Cookie HoYoLAB",
                    hoyomap_error_text: None,
                    area_items: &areas,
                    visible_area_ids: &visible_areas,
                    filter_groups: &groups,
                    visible_label_ids: &visible_labels,
                    route_node_count: 15,
                    route_label_ids: &route_labels,
                    route_use_teleports: true,
                    route_use_statues: true,
                    route_teleport_cost: 60.0,
                    route_available_teleports: 120,
                    route_available_statues: 16,
                    route_eligible_by_label: &route_eligible,
                    route_eligible_total: 3,
                    active_route: Some(SidebarRouteSummary {
                        completed: 1,
                        total: 3,
                        item_completed: 1,
                        item_total: 2,
                        teleport_steps: 1,
                        next_order: Some(2),
                        next_label_name: "Điểm dịch chuyển".to_owned(),
                        next_is_teleport: tab == SidebarTab::Route,
                        dist_to_next: Some(42.0),
                        remaining_dist: 120.0,
                    }),
                    route_notice: None,
                    sidebar_icon_textures: &textures,
                };
                let _ = draw_genshin_sidebar(ui, &mut state);
            });
        }
    }
}
