use crate::data::{elevation_label, underground_depth_label, Anchor, PointInfo};
use crate::theme::{
    self, VectorIcon, ANEMO_ACCENT, BG_PANEL, BG_PANEL_HUD, BG_RAIL, BG_SURFACE, BG_SURFACE_ACTIVE,
    BG_SURFACE_HOVER, BORDER_SUBTLE, GOLD_BRIGHT, GOLD_MUTED, GOLD_PRIMARY, PARCHMENT_CREAM,
    STATUS_ERR_FG, STATUS_LIVE_BG, STATUS_LIVE_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui_assets::UiAssets;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, Pos2, Rect, Sense, Shadow,
    Shape, Stroke, StrokeKind, TextureHandle, Vec2,
};

#[allow(dead_code)]
pub struct MapOverlayState<'a> {
    pub canvas_rect: Rect,
    pub sidebar_open: bool,
    pub sidebar_right_x: Option<f32>,
    pub ui_assets: &'a UiAssets,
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
    pub underground_depth: u8,
    pub max_underground_depth: u8,
    pub show_anchors: bool,
    pub show_pinned_markers: bool,
    pub pinned_markers_count: usize,
    pub waypoints_quick_on: bool,
    pub route_drawer_open: bool,
    pub locator_drawer_open: bool,
    pub has_active_route: bool,
    pub auto_bubble_enabled: bool,
    pub hoyomap_has_cookie: bool,
    pub hoyomap_sync_busy: bool,
    pub hoyomap_status_text: &'a str,
    pub hoyomap_error_text: Option<&'a str>,
    pub hoyomap_cookie_input: &'a mut String,
    pub altitude_menu_open: &'a mut bool,
    pub more_menu_open: &'a mut bool,
    pub settings_modal_open: &'a mut bool,
    pub hoyomap_modal_open: &'a mut bool,
    pub is_live: bool,
    pub locator_ready: bool,
    pub player_pos: Option<[f64; 2]>,
    pub center: [f64; 2],
    pub show_debug_hud: &'a mut bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayAction {
    OpenSidebar,
    ZoomIn,
    ZoomOut,
    SetZoom(f64),
    FitMap,
    ToggleMarkers,
    ToggleUnderground,
    SetUndergroundDepth(u8),
    SetSurfaceMode,
    SetUndergroundMode(u8),
    ToggleWaypointsQuick,
    ToggleRouteDrawer,
    ToggleLocatorDrawer,
    ToggleAutoBubble,
    SyncHoyomap,
    SaveHoyomapCookieAndSync,
    ClearHoyomapCookie,
    ToggleAnchors,
    TogglePinnedMarkers,
    FocusPlayer,
    ToggleLive,
    EnterBubble,
    ToggleDebugHud,
    OpenLogFolder,
}

pub struct OverlayOutput {
    pub actions: Vec<OverlayAction>,
    pub pointer_over_overlay: bool,
}

fn track_response(response: &egui::Response, pointer: Option<Pos2>, over: &mut bool) {
    *over |= response.hovered()
        || response.dragged()
        || pointer.is_some_and(|position| response.rect.contains(position));
}

fn push_action_if_clicked(actions: &mut Vec<OverlayAction>, clicked: bool, action: OverlayAction) {
    if clicked {
        actions.push(action);
    }
}

