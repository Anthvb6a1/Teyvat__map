#![allow(dead_code)] // Tokens and shared UI helpers consumed across theme, sidebar, overlay, and app modules.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Margin, Pos2, Rect, Sense, Shadow, Shape, Stroke, StrokeKind, Vec2,
};
use eframe::emath::Rot2;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Genshin Impact / HoYoLAB Color Tokens
// ---------------------------------------------------------------------------
pub const BG_VOID: Color32 = Color32::from_rgb(26, 31, 41); // #1A1F29
pub const BG_RAIL: Color32 = Color32::from_rgb(44, 50, 61); // #2C323D
pub const BG_PANEL: Color32 = Color32::from_rgb(50, 56, 70); // #323846
pub const BG_PANEL_HUD: Color32 = Color32::from_rgba_unmultiplied_const(44, 50, 61, 240);
pub const BG_SURFACE: Color32 = Color32::from_rgb(59, 66, 82); // #3B4252
pub const BG_SURFACE_HOVER: Color32 = Color32::from_rgb(74, 83, 102); // #4A5366
pub const BG_SURFACE_ACTIVE: Color32 = Color32::from_rgb(75, 69, 57); // #4B4539
pub const BG_TILE_DARK: Color32 = Color32::from_rgb(38, 43, 54); // #262B36

pub const PARCHMENT_BG: Color32 = Color32::from_rgb(218, 198, 156); // #DAC69C
pub const PARCHMENT_HOVER: Color32 = Color32::from_rgb(231, 216, 179); // #E7D8B3
pub const PARCHMENT_CREAM: Color32 = Color32::from_rgb(244, 239, 232); // #F4EFE8
pub const PARCHMENT_TEXT: Color32 = Color32::from_rgb(59, 66, 82); // #3B4252

pub const GOLD_PRIMARY: Color32 = Color32::from_rgb(211, 188, 142); // #D3BC8E
pub const GOLD_BRIGHT: Color32 = Color32::from_rgb(231, 216, 179); // #E7D8B3
pub const GOLD_MUTED: Color32 = Color32::from_rgb(153, 119, 84); // #997754
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(74, 83, 102); // #4A5366

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 239, 232); // #F4EFE8
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(198, 203, 214); // #C6CBD6
pub const TEXT_MUTED: Color32 = Color32::from_rgb(155, 162, 176); // #9BA2B0

pub const STATUS_LIVE_BG: Color32 = Color32::from_rgb(28, 61, 46);
pub const STATUS_LIVE_FG: Color32 = Color32::from_rgb(124, 232, 168);
pub const STATUS_WARN_BG: Color32 = Color32::from_rgb(71, 51, 23);
pub const STATUS_WARN_FG: Color32 = Color32::from_rgb(245, 199, 107);
pub const STATUS_ERR_BG: Color32 = Color32::from_rgb(74, 29, 36);
pub const STATUS_ERR_FG: Color32 = Color32::from_rgb(245, 152, 160);
pub const STATUS_INFO_BG: Color32 = Color32::from_rgb(32, 46, 62);
pub const STATUS_INFO_FG: Color32 = Color32::from_rgb(163, 213, 245);

pub const ANEMO_ACCENT: Color32 = Color32::from_rgb(90, 200, 184);
pub const TELEPORT_ACCENT: Color32 = Color32::from_rgb(244, 63, 63);
pub const TELEPORT_BRIGHT: Color32 = Color32::from_rgb(255, 205, 205);
pub const TELEPORT_TEXT_FG: Color32 = Color32::from_rgb(255, 138, 138);

// ---------------------------------------------------------------------------
// Radii & Icon Sizing
// ---------------------------------------------------------------------------
pub const RADIUS_SM: u8 = 6;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 12;
pub const RADIUS_PILL: u8 = 16;

pub const ICON_SM: f32 = 14.0;
pub const ICON_MD: f32 = 16.0;
pub const ICON_LG: f32 = 20.0;

// ---------------------------------------------------------------------------
// Fonts & egui 0.38 Theme
// ---------------------------------------------------------------------------
const SERIF_FAMILY_NAME: &str = "genshin_serif";

pub fn serif_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SERIF_FAMILY_NAME.into()))
}

fn load_first_font(candidates: &[&str]) -> Option<Vec<u8>> {
    candidates.iter().find_map(|path| std::fs::read(path).ok())
}

