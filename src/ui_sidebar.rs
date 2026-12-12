use crate::config::{MAX_SCAN_HZ, MIN_SCAN_HZ};
use crate::route::{MAX_ROUTE_NODE_COUNT, MAX_TELEPORT_COST, MIN_ROUTE_NODE_COUNT};
use crate::theme::{
    self, VectorIcon, ANEMO_ACCENT, BG_PANEL, BG_PANEL_HUD, BG_RAIL, BG_SURFACE, BG_SURFACE_ACTIVE,
    BG_SURFACE_HOVER, BG_TILE_DARK, BG_VOID, BORDER_SUBTLE, GOLD_BRIGHT, GOLD_MUTED, GOLD_PRIMARY,
    PARCHMENT_CREAM, PARCHMENT_TEXT, STATUS_ERR_BG, STATUS_ERR_FG, STATUS_INFO_BG, STATUS_INFO_FG,
    STATUS_LIVE_BG, STATUS_LIVE_FG, STATUS_WARN_BG, STATUS_WARN_FG, TELEPORT_ACCENT,
    TELEPORT_TEXT_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui_assets::UiAssets;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, Pos2, Rect, Sense, Shadow,
    Stroke, StrokeKind, TextureHandle, Vec2,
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

#[allow(dead_code)]
pub struct SidebarState<'a> {
    pub canvas_rect: Rect,
    pub sidebar_open: bool,
    pub region_dropdown_open: &'a mut bool,
    pub active_category_key: &'a mut Option<String>,
    pub scroll_to_category: &'a mut Option<String>,
    pub active_pins_bar_collapsed: &'a mut bool,
    pub ui_assets: &'a UiAssets,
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

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarAction {
    OpenSidebar,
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

pub struct SidebarOutput {
    pub actions: Vec<SidebarAction>,
    pub pointer_over_sidebar: bool,
    pub panel_rect: Option<Rect>,
}

fn track_rect_hover(response: &egui::Response, pointer: Option<Pos2>, over: &mut bool) {
    *over |= response.hovered()
        || response.dragged()
        || pointer.is_some_and(|p| response.rect.contains(p));
}

fn rail_category_label(title: &str) -> &str {
    match title {
        "Điểm Dịch Chuyển & Bí Cảnh" => "Điểm Dịch Chuyển",
        "Thần Đồng & Thu Thập" => "Vật Thu Thập Quý Hiếm",
        "Rương Báu" => "Rương",
        "Giải Đố & Khám Phá" => "Rương Giải Đố",
        "Đặc Sản Địa Phương" => "Đặc Sản Khu Vực",
        "Khoáng Sản" => "Khoáng Vật",
        "Nguyên Liệu & Thực Phẩm" => "Túi/Nguyên Liệu",
        "Gỗ" => "Gỗ",
        "Quái Vật & Thủ Lĩnh" => "Kẻ Địch",
        "Nhiệm Vụ & Tương Tác" => "Kiến Thức",
        "Điểm Câu Cá" => "Câu Cá",
        "Sinh Vật Hoang Dã" => "Động Vật",
        "Lối Vào & Địa Hình" => "Lối Vào",
        "Điểm Khác" => "Khác",
        other => other,
    }
}

pub fn draw_genshin_sidebar_overlay(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
) -> SidebarOutput {
    let ctx = ui.ctx().clone();
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let canvas = state.canvas_rect;
    let mut actions = Vec::new();
    let mut pointer_over_sidebar = false;
    let mut panel_rect = None;

    let panel_w = 376.0_f32.min((canvas.width() - 88.0).max(260.0));
    let panel_h = (canvas.height() - 32.0).max(240.0);
    let panel_pos = Pos2::new(canvas.left() + 16.0, canvas.top() + 16.0);

    if state.sidebar_open {
        let area = egui::Area::new(egui::Id::unique("hoyolab_floating_sidebar"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel_pos)
            .constrain_to(canvas)
            .show(&ctx, |ui| {
                ui.set_min_size(Vec2::new(panel_w, panel_h));
                ui.set_max_size(Vec2::new(panel_w, panel_h));
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                    ))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .show(ui, |ui| {
                        ui.set_width(panel_w);
                        ui.set_min_height(panel_h);
                        ui.set_max_height(panel_h);

                        match *state.active_tab {
                            SidebarTab::Markers => {
                                draw_markers_view(ui, panel_w, panel_h, state, &mut actions);
                            }
                            SidebarTab::Route => {
                                draw_route_drawer(ui, panel_w, panel_h, state, &mut actions);
                            }
                            SidebarTab::Locator => {
                                draw_locator_drawer(ui, panel_w, panel_h, state, &mut actions);
                            }
                        }
                    });
            });
        panel_rect = Some(area.response.rect);
        track_rect_hover(&area.response, pointer, &mut pointer_over_sidebar);
    }

    // Outside-right edge controls: Collapse/Expand tab, Location/Live button, Active Pins quick bar
    let edge_x = if state.sidebar_open {
        panel_pos.x + panel_w
    } else {
        canvas.left() + 16.0
    };

    let tab_area = egui::Area::new(egui::Id::unique("hoyolab_sidebar_fold_tab"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(edge_x, canvas.top() + 28.0))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0, 40.0), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let radius = if state.sidebar_open {
                CornerRadius {
                    nw: 0,
                    ne: 10,
                    se: 10,
                    sw: 0,
                }
            } else {
                CornerRadius::same(10)
            };
            ui.painter().rect(
                rect,
                radius,
                if hovered { BG_SURFACE_HOVER } else { BG_PANEL_HUD },
                Stroke::new(
                    1.0,
                    if hovered {
                        GOLD_BRIGHT
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 24)
                    },
                ),
                StrokeKind::Inside,
            );
            theme::draw_vector_icon(
                ui.painter(),
                rect.center(),
                theme::ICON_MD,
                if state.sidebar_open {
                    VectorIcon::ChevronLeft
                } else {
                    VectorIcon::ChevronRight
                },
                if hovered { GOLD_BRIGHT } else { TEXT_PRIMARY },
            );
            if resp.clicked() {
                actions.push(if state.sidebar_open {
                    SidebarAction::CollapseSidebar
                } else {
                    SidebarAction::OpenSidebar
                });
            }
            let resp = resp.on_hover_text(if state.sidebar_open {
                "Thu gọn bảng điều khiển"
            } else {
                "Mở bảng điều khiển"
            });
            track_rect_hover(&resp, pointer, &mut pointer_over_sidebar);
        });
    track_rect_hover(&tab_area.response, pointer, &mut pointer_over_sidebar);

    let loc_x = edge_x + if state.sidebar_open { 10.0 } else { 0.0 };
    let loc_area = egui::Area::new(egui::Id::unique("hoyolab_sidebar_loc_btn"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(loc_x, canvas.top() + 80.0))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let fill = if state.is_live {
                STATUS_LIVE_BG
            } else if hovered {
                BG_SURFACE_HOVER
            } else {
                BG_PANEL_HUD
            };
            let stroke_col = if state.is_live {
                STATUS_LIVE_FG
            } else if hovered {
                GOLD_BRIGHT
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 24)
            };
            let icon_col = if state.is_live {
                STATUS_LIVE_FG
            } else if hovered {
                GOLD_BRIGHT
            } else {
                TEXT_PRIMARY
            };
            ui.painter().rect(
                rect,
                CornerRadius::same(8),
                fill,
                Stroke::new(1.0, stroke_col),
                StrokeKind::Inside,
            );
            theme::draw_vector_icon(
                ui.painter(),
                rect.center(),
                theme::ICON_LG,
                VectorIcon::Crosshair,
                icon_col,
            );
            if resp.clicked() {
                if state.has_player {
                    actions.push(SidebarAction::FocusPlayer);
                } else {
                    *state.active_tab = SidebarTab::Locator;
                    if !state.sidebar_open {
                        actions.push(SidebarAction::OpenSidebar);
                    }
                }
            }
            let tooltip = if state.has_player {
                "Tới vị trí nhân vật"
            } else {
                "Mở La Bàn Định Vị"
            };
            let resp = resp.on_hover_text(tooltip);
            track_rect_hover(&resp, pointer, &mut pointer_over_sidebar);
        });
    track_rect_hover(&loc_area.response, pointer, &mut pointer_over_sidebar);

    // Active Filter Quick Pill Bar
    if state.sidebar_open
        && *state.active_tab == SidebarTab::Markers
        && !state.visible_label_ids.is_empty()
    {
        let mut active_items: Vec<&SidebarFilterItem> = Vec::new();
        for g in state.filter_groups {
            for it in &g.items {
                if state.visible_label_ids.contains(&it.label_id) {
                    active_items.push(it);
                }
            }
        }
        if !active_items.is_empty() {
            let max_shown = 8usize;
            let shown_count = active_items.len().min(max_shown);
            let extra = active_items.len().saturating_sub(max_shown);
            let pill_area = egui::Area::new(egui::Id::unique("hoyolab_active_pins_pill"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(edge_x + 10.0, canvas.top() + 130.0))
                .constrain_to(canvas)
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(BG_PANEL_HUD)
                        .stroke(Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                        ))
                        .corner_radius(CornerRadius::same(20))
                        .inner_margin(Margin::symmetric(5, 6))
                        .show(ui, |ui| {
                            ui.set_width(30.0);
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 5.0;
                                let (chev_rect, chev_resp) =
                                    ui.allocate_exact_size(Vec2::new(26.0, 18.0), Sense::click());
                                if chev_resp.hovered() {
                                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                                }
                                let c = chev_rect.center();
                                let col = if chev_resp.hovered() {
                                    GOLD_BRIGHT
                                } else {
                                    TEXT_SECONDARY
                                };
                                if *state.active_pins_bar_collapsed {
                                    ui.painter().line(
                                        vec![
                                            Pos2::new(c.x - 4.0, c.y - 2.0),
                                            Pos2::new(c.x, c.y + 2.0),
                                            Pos2::new(c.x + 4.0, c.y - 2.0),
                                        ],
                                        Stroke::new(1.6, col),
                                    );
                                } else {
                                    ui.painter().line(
                                        vec![
                                            Pos2::new(c.x - 4.0, c.y + 2.0),
                                            Pos2::new(c.x, c.y - 2.0),
                                            Pos2::new(c.x + 4.0, c.y + 2.0),
                                        ],
                                        Stroke::new(1.6, col),
                                    );
                                }
                                if chev_resp.clicked() {
                                    *state.active_pins_bar_collapsed =
                                        !*state.active_pins_bar_collapsed;
                                }
                                let chev_resp = chev_resp.on_hover_text(
                                    if *state.active_pins_bar_collapsed {
                                        "Mở rộng danh sách ghim đang bật"
                                    } else {
                                        "Thu gọn danh sách ghim đang bật"
                                    },
                                );
                                track_rect_hover(&chev_resp, pointer, &mut pointer_over_sidebar);

                                if !*state.active_pins_bar_collapsed {
                                    for item in active_items.iter().take(shown_count) {
                                        let (b_rect, b_resp) = ui.allocate_exact_size(
                                            Vec2::splat(30.0),
                                            Sense::click(),
                                        );
                                        let hov = b_resp.hovered();
                                        if hov {
                                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        ui.painter().circle_filled(
                                            b_rect.center(),
                                            14.5,
                                            BG_TILE_DARK,
                                        );
                                        ui.painter().circle_stroke(
                                            b_rect.center(),
                                            14.0,
                                            Stroke::new(
                                                1.0,
                                                if hov { GOLD_BRIGHT } else { GOLD_MUTED },
                                            ),
                                        );
                                        if let Some(tex) =
                                            state.sidebar_icon_textures.get(&item.label_id)
                                        {
                                            let ts = tex.resolution_vec2();
                                            let sz = ts * (20.0 / ts.x.max(ts.y).max(1.0));
                                            ui.painter().image(
                                                tex.id(),
                                                Rect::from_center_size(b_rect.center(), sz),
                                                Rect::from_min_max(
                                                    Pos2::ZERO,
                                                    Pos2::new(1.0, 1.0),
                                                ),
                                                Color32::WHITE,
                                            );
                                        } else {
                                            ui.painter().circle_filled(
                                                b_rect.center(),
                                                4.0,
                                                GOLD_PRIMARY,
                                            );
                                        }
                                        if b_resp.clicked() {
                                            actions.push(SidebarAction::ToggleLabel(item.label_id));
                                        }
                                        let b_resp = b_resp.on_hover_text(format!(
                                            "{} ({})\nClick để tắt",
                                            item.name, item.count
                                        ));
                                        track_rect_hover(
                                            &b_resp,
                                            pointer,
                                            &mut pointer_over_sidebar,
                                        );
                                    }
                                    if extra > 0 {
                                        ui.label(
                                            egui::RichText::new(format!("+{extra}"))
                                                .size(10.0)
                                                .strong()
                                                .color(GOLD_PRIMARY),
                                        );
                                    }
                                }
                            });
                        });
                });
            track_rect_hover(&pill_area.response, pointer, &mut pointer_over_sidebar);
        }
    }

    if *state.active_tab != SidebarTab::Markers {
        actions.retain(|a| !matches!(a, SidebarAction::SearchChanged));
    }

    SidebarOutput {
        actions,
        pointer_over_sidebar,
        panel_rect,
    }
}