fn toolbar_button(
    ui: &mut egui::Ui,
    icon: VectorIcon,
    active: bool,
    live_green: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let size = Vec2::splat(40.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let fill = if live_green && enabled {
        STATUS_LIVE_BG
    } else if !enabled {
        BG_PANEL_HUD
    } else if active || pressed {
        BG_SURFACE_ACTIVE
    } else if hovered {
        BG_SURFACE_HOVER
    } else {
        BG_PANEL_HUD
    };
    let border = if live_green && enabled {
        STATUS_LIVE_FG
    } else if hovered || pressed {
        GOLD_BRIGHT
    } else if active {
        GOLD_PRIMARY
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    };
    let icon_color = if live_green && enabled {
        STATUS_LIVE_FG
    } else if !enabled {
        TEXT_MUTED
    } else if active || hovered {
        GOLD_BRIGHT
    } else {
        TEXT_PRIMARY
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        fill,
        Stroke::new(if hovered || active { 1.2 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
    theme::draw_vector_icon(
        ui.painter(),
        rect.center(),
        theme::ICON_LG,
        icon,
        icon_color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.on_hover_text(tooltip)
}

fn icon_button(
    ui: &mut egui::Ui,
    icon: VectorIcon,
    active: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let size = Vec2::splat(32.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let fill = if active {
        BG_SURFACE_ACTIVE
    } else if hovered {
        BG_SURFACE_HOVER
    } else {
        BG_SURFACE
    };
    let border = if hovered {
        GOLD_BRIGHT
    } else if active {
        GOLD_PRIMARY
    } else {
        BORDER_SUBTLE
    };
    let icon_color = if !enabled {
        TEXT_MUTED
    } else if active || hovered {
        GOLD_BRIGHT
    } else {
        TEXT_PRIMARY
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    theme::draw_vector_icon(
        ui.painter(),
        rect.center(),
        theme::ICON_MD,
        icon,
        icon_color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.on_hover_text(tooltip)
}

pub fn zoom_to_slider_ratio(zoom: f64, min_zoom: f64, max_zoom: f64) -> f32 {
    if !zoom.is_finite() || !min_zoom.is_finite() || !max_zoom.is_finite() || max_zoom <= min_zoom {
        return 0.0;
    }
    ((zoom - min_zoom) / (max_zoom - min_zoom)).clamp(0.0, 1.0) as f32
}

pub fn slider_ratio_to_zoom(ratio: f32, min_zoom: f64, max_zoom: f64) -> f64 {
    if !ratio.is_finite() || !min_zoom.is_finite() || !max_zoom.is_finite() || max_zoom <= min_zoom
    {
        return min_zoom;
    }
    min_zoom + f64::from(ratio.clamp(0.0, 1.0)) * (max_zoom - min_zoom)
}

fn draw_shadowed_label(painter: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32) {
    painter.text(
        pos + Vec2::new(1.0, 1.0),
        Align2::LEFT_TOP,
        text,
        font.clone(),
        Color32::from_black_alpha(190),
    );
    painter.text(pos, Align2::LEFT_TOP, text, font, color);
}

pub fn draw_map_overlays(ui: &mut egui::Ui, state: &mut MapOverlayState<'_>) -> OverlayOutput {
    let ctx = ui.ctx().clone();
    let pointer = ctx.input(|input| input.pointer.hover_pos());
    let mut actions = Vec::new();
    let mut pointer_over_overlay = false;
    let canvas = state.canvas_rect;

    // -----------------------------------------------------------------------
    // 1. Top-Right Vertical Floating Toolbar (40px wide, 10px gaps)
    // -----------------------------------------------------------------------
    let toolbar_x = (canvas.right() - 58.0).max(canvas.left() + 8.0);
    let toolbar_y = canvas.top() + 18.0;
    let toolbar = egui::Area::new(egui::Id::unique("hoyolab_top_right_toolbar"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(toolbar_x, toolbar_y))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 10.0);
            ui.vertical(|ui| {
                // Card 1: User Avatar + More Dots (40x82)
                let (c1_rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 82.0), Sense::hover());
                ui.painter().rect(
                    c1_rect,
                    CornerRadius::same(10),
                    BG_PANEL_HUD,
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                    StrokeKind::Inside,
                );
                let top_half = Rect::from_min_size(c1_rect.min, Vec2::new(40.0, 41.0));
                let bot_half = Rect::from_min_size(
                    Pos2::new(c1_rect.left(), c1_rect.top() + 41.0),
                    Vec2::new(40.0, 41.0),
                );

                let av_resp = ui
                    .interact(top_half, egui::Id::unique("tb_user_avatar"), Sense::click())
                    .on_hover_text("Đồng bộ HoYoMap & Tài khoản");
                if av_resp.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                    ui.painter().rect_filled(
                        top_half,
                        CornerRadius {
                            nw: 10,
                            ne: 10,
                            se: 0,
                            sw: 0,
                        },
                        BG_SURFACE_HOVER,
                    );
                }
                let av_circle = Rect::from_center_size(top_half.center(), Vec2::splat(26.0));
                ui.painter()
                    .circle_filled(av_circle.center(), 13.0, BG_SURFACE);
                if let Some(tex) = &state.ui_assets.guest_avatar {
                    ui.painter().image(
                        tex.id(),
                        av_circle.shrink(1.0),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    theme::draw_vector_icon(
                        ui.painter(),
                        av_circle.center(),
                        15.0,
                        VectorIcon::User,
                        TEXT_PRIMARY,
                    );
                }
                if state.hoyomap_has_cookie {
                    ui.painter().circle_filled(
                        Pos2::new(av_circle.right() - 2.0, av_circle.bottom() - 2.0),
                        4.0,
                        STATUS_LIVE_FG,
                    );
                }
                if av_resp.clicked() {
                    *state.hoyomap_modal_open = !*state.hoyomap_modal_open;
                    if *state.hoyomap_modal_open {
                        *state.settings_modal_open = false;
                        *state.more_menu_open = false;
                        *state.altitude_menu_open = false;
                    }
                }
                track_response(&av_resp, pointer, &mut pointer_over_overlay);

                // Divider
                ui.painter().line_segment(
                    [
                        Pos2::new(c1_rect.left() + 8.0, c1_rect.center().y),
                        Pos2::new(c1_rect.right() - 8.0, c1_rect.center().y),
                    ],
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
                );

                // More Dots
                let more_resp = ui
                    .interact(bot_half, egui::Id::unique("tb_more_dots"), Sense::click())
                    .on_hover_text("Tùy chọn hiển thị & Debug");
                if more_resp.hovered() || *state.more_menu_open {
                    if more_resp.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    ui.painter().rect_filled(
                        bot_half,
                        CornerRadius {
                            nw: 0,
                            ne: 0,
                            se: 10,
                            sw: 10,
                        },
                        if *state.more_menu_open {
                            BG_SURFACE_ACTIVE
                        } else {
                            BG_SURFACE_HOVER
                        },
                    );
                }
                theme::draw_vector_icon(
                    ui.painter(),
                    bot_half.center(),
                    theme::ICON_MD,
                    VectorIcon::MoreDots,
                    if *state.more_menu_open {
                        GOLD_BRIGHT
                    } else {
                        TEXT_PRIMARY
                    },
                );
                if more_resp.clicked() {
                    *state.more_menu_open = !*state.more_menu_open;
                    if *state.more_menu_open {
                        *state.settings_modal_open = false;
                        *state.hoyomap_modal_open = false;
                        *state.altitude_menu_open = false;
                    }
                }
                track_response(&more_resp, pointer, &mut pointer_over_overlay);

                // Card 2: Settings
                let set_resp = toolbar_button(
                    ui,
                    VectorIcon::Settings,
                    *state.settings_modal_open,
                    false,
                    true,
                    "Thiết Lập",
                );
                track_response(&set_resp, pointer, &mut pointer_over_overlay);
                if set_resp.clicked() {
                    *state.settings_modal_open = !*state.settings_modal_open;
                    if *state.settings_modal_open {
                        *state.more_menu_open = false;
                        *state.hoyomap_modal_open = false;
                        *state.altitude_menu_open = false;
                    }
                }

                // Card 3: Bubble Mode
                let bub_resp = toolbar_button(
                    ui,
                    VectorIcon::Bubble,
                    false,
                    false,
                    true,
                    "Chế độ bong bóng nổi [B]",
                );
                track_response(&bub_resp, pointer, &mut pointer_over_overlay);
                push_action_if_clicked(&mut actions, bub_resp.clicked(), OverlayAction::EnterBubble);

                // Card 4: Route Planner Drawer
                let route_resp = toolbar_button(
                    ui,
                    VectorIcon::Route,
                    state.route_drawer_open || state.has_active_route,
                    false,
                    true,
                    "Tuyến đường điều hướng",
                );
                track_response(&route_resp, pointer, &mut pointer_over_overlay);
                push_action_if_clicked(
                    &mut actions,
                    route_resp.clicked(),
                    OverlayAction::ToggleRouteDrawer,
                );

                // Card 5: Live Radar / Locator Drawer
                let loc_resp = toolbar_button(
                    ui,
                    VectorIcon::LiveRadar,
                    state.locator_drawer_open,
                    state.is_live,
                    true,
                    "La bàn định vị Live [L]",
                );
                track_response(&loc_resp, pointer, &mut pointer_over_overlay);
                push_action_if_clicked(
                    &mut actions,
                    loc_resp.clicked(),
                    OverlayAction::ToggleLocatorDrawer,
                );
            });
        });
    track_response(&toolbar.response, pointer, &mut pointer_over_overlay);

    // More Actions Popover
    if *state.more_menu_open {
        let pop_pos = Pos2::new((toolbar_x - 224.0).max(canvas.left() + 8.0), toolbar_y + 40.0);
        let more_pop = egui::Area::new(egui::Id::unique("hoyolab_more_menu_popover"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pop_pos)
            .constrain_to(canvas)
            .show(&ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                    ))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(8, 8))
                    .shadow(Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(120),
                    })
                    .show(ui, |ui| {
                        ui.set_width(196.0);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for (label, checked, action) in [
                            ("Tên khu vực [K]", Some(state.show_anchors), OverlayAction::ToggleAnchors),
                            ("Điểm đánh dấu [H]", Some(state.show_markers), OverlayAction::ToggleMarkers),
                            ("Toàn bản đồ [Home]", None, OverlayAction::FitMap),
                            (
                                "Chi tiết kỹ thuật (Debug)",
                                Some(*state.show_debug_hud),
                                OverlayAction::ToggleDebugHud,
                            ),
                            ("Mở thư mục Log", None, OverlayAction::OpenLogFolder),
                        ] {
                            let r = popover_menu_row(ui, label, checked);
                            track_response(&r, pointer, &mut pointer_over_overlay);
                            if r.clicked() {
                                actions.push(action);
                                *state.more_menu_open = false;
                            }
                        }
                    });
            });
        track_response(&more_pop.response, pointer, &mut pointer_over_overlay);
    }

    // -----------------------------------------------------------------------
    // 2. Bottom-Right HoYoLAB Vertical Zoom Slider (28x192px)
    // -----------------------------------------------------------------------
    let zoom_x = (canvas.right() - 46.0).max(canvas.left() + 8.0);
    let zoom_y = (canvas.bottom() - 220.0).max(canvas.top() + 310.0);
    let zoom_area = egui::Area::new(egui::Id::unique("hoyolab_zoom_slider"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(zoom_x, zoom_y))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);
            ui.vertical_centered(|ui| {
                let plus_resp = zoom_circle_button(ui, VectorIcon::Plus, "Phóng to (+)");
                track_response(&plus_resp, pointer, &mut pointer_over_overlay);
                push_action_if_clicked(&mut actions, plus_resp.clicked(), OverlayAction::ZoomIn);

                let (track_rect, track_resp) =
                    ui.allocate_exact_size(Vec2::new(26.0, 132.0), Sense::click_and_drag());
                let bar_rect = Rect::from_center_size(track_rect.center(), Vec2::new(6.0, 124.0));
                ui.painter().rect(
                    bar_rect,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(44, 50, 61, 210),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(244, 239, 232, 130)),
                    StrokeKind::Inside,
                );
                let ratio = zoom_to_slider_ratio(state.zoom, state.min_zoom, state.max_zoom);
                let thumb_y = bar_rect.bottom() - bar_rect.height() * ratio;
                let active_rect =
                    Rect::from_min_max(Pos2::new(bar_rect.left(), thumb_y), bar_rect.right_bottom());
                ui.painter()
                    .rect_filled(active_rect, CornerRadius::same(3), GOLD_PRIMARY);

                // 4-point cream diamond thumb
                let thumb_center = Pos2::new(bar_rect.center().x, thumb_y);
                theme::draw_diamond(
                    ui.painter(),
                    thumb_center,
                    7.5,
                    Color32::from_rgba_unmultiplied(26, 31, 41, 200),
                );
                theme::draw_diamond(ui.painter(), thumb_center, 6.2, PARCHMENT_CREAM);
                ui.painter().circle_filled(thumb_center, 1.8, BG_RAIL);

                if track_resp.hovered() || track_resp.dragged() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                if track_resp.clicked() || track_resp.dragged() {
                    if let Some(pos) = track_resp.interact_pointer_pos() {
                        let new_ratio =
                            ((bar_rect.bottom() - pos.y) / bar_rect.height().max(1.0))
                                .clamp(0.0, 1.0);
                        actions.push(OverlayAction::SetZoom(slider_ratio_to_zoom(
                            new_ratio,
                            state.min_zoom,
                            state.max_zoom,
                        )));
                    }
                }
                track_response(&track_resp, pointer, &mut pointer_over_overlay);

                let minus_resp = zoom_circle_button(ui, VectorIcon::Minus, "Thu nhỏ (-)");
                track_response(&minus_resp, pointer, &mut pointer_over_overlay);
                push_action_if_clicked(&mut actions, minus_resp.clicked(), OverlayAction::ZoomOut);
            });
        });
    track_response(&zoom_area.response, pointer, &mut pointer_over_overlay);

    // -----------------------------------------------------------------------
    // 3. Bottom-Left HoYoLAB Map Switches ("Lọc theo tầng" + "Điểm Dịch Chuyển")
    // -----------------------------------------------------------------------
    let sw_x = state
        .sidebar_right_x
        .map(|r| r + 16.0)
        .unwrap_or(canvas.left() + 20.0);
    let sw_y = (canvas.bottom() - 138.0).max(canvas.top() + 100.0);
    let mut alt_btn_rect = Rect::NOTHING;

    let sw_area = egui::Area::new(egui::Id::unique("hoyolab_bottom_left_switches"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(sw_x, sw_y))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 6.0);
            ui.vertical(|ui| {
                let (lbl1_r, _) = ui.allocate_exact_size(Vec2::new(140.0, 18.0), Sense::hover());
                draw_shadowed_label(
                    ui.painter(),
                    lbl1_r.min,
                    "Lọc theo tầng",
                    FontId::proportional(13.0),
                    TEXT_PRIMARY,
                );

                let alt_text = if state.show_underground {
                    format!("Tầng ngầm · {}", underground_depth_label(state.underground_depth))
                } else {
                    "Mặt đất".to_string()
                };
                let galley = ui.painter().layout_no_wrap(
                    alt_text.clone(),
                    FontId::proportional(12.5),
                    TEXT_PRIMARY,
                );
                let pill_w = (galley.size().x + 52.0).clamp(118.0, 200.0);
                let (pill_r, pill_resp) =
                    ui.allocate_exact_size(Vec2::new(pill_w, 34.0), Sense::click());
                alt_btn_rect = pill_r;
                let hov = pill_resp.hovered();
                if hov {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                ui.painter().rect(
                    pill_r,
                    CornerRadius::same(17),
                    if *state.altitude_menu_open {
                        BG_SURFACE_ACTIVE
                    } else if hov {
                        BG_SURFACE_HOVER
                    } else {
                        BG_PANEL_HUD
                    },
                    Stroke::new(
                        1.0,
                        if *state.altitude_menu_open || hov || state.show_underground {
                            GOLD_PRIMARY
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 24)
                        },
                    ),
                    StrokeKind::Inside,
                );
                theme::draw_vector_icon(
                    ui.painter(),
                    Pos2::new(pill_r.left() + 18.0, pill_r.center().y),
                    15.0,
                    VectorIcon::Layers,
                    if state.show_underground {
                        ANEMO_ACCENT
                    } else {
                        TEXT_PRIMARY
                    },
                );
                ui.painter().galley(
                    Pos2::new(
                        pill_r.left() + 33.0,
                        pill_r.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    TEXT_PRIMARY,
                );
                ui.painter().text(
                    Pos2::new(pill_r.right() - 12.0, pill_r.center().y),
                    Align2::RIGHT_CENTER,
                    "▸",
                    FontId::proportional(12.0),
                    TEXT_SECONDARY,
                );
                if pill_resp.clicked() {
                    *state.altitude_menu_open = !*state.altitude_menu_open;
                    if *state.altitude_menu_open {
                        *state.more_menu_open = false;
                    }
                }
                track_response(&pill_resp, pointer, &mut pointer_over_overlay);

                ui.add_space(4.0);
                let (lbl2_r, _) = ui.allocate_exact_size(Vec2::new(140.0, 18.0), Sense::hover());
                draw_shadowed_label(
                    ui.painter(),
                    lbl2_r.min,
                    "Điểm Dịch Chuyển",
                    FontId::proportional(13.0),
                    TEXT_PRIMARY,
                );

                let wp_resp = theme::draw_hoyolab_toggle_switch(
                    ui,
                    state.waypoints_quick_on,
                    true,
                    Vec2::new(64.0, 32.0),
                )
                .on_hover_text("Bật/Tắt nhanh Điểm Dịch Chuyển & Thất Thiên Thần Tượng");
                track_response(&wp_resp, pointer, &mut pointer_over_overlay);
                push_action_if_clicked(
                    &mut actions,
                    wp_resp.clicked(),
                    OverlayAction::ToggleWaypointsQuick,
                );
            });
        });
    track_response(&sw_area.response, pointer, &mut pointer_over_overlay);

    // Altitude Popover Menu
    if *state.altitude_menu_open {
        let menu_x = (alt_btn_rect.right() + 10.0).min(canvas.right() - 230.0);
        let menu_y = (alt_btn_rect.top() - 60.0).max(canvas.top() + 20.0);
        let alt_pop = egui::Area::new(egui::Id::unique("hoyolab_altitude_popover"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::new(menu_x, menu_y))
            .constrain_to(canvas)
            .show(&ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                    ))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(8, 8))
                    .shadow(Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(120),
                    })
                    .show(ui, |ui| {
                        ui.set_width(210.0);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let r_surf = altitude_menu_row(
                            ui,
                            "Chỉ ghim trên mặt đất",
                            !state.show_underground,
                        );
                        track_response(&r_surf, pointer, &mut pointer_over_overlay);
                        if r_surf.clicked() {
                            actions.push(OverlayAction::SetSurfaceMode);
                            *state.altitude_menu_open = false;
                        }

                        let r_all_ug = altitude_menu_row(
                            ui,
                            "Tầng ngầm — Tất cả tầng",
                            state.show_underground && state.underground_depth == 0,
                        );
                        track_response(&r_all_ug, pointer, &mut pointer_over_overlay);
                        if r_all_ug.clicked() {
                            actions.push(OverlayAction::SetUndergroundMode(0));
                            *state.altitude_menu_open = false;
                        }

                        let max_d = state.max_underground_depth.clamp(1, 6);
                        for d in 1..=max_d {
                            let r_d = altitude_menu_row(
                                ui,
                                &format!("Tầng ngầm — B{d}"),
                                state.show_underground && state.underground_depth == d,
                            );
                            track_response(&r_d, pointer, &mut pointer_over_overlay);
                            if r_d.clicked() {
                                actions.push(OverlayAction::SetUndergroundMode(d));
                                *state.altitude_menu_open = false;
                            }
                        }
                    });
            });
        track_response(&alt_pop.response, pointer, &mut pointer_over_overlay);
    }

    // -----------------------------------------------------------------------
    // 4. Optional Compact Debug HUD (Bottom-Center, only when toggled on)
    // -----------------------------------------------------------------------
    if *state.show_debug_hud {
        let dbg_id = egui::Id::unique("hoyolab_debug_hud");
        let dbg_area = egui::Area::new(dbg_id)
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(canvas.center().x, canvas.bottom() - 12.0))
            .constrain_to(canvas)
            .show(&ctx, |ui| {
                ui.set_max_width((canvas.width() - 140.0).max(240.0));
                theme::genshin_hud_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some([x, y]) = state.player_pos {
                            ui.label(
                                egui::RichText::new(format!("Vị trí: ({x:.0}, {y:.0})"))
                                    .size(11.5)
                                    .color(STATUS_LIVE_FG),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Tâm: ({:.0}, {:.0})",
                                    state.center[0], state.center[1]
                                ))
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                            );
                        }
                        ui.label(egui::RichText::new("·").color(GOLD_MUTED));
                        ui.label(
                            egui::RichText::new(format!(
                                "{}/{} điểm",
                                state.visible_markers, state.total_markers
                            ))
                            .size(11.5)
                            .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "z={:.2} (t{}) | drawn {} | cache {}",
                                state.zoom, state.tile_z, state.drawn_tiles, state.cached_tiles
                            ))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                        );
                        let log_btn = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Mở log").small().color(GOLD_PRIMARY),
                                )
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Mở thư mục lưu log lỗi");
                        track_response(&log_btn, pointer, &mut pointer_over_overlay);
                        push_action_if_clicked(
                            &mut actions,
                            log_btn.clicked(),
                            OverlayAction::OpenLogFolder,
                        );
                    });
                });
            });
        track_response(&dbg_area.response, pointer, &mut pointer_over_overlay);
    }

    // -----------------------------------------------------------------------
    // 5. Centered "Thiết Lập" Modal
    // -----------------------------------------------------------------------
    if *state.settings_modal_open {
        let mut close_modal = false;
        let modal = egui::Area::new(egui::Id::unique("hoyolab_settings_modal"))
            .order(egui::Order::Tooltip)
            .fixed_pos(canvas.min)
            .show(&ctx, |ui| {
                let (bg_r, bg_resp) = ui.allocate_exact_size(canvas.size(), Sense::click());
                pointer_over_overlay = true;
                ui.painter().rect_filled(
                    bg_r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                );
                let card_w = (canvas.width() - 40.0).clamp(280.0, 430.0);
                let card_pos = Pos2::new(
                    canvas.center().x - card_w * 0.5,
                    (canvas.center().y - 210.0).max(canvas.top() + 20.0),
                );
                let mut clicked_inside = false;
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        card_pos,
                        Vec2::new(card_w, canvas.height() - 40.0),
                    )),
                    |ui| {
                        let card_resp = egui::Frame::NONE
                            .fill(BG_PANEL)
                            .stroke(Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                            ))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(18, 16))
                            .shadow(Shadow {
                                offset: [0, 8],
                                blur: 24,
                                spread: 0,
                                color: Color32::from_black_alpha(160),
                            })
                            .show(ui, |ui| {
                                ui.set_width(card_w - 36.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Thiết Lập")
                                            .font(theme::serif_font(17.5))
                                            .color(GOLD_BRIGHT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if modal_close_button(ui).clicked() {
                                                close_modal = true;
                                            }
                                        },
                                    );
                                });
                                ui.add_space(12.0);

                                let rows: [(&str, &str, bool, OverlayAction); 5] = [
                                    (
                                        "Ẩn Ghim Đã Đánh Dấu",
                                        "Sau khi mở, ghim đã đánh dấu trên màn hình sẽ bị ẩn",
                                        !state.show_pinned_markers,
                                        OverlayAction::TogglePinnedMarkers,
                                    ),
                                    (
                                        "Hiển Thị Điểm Đánh Dấu [H]",
                                        "Bật hoặc tắt toàn bộ ghim tài nguyên trên bản đồ",
                                        state.show_markers,
                                        OverlayAction::ToggleMarkers,
                                    ),
                                    (
                                        "Hiển Thị Tên Khu Vực [K]",
                                        "Hiển thị nhãn tên các khu vực và tiểu vùng trên bản đồ",
                                        state.show_anchors,
                                        OverlayAction::ToggleAnchors,
                                    ),
                                    (
                                        "Tự Ẩn Về Bong Bóng Nổi",
                                        "Tự thu gọn thành bong bóng nổi khi chuyển sang cửa sổ game",
                                        state.auto_bubble_enabled,
                                        OverlayAction::ToggleAutoBubble,
                                    ),
                                    (
                                        "Chi Tiết Kỹ Thuật (Debug HUD)",
                                        "Hiển thị thông số tọa độ, zoom, tile cache và nút Mở log",
                                        *state.show_debug_hud,
                                        OverlayAction::ToggleDebugHud,
                                    ),
                                ];

                                for (title, desc, is_on, act) in rows {
                                    if setting_toggle_card(ui, title, desc, is_on) {
                                        actions.push(act);
                                    }
                                    ui.add_space(8.0);
                                }
                            })
                            .response;
                        clicked_inside =
                            pointer.is_some_and(|p| card_resp.rect.contains(p));
                    },
                );
                if bg_resp.clicked() && !clicked_inside {
                    close_modal = true;
                }
            });
        let _ = modal;
        if close_modal {
            *state.settings_modal_open = false;
        }
    }

    // -----------------------------------------------------------------------
    // 6. Centered "Đồng Bộ HoYoMap" Modal
    // -----------------------------------------------------------------------
    if *state.hoyomap_modal_open {
        let mut close_modal = false;
        let modal = egui::Area::new(egui::Id::unique("hoyolab_hoyomap_modal"))
            .order(egui::Order::Tooltip)
            .fixed_pos(canvas.min)
            .show(&ctx, |ui| {
                let (bg_r, bg_resp) = ui.allocate_exact_size(canvas.size(), Sense::click());
                pointer_over_overlay = true;
                ui.painter().rect_filled(
                    bg_r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                );
                let card_w = (canvas.width() - 40.0).clamp(280.0, 430.0);
                let card_pos = Pos2::new(
                    canvas.center().x - card_w * 0.5,
                    (canvas.center().y - 170.0).max(canvas.top() + 20.0),
                );
                let mut clicked_inside = false;
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        card_pos,
                        Vec2::new(card_w, canvas.height() - 40.0),
                    )),
                    |ui| {
                        let card_resp = egui::Frame::NONE
                            .fill(BG_PANEL)
                            .stroke(Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                            ))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(18, 16))
                            .shadow(Shadow {
                                offset: [0, 8],
                                blur: 24,
                                spread: 0,
                                color: Color32::from_black_alpha(160),
                            })
                            .show(ui, |ui| {
                                ui.set_width(card_w - 36.0);
                                ui.horizontal(|ui| {
                                    if let Some(tex) = &state.ui_assets.guest_avatar {
                                        let (av_r, _) = ui.allocate_exact_size(
                                            Vec2::splat(28.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().image(
                                            tex.id(),
                                            av_r,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new("Đồng Bộ HoYoMap")
                                            .font(theme::serif_font(17.0))
                                            .color(GOLD_BRIGHT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if modal_close_button(ui).clicked() {
                                                close_modal = true;
                                            }
                                        },
                                    );
                                });

                                ui.add_space(10.0);
                                if let Some(err) = state.hoyomap_error_text {
                                    ui.label(
                                        egui::RichText::new(err)
                                            .size(12.0)
                                            .color(STATUS_ERR_FG),
                                    );
                                } else if !state.hoyomap_status_text.is_empty() {
                                    ui.label(
                                        egui::RichText::new(state.hoyomap_status_text)
                                            .size(12.0)
                                            .color(if state.hoyomap_has_cookie {
                                                STATUS_LIVE_FG
                                            } else {
                                                TEXT_SECONDARY
                                            }),
                                    );
                                }

                                ui.add_space(10.0);
                                egui::Frame::NONE
                                    .fill(BG_SURFACE)
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(
                                                "Dán Cookie hoặc 'Copy as cURL' từ F12 HoYoMap:",
                                            )
                                            .size(12.0)
                                            .color(TEXT_PRIMARY),
                                        );
                                        ui.add_space(6.0);
                                        ui.add(
                                            egui::TextEdit::singleline(state.hoyomap_cookie_input)
                                                .password(true)
                                                .hint_text("Cookie: ltuid_v2=... hoặc curl '...'")
                                                .desired_width(ui.available_width())
                                                .text_color(TEXT_PRIMARY),
                                        );
                                    });

                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    let btn_w = ((ui.available_width() - 8.0) * 0.5).max(110.0);
                                    if theme::draw_hoyolab_primary_cta(
                                        ui,
                                        if state.hoyomap_sync_busy {
                                            "Đang sync..."
                                        } else {
                                            "Lưu & Sync"
                                        },
                                        None,
                                        false,
                                        Vec2::new(btn_w, 36.0),
                                        !state.hoyomap_sync_busy,
                                        state.ui_assets.pop_bg_texture.as_ref(),
                                    )
                                    .clicked()
                                    {
                                        actions.push(OverlayAction::SaveHoyomapCookieAndSync);
                                    }
                                    if state.hoyomap_has_cookie
                                        && theme::draw_hoyolab_outline_cta(
                                            ui,
                                            "Sync HoYoMap",
                                            Vec2::new(btn_w, 36.0),
                                            !state.hoyomap_sync_busy,
                                        )
                                        .clicked()
                                    {
                                        actions.push(OverlayAction::SyncHoyomap);
                                    }
                                });
                                if state.hoyomap_has_cookie {
                                    ui.add_space(8.0);
                                    if theme::draw_hoyolab_outline_cta(
                                        ui,
                                        "Xóa Cookie",
                                        Vec2::new(ui.available_width(), 32.0),
                                        !state.hoyomap_sync_busy,
                                    )
                                    .clicked()
                                    {
                                        actions.push(OverlayAction::ClearHoyomapCookie);
                                    }
                                }
                            })
                            .response;
                        clicked_inside =
                            pointer.is_some_and(|p| card_resp.rect.contains(p));
                    },
                );
                if bg_resp.clicked() && !clicked_inside {
                    close_modal = true;
                }
            });
        let _ = modal;
        if close_modal {
            *state.hoyomap_modal_open = false;
        }
    }

    OverlayOutput {
        actions,
        pointer_over_overlay,
    }
}