pub fn setup_genshin_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let ui_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    let has_ui = if let Some(bytes) = load_first_font(&ui_candidates) {
        fonts
            .font_data
            .insert("win_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "win_ui".to_owned());
        }
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.push("win_ui".to_owned());
        }
        true
    } else {
        false
    };

    let serif_candidates = [
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\georgia.ttf",
    ];
    let has_serif = if let Some(bytes) = load_first_font(&serif_candidates) {
        fonts
            .font_data
            .insert("win_serif".to_owned(), Arc::new(FontData::from_owned(bytes)));
        true
    } else {
        false
    };

    // Fallback to win_ui after win_serif so Vietnamese diacritics always render cleanly.
    let mut serif_chain = Vec::new();
    if has_serif {
        serif_chain.push("win_serif".to_owned());
    }
    if has_ui {
        serif_chain.push("win_ui".to_owned());
    }
    if serif_chain.is_empty() {
        if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
            serif_chain.extend(prop.iter().cloned());
        }
    }
    fonts
        .families
        .insert(FontFamily::Name(SERIF_FAMILY_NAME.into()), serif_chain);

    ctx.set_fonts(fonts);
}

pub fn apply_genshin_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_PANEL;
    visuals.window_stroke = Stroke::new(1.0, GOLD_MUTED);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LG);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    visuals.faint_bg_color = BG_SURFACE;
    visuals.extreme_bg_color = BG_VOID;
    visuals.text_edit_bg_color = Some(BG_VOID);
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(TEXT_SECONDARY);
    visuals.hyperlink_color = GOLD_BRIGHT;
    visuals.warn_fg_color = STATUS_WARN_FG;
    visuals.error_fg_color = STATUS_ERR_FG;
    visuals.button_frame = true;
    visuals.collapsing_header_frame = true;
    visuals.indent_has_left_vline = false;

    visuals.selection.bg_fill = BG_SURFACE_ACTIVE;
    visuals.selection.stroke = Stroke::new(1.2, GOLD_PRIMARY);

    let widget_radius = CornerRadius::same(7);
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = widget_radius;

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = widget_radius;

    visuals.widgets.hovered.bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, GOLD_PRIMARY);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, GOLD_BRIGHT);
    visuals.widgets.hovered.corner_radius = widget_radius;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = BG_SURFACE_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_SURFACE_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2, GOLD_BRIGHT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.2, GOLD_BRIGHT);
    visuals.widgets.active.corner_radius = widget_radius;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = BG_SURFACE_ACTIVE;
    visuals.widgets.open.weak_bg_fill = BG_SURFACE_ACTIVE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, GOLD_PRIMARY);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = widget_radius;

    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.indent = 14.0;
    style.spacing.interact_size = Vec2::new(36.0, 24.0);

    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(egui::Theme::Dark);
}

// ---------------------------------------------------------------------------
// Ornate & UI Helpers
// ---------------------------------------------------------------------------
pub fn draw_diamond(painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32) {
    if radius <= 0.0 {
        return;
    }
    let pts = vec![
        Pos2::new(center.x, center.y - radius),
        Pos2::new(center.x + radius, center.y),
        Pos2::new(center.x, center.y + radius),
        Pos2::new(center.x - radius, center.y),
    ];
    painter.add(Shape::convex_polygon(pts, fill, Stroke::NONE));
}

fn draw_four_point_star(painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32) {
    let minor = radius * 0.38;
    let vertical = vec![
        Pos2::new(center.x, center.y - radius),
        Pos2::new(center.x + minor, center.y),
        Pos2::new(center.x, center.y + radius),
        Pos2::new(center.x - minor, center.y),
    ];
    let horizontal = vec![
        Pos2::new(center.x, center.y - minor),
        Pos2::new(center.x + radius, center.y),
        Pos2::new(center.x, center.y + minor),
        Pos2::new(center.x - radius, center.y),
    ];
    painter.add(Shape::convex_polygon(vertical, fill, Stroke::NONE));
    painter.add(Shape::convex_polygon(horizontal, fill, Stroke::NONE));
}

pub fn draw_ornate_divider(ui: &mut egui::Ui) {
    let width = ui.available_width().max(24.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 12.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let cy = rect.center().y;
    let cx = rect.center().x;
    let gap = 10.0_f32.min(rect.width() * 0.25);

    if rect.width() > gap * 2.0 + 4.0 {
        let hairline = Stroke::new(1.0, GOLD_MUTED);
        painter.line_segment([Pos2::new(rect.left(), cy), Pos2::new(cx - gap, cy)], hairline);
        painter.line_segment([Pos2::new(cx + gap, cy), Pos2::new(rect.right(), cy)], hairline);
        draw_diamond(painter, Pos2::new(cx - gap, cy), 1.6, GOLD_MUTED);
        draw_diamond(painter, Pos2::new(cx + gap, cy), 1.6, GOLD_MUTED);
    }

    draw_four_point_star(painter, Pos2::new(cx, cy), 4.6, GOLD_PRIMARY);
    draw_diamond(painter, Pos2::new(cx, cy), 1.7, GOLD_BRIGHT);
}

pub fn draw_corner_ornaments(painter: &egui::Painter, rect: Rect, color: Color32) {
    if rect.width() < 24.0 || rect.height() < 24.0 {
        return;
    }
    let inset = 4.0;
    let inner = rect.shrink(inset);
    let arm = (inner.width().min(inner.height()) * 0.14).clamp(5.0, 9.0);
    let stroke = Stroke::new(1.1, color);

    let corners = [
        (inner.left_top(), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)),
        (inner.right_top(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)),
        (inner.left_bottom(), Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0)),
        (inner.right_bottom(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, -1.0)),
    ];

    for (corner, dx, dy) in corners {
        painter.line_segment([corner, corner + dx * arm], stroke);
        painter.line_segment([corner, corner + dy * arm], stroke);
        draw_diamond(painter, corner, 1.8, color);
    }
}