#[allow(dead_code)]
pub fn draw_genshin_sidebar(ui: &mut egui::Ui, state: &mut SidebarState<'_>) -> Vec<SidebarAction> {
    draw_genshin_sidebar_overlay(ui, state).actions
}

fn draw_markers_view(
    ui: &mut egui::Ui,
    panel_w: f32,
    panel_h: f32,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let panel_top = ui.cursor().top();

    // Header
    egui::Frame::NONE
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 14,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width((panel_w - 28.0).max(160.0));
            ui.horizontal(|ui| {
                // Determine current region title & emblem
                let (region_title, solo_area_id) = if state.visible_area_ids.is_empty()
                    || state.visible_area_ids.len() == state.area_items.len()
                {
                    ("Teyvat".to_string(), None)
                } else if state.visible_area_ids.len() == 1 {
                    let aid = *state.visible_area_ids.iter().next().unwrap();
                    let name = state
                        .area_items
                        .iter()
                        .find(|a| a.area_id == aid)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| "Teyvat".to_string());
                    (name, Some(aid))
                } else {
                    (format!("Teyvat ({} vùng)", state.visible_area_ids.len()), None)
                };

                let (emblem_rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                let emblem_tex = solo_area_id
                    .and_then(|aid| state.ui_assets.region_icon(aid))
                    .or(state.ui_assets.teyvat_crest.as_ref());
                if let Some(tex) = emblem_tex {
                    ui.painter().image(
                        tex.id(),
                        emblem_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter()
                        .circle_filled(emblem_rect.center(), 17.0, BG_RAIL);
                    theme::draw_vector_icon(
                        ui.painter(),
                        emblem_rect.center(),
                        20.0,
                        VectorIcon::Compass,
                        GOLD_BRIGHT,
                    );
                }

                ui.label(
                    egui::RichText::new(region_title)
                        .font(theme::serif_font(17.0))
                        .color(TEXT_PRIMARY),
                );

                // "Chuyển" pill button
                let switch_btn = draw_switch_pill(ui, *state.region_dropdown_open);
                if switch_btn.clicked() {
                    *state.region_dropdown_open = !*state.region_dropdown_open;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.is_live {
                        draw_status_badge(ui, state.badge_state);
                    }
                });
            });

            ui.add_space(10.0);

            // Search bar + "Ghim" (pinned markers) pill button
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let bag_w = 72.0;
                let search_w = (panel_w - 28.0 - bag_w - 8.0).max(110.0);
                draw_hoyolab_search_bar(ui, search_w, state, actions);

                let (bag_rect, bag_resp) =
                    ui.allocate_exact_size(Vec2::new(bag_w, 34.0), Sense::click());
                let hov = bag_resp.hovered();
                if hov {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let fill = if state.show_pinned_markers {
                    if hov { BG_SURFACE_HOVER } else { BG_SURFACE }
                } else if hov {
                    BG_SURFACE
                } else {
                    BG_RAIL
                };
                let stroke = if state.show_pinned_markers || hov {
                    GOLD_PRIMARY
                } else {
                    BORDER_SUBTLE
                };
                ui.painter().rect(
                    bag_rect,
                    CornerRadius::same(17),
                    fill,
                    Stroke::new(1.0, stroke),
                    StrokeKind::Inside,
                );
                theme::draw_vector_icon(
                    ui.painter(),
                    Pos2::new(bag_rect.left() + 18.0, bag_rect.center().y),
                    15.0,
                    VectorIcon::Backpack,
                    if state.show_pinned_markers {
                        GOLD_BRIGHT
                    } else {
                        TEXT_MUTED
                    },
                );
                ui.painter().text(
                    Pos2::new(bag_rect.left() + 34.0, bag_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Ghim",
                    FontId::proportional(12.5),
                    if state.show_pinned_markers {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                );
                if bag_resp.clicked() {
                    actions.push(SidebarAction::TogglePinnedMarkers);
                }
                let _ = bag_resp.on_hover_text(format!(
                    "Hiện/Ẩn điểm đã ghim ({}) [P]\nTrạng thái: {}",
                    state.pinned_markers_count,
                    if state.show_pinned_markers {
                        "Đang hiện"
                    } else {
                        "Đang ẩn"
                    }
                ));
            });
        });

    ui.painter().line_segment(
        [
            Pos2::new(ui.min_rect().left(), ui.cursor().top()),
            Pos2::new(ui.min_rect().left() + panel_w, ui.cursor().top()),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );

    let header_used = (ui.cursor().top() - panel_top).max(0.0);
    if *state.region_dropdown_open {
        let dropdown_h = (panel_h - header_used).max(120.0);
        draw_region_dropdown(ui, panel_w, dropdown_h, state, actions);
        return;
    }

    let footer_h = 56.0;
    let body_h = (panel_h - header_used - footer_h).max(100.0);
    let rail_w = 94.0;
    let grid_w = (panel_w - rail_w).max(160.0);

    ui.allocate_ui_with_layout(
        Vec2::new(panel_w, body_h),
        egui::Layout::left_to_right(egui::Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            draw_category_rail(ui, rail_w, body_h, state);
            draw_pin_tile_grid(ui, grid_w, body_h, state, actions);
        },
    );

    // Sticky Footer
    let footer_top = ui.cursor().top();
    ui.painter().line_segment(
        [
            Pos2::new(ui.min_rect().left(), footer_top),
            Pos2::new(ui.min_rect().left() + panel_w, footer_top),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(14, 9))
        .show(ui, |ui| {
            let cta_label = if state.selected_labels_count > 0 {
                "Làm mới"
            } else {
                "Hiện tất cả"
            };
            let cta = theme::draw_hoyolab_primary_cta(
                ui,
                cta_label,
                Some(VectorIcon::Refresh),
                false,
                Vec2::new((panel_w - 28.0).max(120.0), 38.0),
                true,
                state.ui_assets.pop_bg_texture.as_ref(),
            );
            if cta.clicked() {
                if state.selected_labels_count > 0 {
                    actions.push(SidebarAction::HideAllLabels);
                } else {
                    actions.push(SidebarAction::ShowAllLabels);
                }
            }
        });
}

fn draw_switch_pill(ui: &mut egui::Ui, open: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(76.0, 26.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(13),
        if open {
            BG_SURFACE_ACTIVE
        } else if hov {
            BG_SURFACE_HOVER
        } else {
            BG_SURFACE
        },
        Stroke::new(1.0, if open || hov { GOLD_PRIMARY } else { BORDER_SUBTLE }),
        StrokeKind::Inside,
    );
    theme::draw_vector_icon(
        ui.painter(),
        Pos2::new(rect.left() + 14.0, rect.center().y),
        12.0,
        VectorIcon::SwitchArrows,
        if open || hov { GOLD_BRIGHT } else { TEXT_SECONDARY },
    );
    ui.painter().text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Chuyển",
        FontId::proportional(11.5),
        if open || hov { GOLD_BRIGHT } else { TEXT_PRIMARY },
    );
    resp.on_hover_text("Chọn khu vực trên bản đồ")
}