fn zoom_circle_button(ui: &mut egui::Ui, icon: VectorIcon, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    ui.painter().circle_filled(
        rect.center(),
        10.5,
        Color32::from_rgba_unmultiplied(44, 50, 61, if hov { 230 } else { 175 }),
    );
    ui.painter().circle_stroke(
        rect.center(),
        10.5,
        Stroke::new(
            1.1,
            if hov {
                GOLD_BRIGHT
            } else {
                Color32::from_rgba_unmultiplied(244, 239, 232, 180)
            },
        ),
    );
    theme::draw_vector_icon(
        ui.painter(),
        rect.center(),
        11.0,
        icon,
        if hov { GOLD_BRIGHT } else { PARCHMENT_CREAM },
    );
    resp.on_hover_text(tooltip)
}

fn popover_menu_row(ui: &mut egui::Ui, label: &str, checked: Option<bool>) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), BG_SURFACE_HOVER);
    }
    let text_col = if checked == Some(true) || hov {
        GOLD_BRIGHT
    } else {
        TEXT_PRIMARY
    };
    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        text_col,
    );
    if checked == Some(true) {
        theme::draw_vector_icon(
            ui.painter(),
            Pos2::new(rect.right() - 14.0, rect.center().y),
            12.0,
            VectorIcon::Check,
            GOLD_BRIGHT,
        );
    }
    resp
}