pub fn genshin_hud_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_PANEL_HUD)
        .stroke(Stroke::new(1.0, GOLD_MUTED))
        .corner_radius(CornerRadius::same(RADIUS_LG))
        .inner_margin(Margin::symmetric(10, 8))
        .shadow(Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(110),
        })
}

pub fn genshin_card_frame(active: bool) -> egui::Frame {
    let (fill, border) = if active {
        (BG_SURFACE_ACTIVE, GOLD_PRIMARY)
    } else {
        (BG_SURFACE, BORDER_SUBTLE)
    };
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::symmetric(10, 8))
}

pub fn genshin_pill_button(
    ui: &mut egui::Ui,
    text: &str,
    active: bool,
    primary: bool,
    min_size: Vec2,
) -> egui::Response {
    let font_id = FontId::proportional(13.0);
    let text_galley = ui.painter().layout_no_wrap(text.to_owned(), font_id, TEXT_PRIMARY);
    let padded = text_galley.size() + Vec2::new(22.0, 10.0);
    let desired_size = Vec2::new(padded.x.max(min_size.x), padded.y.max(min_size.y));

    let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let enabled = ui.is_enabled();
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();

    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let (mut fill, mut stroke_color, mut text_color) = if primary {
        if pressed || active {
            (GOLD_BRIGHT, GOLD_PRIMARY, PARCHMENT_TEXT)
        } else if hovered {
            (PARCHMENT_HOVER, GOLD_BRIGHT, PARCHMENT_TEXT)
        } else {
            (PARCHMENT_BG, GOLD_PRIMARY, PARCHMENT_TEXT)
        }
    } else if active {
        if hovered || pressed {
            (BG_SURFACE_ACTIVE, GOLD_BRIGHT, GOLD_BRIGHT)
        } else {
            (BG_SURFACE_ACTIVE, GOLD_PRIMARY, GOLD_BRIGHT)
        }
    } else if pressed {
        (BG_SURFACE_ACTIVE, GOLD_BRIGHT, GOLD_BRIGHT)
    } else if hovered {
        (BG_SURFACE_HOVER, GOLD_PRIMARY, TEXT_PRIMARY)
    } else {
        (BG_SURFACE, BORDER_SUBTLE, TEXT_PRIMARY)
    };

    if !enabled {
        fill = fill.gamma_multiply(0.55);
        stroke_color = stroke_color.gamma_multiply(0.55);
        text_color = TEXT_MUTED;
    }

    let painter = ui.painter();
    let stroke_width = if hovered || active { 1.2 } else { 1.0 };
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_PILL),
        fill,
        Stroke::new(stroke_width, stroke_color),
        StrokeKind::Inside,
    );

    let final_galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(13.0),
        text_color,
    );
    let text_pos = rect.center() - final_galley.size() * 0.5;
    painter.galley(text_pos, final_galley, text_color);

    response
}

pub fn draw_hoyolab_toggle_switch(
    ui: &mut egui::Ui,
    on: bool,
    enabled: bool,
    size: Vec2,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hovered = enabled && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let track_radius = CornerRadius::same((size.y * 0.5).round() as u8);
    let (mut track_fill, mut track_stroke) = if on {
        (
            if hovered { PARCHMENT_HOVER } else { PARCHMENT_BG },
            GOLD_BRIGHT,
        )
    } else {
        (
            if hovered { BG_SURFACE_HOVER } else { BG_SURFACE },
            Color32::from_rgb(142, 149, 164),
        )
    };
    if !enabled {
        track_fill = track_fill.gamma_multiply(0.55);
        track_stroke = track_stroke.gamma_multiply(0.55);
    }

    let painter = ui.painter();
    painter.rect(
        rect,
        track_radius,
        track_fill,
        Stroke::new(1.2, track_stroke),
        StrokeKind::Inside,
    );

    let pad = (size.y * 0.12).max(2.5);
    let knob_r = (size.y * 0.5 - pad).max(4.0);
    let knob_cx = if on {
        rect.right() - pad - knob_r
    } else {
        rect.left() + pad + knob_r
    };
    let knob_center = Pos2::new(knob_cx, rect.center().y);
    let knob_fill = if on {
        PARCHMENT_CREAM
    } else {
        Color32::from_rgb(236, 229, 216)
    };
    painter.circle_filled(knob_center, knob_r, knob_fill);
    painter.circle_stroke(
        knob_center,
        knob_r,
        Stroke::new(1.0, if on { GOLD_PRIMARY } else { BG_RAIL }),
    );

    let icon_size = (knob_r * 0.95).max(6.0);
    if on {
        draw_vector_icon(painter, knob_center, icon_size, VectorIcon::Check, GOLD_MUTED);
    } else {
        draw_vector_icon(
            painter,
            knob_center,
            icon_size * 0.88,
            VectorIcon::Close,
            BG_RAIL,
        );
    }

    response
}

