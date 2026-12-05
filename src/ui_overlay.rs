use crate::data::Anchor;
use crate::theme::{
    self, VectorIcon, ANEMO_ACCENT, BG_PANEL_HUD, BG_SURFACE, BG_SURFACE_ACTIVE, BG_SURFACE_HOVER,
    BG_VOID, BORDER_SUBTLE, GOLD_BRIGHT, GOLD_MUTED, GOLD_PRIMARY, STATUS_LIVE_BG, STATUS_LIVE_FG,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, Vec2,
};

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

fn icon_button(
    ui: &mut egui::Ui,
    icon: VectorIcon,
    active: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let size = Vec2::splat(34.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let live_active = icon == VectorIcon::LiveRadar && active && enabled;
    let fill = if live_active {
        STATUS_LIVE_BG
    } else if !enabled {
        BG_PANEL_HUD
    } else if active || pressed {
        if active {
            BG_SURFACE_ACTIVE
        } else {
            BG_SURFACE_HOVER
        }
    } else if hovered {
        BG_SURFACE_HOVER
    } else {
        BG_PANEL_HUD
    };
    let border = if live_active {
        STATUS_LIVE_FG
    } else if hovered || pressed {
        GOLD_BRIGHT
    } else if active {
        GOLD_PRIMARY
    } else {
        BORDER_SUBTLE
    };
    let icon_color = if live_active {
        STATUS_LIVE_FG
    } else if !enabled {
        TEXT_MUTED
    } else if active {
        GOLD_BRIGHT
    } else {
        TEXT_PRIMARY
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(if hovered || active { 1.2 } else { 0.8 }, border),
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

pub fn draw_map_overlays(ui: &mut egui::Ui, state: &mut MapOverlayState<'_>) -> OverlayOutput {
    let ctx = ui.ctx().clone();
    let pointer = ctx.input(|input| input.pointer.hover_pos());
    let mut actions = Vec::new();
    let mut pointer_over_overlay = false;
    let canvas = state.canvas_rect;

    if !state.sidebar_open {
        let tab = egui::Area::new(egui::Id::unique("overlay_sidebar_expand"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(canvas.left() + 10.0, canvas.top() + 20.0))
            .constrain_to(canvas)
            .show(&ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(36.0, 40.0), Sense::click());
                let hovered = response.hovered();
                ui.painter().rect(
                    rect,
                    CornerRadius::same(10),
                    BG_PANEL_HUD,
                    Stroke::new(1.0, if hovered { GOLD_BRIGHT } else { GOLD_MUTED }),
                    StrokeKind::Inside,
                );
                theme::draw_vector_icon(
                    ui.painter(),
                    rect.center(),
                    theme::ICON_MD,
                    VectorIcon::ChevronRight,
                    if hovered { GOLD_BRIGHT } else { GOLD_PRIMARY },
                );
                theme::draw_diamond(
                    ui.painter(),
                    Pos2::new(rect.right() - 3.0, rect.center().y),
                    2.0,
                    GOLD_MUTED,
                );
                if hovered {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                push_action_if_clicked(
                    &mut actions,
                    response.clicked(),
                    OverlayAction::OpenSidebar,
                );
                let response = response.on_hover_text("Mở bảng điều khiển");
                track_response(&response, pointer, &mut pointer_over_overlay);
            });
        track_response(&tab.response, pointer, &mut pointer_over_overlay);
    }

    let zoom_height = 268.0;
    let layer_height = 240.0;
    let dock_height = zoom_height + layer_height + 8.0;
    let dock_x = (canvas.right() - 64.0).max(canvas.left() + 4.0);
    let dock_y = (canvas.center().y - dock_height * 0.5).clamp(
        canvas.top() + 6.0,
        (canvas.bottom() - dock_height - 6.0).max(canvas.top() + 6.0),
    );

    let dock = egui::Area::new(egui::Id::unique("genshin_map_control_dock"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(dock_x, dock_y))
        .constrain_to(canvas)
        .show(&ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 3.0);
            theme::genshin_hud_frame().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let response = icon_button(ui, VectorIcon::Plus, false, true, "Phóng to (+)");
                    track_response(&response, pointer, &mut pointer_over_overlay);
                    push_action_if_clicked(&mut actions, response.clicked(), OverlayAction::ZoomIn);

                    let (track_rect, response) =
                        ui.allocate_exact_size(Vec2::new(28.0, 110.0), Sense::click_and_drag());
                    let slider_rect = track_rect.shrink2(Vec2::new(10.0, 5.0));
                    ui.painter()
                        .rect_filled(slider_rect, CornerRadius::same(4), BG_VOID);
                    let ratio = zoom_to_slider_ratio(state.zoom, state.min_zoom, state.max_zoom);
                    let thumb_y = slider_rect.bottom() - slider_rect.height() * ratio;
                    let active_rect = Rect::from_min_max(
                        Pos2::new(slider_rect.left(), thumb_y),
                        slider_rect.right_bottom(),
                    );
                    ui.painter()
                        .rect_filled(active_rect, CornerRadius::same(4), GOLD_MUTED);
                    ui.painter().circle_filled(
                        Pos2::new(slider_rect.center().x, thumb_y),
                        6.0,
                        BG_VOID,
                    );
                    ui.painter().circle_filled(
                        Pos2::new(slider_rect.center().x, thumb_y),
                        4.2,
                        GOLD_BRIGHT,
                    );
                    if response.hovered() || response.dragged() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if response.clicked() || response.dragged() {
                        if let Some(position) = response.interact_pointer_pos() {
                            let new_ratio = ((slider_rect.bottom() - position.y)
                                / slider_rect.height().max(1.0))
                            .clamp(0.0, 1.0);
                            push_action_if_clicked(
                                &mut actions,
                                true,
                                OverlayAction::SetZoom(slider_ratio_to_zoom(
                                    new_ratio,
                                    state.min_zoom,
                                    state.max_zoom,
                                )),
                            );
                        }
                    }
                    track_response(&response, pointer, &mut pointer_over_overlay);

                    for (icon, tooltip, action) in [
                        (VectorIcon::Minus, "Thu nhỏ (-)", OverlayAction::ZoomOut),
                        (VectorIcon::Fit, "Toàn bản đồ (Home)", OverlayAction::FitMap),
                    ] {
                        let response = icon_button(ui, icon, false, true, tooltip);
                        track_response(&response, pointer, &mut pointer_over_overlay);
                        push_action_if_clicked(&mut actions, response.clicked(), action);
                    }
                });
            });

            theme::genshin_hud_frame().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let layer_buttons = [
                        (
                            VectorIcon::Pin,
                            state.show_markers,
                            true,
                            "Hiện/Ẩn điểm đánh dấu [H]",
                            OverlayAction::ToggleMarkers,
                        ),
                        (
                            VectorIcon::Underground,
                            state.show_underground,
                            true,
                            "Tầng ngầm [U]",
                            OverlayAction::ToggleUnderground,
                        ),
                        (
                            VectorIcon::Labels,
                            state.show_anchors,
                            true,
                            "Tên khu vực [K]",
                            OverlayAction::ToggleAnchors,
                        ),
                        (
                            VectorIcon::Crosshair,
                            false,
                            state.player_pos.is_some(),
                            "Tới vị trí nhân vật",
                            OverlayAction::FocusPlayer,
                        ),
                        (
                            VectorIcon::LiveRadar,
                            state.is_live,
                            state.locator_ready,
                            "Theo dõi Live [L]",
                            OverlayAction::ToggleLive,
                        ),
                        (
                            VectorIcon::Bubble,
                            false,
                            true,
                            "Chế độ bong bóng [B]",
                            OverlayAction::EnterBubble,
                        ),
                    ];
                    for (index, (icon, active, enabled, tooltip, action)) in
                        layer_buttons.into_iter().enumerate()
                    {
                        if index == 3 {
                            let (line_rect, _) =
                                ui.allocate_exact_size(Vec2::new(30.0, 8.0), Sense::hover());
                            ui.painter().line_segment(
                                [
                                    Pos2::new(line_rect.left() + 3.0, line_rect.center().y),
                                    Pos2::new(line_rect.right() - 3.0, line_rect.center().y),
                                ],
                                Stroke::new(1.0, GOLD_MUTED),
                            );
                        }
                        let response = icon_button(ui, icon, active, enabled, tooltip);
                        track_response(&response, pointer, &mut pointer_over_overlay);
                        push_action_if_clicked(&mut actions, response.clicked(), action);
                    }
                });
            });
        });
    track_response(&dock.response, pointer, &mut pointer_over_overlay);

    let info_id = egui::Id::unique("genshin_map_info_hud");
    let prev_debug = ctx.data_mut(|d| {
        let prev = d.get_temp::<bool>(info_id.with("prev_debug"));
        d.insert_temp(info_id.with("prev_debug"), *state.show_debug_hud);
        prev
    });
    let debug_toggled = prev_debug.is_some_and(|prev| prev != *state.show_debug_hud);

    let info = egui::Area::new(info_id)
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(Pos2::new(canvas.left() + 12.0, canvas.bottom() - 12.0))
        .constrain_to(canvas)
        .sizing_pass(debug_toggled)
        .show(&ctx, |ui| {
            ui.set_max_width((canvas.width() - 92.0).max(240.0));
            theme::genshin_hud_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some([x, y]) = state.player_pos {
                        ui.label(
                            egui::RichText::new(format!("Vị trí: ({x:.0}, {y:.0})"))
                                .color(STATUS_LIVE_FG),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!(
                                "Tâm: ({:.0}, {:.0})",
                                state.center[0], state.center[1]
                            ))
                            .color(TEXT_SECONDARY),
                        );
                    }
                    ui.label(egui::RichText::new("·").color(GOLD_MUTED));
                    ui.label(
                        egui::RichText::new(format!(
                            "{}/{} điểm",
                            state.visible_markers, state.total_markers
                        ))
                        .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(if state.show_underground {
                            "Ngầm + Mặt đất"
                        } else {
                            "Mặt đất"
                        })
                        .color(if state.show_underground {
                            ANEMO_ACCENT
                        } else {
                            TEXT_SECONDARY
                        }),
                    );
                    let response =
                        icon_button(ui, VectorIcon::Info, *state.show_debug_hud, true, "Chi tiết kỹ thuật & phím tắt");
                    track_response(&response, pointer, &mut pointer_over_overlay);
                    push_action_if_clicked(
                        &mut actions,
                        response.clicked(),
                        OverlayAction::ToggleDebugHud,
                    );
                });
                if *state.show_debug_hud {
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "zoom {:.2} | tile_z {} [{}..{}] | drawn {} | missing {} | cache {} | pending {} | scan {:.1} Hz",
                            state.zoom,
                            state.tile_z,
                            state.tile_min_z,
                            state.tile_max_z,
                            state.drawn_tiles,
                            state.missing_tiles,
                            state.cached_tiles,
                            state.pending_tiles,
                            state.scan_hz
                        ))
                        .small()
                        .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Phím tắt: H:điểm  U:tầng ngầm  K:tên vùng  L:live  F:bám cam  B:bong bóng  R:tải lại  Home:vừa khung  Ctrl+V:ảnh",
                        )
                        .small()
                        .color(TEXT_MUTED),
                    );
                }
            });
        });
    track_response(&info.response, pointer, &mut pointer_over_overlay);

    OverlayOutput {
        actions,
        pointer_over_overlay,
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
    let width = 330.0;
    let inner_width = width - 32.0;
    let name_galley = painter.layout(
        info.name.to_owned(),
        theme::serif_font(14.5),
        GOLD_BRIGHT,
        inner_width - 42.0,
    );
    let header_height = name_galley.size().y.max(30.0);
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
    body_rows.push(painter.layout(
        format!("ID: {}  ·  Nhãn: {}", info.marker_id, info.label_id),
        FontId::proportional(11.0),
        TEXT_MUTED,
        inner_width,
    ));

    let body_height: f32 = body_rows
        .iter()
        .map(|row| row.size().y.max(16.0) + 3.0)
        .sum();
    let size = Vec2::new(width, 20.0 + header_height + 14.0 + body_height + 10.0);
    let rect = clamp_tooltip_rect(anchor_pos, size, canvas_rect);

    painter.add(Shape::rect_filled(
        rect.translate(Vec2::new(0.0, 4.0)),
        CornerRadius::same(10),
        Color32::from_black_alpha(95),
    ));
    painter.rect(
        rect,
        CornerRadius::same(10),
        BG_PANEL_HUD,
        Stroke::new(1.3, GOLD_PRIMARY),
        StrokeKind::Inside,
    );
    theme::draw_corner_ornaments(painter, rect, GOLD_MUTED);

    let mut x = rect.left() + 14.0;
    let header_y = rect.top() + 10.0;
    if let Some(texture) = info.icon {
        let medallion = Rect::from_min_size(
            Pos2::new(x, header_y),
            Vec2::splat(30.0).min(Vec2::new(rect.width() - 20.0, header_height)),
        );
        painter.circle_filled(
            medallion.center(),
            medallion.width().min(medallion.height()) * 0.5 + 2.0,
            GOLD_MUTED,
        );
        painter.circle_filled(
            medallion.center(),
            medallion.width().min(medallion.height()) * 0.5,
            BG_SURFACE,
        );
        painter.image(
            texture.id(),
            medallion.shrink(2.0),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        x += 42.0;
    }
    painter.galley(
        Pos2::new(x, header_y + (header_height - name_galley.size().y) * 0.5),
        name_galley,
        GOLD_BRIGHT,
    );

    let divider_y = header_y + header_height + 7.0;
    painter.line_segment(
        [
            Pos2::new(rect.left() + 12.0, divider_y),
            Pos2::new(rect.right() - 12.0, divider_y),
        ],
        Stroke::new(0.8, GOLD_MUTED),
    );

    let mut y = divider_y + 7.0;
    let row_colors = if info.underground {
        vec![TEXT_PRIMARY, TEXT_SECONDARY, ANEMO_ACCENT, TEXT_MUTED]
    } else {
        vec![TEXT_PRIMARY, TEXT_SECONDARY, TEXT_MUTED]
    };
    for (row, color) in body_rows.into_iter().zip(row_colors) {
        painter.galley(Pos2::new(rect.left() + 14.0, y), row.clone(), color);
        y += row.size().y.max(16.0) + 3.0;
    }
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
            theme::serif_font((width.min(height) * 0.12).clamp(11.0, 28.0)),
            Color32::from_rgba_unmultiplied(242, 220, 155, 242),
            Color32::from_rgba_unmultiplied(12, 14, 20, 220),
        )
    } else {
        (
            FontId::proportional((width.min(height) * 0.18).clamp(9.0, 18.0)),
            Color32::from_rgba_unmultiplied(236, 229, 216, 228),
            Color32::from_rgba_unmultiplied(12, 14, 20, 220),
        )
    };
    let center = bounds.center();
    let text = a.name.clone();
    for offset in [
        Vec2::new(-1.5, 0.0),
        Vec2::new(1.5, 0.0),
        Vec2::new(0.0, -1.5),
        Vec2::new(0.0, 1.5),
        Vec2::new(-1.0, -1.0),
        Vec2::new(1.0, -1.0),
        Vec2::new(-1.0, 1.0),
        Vec2::new(1.0, 1.0),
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
        state: &mut MapOverlayState<'_>,
        position: Pos2,
        button: Option<bool>,
    ) -> (bool, Vec<OverlayAction>) {
        let mut result = None;
        let _ = ctx.run_ui(input_at(position, button), |ui| {
            let output = draw_map_overlays(ui, state);
            result = Some((output.pointer_over_overlay, output.actions));
        });
        result.expect("overlay frame should run")
    }

    fn test_state<'a>(debug: &'a mut bool, sidebar_open: bool) -> MapOverlayState<'a> {
        MapOverlayState {
            canvas_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 600.0)),
            sidebar_open,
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
            show_anchors: true,
            is_live: false,
            locator_ready: true,
            player_pos: Some([10.0, 20.0]),
            center: [0.0, 0.0],
            show_debug_hud: debug,
        }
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
        let mut debug_closed = true;
        let mut sidebar_closed = test_state(&mut debug_closed, false);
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
        let output = ctx.run_ui(input_at(Pos2::new(20.0, 30.0), None), |ui| {
            let _ = draw_map_overlays(ui, &mut sidebar_closed);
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
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn overlay_hover_tracking_covers_dock_and_info_but_not_empty_canvas() {
        let ctx = egui::Context::default();
        let mut debug = true;
        let mut state = test_state(&mut debug, true);

        let (over_empty, _) = render_frame(&ctx, &mut state, Pos2::new(480.0, 300.0), None);
        assert!(!over_empty);
        let (over_dock, _) = render_frame(&ctx, &mut state, Pos2::new(931.0, 70.0), None);
        assert!(over_dock);
        let (over_info, _) = render_frame(&ctx, &mut state, Pos2::new(40.0, 550.0), None);
        assert!(over_info);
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
        let output = ctx.run_ui(input_at(Pos2::ZERO, None), |ui| {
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
        assert!(!output.shapes.is_empty());
    }
}