fn altitude_menu_row(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), BG_SURFACE_ACTIVE);
    } else if hov {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), BG_SURFACE_HOVER);
    }
    theme::draw_vector_icon(
        ui.painter(),
        Pos2::new(rect.left() + 14.0, rect.center().y),
        13.0,
        VectorIcon::Layers,
        if active { GOLD_BRIGHT } else { TEXT_SECONDARY },
    );
    ui.painter().text(
        Pos2::new(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        if active { GOLD_BRIGHT } else { TEXT_PRIMARY },
    );
    resp
}

fn modal_close_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), BG_SURFACE_HOVER);
    }
    theme::draw_vector_icon(
        ui.painter(),
        rect.center(),
        14.0,
        VectorIcon::Close,
        if hov { GOLD_BRIGHT } else { GOLD_PRIMARY },
    );
    resp.on_hover_text("Đóng [Esc]")
}

fn setting_toggle_card(ui: &mut egui::Ui, title: &str, desc: &str, is_on: bool) -> bool {
    let mut toggled = false;
    egui::Frame::NONE
        .fill(BG_SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let text_w = (ui.available_width() - 68.0).max(120.0);
                ui.vertical(|ui| {
                    ui.set_max_width(text_w);
                    ui.label(
                        egui::RichText::new(title)
                            .strong()
                            .size(13.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(egui::RichText::new(desc).size(11.5).color(TEXT_MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::draw_hoyolab_toggle_switch(ui, is_on, true, Vec2::new(56.0, 28.0))
                        .clicked()
                    {
                        toggled = true;
                    }
                });
            });
        });
    toggled
}

#[allow(dead_code)]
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

pub fn clamp_tooltip_rect(anchor: Pos2, size: Vec2, bounds: Rect) -> Rect {
    let available_width = bounds.width().max(0.0);
    let available_height = bounds.height().max(0.0);
    let tooltip_size = Vec2::new(
        size.x.max(0.0).min((available_width - 20.0).max(0.0)),
        size.y.max(0.0).min((available_height - 20.0).max(0.0)),
    );
    let left_limit = bounds.left() + 10.0;
    let right_limit = bounds.right() - tooltip_size.x - 10.0;
    let top_limit = bounds.top() + 10.0;
    let bottom_limit = bounds.bottom() - tooltip_size.y - 10.0;

    let preferred = Pos2::new(anchor.x + 18.0, anchor.y - tooltip_size.y * 0.4);
    let flipped_x = anchor.x - 18.0 - tooltip_size.x;
    let initial_x = if preferred.x + tooltip_size.x > bounds.right() - 10.0 {
        flipped_x
    } else {
        preferred.x
    };
    let x = initial_x.clamp(left_limit.min(right_limit), right_limit.max(left_limit));
    let y = preferred
        .y
        .clamp(top_limit.min(bottom_limit), bottom_limit.max(top_limit));
    Rect::from_min_size(Pos2::new(x, y), tooltip_size)
}

pub fn draw_genshin_tooltip(
    painter: &egui::Painter,
    canvas_rect: Rect,
    anchor_pos: Pos2,
    info: &MarkerTooltipInfo<'_>,
) {
    let width = 320.0;
    let inner_width = width - 28.0;
    let name_galley = painter.layout(
        info.name.to_owned(),
        theme::serif_font(14.5),
        GOLD_BRIGHT,
        inner_width - 42.0,
    );
    let header_height = name_galley.size().y.max(28.0);
    let mut body_rows = vec![
        painter.layout(
            format!("Khu vực: {}", info.region_name),
            FontId::proportional(12.5),
            TEXT_PRIMARY,
            inner_width,
        ),
        painter.layout(
            format!("Tọa độ: ({:.0}, {:.0})", info.x, info.y),
            FontId::proportional(12.0),
            TEXT_SECONDARY,
            inner_width,
        ),
    ];
    if info.underground {
        body_rows.push(painter.layout(
            format!(
                "Tầng ngầm{}",
                info.floor_id
                    .map(|floor| format!(" · Tầng {floor}"))
                    .unwrap_or_default()
            ),
            FontId::proportional(12.0),
            ANEMO_ACCENT,
            inner_width,
        ));
    }

    let body_height: f32 = body_rows
        .iter()
        .map(|row| row.size().y.max(16.0) + 3.0)
        .sum();
    let size = Vec2::new(width, 20.0 + header_height + 12.0 + body_height + 10.0);
    let rect = clamp_tooltip_rect(anchor_pos, size, canvas_rect);

    painter.add(Shape::rect_filled(
        rect.translate(Vec2::new(0.0, 4.0)),
        CornerRadius::same(10),
        Color32::from_black_alpha(95),
    ));
    painter.rect(
        rect,
        CornerRadius::same(10),
        BG_SURFACE,
        Stroke::new(1.1, GOLD_PRIMARY),
        StrokeKind::Inside,
    );

    let mut x = rect.left() + 14.0;
    let header_y = rect.top() + 10.0;
    if let Some(texture) = info.icon {
        let medallion = Rect::from_min_size(
            Pos2::new(x, header_y),
            Vec2::splat(28.0).min(Vec2::new(rect.width() - 20.0, header_height)),
        );
        painter.circle_filled(medallion.center(), 14.0, BG_RAIL);
        painter.image(
            texture.id(),
            medallion.shrink(2.0),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        x += 38.0;
    }
    painter.galley(
        Pos2::new(x, header_y + (header_height - name_galley.size().y) * 0.5),
        name_galley,
        GOLD_BRIGHT,
    );

    let divider_y = header_y + header_height + 6.0;
    painter.line_segment(
        [
            Pos2::new(rect.left() + 12.0, divider_y),
            Pos2::new(rect.right() - 12.0, divider_y),
        ],
        Stroke::new(0.8, BORDER_SUBTLE),
    );

    let mut y = divider_y + 6.0;
    let row_colors = if info.underground {
        vec![TEXT_PRIMARY, TEXT_SECONDARY, ANEMO_ACCENT]
    } else {
        vec![TEXT_PRIMARY, TEXT_SECONDARY]
    };
    for (row, color) in body_rows.into_iter().zip(row_colors) {
        painter.galley(Pos2::new(rect.left() + 14.0, y), row.clone(), color);
        y += row.size().y.max(16.0) + 3.0;
    }
}

#[allow(dead_code)]
pub struct MarkerDetailState<'a> {
    pub canvas_rect: Rect,
    pub anchor_pos: Pos2,
    pub marker_id: i64,
    pub label_id: i64,
    pub name: &'a str,
    pub region_name: &'a str,
    pub x: f64,
    pub y: f64,
    pub underground: bool,
    pub floor_id: Option<&'a str>,
    pub elevation: Option<u8>,
    pub icon: Option<&'a TextureHandle>,
    pub is_pinned: bool,
    pub info_loading: bool,
    pub info_error: Option<&'a str>,
    pub info: Option<&'a PointInfo>,
    pub image_loading: bool,
    pub image_error: Option<&'a str>,
    pub image_texture: Option<&'a TextureHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkerPopupAction {
    Close,
    TogglePin,
    RetryInfo,
    RetryImage,
    OpenImageLightbox,
    OpenApiLink,
}

pub struct MarkerPopupOutput {
    pub actions: Vec<MarkerPopupAction>,
    pub pointer_over_popup: bool,
}

fn draw_popup_pill(ui: &mut egui::Ui, text: &str, text_color: Color32, border_color: Color32) {
    egui::Frame::NONE
        .fill(BG_RAIL)
        .stroke(Stroke::new(1.0, border_color))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(11.0).color(text_color));
        });
}