pub fn draw_hoyolab_primary_cta(
    ui: &mut egui::Ui,
    label: &str,
    left_icon: Option<VectorIcon>,
    right_star: bool,
    size: Vec2,
    enabled: bool,
    texture: Option<&egui::TextureHandle>,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut fill = if pressed {
        GOLD_PRIMARY
    } else if hovered {
        PARCHMENT_HOVER
    } else {
        PARCHMENT_BG
    };
    let mut border = if hovered { GOLD_BRIGHT } else { GOLD_PRIMARY };
    let mut text_color = PARCHMENT_TEXT;
    if !enabled {
        fill = fill.gamma_multiply(0.5);
        border = border.gamma_multiply(0.5);
        text_color = text_color.gamma_multiply(0.6);
    }

    let radius = CornerRadius::same((size.y * 0.5).round() as u8);
    let painter = ui.painter();
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    if let Some(tex) = texture {
        let img_painter = painter.with_clip_rect(rect);
        img_painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, 38),
        );
    }

    if let Some(icon) = left_icon {
        let badge_r = (size.y * 0.34).max(9.0);
        let badge_center = Pos2::new(rect.left() + size.y * 0.52, rect.center().y);
        painter.circle_filled(badge_center, badge_r, BG_RAIL);
        draw_vector_icon(
            painter,
            badge_center,
            badge_r * 1.15,
            icon,
            if enabled { GOLD_BRIGHT } else { TEXT_MUTED },
        );
    }

    if right_star {
        let star_center = Pos2::new(rect.right() - size.y * 0.42, rect.center().y);
        draw_four_point_star(
            painter,
            star_center,
            (size.y * 0.24).clamp(5.0, 8.5),
            PARCHMENT_CREAM,
        );
    }

    let galley = painter.layout_no_wrap(
        label.to_owned(),
        FontId::proportional(13.5),
        text_color,
    );
    painter.galley(rect.center() - galley.size() * 0.5, galley, text_color);
    response
}

pub fn draw_hoyolab_outline_cta(
    ui: &mut egui::Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hovered = enabled && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let radius = CornerRadius::same((size.y * 0.5).round() as u8);
    let fill = if hovered {
        BG_SURFACE_HOVER
    } else {
        BG_SURFACE
    };
    let border = if hovered { GOLD_BRIGHT } else { GOLD_PRIMARY };
    let text_color = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
    let painter = ui.painter();
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let galley = painter.layout_no_wrap(
        label.to_owned(),
        FontId::proportional(13.0),
        text_color,
    );
    painter.galley(rect.center() - galley.size() * 0.5, galley, text_color);
    response
}

// ---------------------------------------------------------------------------
// Pure Painter Vector Icons (zero emojis)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorIcon {
    Compass,
    Crosshair,
    Pin,
    Underground,
    Labels,
    Bubble,
    Plus,
    Minus,
    Fit,
    ChevronLeft,
    ChevronRight,
    Search,
    Close,
    LiveRadar,
    Info,
    Refresh,
    Image,
    PinnedFilter,
    ExternalLink,
    Route,
    Settings,
    MoreDots,
    Layers,
    SwitchArrows,
    Check,
    User,
    Backpack,
    Waypoint,
}