fn draw_hoyolab_search_bar(
    ui: &mut egui::Ui,
    width: f32,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let output = egui::Frame::NONE
        .fill(BG_RAIL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(17))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(60.0));
            ui.horizontal(|ui| {
                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                theme::draw_vector_icon(
                    ui.painter(),
                    icon_r.center(),
                    theme::ICON_SM,
                    VectorIcon::Search,
                    TEXT_MUTED,
                );
                let clear_space = if state.filter_search.is_empty() { 4.0 } else { 24.0 };
                let edit = ui.add(
                    egui::TextEdit::singleline(state.filter_search)
                        .frame(egui::Frame::NONE)
                        .hint_text("Tìm phân loại ghim...")
                        .desired_width((ui.available_width() - clear_space).max(40.0))
                        .text_color(TEXT_PRIMARY),
                );
                if edit.changed() {
                    actions.push(SidebarAction::SearchChanged);
                }
                if !state.filter_search.is_empty()
                    && small_close_button(ui, "Xóa tìm kiếm").clicked()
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
            CornerRadius::same(17),
            Stroke::new(1.0, GOLD_PRIMARY),
            StrokeKind::Inside,
        );
    }
}

fn draw_region_dropdown(
    ui: &mut egui::Ui,
    panel_w: f32,
    body_h: f32,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let all_selected = !state.area_items.is_empty()
        && state.visible_area_ids.len() == state.area_items.len();
    let total_points: usize = state.area_items.iter().map(|a| a.count).sum();

    egui::Frame::NONE
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            let inner_w = (panel_w - 24.0).max(140.0);
            ui.set_width(inner_w);
            let avail_h = (body_h - 46.0).max(100.0);
            egui::ScrollArea::vertical()
                .id_salt("hoyolab_region_dropdown")
                .max_width(inner_w)
                .max_height(avail_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width((inner_w - 8.0).max(120.0));
                    ui.spacing_mut().item_spacing.y = 6.0;
                    // Teyvat (All) row
                    let resp = draw_region_dropdown_row(
                        ui,
                        "Teyvat",
                        total_points,
                        all_selected,
                        false,
                        state.ui_assets.teyvat_all_icon.as_ref(),
                    );
                    if resp.clicked() {
                        actions.push(SidebarAction::SelectAllAreas);
                        *state.region_dropdown_open = false;
                    }

                    for area in state.area_items {
                        let is_solo = !all_selected
                            && state.visible_area_ids.len() == 1
                            && state.visible_area_ids.contains(&area.area_id);
                        let is_multi = !all_selected
                            && state.visible_area_ids.len() > 1
                            && state.visible_area_ids.contains(&area.area_id);
                        let row_resp = draw_region_dropdown_row(
                            ui,
                            &area.name,
                            area.count,
                            is_solo,
                            is_multi,
                            state.ui_assets.region_icon(area.area_id),
                        );
                        if row_resp.clicked() {
                            actions.push(SidebarAction::SoloArea(area.area_id));
                            *state.region_dropdown_open = false;
                        }
                        if row_resp.secondary_clicked() {
                            actions.push(SidebarAction::ToggleArea(area.area_id));
                        }
                    }
                });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Click: chuyển khu vực · Chuột phải: bật/tắt nhiều vùng")
                    .size(10.5)
                    .color(TEXT_MUTED),
            );
        });
}