pub fn draw_marker_detail_popup(
    ui: &mut egui::Ui,
    state: &MarkerDetailState<'_>,
) -> MarkerPopupOutput {
    let ctx = ui.ctx().clone();
    let pointer = ctx.input(|input| input.pointer.hover_pos());
    let mut actions = Vec::new();
    let mut pointer_over_popup = false;

    let canvas = state.canvas_rect;
    let card_width = (canvas.width() - 28.0).clamp(240.0, 388.0);
    let safe_bounds = Rect::from_min_max(
        Pos2::new(canvas.left() + 8.0, canvas.top() + 8.0),
        Pos2::new(
            (canvas.right() - 74.0).max(canvas.left() + card_width + 20.0),
            (canvas.bottom() - 8.0).max(canvas.top() + 220.0),
        ),
    )
    .intersect(canvas);
    let initial_pos =
        clamp_tooltip_rect(state.anchor_pos, Vec2::new(card_width, 330.0), safe_bounds).min;

    let area = egui::Area::new(egui::Id::unique("marker_detail_popup").with(state.marker_id))
        .order(egui::Order::Foreground)
        .movable(true)
        .default_pos(initial_pos)
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            ui.set_width(card_width);
            let frame = egui::Frame::NONE
                .fill(BG_SURFACE)
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                ))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(16, 14))
                .shadow(Shadow {
                    offset: [0, 6],
                    blur: 20,
                    spread: 0,
                    color: Color32::from_black_alpha(150),
                });

            frame.show(ui, |ui| {
                // Header: title + gold close X
                ui.horizontal(|ui| {
                    if let Some(tex) = state.icon {
                        let (m_rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                        ui.painter().image(
                            tex.id(),
                            m_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(state.name)
                                .font(theme::serif_font(16.5))
                                .color(GOLD_PRIMARY),
                        )
                        .wrap(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let x_resp = modal_close_button(ui);
                        if x_resp.clicked() {
                            actions.push(MarkerPopupAction::Close);
                        }
                        track_response(&x_resp, pointer, &mut pointer_over_popup);
                    });
                });

                ui.add_space(6.0);
                let eff_elev = state
                    .info
                    .and_then(|i| i.elevation)
                    .or(state.elevation)
                    .and_then(elevation_label);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    draw_popup_pill(ui, state.region_name, TEXT_SECONDARY, BORDER_SUBTLE);
                    if let Some(elev_txt) = eff_elev {
                        draw_popup_pill(ui, elev_txt, TEXT_PRIMARY, BORDER_SUBTLE);
                    }
                    if state.underground {
                        let ug_txt = match state.floor_id {
                            Some(f) if !f.is_empty() => format!("Tầng ngầm · {f}"),
                            _ => "Tầng ngầm".to_string(),
                        };
                        draw_popup_pill(ui, &ug_txt, ANEMO_ACCENT, ANEMO_ACCENT.gamma_multiply(0.6));
                    }
                    if state.is_pinned {
                        draw_popup_pill(ui, "Đã ghim", GOLD_BRIGHT, GOLD_PRIMARY);
                    }
                });

                let inner_width = (card_width - 32.0).max(160.0);

                if state.info_loading {
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(BG_RAIL)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 16))
                        .show(ui, |ui| {
                            ui.set_width(inner_width - 24.0);
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    egui::RichText::new("Đang tải thông tin điểm...")
                                        .size(12.5)
                                        .color(TEXT_SECONDARY),
                                );
                            });
                        });
                } else if let Some(info) = state.info {
                    if !info.img_url.is_empty() {
                        ui.add_space(8.0);
                        if let Some(tex) = state.image_texture {
                            let tex_sz = tex.resolution_vec2();
                            let aspect = if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
                                tex_sz.x / tex_sz.y
                            } else {
                                16.0 / 9.0
                            };
                            let mut disp_w = inner_width;
                            let mut disp_h = disp_w / aspect;
                            if disp_h > 210.0 {
                                disp_h = 210.0;
                                disp_w = (disp_h * aspect).min(inner_width);
                            }
                            let (img_rect, img_resp) = ui.allocate_exact_size(
                                Vec2::new(inner_width, disp_h),
                                Sense::click(),
                            );
                            let target_rect =
                                Rect::from_center_size(img_rect.center(), Vec2::new(disp_w, disp_h));
                            ui.painter()
                                .rect_filled(img_rect, CornerRadius::same(8), BG_RAIL);
                            ui.painter().image(
                                tex.id(),
                                target_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            let hovered = img_resp.hovered();
                            if hovered {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                                ui.painter().rect_stroke(
                                    img_rect,
                                    CornerRadius::same(8),
                                    Stroke::new(1.3, GOLD_BRIGHT),
                                    StrokeKind::Inside,
                                );
                            }
                            if img_resp.clicked() {
                                actions.push(MarkerPopupAction::OpenImageLightbox);
                            }
                            let img_resp = img_resp.on_hover_text("Click để phóng to ảnh");
                            track_response(&img_resp, pointer, &mut pointer_over_popup);
                        } else if state.image_loading {
                            egui::Frame::NONE
                                .fill(BG_RAIL)
                                .corner_radius(CornerRadius::same(8))
                                .show(ui, |ui| {
                                    let (r, _) = ui.allocate_exact_size(
                                        Vec2::new(inner_width, 140.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().text(
                                        r.center(),
                                        Align2::CENTER_CENTER,
                                        "Đang tải ảnh...",
                                        FontId::proportional(12.5),
                                        TEXT_SECONDARY,
                                    );
                                });
                        } else if let Some(err) = state.image_error {
                            egui::Frame::NONE
                                .fill(BG_RAIL)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("Không tải được ảnh: {err}"))
                                                .size(11.5)
                                                .color(STATUS_ERR_FG),
                                        );
                                        if theme::draw_hoyolab_outline_cta(
                                            ui,
                                            "Thử lại",
                                            Vec2::new(68.0, 26.0),
                                            true,
                                        )
                                        .clicked()
                                        {
                                            actions.push(MarkerPopupAction::RetryImage);
                                        }
                                    });
                                });
                        }
                    }

                    if !info.content.is_empty() {
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical()
                            .id_salt(("point_content", state.marker_id))
                            .max_height(100.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&info.content)
                                            .size(13.0)
                                            .color(TEXT_PRIMARY),
                                    )
                                    .wrap(),
                                );
                            });
                    }
                } else if let Some(err) = state.info_error {
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(BG_RAIL)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("Lỗi tải thông tin: {err}"))
                                        .size(11.5)
                                        .color(STATUS_ERR_FG),
                                );
                                if theme::draw_hoyolab_outline_cta(
                                    ui,
                                    "Thử lại",
                                    Vec2::new(68.0, 26.0),
                                    true,
                                )
                                .clicked()
                                {
                                    actions.push(MarkerPopupAction::RetryInfo);
                                }
                            });
                        });
                }

                ui.add_space(8.0);
                if let Some(info) = state.info {
                    if !info.last_update_time.is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "Thời gian cập nhật: {}",
                                info.last_update_time
                            ))
                            .size(11.5)
                            .color(TEXT_MUTED),
                        );
                    }
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let api_btn = icon_button(
                        ui,
                        VectorIcon::ExternalLink,
                        false,
                        true,
                        "Mở liên kết thông tin điểm (HoYoLAB API)",
                    );
                    track_response(&api_btn, pointer, &mut pointer_over_popup);
                    if api_btn.clicked() {
                        actions.push(MarkerPopupAction::OpenApiLink);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let pin_btn = if state.is_pinned {
                            theme::draw_hoyolab_outline_cta(
                                ui,
                                "Đã ghim",
                                Vec2::new(124.0, 34.0),
                                true,
                            )
                            .on_hover_text("Click để bỏ ghim")
                        } else {
                            theme::draw_hoyolab_primary_cta(
                                ui,
                                "Ghim",
                                None,
                                true,
                                Vec2::new(124.0, 34.0),
                                true,
                                None,
                            )
                            .on_hover_text("Ghim đánh dấu điểm này (hiển thị mờ trên bản đồ)")
                        };
                        track_response(&pin_btn, pointer, &mut pointer_over_popup);
                        if pin_btn.clicked() {
                            actions.push(MarkerPopupAction::TogglePin);
                        }

                        if state.image_texture.is_some() {
                            let zoom_btn = theme::draw_hoyolab_outline_cta(
                                ui,
                                "Phóng to",
                                Vec2::new(104.0, 34.0),
                                true,
                            );
                            track_response(&zoom_btn, pointer, &mut pointer_over_popup);
                            if zoom_btn.clicked() {
                                actions.push(MarkerPopupAction::OpenImageLightbox);
                            }
                        } else {
                            let close_btn = theme::draw_hoyolab_outline_cta(
                                ui,
                                "Đóng",
                                Vec2::new(96.0, 34.0),
                                true,
                            );
                            track_response(&close_btn, pointer, &mut pointer_over_popup);
                            if close_btn.clicked() {
                                actions.push(MarkerPopupAction::Close);
                            }
                        }
                    });
                });
            });
        });

    track_response(&area.response, pointer, &mut pointer_over_popup);
    MarkerPopupOutput {
        actions,
        pointer_over_popup,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightboxAction {
    Close,
    OpenImageInBrowser,
}

pub fn draw_point_image_lightbox(
    ui: &mut egui::Ui,
    canvas_rect: Rect,
    title: &str,
    texture: &TextureHandle,
) -> (Option<LightboxAction>, bool) {
    let ctx = ui.ctx().clone();
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let mut action = None;
    let mut pointer_over = false;

    let area = egui::Area::new(egui::Id::unique("point_image_lightbox"))
        .order(egui::Order::Tooltip)
        .fixed_pos(canvas_rect.min)
        .show(&ctx, |ui| {
            let (bg_rect, bg_resp) =
                ui.allocate_exact_size(canvas_rect.size(), Sense::click());
            pointer_over = true;
            ui.painter()
                .rect_filled(bg_rect, CornerRadius::ZERO, Color32::from_black_alpha(195));

            let tex_sz = texture.resolution_vec2();
            let aspect = if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
                tex_sz.x / tex_sz.y
            } else {
                16.0 / 9.0
            };
            let max_w = (canvas_rect.width() * 0.86).max(160.0);
            let max_h = (canvas_rect.height() * 0.78).max(120.0);
            let mut disp_w = max_w;
            let mut disp_h = disp_w / aspect;
            if disp_h > max_h {
                disp_h = max_h;
                disp_w = (disp_h * aspect).min(max_w);
            }
            let img_rect = Rect::from_center_size(
                canvas_rect.center() - Vec2::new(0.0, 12.0),
                Vec2::new(disp_w, disp_h),
            );
            ui.painter().rect_filled(
                img_rect.expand(6.0),
                CornerRadius::same(10),
                BG_PANEL_HUD,
            );
            ui.painter().image(
                texture.id(),
                img_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.painter().rect_stroke(
                img_rect.expand(6.0),
                CornerRadius::same(10),
                Stroke::new(1.2, GOLD_PRIMARY),
                StrokeKind::Inside,
            );

            ui.painter().text(
                Pos2::new(img_rect.left(), img_rect.top() - 18.0),
                Align2::LEFT_BOTTOM,
                title,
                theme::serif_font(15.0),
                GOLD_BRIGHT,
            );

            let open_rect = Rect::from_min_size(
                Pos2::new(img_rect.center().x - 130.0, img_rect.bottom() + 18.0),
                Vec2::new(150.0, 32.0),
            );
            let close_rect = Rect::from_min_size(
                Pos2::new(img_rect.center().x + 30.0, img_rect.bottom() + 18.0),
                Vec2::new(100.0, 32.0),
            );

            let open_resp = ui.interact(open_rect, egui::Id::unique("lb_open_url"), Sense::click());
            let close_resp =
                ui.interact(close_rect, egui::Id::unique("lb_close_btn"), Sense::click());
            for (r, label, primary) in [
                (&open_resp, "Mở ảnh gốc", false),
                (&close_resp, "Đóng [Esc]", true),
            ] {
                let hov = r.hovered();
                if hov {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                let (fill, stroke_col, fg) = if primary {
                    (
                        if hov {
                            theme::PARCHMENT_HOVER
                        } else {
                            theme::PARCHMENT_BG
                        },
                        GOLD_PRIMARY,
                        theme::PARCHMENT_TEXT,
                    )
                } else {
                    (
                        if hov { BG_SURFACE_HOVER } else { BG_SURFACE },
                        if hov { GOLD_PRIMARY } else { BORDER_SUBTLE },
                        TEXT_PRIMARY,
                    )
                };
                ui.painter().rect(
                    r.rect,
                    CornerRadius::same(theme::RADIUS_PILL),
                    fill,
                    Stroke::new(1.0, stroke_col),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    r.rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(13.0),
                    fg,
                );
            }

            if open_resp.clicked() {
                action = Some(LightboxAction::OpenImageInBrowser);
            } else if close_resp.clicked() || bg_resp.clicked() {
                action = Some(LightboxAction::Close);
            }
            let _ = pointer;
        });

    let _ = area;
    (action, pointer_over)
}

pub fn paint_genshin_anchor(
    painter: &egui::Painter,
    rect: Rect,
    a: &Anchor,
    left: f64,
    top: f64,
    s: f64,
    is_parent: bool,
) {
    if !left.is_finite() || !top.is_finite() || !s.is_finite() {
        return;
    }
    let first = Pos2::new(
        rect.left() + ((a.l_x - left) * s) as f32,
        rect.top() + ((a.l_y - top) * s) as f32,
    );
    let second = Pos2::new(
        rect.left() + ((a.r_x - left) * s) as f32,
        rect.top() + ((a.r_y - top) * s) as f32,
    );
    let bounds = Rect::from_two_pos(first, second);
    if !bounds.is_positive() || !bounds.intersects(rect) {
        return;
    }
    let width = bounds.width();
    let height = bounds.height();
    if (is_parent && (width < 50.0 || height < 25.0))
        || (!is_parent && (width < 70.0 || height < 30.0))
    {
        return;
    }
    let (font, foreground, halo) = if is_parent {
        (
            FontId::proportional((width.min(height) * 0.12).clamp(12.0, 26.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, 240),
            Color32::from_rgba_unmultiplied(12, 16, 24, 195),
        )
    } else {
        (
            FontId::proportional((width.min(height) * 0.17).clamp(10.0, 17.0)),
            Color32::from_rgba_unmultiplied(244, 239, 232, 232),
            Color32::from_rgba_unmultiplied(12, 16, 24, 195),
        )
    };
    let center = bounds.center();
    let text = a.name.clone();
    for offset in [
        Vec2::new(-1.2, 0.0),
        Vec2::new(1.2, 0.0),
        Vec2::new(0.0, -1.2),
        Vec2::new(0.0, 1.2),
        Vec2::new(1.0, 1.2),
    ] {
        painter.text(
            center + offset,
            Align2::CENTER_CENTER,
            &text,
            font.clone(),
            halo,
        );
    }
    painter.text(center, Align2::CENTER_CENTER, text, font, foreground);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestOverlayHarness {
        debug: bool,
        sidebar_open: bool,
        assets: UiAssets,
        cookie_input: String,
        altitude_menu_open: bool,
        more_menu_open: bool,
        settings_modal_open: bool,
        hoyomap_modal_open: bool,
    }

    impl TestOverlayHarness {
        fn new(debug: bool, sidebar_open: bool) -> Self {
            Self {
                debug,
                sidebar_open,
                assets: UiAssets::default(),
                cookie_input: String::new(),
                altitude_menu_open: false,
                more_menu_open: false,
                settings_modal_open: false,
                hoyomap_modal_open: false,
            }
        }

        fn state(&mut self) -> MapOverlayState<'_> {
            MapOverlayState {
                canvas_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0)),
                sidebar_open: self.sidebar_open,
                sidebar_right_x: if self.sidebar_open { Some(392.0) } else { None },
                ui_assets: &self.assets,
                zoom: 2.0,
                min_zoom: 0.5,
                max_zoom: 5.0,
                tile_z: 2,
                tile_min_z: 0,
                tile_max_z: 5,
                drawn_tiles: 12,
                missing_tiles: 1,
                cached_tiles: 8,
                pending_tiles: 2,
                scan_hz: 4.5,
                visible_markers: 20,
                total_markers: 80,
                show_markers: true,
                show_underground: false,
                underground_depth: 1,
                max_underground_depth: 6,
                show_anchors: true,
                show_pinned_markers: true,
                pinned_markers_count: 3,
                waypoints_quick_on: false,
                route_drawer_open: false,
                locator_drawer_open: false,
                has_active_route: false,
                auto_bubble_enabled: false,
                hoyomap_has_cookie: false,
                hoyomap_sync_busy: false,
                hoyomap_status_text: "Chưa gắn Cookie HoYoLAB",
                hoyomap_error_text: None,
                hoyomap_cookie_input: &mut self.cookie_input,
                altitude_menu_open: &mut self.altitude_menu_open,
                more_menu_open: &mut self.more_menu_open,
                settings_modal_open: &mut self.settings_modal_open,
                hoyomap_modal_open: &mut self.hoyomap_modal_open,
                is_live: false,
                locator_ready: true,
                player_pos: Some([10.0, 20.0]),
                center: [0.0, 0.0],
                show_debug_hud: &mut self.debug,
            }
        }
    }

    fn input_at(position: Pos2, button: Option<bool>) -> egui::RawInput {
        let mut events = vec![egui::Event::PointerMoved(position)];
        if let Some(pressed) = button {
            events.push(egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0))),
            events,
            ..Default::default()
        }
    }

    fn render_frame(
        ctx: &egui::Context,
        harness: &mut TestOverlayHarness,
        position: Pos2,
        button: Option<bool>,
    ) -> (bool, Vec<OverlayAction>) {
        let mut result = None;
        let mut full_output = ctx.run_ui(input_at(position, button), |ui| {
            let mut st = harness.state();
            let output = draw_map_overlays(ui, &mut st);
            result = Some((output.pointer_over_overlay, output.actions));
        });
        full_output.textures_delta.clear();
        result.expect("overlay frame should run")
    }

    #[test]
    fn tooltip_flips_left_and_clamps_to_small_bounds() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let flipped = clamp_tooltip_rect(Pos2::new(380.0, 150.0), Vec2::new(180.0, 120.0), bounds);
        assert!(flipped.right() <= bounds.right() - 10.0);
        assert!(flipped.left() < 380.0);

        let small = Rect::from_min_size(Pos2::new(5.0, 7.0), Vec2::new(30.0, 24.0));
        let clamped = clamp_tooltip_rect(Pos2::new(200.0, -50.0), Vec2::new(180.0, 120.0), small);
        assert!(clamped.is_finite());
        assert!(clamped.width() >= 0.0 && clamped.height() >= 0.0);
        assert!(small.contains(clamped.min) && small.contains(clamped.max));
    }

    #[test]
    fn zoom_slider_conversion_roundtrips_and_clamps() {
        let ratio = zoom_to_slider_ratio(2.25, 0.5, 5.0);
        assert!((slider_ratio_to_zoom(ratio, 0.5, 5.0) - 2.25).abs() < 0.0001);
        assert_eq!(zoom_to_slider_ratio(-1.0, 0.5, 5.0), 0.0);
        assert_eq!(zoom_to_slider_ratio(9.0, 0.5, 5.0), 1.0);
        assert_eq!(slider_ratio_to_zoom(-0.5, 0.5, 5.0), 0.5);
        assert_eq!(slider_ratio_to_zoom(1.5, 0.5, 5.0), 5.0);
    }

    #[test]
    fn overlay_tooltip_and_anchor_render_without_panicking() {
        let ctx = egui::Context::default();
        let mut harness = TestOverlayHarness::new(true, false);
        let anchor = Anchor {
            id: "1".into(),
            name: "Mondstadt".into(),
            l_x: 20.0,
            l_y: 20.0,
            r_x: 220.0,
            r_y: 100.0,
            parent_id: String::new(),
            children: Vec::new(),
        };
        let info = MarkerTooltipInfo {
            name: "A marker name",
            region_name: "Mondstadt",
            marker_id: 1,
            label_id: 2,
            x: 10.0,
            y: 20.0,
            underground: true,
            floor_id: Some("B1"),
            icon: None,
        };
        let mut output = ctx.run_ui(input_at(Pos2::new(20.0, 30.0), None), |ui| {
            let mut st = harness.state();
            let _ = draw_map_overlays(ui, &mut st);
            draw_genshin_tooltip(
                ui.painter(),
                Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0)),
                Pos2::new(500.0, 300.0),
                &info,
            );
            paint_genshin_anchor(
                ui.painter(),
                Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0)),
                &anchor,
                0.0,
                0.0,
                1.0,
                true,
            );
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn overlay_hover_tracking_covers_dock_and_info_but_not_empty_canvas() {
        let ctx = egui::Context::default();
        let mut harness = TestOverlayHarness::new(true, true);

        // Warm up 1 frame so egui Area sizes/pivots settle, then test empty canvas & overlays.
        let _ = render_frame(&ctx, &mut harness, Pos2::new(480.0, 300.0), None);
        let (over_empty, _) = render_frame(&ctx, &mut harness, Pos2::new(480.0, 300.0), None);
        assert!(!over_empty);
        // Top-right toolbar at x=902..942, y=18..
        let (over_toolbar, _) = render_frame(&ctx, &mut harness, Pos2::new(922.0, 115.0), None);
        assert!(over_toolbar);
        // Bottom-left switches at x=408, y=500..570
        let (over_switches, _) = render_frame(&ctx, &mut harness, Pos2::new(430.0, 540.0), None);
        assert!(over_switches);
        // Bottom-center debug HUD
        let (over_debug, _) = render_frame(&ctx, &mut harness, Pos2::new(480.0, 578.0), None);
        assert!(over_debug);
    }

    #[test]
    fn overlay_modals_and_popovers_render_cleanly() {
        let ctx = egui::Context::default();
        let mut harness = TestOverlayHarness::new(false, true);
        harness.altitude_menu_open = true;
        harness.more_menu_open = true;
        harness.settings_modal_open = true;
        let (over_settings, _) = render_frame(&ctx, &mut harness, Pos2::new(480.0, 300.0), None);
        assert!(over_settings);

        harness.settings_modal_open = false;
        harness.hoyomap_modal_open = true;
        let (over_hoyomap, _) = render_frame(&ctx, &mut harness, Pos2::new(480.0, 300.0), None);
        assert!(over_hoyomap);
    }

    #[test]
    fn button_and_slider_actions_are_emitted_on_activation() {
        let mut actions = Vec::new();
        push_action_if_clicked(&mut actions, false, OverlayAction::OpenSidebar);
        assert!(actions.is_empty());
        push_action_if_clicked(&mut actions, true, OverlayAction::OpenSidebar);
        push_action_if_clicked(
            &mut actions,
            true,
            OverlayAction::SetZoom(slider_ratio_to_zoom(0.5, 0.5, 5.0)),
        );
        assert_eq!(
            actions,
            vec![OverlayAction::OpenSidebar, OverlayAction::SetZoom(2.75)]
        );
    }

    #[test]
    fn anchor_world_coordinates_transform_into_offset_canvas() {
        let ctx = egui::Context::default();
        let anchor = Anchor {
            id: "1".into(),
            name: "Region".into(),
            l_x: 1010.0,
            l_y: 2020.0,
            r_x: 1110.0,
            r_y: 2080.0,
            parent_id: String::new(),
            children: Vec::new(),
        };
        let mut output = ctx.run_ui(input_at(Pos2::ZERO, None), |ui| {
            paint_genshin_anchor(
                ui.painter(),
                Rect::from_min_size(Pos2::new(100.0, 60.0), Vec2::new(600.0, 400.0)),
                &anchor,
                1000.0,
                2000.0,
                2.0,
                true,
            );
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn marker_detail_popup_renders_with_and_without_image() {
        let ctx = egui::Context::default();
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0));
        let info_no_img = PointInfo {
            point_id: 107297,
            content: "Gần vách đá phía bắc".to_string(),
            img_url: String::new(),
            last_update_time: "2026-08-19 10:20:17".to_string(),
            elevation: Some(65),
        };
        let state_no_img = MarkerDetailState {
            canvas_rect: canvas,
            anchor_pos: Pos2::new(400.0, 300.0),
            marker_id: 107297,
            label_id: 833,
            name: "Băng Thần Đồng",
            region_name: "Snezhnaya",
            x: -4673.5,
            y: -7569.5,
            underground: false,
            floor_id: None,
            elevation: Some(65),
            icon: None,
            is_pinned: false,
            info_loading: false,
            info_error: None,
            info: Some(&info_no_img),
            image_loading: false,
            image_error: None,
            image_texture: None,
        };
        let mut output = ctx.run_ui(input_at(Pos2::new(10.0, 10.0), None), |ui| {
            let out = draw_marker_detail_popup(ui, &state_no_img);
            assert!(out.actions.is_empty());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());

        let tex = ctx.load_texture(
            "test_point_img",
            egui::ColorImage::filled([32, 18], Color32::LIGHT_BLUE),
            egui::TextureOptions::LINEAR,
        );
        let info_with_img = PointInfo {
            point_id: 163,
            content: String::new(),
            img_url: "https://example.com/163.gif".to_string(),
            last_update_time: "2025-06-16 11:13:20".to_string(),
            elevation: Some(65),
        };
        let state_with_img = MarkerDetailState {
            info: Some(&info_with_img),
            image_texture: Some(&tex),
            is_pinned: true,
            ..state_no_img
        };
        let mut output2 = ctx.run_ui(input_at(Pos2::new(10.0, 10.0), None), |ui| {
            let _ = draw_marker_detail_popup(ui, &state_with_img);
            let _ = draw_point_image_lightbox(ui, canvas, "Băng Thần Đồng", &tex);
        });
        output2.textures_delta.clear();
        assert!(!output2.shapes.is_empty());
    }

    #[test]
    fn zoom_slider_handles_degenerate_bounds() {
        assert_eq!(zoom_to_slider_ratio(2.0, 2.0, 2.0), 0.0);
        assert_eq!(slider_ratio_to_zoom(0.5, 3.0, 3.0), 3.0);
    }

    #[test]
    fn draw_map_overlays_renders_underground_depth_controls_and_lightbox_close() {
        let ctx = egui::Context::default();
        let mut harness = TestOverlayHarness::new(false, false);
        harness.altitude_menu_open = true;
        let mut output = ctx.run_ui(input_at(Pos2::new(50.0, 50.0), None), |ui| {
            let mut st = harness.state();
            st.show_underground = true;
            st.underground_depth = 2;
            st.is_live = true;
            let out = draw_map_overlays(ui, &mut st);
            assert!(out.actions.is_empty());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());

        let tex = ctx.load_texture(
            "lb_tex",
            egui::ColorImage::filled([64, 64], Color32::DARK_GRAY),
            egui::TextureOptions::LINEAR,
        );
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0));
        let mut lb_actions = Vec::new();
        for (idx, btn) in [None, None, Some(true), Some(false)].into_iter().enumerate() {
            let mut raw = input_at(Pos2::new(5.0, 5.0), btn);
            raw.time = Some((idx + 1) as f64 * 0.05);
            let mut out = ctx.run_ui(raw, |ui| {
                if let (Some(act), _) = draw_point_image_lightbox(ui, canvas, "Ảnh điểm", &tex) {
                    lb_actions.push(act);
                }
            });
            out.textures_delta.clear();
        }
        assert!(lb_actions.contains(&LightboxAction::Close));
    }

    #[test]
    fn marker_detail_popup_renders_loading_and_error_states() {
        let ctx = egui::Context::default();
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0));
        let state = MarkerDetailState {
            canvas_rect: canvas,
            anchor_pos: Pos2::new(300.0, 260.0),
            marker_id: 42,
            label_id: 3,
            name: "Điểm dịch chuyển",
            region_name: "Mondstadt",
            x: 100.0,
            y: 200.0,
            underground: true,
            floor_id: Some("B2"),
            elevation: Some(66),
            icon: None,
            is_pinned: true,
            info_loading: true,
            info_error: Some("Timeout"),
            info: None,
            image_loading: true,
            image_error: Some("404"),
            image_texture: None,
        };
        let mut output = ctx.run_ui(input_at(Pos2::new(10.0, 10.0), None), |ui| {
            let _ = draw_marker_detail_popup(ui, &state);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