pub fn draw_vector_icon(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    icon: VectorIcon,
    color: Color32,
) {
    let r = (size * 0.5).max(1.0);
    let stroke_w = (size * 0.11).clamp(1.2, 2.2);
    let stroke = Stroke::new(stroke_w, color);
    let thin = Stroke::new((stroke_w * 0.8).max(1.0), color);

    match icon {
        VectorIcon::Compass => {
            painter.circle_stroke(center, r * 0.84, stroke);
            let north = center + Vec2::new(r * 0.44, -r * 0.44);
            let south = center + Vec2::new(-r * 0.44, r * 0.44);
            let left_w = center + Vec2::new(-r * 0.16, -r * 0.16);
            let right_w = center + Vec2::new(r * 0.16, r * 0.16);
            painter.add(Shape::convex_polygon(
                vec![north, right_w, left_w],
                color,
                Stroke::NONE,
            ));
            painter.add(Shape::closed_line(vec![south, left_w, right_w], thin));
        }
        VectorIcon::Crosshair => {
            painter.circle_stroke(center, r * 0.52, stroke);
            painter.line_segment(
                [center + Vec2::new(0.0, -r * 0.88), center + Vec2::new(0.0, -r * 0.32)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(0.0, r * 0.32), center + Vec2::new(0.0, r * 0.88)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-r * 0.88, 0.0), center + Vec2::new(-r * 0.32, 0.0)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(r * 0.32, 0.0), center + Vec2::new(r * 0.88, 0.0)],
                stroke,
            );
            painter.circle_filled(center, (r * 0.14).max(1.2), color);
        }
        VectorIcon::Pin => {
            let head = center + Vec2::new(0.0, -r * 0.24);
            let hr = r * 0.44;
            let mut pts = Vec::with_capacity(18);
            let start = std::f32::consts::FRAC_PI_6;
            let sweep = 4.0 * std::f32::consts::FRAC_PI_3;
            for i in 0..=14 {
                let t = i as f32 / 14.0;
                let ang = start - t * sweep;
                pts.push(head + Vec2::new(ang.cos() * hr, ang.sin() * hr));
            }
            pts.push(center + Vec2::new(0.0, r * 0.84));
            painter.add(Shape::closed_line(pts, stroke));
            painter.circle_stroke(head, r * 0.18, thin);
        }
        VectorIcon::Underground => {
            let slab = vec![
                center + Vec2::new(0.0, -r * 0.72),
                center + Vec2::new(r * 0.68, -r * 0.28),
                center + Vec2::new(0.0, r * 0.16),
                center + Vec2::new(-r * 0.68, -r * 0.28),
            ];
            painter.add(Shape::closed_line(slab, stroke));
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.60, r * 0.18),
                    center + Vec2::new(0.0, r * 0.68),
                    center + Vec2::new(r * 0.60, r * 0.18),
                ],
                stroke,
            );
        }
        VectorIcon::Labels => {
            let tag = vec![
                center + Vec2::new(-r * 0.78, 0.0),
                center + Vec2::new(-r * 0.30, -r * 0.52),
                center + Vec2::new(r * 0.74, -r * 0.52),
                center + Vec2::new(r * 0.74, r * 0.52),
                center + Vec2::new(-r * 0.30, r * 0.52),
            ];
            painter.add(Shape::closed_line(tag, stroke));
            painter.circle_filled(center + Vec2::new(-r * 0.32, 0.0), (r * 0.14).max(1.2), color);
        }
        VectorIcon::Bubble => {
            painter.circle_stroke(center, r * 0.80, stroke);
            painter.circle_stroke(center, r * 0.44, thin);
            painter.circle_filled(center, (r * 0.16).max(1.3), color);
        }
        VectorIcon::Plus => {
            painter.line_segment(
                [center + Vec2::new(-r * 0.64, 0.0), center + Vec2::new(r * 0.64, 0.0)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(0.0, -r * 0.64), center + Vec2::new(0.0, r * 0.64)],
                stroke,
            );
        }
        VectorIcon::Minus => {
            painter.line_segment(
                [center + Vec2::new(-r * 0.64, 0.0), center + Vec2::new(r * 0.64, 0.0)],
                stroke,
            );
        }
        VectorIcon::Fit => {
            let ext = r * 0.72;
            let arm = r * 0.34;
            let corners = [
                (Vec2::new(-ext, -ext), Vec2::new(arm, 0.0), Vec2::new(0.0, arm)),
                (Vec2::new(ext, -ext), Vec2::new(-arm, 0.0), Vec2::new(0.0, arm)),
                (Vec2::new(-ext, ext), Vec2::new(arm, 0.0), Vec2::new(0.0, -arm)),
                (Vec2::new(ext, ext), Vec2::new(-arm, 0.0), Vec2::new(0.0, -arm)),
            ];
            for (c_off, dx, dy) in corners {
                let corner = center + c_off;
                painter.line_segment([corner, corner + dx], stroke);
                painter.line_segment([corner, corner + dy], stroke);
            }
            draw_diamond(painter, center, r * 0.18, color);
        }
        VectorIcon::ChevronLeft => {
            painter.line(
                vec![
                    center + Vec2::new(r * 0.26, -r * 0.56),
                    center + Vec2::new(-r * 0.30, 0.0),
                    center + Vec2::new(r * 0.26, r * 0.56),
                ],
                stroke,
            );
        }
        VectorIcon::ChevronRight => {
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.26, -r * 0.56),
                    center + Vec2::new(r * 0.30, 0.0),
                    center + Vec2::new(-r * 0.26, r * 0.56),
                ],
                stroke,
            );
        }
        VectorIcon::Search => {
            let glass = center + Vec2::new(-r * 0.16, -r * 0.16);
            painter.circle_stroke(glass, r * 0.48, stroke);
            painter.line_segment(
                [glass + Vec2::new(r * 0.34, r * 0.34), center + Vec2::new(r * 0.74, r * 0.74)],
                stroke,
            );
        }
        VectorIcon::Close => {
            painter.line_segment(
                [center + Vec2::new(-r * 0.52, -r * 0.52), center + Vec2::new(r * 0.52, r * 0.52)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(r * 0.52, -r * 0.52), center + Vec2::new(-r * 0.52, r * 0.52)],
                stroke,
            );
        }
        VectorIcon::LiveRadar => {
            painter.circle_stroke(center, r * 0.80, thin);
            painter.circle_stroke(center, r * 0.46, thin);
            painter.circle_filled(center, (r * 0.17).max(1.3), color);
            painter.line_segment([center, center + Vec2::new(r * 0.56, -r * 0.56)], stroke);
        }
        VectorIcon::Info => {
            painter.circle_stroke(center, r * 0.80, stroke);
            painter.circle_filled(center + Vec2::new(0.0, -r * 0.34), (r * 0.13).max(1.2), color);
            painter.line_segment(
                [center + Vec2::new(0.0, -r * 0.06), center + Vec2::new(0.0, r * 0.42)],
                stroke,
            );
        }
        VectorIcon::Refresh => {
            let rad = r * 0.68;
            let start_ang = std::f32::consts::FRAC_PI_4;
            let sweep = std::f32::consts::PI * 1.55;
            let end_ang = start_ang + sweep;
            let mut pts = Vec::with_capacity(18);
            for i in 0..=16 {
                let t = i as f32 / 16.0;
                let ang = start_ang + t * sweep;
                pts.push(center + Vec2::new(ang.cos() * rad, ang.sin() * rad));
            }
            painter.line(pts, stroke);
            let tip = center + Vec2::new(end_ang.cos() * rad, end_ang.sin() * rad);
            let tangent = Vec2::new(-end_ang.sin(), end_ang.cos());
            let back = -tangent * (r * 0.36);
            painter.line_segment([tip, tip + Rot2::from_angle(0.55) * back], stroke);
            painter.line_segment([tip, tip + Rot2::from_angle(-0.55) * back], stroke);
        }
        VectorIcon::Image => {
            let frame = Rect::from_center_size(center, Vec2::new(r * 1.56, r * 1.24));
            painter.rect_stroke(frame, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.circle_filled(
                frame.min + Vec2::new(frame.width() * 0.28, frame.height() * 0.30),
                (r * 0.13).max(1.2),
                color,
            );
            painter.line(
                vec![
                    Pos2::new(frame.left() + frame.width() * 0.12, frame.bottom() - frame.height() * 0.18),
                    Pos2::new(frame.left() + frame.width() * 0.40, frame.bottom() - frame.height() * 0.48),
                    Pos2::new(frame.left() + frame.width() * 0.58, frame.bottom() - frame.height() * 0.26),
                    Pos2::new(frame.left() + frame.width() * 0.74, frame.bottom() - frame.height() * 0.56),
                    Pos2::new(frame.right() - frame.width() * 0.10, frame.bottom() - frame.height() * 0.18),
                ],
                thin,
            );
        }
        VectorIcon::PinnedFilter => {
            let pts = vec![
                center + Vec2::new(-r * 0.48, -r * 0.78),
                center + Vec2::new(r * 0.48, -r * 0.78),
                center + Vec2::new(r * 0.48, r * 0.78),
                center + Vec2::new(0.0, r * 0.36),
                center + Vec2::new(-r * 0.48, r * 0.78),
            ];
            painter.add(Shape::closed_line(pts, stroke));
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.22, -r * 0.16),
                    center + Vec2::new(-r * 0.04, r * 0.04),
                    center + Vec2::new(r * 0.24, -r * 0.30),
                ],
                thin,
            );
        }
        VectorIcon::ExternalLink => {
            let box_rect = Rect::from_min_max(
                center + Vec2::new(-r * 0.72, -r * 0.44),
                center + Vec2::new(r * 0.44, r * 0.72),
            );
            painter.line(
                vec![
                    Pos2::new(box_rect.center().x, box_rect.top()),
                    box_rect.left_top(),
                    box_rect.left_bottom(),
                    box_rect.right_bottom(),
                    Pos2::new(box_rect.right(), box_rect.center().y),
                ],
                thin,
            );
            let tip = center + Vec2::new(r * 0.74, -r * 0.74);
            painter.line_segment([center + Vec2::new(-r * 0.04, r * 0.04), tip], stroke);
            painter.line_segment([tip, tip + Vec2::new(-r * 0.44, 0.0)], stroke);
            painter.line_segment([tip, tip + Vec2::new(0.0, r * 0.44)], stroke);
        }
        VectorIcon::Route => {
            let p0 = center + Vec2::new(-r * 0.65, r * 0.55);
            let p1 = center + Vec2::new(-r * 0.15, -r * 0.35);
            let p2 = center + Vec2::new(r * 0.25, r * 0.20);
            let p3 = center + Vec2::new(r * 0.68, -r * 0.55);
            painter.line_segment([p0, p1], stroke);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p3], stroke);
            painter.circle_filled(p0, r * 0.22, color);
            painter.circle_filled(p3, r * 0.24, color);
            painter.circle_stroke(p1, r * 0.15, thin);
        }
        VectorIcon::Settings => {
            painter.circle_stroke(center, r * 0.36, stroke);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dir = Vec2::new(ang.cos(), ang.sin());
                painter.line_segment([center + dir * (r * 0.56), center + dir * (r * 0.84)], stroke);
            }
        }
        VectorIcon::MoreDots => {
            let dot_r = (r * 0.17).max(1.4);
            for dx in [-r * 0.58, 0.0, r * 0.58] {
                painter.circle_filled(center + Vec2::new(dx, 0.0), dot_r, color);
            }
        }
        VectorIcon::Layers => {
            let top = vec![
                center + Vec2::new(0.0, -r * 0.72),
                center + Vec2::new(r * 0.72, -r * 0.28),
                center + Vec2::new(0.0, r * 0.16),
                center + Vec2::new(-r * 0.72, -r * 0.28),
            ];
            painter.add(Shape::closed_line(top, stroke));
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.66, r * 0.08),
                    center + Vec2::new(0.0, r * 0.46),
                    center + Vec2::new(r * 0.66, r * 0.08),
                ],
                thin,
            );
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.66, r * 0.42),
                    center + Vec2::new(0.0, r * 0.80),
                    center + Vec2::new(r * 0.66, r * 0.42),
                ],
                thin,
            );
        }
        VectorIcon::SwitchArrows => {
            // Top arrow right
            painter.line_segment(
                [center + Vec2::new(-r * 0.68, -r * 0.28), center + Vec2::new(r * 0.68, -r * 0.28)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(r * 0.34, -r * 0.58), center + Vec2::new(r * 0.68, -r * 0.28)],
                stroke,
            );
            // Bottom arrow left
            painter.line_segment(
                [center + Vec2::new(-r * 0.68, r * 0.28), center + Vec2::new(r * 0.68, r * 0.28)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-r * 0.68, r * 0.28), center + Vec2::new(-r * 0.34, r * 0.58)],
                stroke,
            );
        }
        VectorIcon::Check => {
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.58, r * 0.04),
                    center + Vec2::new(-r * 0.14, r * 0.48),
                    center + Vec2::new(r * 0.62, -r * 0.44),
                ],
                stroke,
            );
        }
        VectorIcon::User => {
            painter.circle_stroke(center + Vec2::new(0.0, -r * 0.34), r * 0.30, stroke);
            let mut arc = Vec::with_capacity(10);
            for i in 0..=8 {
                let t = i as f32 / 8.0;
                let ang = std::f32::consts::PI * (1.0 + t);
                arc.push(
                    center
                        + Vec2::new(0.0, r * 0.68)
                        + Vec2::new(ang.cos() * r * 0.62, ang.sin() * r * 0.42),
                );
            }
            painter.line(arc, stroke);
        }
        VectorIcon::Backpack => {
            let body = Rect::from_min_max(
                center + Vec2::new(-r * 0.64, -r * 0.32),
                center + Vec2::new(r * 0.64, r * 0.66),
            );
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.line(
                vec![
                    center + Vec2::new(-r * 0.30, -r * 0.32),
                    center + Vec2::new(-r * 0.30, -r * 0.66),
                    center + Vec2::new(r * 0.30, -r * 0.66),
                    center + Vec2::new(r * 0.30, -r * 0.32),
                ],
                thin,
            );
            painter.line_segment(
                [
                    Pos2::new(body.left(), center.y + r * 0.05),
                    Pos2::new(body.right(), center.y + r * 0.05),
                ],
                thin,
            );
            painter.circle_filled(center + Vec2::new(0.0, r * 0.05), (r * 0.14).max(1.2), color);
        }
        VectorIcon::Waypoint => {
            draw_four_point_star(painter, center, r * 0.84, color);
        }
    }
}