fn draw_region_dropdown_row(
    ui: &mut egui::Ui,
    name: &str,
    count: usize,
    active_cream: bool,
    multi_selected: bool,
    icon: Option<&TextureHandle>,
) -> egui::Response {
    let w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let (fill, stroke_col, text_col, sub_col) = if active_cream {
        (
            PARCHMENT_CREAM,
            GOLD_BRIGHT,
            PARCHMENT_TEXT,
            Color32::from_rgb(95, 102, 118),
        )
    } else if multi_selected {
        (
            if hov { BG_SURFACE_HOVER } else { BG_SURFACE },
            GOLD_MUTED,
            GOLD_BRIGHT,
            TEXT_SECONDARY,
        )
    } else {
        (
            if hov { BG_SURFACE_HOVER } else { BG_SURFACE },
            if hov { GOLD_PRIMARY } else { BORDER_SUBTLE },
            TEXT_PRIMARY,
            TEXT_MUTED,
        )
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, stroke_col),
        StrokeKind::Inside,
    );

    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Vec2::splat(28.0),
    );
    if let Some(tex) = icon {
        let tint = if active_cream {
            PARCHMENT_TEXT
        } else {
            Color32::WHITE
        };
        ui.painter().image(
            tex.id(),
            icon_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    } else {
        theme::draw_vector_icon(
            ui.painter(),
            icon_rect.center(),
            20.0,
            VectorIcon::Compass,
            text_col,
        );
    }

    ui.painter().text(
        Pos2::new(rect.left() + 50.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(13.5),
        text_col,
    );

    if count > 0 {
        ui.painter().text(
            Pos2::new(rect.right() - 14.0, rect.center().y),
            Align2::RIGHT_CENTER,
            count.to_string(),
            FontId::proportional(11.0),
            sub_col,
        );
    }

    resp
}

fn draw_category_rail(
    ui: &mut egui::Ui,
    rail_w: f32,
    body_h: f32,
    state: &mut SidebarState<'_>,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(rail_w, body_h),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            ui.set_min_size(Vec2::new(rail_w, body_h));
            ui.set_max_size(Vec2::new(rail_w, body_h));
            let rail_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(rail_w, body_h));
            ui.painter()
                .rect_filled(rail_rect, CornerRadius::ZERO, BG_RAIL);
            ui.painter().line_segment(
                [rail_rect.right_top(), rail_rect.right_bottom()],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
            );

            let selected_key = state
                .active_category_key
                .clone()
                .or_else(|| state.filter_groups.first().map(|g| g.group_key.clone()));

            egui::ScrollArea::vertical()
                .id_salt("hoyolab_cat_rail")
                .max_width(rail_w)
                .max_height(body_h)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.set_width(rail_w);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for group in state.filter_groups {
                        let is_active = selected_key.as_deref() == Some(group.group_key.as_str());
                        let active_count = group
                            .items
                            .iter()
                            .filter(|it| state.visible_label_ids.contains(&it.label_id))
                            .count();
                        let label = rail_category_label(&group.title);
                        let text_col = if is_active {
                            GOLD_BRIGHT
                        } else {
                            TEXT_SECONDARY
                        };
                        let galley = ui.painter().layout(
                            label.to_string(),
                            FontId::proportional(11.0),
                            text_col,
                            rail_w - 18.0,
                        );
                        let row_h = (galley.size().y + 20.0).max(44.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(rail_w, row_h), Sense::click());
                        let hov = resp.hovered();
                        if hov {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if is_active {
                            ui.painter().rect_filled(rect, CornerRadius::ZERO, BG_PANEL);
                            ui.painter().rect_filled(
                                Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                                CornerRadius::ZERO,
                                GOLD_BRIGHT,
                            );
                        } else if hov {
                            ui.painter().rect_filled(rect, CornerRadius::ZERO, BG_SURFACE);
                        }

                        let final_col = if is_active {
                            GOLD_BRIGHT
                        } else if hov {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        };
                        let final_galley = ui.painter().layout(
                            label.to_string(),
                            FontId::proportional(11.0),
                            final_col,
                            rail_w - 18.0,
                        );
                        ui.painter().galley(
                            Pos2::new(
                                rect.left() + 10.0,
                                rect.center().y - final_galley.size().y * 0.5,
                            ),
                            final_galley,
                            final_col,
                        );

                        if active_count > 0 {
                            ui.painter().text(
                                Pos2::new(rect.right() - 5.0, rect.top() + 5.0),
                                Align2::RIGHT_TOP,
                                active_count.to_string(),
                                FontId::proportional(9.5),
                                GOLD_PRIMARY,
                            );
                        }

                        if resp.clicked() {
                            *state.active_category_key = Some(group.group_key.clone());
                            *state.scroll_to_category = Some(group.group_key.clone());
                        }
                    }
                });
        },
    );
}