// ---------------------------------------------------------------------------
// WCAG Contrast Helpers
// ---------------------------------------------------------------------------
pub fn relative_luminance(c: Color32) -> f32 {
    fn channel(v: u8) -> f32 {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_tokens_meet_wcag_aa_contrast() {
        let pairs = [
            ("TEXT_PRIMARY on BG_PANEL", TEXT_PRIMARY, BG_PANEL),
            ("TEXT_SECONDARY on BG_PANEL", TEXT_SECONDARY, BG_PANEL),
            ("TEXT_PRIMARY on BG_SURFACE", TEXT_PRIMARY, BG_SURFACE),
            ("PARCHMENT_TEXT on PARCHMENT_BG", PARCHMENT_TEXT, PARCHMENT_BG),
        ];
        for (name, fg, bg) in pairs {
            let ratio = contrast_ratio(fg, bg);
            assert!(
                ratio >= 4.5,
                "{name} contrast ratio {ratio:.2} is below 4.5:1"
            );
        }
    }

    #[test]
    fn serif_font_uses_genshin_serif_family() {
        let f = serif_font(15.0);
        assert_eq!(f.size, 15.0);
        assert_eq!(f.family, FontFamily::Name("genshin_serif".into()));
    }

    #[test]
    fn bg_panel_hud_matches_unmultiplied_alpha_token() {
        assert_eq!(
            BG_PANEL_HUD,
            Color32::from_rgba_unmultiplied(44, 50, 61, 240)
        );
    }

    #[test]
    fn theme_setup_and_widgets_render_without_panic() {
        let ctx = egui::Context::default();
        setup_genshin_fonts(&ctx);
        apply_genshin_theme(&ctx);

        let all_icons = [
            VectorIcon::Compass,
            VectorIcon::Crosshair,
            VectorIcon::Pin,
            VectorIcon::Underground,
            VectorIcon::Labels,
            VectorIcon::Bubble,
            VectorIcon::Plus,
            VectorIcon::Minus,
            VectorIcon::Fit,
            VectorIcon::ChevronLeft,
            VectorIcon::ChevronRight,
            VectorIcon::Search,
            VectorIcon::Close,
            VectorIcon::LiveRadar,
            VectorIcon::Info,
            VectorIcon::Refresh,
            VectorIcon::Image,
            VectorIcon::PinnedFilter,
            VectorIcon::ExternalLink,
            VectorIcon::Route,
            VectorIcon::Settings,
            VectorIcon::MoreDots,
            VectorIcon::Layers,
            VectorIcon::SwitchArrows,
            VectorIcon::Check,
            VectorIcon::User,
            VectorIcon::Backpack,
            VectorIcon::Waypoint,
        ];

        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            genshin_hud_frame().show(ui, |ui| {
                ui.label(egui::RichText::new("Teyvat Map").font(serif_font(16.0)));
                draw_ornate_divider(ui);
                let _ = genshin_pill_button(ui, "Định vị ảnh", false, true, Vec2::new(120.0, 30.0));
                let _ = genshin_pill_button(ui, "Trực tiếp", true, false, Vec2::new(100.0, 30.0));
                let _ = draw_hoyolab_toggle_switch(ui, true, true, Vec2::new(56.0, 28.0));
                let _ = draw_hoyolab_toggle_switch(ui, false, true, Vec2::new(56.0, 28.0));
                let _ = draw_hoyolab_primary_cta(
                    ui,
                    "Làm mới",
                    Some(VectorIcon::Refresh),
                    true,
                    Vec2::new(180.0, 36.0),
                    true,
                    None,
                );
                let _ = draw_hoyolab_outline_cta(ui, "Ghim Nhiều", Vec2::new(120.0, 34.0), true);
            });
            genshin_card_frame(true).show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 48.0), Sense::hover());
                draw_corner_ornaments(ui.painter(), rect, GOLD_MUTED);
                for (idx, icon) in all_icons.iter().enumerate() {
                    let pos = rect.min + Vec2::new(12.0 + (idx as f32) * 10.0, 24.0);
                    draw_vector_icon(ui.painter(), pos, ICON_MD, *icon, GOLD_PRIMARY);
                }
            });
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn contrast_ratio_is_symmetric_and_matches_bw_bounds() {
        let bw = contrast_ratio(Color32::WHITE, Color32::BLACK);
        let wb = contrast_ratio(Color32::BLACK, Color32::WHITE);
        assert!((bw - 21.0).abs() < 0.01, "bw={bw}");
        assert!((bw - wb).abs() < 1e-6);
        assert!((contrast_ratio(GOLD_PRIMARY, GOLD_PRIMARY) - 1.0).abs() < 1e-6);
        assert!(relative_luminance(Color32::BLACK) < 1e-6);
        assert!((relative_luminance(Color32::WHITE) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn accent_and_status_tokens_meet_readable_contrast() {
        for (name, fg, bg) in [
            ("GOLD_PRIMARY on BG_PANEL", GOLD_PRIMARY, BG_PANEL),
            ("GOLD_BRIGHT on BG_SURFACE", GOLD_BRIGHT, BG_SURFACE),
            ("STATUS_LIVE_FG on STATUS_LIVE_BG", STATUS_LIVE_FG, STATUS_LIVE_BG),
            ("STATUS_ERR_FG on STATUS_ERR_BG", STATUS_ERR_FG, STATUS_ERR_BG),
            ("TEXT_MUTED on BG_VOID", TEXT_MUTED, BG_VOID),
        ] {
            let ratio = contrast_ratio(fg, bg);
            assert!(ratio >= 4.5, "{name} ratio {ratio:.2} < 4.5");
        }
    }
}