fn draw_pin_tile_grid(
    ui: &mut egui::Ui,
    grid_w: f32,
    body_h: f32,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let query = state.filter_search.trim().to_lowercase();
    let inner_w = (grid_w - 20.0).max(140.0);
    let inner_h = (body_h - 16.0).max(80.0);
    let content_w = (inner_w - 10.0).max(120.0);

    ui.allocate_ui_with_layout(
        Vec2::new(grid_w, body_h),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            ui.set_min_size(Vec2::new(grid_w, body_h));
            ui.set_max_size(Vec2::new(grid_w, body_h));
            egui::Frame::NONE
                .fill(BG_PANEL)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new(inner_w, inner_h));
                    ui.set_max_size(Vec2::new(inner_w, inner_h));
                    egui::ScrollArea::vertical()
                        .id_salt("hoyolab_pin_grid")
                        .max_width(inner_w)
                        .max_height(inner_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(content_w);
                            let tile_w = ((content_w - 18.0) / 4.0).floor().clamp(44.0, 62.0);
                            let mut any_shown = false;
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
                                any_shown = true;
                                let active_count =
                                    count_active_in_group(&filtered, state.visible_label_ids);

                                let header_resp = ui
                                    .horizontal(|ui| {
                                        ui.set_width(content_w);
                                        ui.label(
                                            egui::RichText::new(rail_category_label(&group.title))
                                                .strong()
                                                .size(12.5)
                                                .color(TEXT_PRIMARY),
                                        );
                                        if active_count > 0 {
                                            ui.label(
                                                egui::RichText::new(format!("({active_count})"))
                                                    .size(11.0)
                                                    .color(GOLD_PRIMARY),
                                            );
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if compact_link(ui, "Bật/Tắt").clicked() {
                                                    actions.push(SidebarAction::ToggleGroupLabels(
                                                        group.group_key.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    })
                                    .response;

                                if state.scroll_to_category.as_deref()
                                    == Some(group.group_key.as_str())
                                {
                                    header_resp.scroll_to_me(Some(egui::Align::TOP));
                                    *state.scroll_to_category = None;
                                }

                                ui.add_space(4.0);
                                for row in filtered.chunks(4) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for item in row {
                                            draw_hoyolab_pin_tile(ui, tile_w, item, state, actions);
                                        }
                                    });
                                    ui.add_space(6.0);
                                }
                                ui.add_space(6.0);
                            }

                            if !any_shown {
                                ui.add_space(16.0);
                                ui.label(
                                    egui::RichText::new("Không tìm thấy phân loại ghim phù hợp.")
                                        .size(12.0)
                                        .color(TEXT_MUTED),
                                );
                            }
                        });
                });
        },
    );
}

fn draw_hoyolab_pin_tile(
    ui: &mut egui::Ui,
    tile_w: f32,
    item: &SidebarFilterItem,
    state: &SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let active = state.visible_label_ids.contains(&item.label_id);
    let box_h = (tile_w * 0.92).round();
    let total_h = box_h + 18.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tile_w, total_h), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let box_rect = Rect::from_min_size(rect.min, Vec2::new(tile_w, box_h));
    let box_fill = if hov {
        BG_SURFACE
    } else if active {
        Color32::from_rgb(56, 54, 48)
    } else {
        BG_TILE_DARK
    };
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(8), box_fill);

    if active {
        ui.painter().rect_filled(
            box_rect,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(211, 188, 142, 30),
        );
    }

    // Icon texture
    if let Some(tex) = state.sidebar_icon_textures.get(&item.label_id) {
        let ts = tex.resolution_vec2();
        let max_dim = tile_w * 0.68;
        let sz = ts * (max_dim / ts.x.max(ts.y).max(1.0));
        ui.painter().image(
            tex.id(),
            Rect::from_center_size(box_rect.center(), sz),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter().circle_filled(
            box_rect.center(),
            5.0,
            if active { GOLD_BRIGHT } else { ANEMO_ACCENT },
        );
    }

    // Bottom-right count
    let count_str = item.count.to_string();
    let count_pos = Pos2::new(box_rect.right() - 4.0, box_rect.bottom() - 2.0);
    ui.painter().text(
        count_pos + Vec2::new(1.0, 1.0),
        Align2::RIGHT_BOTTOM,
        &count_str,
        FontId::proportional(9.5),
        Color32::from_black_alpha(180),
    );
    ui.painter().text(
        count_pos,
        Align2::RIGHT_BOTTOM,
        count_str,
        FontId::proportional(9.5),
        TEXT_SECONDARY,
    );

    if active {
        ui.painter().rect_stroke(
            box_rect,
            CornerRadius::same(8),
            Stroke::new(1.6, GOLD_BRIGHT),
            StrokeKind::Inside,
        );
        // Top-right cream-gold corner tab with checkmark
        let badge_rect = Rect::from_min_size(
            Pos2::new(box_rect.right() - 16.0, box_rect.top()),
            Vec2::new(16.0, 14.0),
        );
        ui.painter().rect_filled(
            badge_rect,
            CornerRadius {
                nw: 0,
                ne: 7,
                se: 0,
                sw: 6,
            },
            GOLD_BRIGHT,
        );
        theme::draw_vector_icon(
            ui.painter(),
            badge_rect.center(),
            9.0,
            VectorIcon::Check,
            PARCHMENT_TEXT,
        );
    } else if hov {
        ui.painter().rect_stroke(
            box_rect,
            CornerRadius::same(8),
            Stroke::new(1.0, GOLD_PRIMARY),
            StrokeKind::Inside,
        );
    }

    // 1-line truncated label below box
    let label = truncate_chars(&item.name, 9);
    ui.painter().text(
        Pos2::new(rect.center().x, box_rect.bottom() + 9.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.0),
        if active { GOLD_BRIGHT } else { TEXT_SECONDARY },
    );

    if resp.clicked() {
        actions.push(SidebarAction::ToggleLabel(item.label_id));
    }
    resp.on_hover_text(format!(
        "{}\n{} điểm · ID: {}\n{}",
        item.name, item.count, item.label_id, item.parent_key
    ));
}

fn draw_drawer_header(
    ui: &mut egui::Ui,
    title: &str,
    badge: Option<LocatorBadgeState>,
    state: &mut SidebarState<'_>,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(theme::serif_font(16.0))
                    .color(GOLD_BRIGHT),
            );
            let (line_r, _) = ui.allocate_exact_size(Vec2::new(52.0, 2.0), Sense::hover());
            ui.painter()
                .rect_filled(line_r, CornerRadius::ZERO, GOLD_PRIMARY);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_close_button(ui, "Quay lại bộ lọc ghim").clicked() {
                *state.active_tab = SidebarTab::Markers;
            }
            if let Some(b) = badge {
                draw_status_badge(ui, b);
            }
        });
    });
}

fn draw_route_drawer(
    ui: &mut egui::Ui,
    panel_w: f32,
    panel_h: f32,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let panel_top = ui.cursor().top();
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width((panel_w - 28.0).max(160.0));
            draw_drawer_header(ui, "Tuyến Đường", None, state);
        });
    ui.painter().line_segment(
        [
            Pos2::new(ui.min_rect().left(), ui.cursor().top()),
            Pos2::new(ui.min_rect().left() + panel_w, ui.cursor().top()),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );

    let header_used = (ui.cursor().top() - panel_top).max(0.0);
    let footer_h = 56.0;
    let body_h = (panel_h - header_used - footer_h).max(100.0);
    let inner_w = (panel_w - 28.0).max(160.0);

    egui::Frame::NONE
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_min_size(Vec2::new(inner_w, (body_h - 16.0).max(80.0)));
            ui.set_max_size(Vec2::new(inner_w, (body_h - 16.0).max(80.0)));
            draw_route_tab_body(ui, state, actions);
        });

    let footer_top = ui.cursor().top();
    ui.painter().line_segment(
        [
            Pos2::new(ui.min_rect().left(), footer_top),
            Pos2::new(ui.min_rect().left() + panel_w, footer_top),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(14, 9))
        .show(ui, |ui| {
            let can_build = state.has_player && state.route_eligible_total > 0;
            let cta_label = if state.active_route.is_some() {
                "Khởi tạo lại tuyến đường"
            } else {
                "Tạo tuyến đường"
            };
            if theme::draw_hoyolab_primary_cta(
                ui,
                cta_label,
                Some(VectorIcon::Route),
                false,
                Vec2::new((panel_w - 28.0).max(120.0), 38.0),
                can_build,
                state.ui_assets.pop_bg_texture.as_ref(),
            )
            .clicked()
            {
                actions.push(SidebarAction::BuildRoute);
            }
        });
}

fn draw_locator_drawer(
    ui: &mut egui::Ui,
    panel_w: f32,
    panel_h: f32,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let panel_top = ui.cursor().top();
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width((panel_w - 28.0).max(160.0));
            draw_drawer_header(ui, "La Bàn Định Vị", Some(state.badge_state), state);
        });
    ui.painter().line_segment(
        [
            Pos2::new(ui.min_rect().left(), ui.cursor().top()),
            Pos2::new(ui.min_rect().left() + panel_w, ui.cursor().top()),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );

    let header_used = (ui.cursor().top() - panel_top).max(0.0);
    let inner_w = (panel_w - 28.0).max(160.0);
    let scroll_h = (panel_h - header_used - 20.0).max(120.0);

    egui::Frame::NONE
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(inner_w);
            ui.set_max_width(inner_w);
            egui::ScrollArea::vertical()
                .id_salt("hoyolab_locator_scroll")
                .max_width(inner_w)
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width((inner_w - 8.0).max(120.0));
                    draw_locator_tab(ui, state, actions);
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
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(text);
        });
}

fn small_close_button(ui: &mut egui::Ui, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), BG_SURFACE_HOVER);
    }
    theme::draw_vector_icon(
        ui.painter(),
        rect.center(),
        13.0,
        VectorIcon::Close,
        if hovered { GOLD_BRIGHT } else { GOLD_PRIMARY },
    );
    response.on_hover_text(tooltip)
}

fn compact_link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let response = ui.add(
        egui::Button::new(egui::RichText::new(text).size(10.5).color(GOLD_PRIMARY)).frame(false),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

fn disclosure_button(ui: &mut egui::Ui, expanded: bool, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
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

fn draw_route_tab_body(
    ui: &mut egui::Ui,
    state: &mut SidebarState<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    if let Some(summary) = state.active_route.clone() {
        let ratio = if summary.total > 0 {
            (summary.completed as f32 / summary.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let card_bg = if summary.next_is_teleport {
            Color32::from_rgb(56, 36, 42)
        } else {
            Color32::from_rgb(38, 56, 62)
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
            .inner_margin(Margin::symmetric(10, 8))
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
                            .inner_margin(Margin::symmetric(7, 2))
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
                                .inner_margin(Margin::symmetric(5, 1))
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
                        (true, None) => format!(
                            "Dịch chuyển tới điểm này · Đi bộ còn lại: {:.0}",
                            summary.remaining_dist
                        ),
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
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(notice)
                        .size(11.0)
                        .color(STATUS_INFO_FG),
                );
            });
        ui.add_space(6.0);
    }

    egui::Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(Margin::symmetric(10, 8))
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
                    .inner_margin(Margin::symmetric(7, 4))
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
        });

    ui.add_space(8.0);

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

    ui.add_space(6.0);
    draw_route_category_grid(ui, state, actions);
}

fn draw_route_search_bar(ui: &mut egui::Ui, state: &mut SidebarState<'_>) {
    let output = egui::Frame::NONE
        .fill(BG_RAIL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
        .inner_margin(Margin::symmetric(10, 5))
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
                    && small_close_button(ui, "Xóa tìm kiếm").clicked()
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
                        egui::RichText::new(rail_category_label(&group.title))
                            .strong()
                            .size(12.0)
                            .color(GOLD_PRIMARY),
                    );
                    egui::Frame::NONE
                        .fill(BG_VOID)
                        .corner_radius(CornerRadius::same(theme::RADIUS_PILL))
                        .inner_margin(Margin::symmetric(6, 2))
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
                        "Không có loại vật phẩm nào khớp bộ lọc. Hãy bật loại điểm ở bộ lọc ghim hoặc tắt lọc 'Loại bật trên map'.",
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
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if hovered {
        BG_SURFACE_HOVER
    } else if selected {
        Color32::from_rgb(36, 56, 62)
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
        .circle_filled(medallion.center(), 15.0, BG_TILE_DARK);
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
    let name_color = if visible_on_map || selected {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    };
    let name_galley = ui.painter().layout(
        name,
        FontId::proportional(11.0),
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
        Align2::LEFT_BOTTOM,
        sub_text,
        FontId::proportional(10.0),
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
            "Loại này đang tắt ở bộ lọc ghim"
        }
    ));
}

fn draw_locator_tab(ui: &mut egui::Ui, state: &SidebarState<'_>, actions: &mut Vec<SidebarAction>) {
    ui.add_space(4.0);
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
        theme::draw_hoyolab_primary_cta(
            ui,
            live_label,
            Some(VectorIcon::LiveRadar),
            false,
            Vec2::new(ui.available_width(), 38.0),
            state.locator_ready,
            state.ui_assets.pop_bg_texture.as_ref(),
        )
    };
    if live_response.clicked() {
        actions.push(SidebarAction::ToggleLive);
    }
    ui.add_space(8.0);

    let action_width = ((ui.available_width() - 8.0) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        if action_button(
            ui,
            "Bám Camera [F]",
            state.follow_player,
            false,
            Vec2::new(action_width, 32.0),
            state.locator_ready,
        )
        .clicked()
        {
            actions.push(SidebarAction::ToggleFollow);
        }
        if action_button(
            ui,
            "Định vị ảnh...",
            false,
            false,
            Vec2::new(action_width, 32.0),
            state.locator_ready && !state.single_locate_busy,
        )
        .on_hover_text("Chọn ảnh chụp màn hình hoặc minimap (hoặc Ctrl+V)")
        .clicked()
        {
            actions.push(SidebarAction::PickImage);
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if action_button(
            ui,
            "Tới vị trí",
            false,
            false,
            Vec2::new(action_width, 32.0),
            state.has_player,
        )
        .clicked()
        {
            actions.push(SidebarAction::FocusPlayer);
        }
        if action_button(
            ui,
            "Bong bóng nổi [B]",
            false,
            false,
            Vec2::new(action_width, 32.0),
            true,
        )
        .clicked()
        {
            actions.push(SidebarAction::EnterBubble);
        }
    });

    ui.add_space(8.0);
    theme::genshin_card_frame(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Tự ẩn về bong bóng nổi")
                    .size(12.0)
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::draw_hoyolab_toggle_switch(
                    ui,
                    state.auto_bubble_enabled,
                    true,
                    Vec2::new(50.0, 26.0),
                )
                .clicked()
                {
                    actions.push(SidebarAction::ToggleAutoBubble);
                }
            });
        });
    });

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
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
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
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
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
    fn sidebar_renders_all_tabs_and_region_dropdown_headlessly() {
        let context = egui::Context::default();
        let assets = UiAssets::default();
        let mut filter_search = String::new();
        let mut route_search = String::new();
        let mut collapsed_groups = HashSet::new();
        let mut route_collapsed_groups = HashSet::new();
        let mut route_only_visible_on_map = true;
        let mut regions_expanded = true;
        let mut active_category_key = None;
        let mut scroll_to_category = None;
        let mut active_pins_bar_collapsed = false;
        let mut hoyomap_cookie_editor_open = true;
        let mut hoyomap_cookie_input = String::new();
        let areas = vec![SidebarAreaItem {
            area_id: 1,
            name: "Mondstadt".to_owned(),
            count: 5,
        }];
        let groups = vec![SidebarFilterGroup {
            group_key: "1".to_owned(),
            title: "Điểm Dịch Chuyển & Bí Cảnh".to_owned(),
            items: vec![SidebarFilterItem {
                label_id: 1,
                name: "Hoa Cecilia".to_owned(),
                search_name: "hoa cecilia".to_owned(),
                count: 5,
                parent_key: "Điểm Dịch Chuyển & Bí Cảnh".to_owned(),
            }],
        }];
        let visible_areas = HashSet::from([1]);
        let visible_labels = HashSet::from([1]);
        let route_labels = HashSet::from([1]);
        let route_eligible = HashMap::from([(1, 3)]);
        let textures = HashMap::new();
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));

        for (tab, badge_state, dropdown) in [
            (SidebarTab::Markers, LocatorBadgeState::Live, false),
            (SidebarTab::Markers, LocatorBadgeState::Ready, true),
            (SidebarTab::Route, LocatorBadgeState::Live, false),
            (SidebarTab::Locator, LocatorBadgeState::Building, false),
            (SidebarTab::Locator, LocatorBadgeState::Missing, false),
            (SidebarTab::Locator, LocatorBadgeState::Error, false),
            (SidebarTab::Locator, LocatorBadgeState::Loading, false),
        ] {
            let mut active_tab = tab;
            let mut region_dropdown_open = dropdown;
            let mut out = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(canvas),
                    ..Default::default()
                },
                |ui| {
                    let mut state = SidebarState {
                        canvas_rect: canvas,
                        sidebar_open: true,
                        region_dropdown_open: &mut region_dropdown_open,
                        active_category_key: &mut active_category_key,
                        scroll_to_category: &mut scroll_to_category,
                        active_pins_bar_collapsed: &mut active_pins_bar_collapsed,
                        ui_assets: &assets,
                        active_tab: &mut active_tab,
                        filter_search: &mut filter_search,
                        route_search: &mut route_search,
                        collapsed_groups: &mut collapsed_groups,
                        route_collapsed_groups: &mut route_collapsed_groups,
                        route_only_visible_on_map: &mut route_only_visible_on_map,
                        regions_expanded: &mut regions_expanded,
                        badge_state,
                        locator_ready: true,
                        is_live: badge_state == LocatorBadgeState::Live,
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
                    let out = draw_genshin_sidebar_overlay(ui, &mut state);
                    assert!(out.panel_rect.is_some());
                },
            );
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
        }
    }

    #[test]
    fn sidebar_renders_collapsed_and_empty_search_states() {
        let context = egui::Context::default();
        let assets = UiAssets::default();
        let mut filter_search = "nonexistent_pin".to_owned();
        let mut route_search = "nonexistent_item".to_owned();
        let mut collapsed_groups = HashSet::new();
        let mut route_collapsed_groups = HashSet::new();
        let mut route_only_visible_on_map = false;
        let mut regions_expanded = false;
        let mut region_dropdown_open = false;
        let mut active_category_key = None;
        let mut scroll_to_category = None;
        let mut active_pins_bar_collapsed = true;
        let mut hoyomap_cookie_editor_open = true;
        let mut hoyomap_cookie_input = String::new();
        let areas = vec![SidebarAreaItem {
            area_id: 1,
            name: "Mondstadt".to_owned(),
            count: 5,
        }];
        let groups = vec![SidebarFilterGroup {
            group_key: "10".to_owned(),
            title: "Đặc Sản Địa Phương".to_owned(),
            items: vec![SidebarFilterItem {
                label_id: 1,
                name: "Hoa Cecilia".to_owned(),
                search_name: "hoa cecilia".to_owned(),
                count: 5,
                parent_key: "Đặc Sản Địa Phương".to_owned(),
            }],
        }];
        let visible_areas = HashSet::from([1]);
        let visible_labels = HashSet::new();
        let route_labels = HashSet::new();
        let route_eligible = HashMap::new();
        let textures = HashMap::new();
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));

        for sidebar_open in [false, true] {
            let mut active_tab = SidebarTab::Markers;
            let mut out = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(canvas),
                    ..Default::default()
                },
                |ui| {
                    let mut state = SidebarState {
                        canvas_rect: canvas,
                        sidebar_open,
                        region_dropdown_open: &mut region_dropdown_open,
                        active_category_key: &mut active_category_key,
                        scroll_to_category: &mut scroll_to_category,
                        active_pins_bar_collapsed: &mut active_pins_bar_collapsed,
                        ui_assets: &assets,
                        active_tab: &mut active_tab,
                        filter_search: &mut filter_search,
                        route_search: &mut route_search,
                        collapsed_groups: &mut collapsed_groups,
                        route_collapsed_groups: &mut route_collapsed_groups,
                        route_only_visible_on_map: &mut route_only_visible_on_map,
                        regions_expanded: &mut regions_expanded,
                        badge_state: LocatorBadgeState::Error,
                        locator_ready: false,
                        is_live: false,
                        follow_player: true,
                        has_player: false,
                        show_markers: false,
                        single_locate_busy: true,
                        auto_bubble_enabled: true,
                        scan_hz: 12.0,
                        locator_status_text: "Chưa sẵn sàng",
                        visible_markers_count: 0,
                        selected_labels_count: 0,
                        total_labels_count: 1,
                        show_pinned_markers: false,
                        pinned_markers_count: 0,
                        hoyomap_has_cookie: false,
                        hoyomap_sync_busy: false,
                        hoyomap_cookie_editor_open: &mut hoyomap_cookie_editor_open,
                        hoyomap_cookie_input: &mut hoyomap_cookie_input,
                        hoyomap_status_text: "Chưa gắn Cookie",
                        hoyomap_error_text: None,
                        area_items: &areas,
                        visible_area_ids: &visible_areas,
                        filter_groups: &groups,
                        visible_label_ids: &visible_labels,
                        route_node_count: 10,
                        route_label_ids: &route_labels,
                        route_use_teleports: false,
                        route_use_statues: false,
                        route_teleport_cost: 120.0,
                        route_available_teleports: 0,
                        route_available_statues: 0,
                        route_eligible_by_label: &route_eligible,
                        route_eligible_total: 0,
                        active_route: None,
                        route_notice: Some("Không có điểm phù hợp"),
                        sidebar_icon_textures: &textures,
                    };
                    let out = draw_genshin_sidebar_overlay(ui, &mut state);
                    assert_eq!(out.panel_rect.is_some(), sidebar_open);
                },
            );
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
        }
    }

    #[test]
    fn sidebar_stays_376px_wide_with_many_categories() {
        let context = egui::Context::default();
        let assets = UiAssets::default();
        let mut filter_search = String::new();
        let mut route_search = String::new();
        let mut collapsed_groups = HashSet::new();
        let mut route_collapsed_groups = HashSet::new();
        let mut route_only_visible_on_map = true;
        let mut regions_expanded = true;
        let mut region_dropdown_open = false;
        let mut active_category_key = None;
        let mut scroll_to_category = None;
        let mut active_pins_bar_collapsed = false;
        let mut hoyomap_cookie_editor_open = false;
        let mut hoyomap_cookie_input = String::new();
        let mut active_tab = SidebarTab::Markers;

        let areas = vec![SidebarAreaItem {
            area_id: 16,
            name: "Snezhnaya".to_owned(),
            count: 500,
        }];
        let mut groups = Vec::new();
        for g_idx in 0..14 {
            let mut items = Vec::new();
            for i_idx in 0..6 {
                let lid = (g_idx * 100 + i_idx + 1) as i64;
                items.push(SidebarFilterItem {
                    label_id: lid,
                    name: format!("Vật phẩm {lid}"),
                    search_name: format!("vat pham {lid}"),
                    count: 10 + i_idx,
                    parent_key: format!("Nhóm {g_idx}"),
                });
            }
            groups.push(SidebarFilterGroup {
                group_key: g_idx.to_string(),
                title: if g_idx == 1 {
                    "Thần Đồng & Thu Thập".to_owned()
                } else {
                    format!("Nhóm danh mục {g_idx}")
                },
                items,
            });
        }
        let visible_areas = HashSet::from([16]);
        let visible_labels = HashSet::from([1, 2, 101]);
        let route_labels = HashSet::new();
        let route_eligible = HashMap::new();
        let textures = HashMap::new();
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));

        let mut last_rect = None;
        for _ in 0..2 {
            let mut out = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(canvas),
                    ..Default::default()
                },
                |ui| {
                    let mut state = SidebarState {
                        canvas_rect: canvas,
                        sidebar_open: true,
                        region_dropdown_open: &mut region_dropdown_open,
                        active_category_key: &mut active_category_key,
                        scroll_to_category: &mut scroll_to_category,
                        active_pins_bar_collapsed: &mut active_pins_bar_collapsed,
                        ui_assets: &assets,
                        active_tab: &mut active_tab,
                        filter_search: &mut filter_search,
                        route_search: &mut route_search,
                        collapsed_groups: &mut collapsed_groups,
                        route_collapsed_groups: &mut route_collapsed_groups,
                        route_only_visible_on_map: &mut route_only_visible_on_map,
                        regions_expanded: &mut regions_expanded,
                        badge_state: LocatorBadgeState::Ready,
                        locator_ready: true,
                        is_live: false,
                        follow_player: false,
                        has_player: false,
                        show_markers: true,
                        single_locate_busy: false,
                        auto_bubble_enabled: false,
                        scan_hz: 4.0,
                        locator_status_text: "Sẵn sàng",
                        visible_markers_count: 30,
                        selected_labels_count: 3,
                        total_labels_count: 84,
                        show_pinned_markers: true,
                        pinned_markers_count: 0,
                        hoyomap_has_cookie: false,
                        hoyomap_sync_busy: false,
                        hoyomap_cookie_editor_open: &mut hoyomap_cookie_editor_open,
                        hoyomap_cookie_input: &mut hoyomap_cookie_input,
                        hoyomap_status_text: "",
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
                        route_available_teleports: 0,
                        route_available_statues: 0,
                        route_eligible_by_label: &route_eligible,
                        route_eligible_total: 0,
                        active_route: None,
                        route_notice: None,
                        sidebar_icon_textures: &textures,
                    };
                    let res = draw_genshin_sidebar_overlay(ui, &mut state);
                    last_rect = res.panel_rect;
                },
            );
            out.textures_delta.clear();
        }
        let rect = last_rect.expect("panel_rect should be Some");
        assert!(
            rect.width() >= 370.0 && rect.width() <= 382.0,
            "sidebar width blew up to {}",
            rect.width()
        );
        assert!(
            rect.height() >= 760.0 && rect.height() <= 776.0,
            "sidebar height out of bounds: {}",
            rect.height()
        );
    }
}
