use crate::config::{
    APPSAMPLE_MAX_Z, APPSAMPLE_MIN_Z, APPSAMPLE_ORIGIN_MX, APPSAMPLE_ORIGIN_MY,
    APPSAMPLE_Z15_SCALE_X, APPSAMPLE_Z15_SCALE_Y, MARKER_PIN_TIP_Y, MAX_SCAN_HZ, MIN_SCAN_HZ,
    TILE_SIZE,
};
use crate::data::{
    marker_matches_underground_filter, Marker, MarkerIndex, UndergroundData,
};
use crate::route::{
    paint_route_overlay, ActiveRoute, RoutePaintStyle, STATUE_OF_SEVEN_LABEL_ID,
};
use crate::theme;
use eframe::egui::{
    self, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId,
};
use lru::LruCache;
use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{CreateEllipticRgn, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos,
    GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

pub const BUBBLE_WINDOW_TITLE: &str = "Teyvat Map Bubble";
const BUBBLE_ZOOM_FACTOR_PER_NOTCH: f64 = 1.12;

fn compute_bubble_zoom_factor(scroll_y: f32, zoom_delta: f32, line_scroll_speed: f32) -> f64 {
    let line_speed = (line_scroll_speed as f64).max(1.0);
    let mut factor = 1.0f64;
    if scroll_y.is_finite() && scroll_y.abs() > 0.0 {
        let notches = (scroll_y as f64 / line_speed).clamp(-4.0, 4.0);
        factor *= BUBBLE_ZOOM_FACTOR_PER_NOTCH.powf(notches);
    }
    if zoom_delta.is_finite() && zoom_delta > 0.0 && (zoom_delta - 1.0).abs() > 1e-6 {
        factor *= (zoom_delta as f64).clamp(0.5, 2.0);
    }
    factor
}

#[derive(Debug, Clone)]
pub enum AppCommand {
    RestoreFromBubble,
    ToggleLive,
    SetScanHz(f32),
    SetBubbleSize(f32),
    BubbleMoved([f32; 2]),
    DisableAutoBubble,
    RequestTile { tx: i32, ty: i32, tz: i32 },
    RequestMarkerTexture { label_id: i64, underground: bool },
    RequestUndergroundOverlay { floor_id: i64, url: String },
    PinNextRouteNode,
    ClearRoute,
    QuitApp,
}

pub const MAIN_UNDERGROUND_TEXTURE_CAP: usize = 256;
pub const BUBBLE_UNDERGROUND_TEXTURE_CAP: usize = 24;

pub struct SharedMapView {
    pub total_size: [f64; 2],
    pub origin: [f64; 2],
    pub tile_min_z: i32,
    pub tile_max_z: i32,
    pub center: [f64; 2],
    pub player_pos: Option<[f64; 2]>,
    pub player_footprint_r: f64,
    pub show_markers: bool,
    pub show_underground: bool,
    pub underground_depth: u8,
    pub show_pinned_markers: bool,
    pub visible_label_ids: HashSet<i64>,
    pub visible_area_ids: HashSet<i64>,
    pub pinned_marker_ids: HashSet<i64>,
    pub filter_active: bool,
    pub area_filter_active: bool,
    pub markers: Arc<Vec<Marker>>,
    pub marker_index: Option<Arc<MarkerIndex>>,
    pub underground_data: Arc<UndergroundData>,
    pub tile_textures: LruCache<(i32, i32, i32), TextureHandle>,
    pub underground_textures: LruCache<i64, TextureHandle>,
    pub marker_textures: LruCache<(i64, bool), TextureHandle>,
    pub marker_pin_aspect: f32,
    pub active_route: Option<ActiveRoute>,
    pub is_live: bool,
    pub scan_hz: f32,

    // Bubble configuration & interaction state
    pub bubble_active: bool,
    pub bubble_diameter: f32,
    pub bubble_pos: Option<[f32; 2]>,
    pub bubble_screen_rect_px: Option<[i32; 4]>,
    pub bubble_zoom_factor: f64,
    pub commands: Vec<AppCommand>,

    // Drag & Win32 region tracking
    dragging: bool,
    drag_moved: bool,
    press_cursor: [i32; 2],
    press_win_pos: [f32; 2],
    applied_hwnd: isize,
    applied_diameter: i32,
}

impl SharedMapView {
    pub fn new(bubble_diameter: f32, bubble_pos: Option<[f32; 2]>, scan_hz: f32) -> Self {
        Self {
            total_size: [16384.0, 16384.0],
            origin: [0.0, 0.0],
            tile_min_z: APPSAMPLE_MIN_Z,
            tile_max_z: APPSAMPLE_MAX_Z,
            center: [0.0, 0.0],
            player_pos: None,
            player_footprint_r: 0.0,
            show_markers: true,
            show_underground: false,
            underground_depth: 1,
            show_pinned_markers: true,
            visible_label_ids: HashSet::new(),
            visible_area_ids: HashSet::new(),
            pinned_marker_ids: HashSet::new(),
            filter_active: false,
            area_filter_active: false,
            markers: Arc::new(Vec::new()),
            marker_index: None,
            underground_data: Arc::new(UndergroundData::default()),
            tile_textures: LruCache::new(NonZeroUsize::new(360).unwrap()),
            underground_textures: LruCache::new(
                NonZeroUsize::new(MAIN_UNDERGROUND_TEXTURE_CAP).unwrap(),
            ),
            marker_textures: LruCache::new(NonZeroUsize::new(256).unwrap()),
            marker_pin_aspect: 124.0 / 134.0,
            active_route: None,
            is_live: false,
            scan_hz,
            bubble_active: false,
            bubble_diameter: bubble_diameter.clamp(140.0, 360.0),
            bubble_pos,
            bubble_screen_rect_px: None,
            bubble_zoom_factor: 1.0,
            commands: Vec::new(),
            dragging: false,
            drag_moved: false,
            press_cursor: [0, 0],
            press_win_pos: [100.0, 100.0],
            applied_hwnd: 0,
            applied_diameter: 0,
        }
    }

    pub fn load_tile_fallback(
        &mut self,
        tx: i32,
        ty: i32,
        tz: i32,
    ) -> Option<(&TextureHandle, Rect)> {
        for n in 1..=3 {
            let pz = tz - n;
            if pz < self.tile_min_z {
                break;
            }
            let factor = 1i32 << n;
            let px = tx.div_euclid(factor);
            let py = ty.div_euclid(factor);
            if self.tile_textures.contains(&(px, py, pz)) {
                if let Some(tex) = self.tile_textures.peek(&(px, py, pz)) {
                    let fx = tx.rem_euclid(factor) as f32 / factor as f32;
                    let fy = (factor - 1 - ty.rem_euclid(factor)) as f32 / factor as f32;
                    let step = 1.0 / factor as f32;
                    let uv = Rect::from_min_max(Pos2::new(fx, fy), Pos2::new(fx + step, fy + step));
                    return Some((tex, uv));
                }
            }
        }
        None
    }
}

pub fn bubble_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("teyvat_map_bubble")
}

fn find_bubble_hwnd() -> Option<HWND> {
    let wide: Vec<u16> = BUBBLE_WINDOW_TITLE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let hwnd = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr()));
        match hwnd {
            Ok(h) if !h.0.is_null() => Some(h),
            _ => None,
        }
    }
}

fn apply_win32_bubble_style_and_rgn(hwnd: HWND, diameter_px: i32, margin_px: i32) {
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let desired = ex_style | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize);
        if desired != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        // Circular OS region slightly outside the yellow ring so shadow & border render cleanly
        // while transparent square corners remain click-through.
        let pad = (margin_px - 3).max(0);
        let rgn = CreateEllipticRgn(pad, pad, diameter_px - pad, diameter_px - pad);
        if !rgn.is_invalid() {
            // SetWindowRgn takes ownership of `rgn` on success
            let _ = SetWindowRgn(hwnd, Some(rgn), true);
        }
    }
}

fn get_cursor_screen_xy() -> Option<[i32; 2]> {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            Some([pt.x, pt.y])
        } else {
            None
        }
    }
}

pub fn render_bubble_viewport(ctx: &egui::Context, shared: &Arc<Mutex<SharedMapView>>) {
    let (active, diameter, saved_pos) = {
        let g = shared.lock().unwrap();
        (g.bubble_active, g.bubble_diameter, g.bubble_pos)
    };
    if !active {
        return;
    }

    let mut builder = ViewportBuilder::default()
        .with_title(BUBBLE_WINDOW_TITLE)
        .with_inner_size([diameter, diameter])
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false);

    if let Some([bx, by]) = saved_pos {
        builder = builder.with_position([bx, by]);
    }

    let shared_clone = shared.clone();
    ctx.show_viewport_deferred(bubble_viewport_id(), builder, move |b_ui, _class| {
        let b_ctx = b_ui.ctx().clone();
        let margin = 6.0f32;
        let ppp = b_ctx.pixels_per_point();

        {
            let mut st = shared_clone.lock().unwrap();
            if !st.bubble_active {
                st.bubble_screen_rect_px = None;
                b_ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            let target_px = (st.bubble_diameter * ppp).round() as i32;
            if let Some(hwnd) = find_bubble_hwnd() {
                let hwnd_val = hwnd.0 as isize;
                if st.applied_hwnd != hwnd_val || st.applied_diameter != target_px {
                    apply_win32_bubble_style_and_rgn(hwnd, target_px, (margin * ppp).round() as i32);
                    st.applied_hwnd = hwnd_val;
                    st.applied_diameter = target_px;
                }
                let mut wr = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok() {
                    st.bubble_screen_rect_px = Some([wr.left, wr.top, wr.right, wr.bottom]);
                }
            }
        }

        let frame = egui::Frame::NONE.fill(Color32::TRANSPARENT);
        egui::CentralPanel::default().frame(frame).show(b_ui, |ui| {
            let rect = ui.max_rect();
            let resp = ui.allocate_rect(rect, Sense::click_and_drag());

            // Handle free dragging via Win32 cursor pos
            let outer_min = b_ctx.input(|i| i.viewport().outer_rect.map(|r| [r.min.x, r.min.y]));
            let (primary_pressed, primary_down, primary_released, scroll_y, zoom_delta) =
                b_ctx.input(|i| {
                    (
                        i.pointer.primary_pressed(),
                        i.pointer.primary_down(),
                        i.pointer.primary_released(),
                        i.smooth_scroll_delta.y,
                        i.zoom_delta(),
                    )
                });

            if resp.hovered() {
                let line_speed = b_ctx.options(|opt| opt.input_options.line_scroll_speed);
                let factor = compute_bubble_zoom_factor(scroll_y, zoom_delta, line_speed);
                if (factor - 1.0).abs() > 1e-6 {
                    let mut st = shared_clone.lock().unwrap();
                    st.bubble_zoom_factor = (st.bubble_zoom_factor * factor).clamp(0.5, 2.5);
                    b_ctx.request_repaint();
                }
            }

            if resp.hovered() && primary_pressed {
                if let Some(cur) = get_cursor_screen_xy() {
                    let mut st = shared_clone.lock().unwrap();
                    st.dragging = true;
                    st.drag_moved = false;
                    st.press_cursor = cur;
                    if let Some(pos) = outer_min.or(st.bubble_pos) {
                        st.press_win_pos = pos;
                    }
                }
            }

            let mut wake_root = false;
            {
                let mut st = shared_clone.lock().unwrap();
                if st.dragging && primary_down {
                    if let Some(cur) = get_cursor_screen_xy() {
                        let dx_px = cur[0] - st.press_cursor[0];
                        let dy_px = cur[1] - st.press_cursor[1];
                        if !st.drag_moved && (dx_px.abs() + dy_px.abs()) >= 6 {
                            st.drag_moved = true;
                        }
                        if st.drag_moved {
                            let nx = st.press_win_pos[0] + dx_px as f32 / ppp;
                            let ny = st.press_win_pos[1] + dy_px as f32 / ppp;
                            st.bubble_pos = Some([nx, ny]);
                            b_ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(nx, ny)));
                        }
                    }
                } else if st.dragging && primary_released {
                    let moved = st.drag_moved;
                    st.dragging = false;
                    st.drag_moved = false;
                    if moved {
                        if let Some(pos) = outer_min.or(st.bubble_pos) {
                            st.bubble_pos = Some(pos);
                            st.commands.push(AppCommand::BubbleMoved(pos));
                            wake_root = true;
                        }
                    } else if resp.hovered() {
                        st.commands.push(AppCommand::RestoreFromBubble);
                        wake_root = true;
                    }
                }
            }

            // Right-click context menu
            resp.context_menu(|ui| {
                let (is_live, cur_hz, cur_dia, route_progress) = {
                    let st = shared_clone.lock().unwrap();
                    let rp = st.active_route.as_ref().map(|r| {
                        (
                            r.completed_count(&st.pinned_marker_ids),
                            r.total_initial_nodes,
                            r.next_target(&st.pinned_marker_ids).map(|(ord, node)| {
                                (ord, node.is_special_teleport_target(), node.label_id)
                            }),
                        )
                    });
                    (st.is_live, st.scan_hz, st.bubble_diameter, rp)
                };

                ui.label(
                    egui::RichText::new("La Bàn Teyvat")
                        .font(theme::serif_font(14.0))
                        .color(theme::GOLD_BRIGHT),
                );
                theme::draw_ornate_divider(ui);

                if let Some((done, total, next_info)) = route_progress {
                    ui.label(
                        egui::RichText::new(format!("Route điều hướng: {done}/{total}"))
                            .size(11.5)
                            .strong()
                            .color(theme::ANEMO_ACCENT),
                    );
                    if let Some((ord, is_tp, label_id)) = next_info {
                        if is_tp {
                            let tp_name = if label_id == STATUE_OF_SEVEN_LABEL_ID {
                                "Thất Thiên Thần Tượng"
                            } else {
                                "Điểm dịch chuyển"
                            };
                            ui.label(
                                egui::RichText::new(format!("Dịch chuyển tới #{ord}: {tp_name}"))
                                    .size(11.0)
                                    .strong()
                                    .color(theme::TELEPORT_TEXT_FG),
                            );
                        }
                        let btn_text = if is_tp {
                            format!("Đã tới điểm tele #{ord} (Ctrl+G)")
                        } else {
                            format!("Đã nhặt mục tiêu #{ord} (Ctrl+G)")
                        };
                        let btn_color = if is_tp {
                            theme::TELEPORT_TEXT_FG
                        } else {
                            theme::GOLD_BRIGHT
                        };
                        if ui
                            .button(egui::RichText::new(btn_text).color(btn_color))
                            .clicked()
                        {
                            shared_clone
                                .lock()
                                .unwrap()
                                .commands
                                .push(AppCommand::PinNextRouteNode);
                            wake_root = true;
                            ui.close();
                        }
                    }
                    if ui.button("Hủy route").clicked() {
                        shared_clone
                            .lock()
                            .unwrap()
                            .commands
                            .push(AppCommand::ClearRoute);
                        wake_root = true;
                        ui.close();
                    }
                    ui.separator();
                }

                if ui
                    .button(
                        egui::RichText::new("Mở bản đồ đầy đủ (Ctrl+M)")
                            .color(theme::TEXT_PRIMARY),
                    )
                    .clicked()
                {
                    shared_clone.lock().unwrap().commands.push(AppCommand::RestoreFromBubble);
                    wake_root = true;
                    ui.close();
                }
                let live_label = if is_live {
                    "Đang theo dõi live [L]"
                } else {
                    "Theo dõi live [L]"
                };
                let live_text = egui::RichText::new(live_label).color(if is_live {
                    theme::STATUS_LIVE_FG
                } else {
                    theme::TEXT_PRIMARY
                });
                if ui.button(live_text).clicked() {
                    shared_clone.lock().unwrap().commands.push(AppCommand::ToggleLive);
                    wake_root = true;
                    ui.close();
                }
                if ui
                    .button("Đặt lại vùng thu phóng (1:1)")
                    .clicked()
                {
                    shared_clone.lock().unwrap().bubble_zoom_factor = 1.0;
                    ui.close();
                }

                ui.separator();
                ui.label(format!("Tần số quét ({cur_hz:.1} Hz):"));
                ui.horizontal(|ui| {
                    for hz in [1.0f32, 2.0, 4.0, 8.0] {
                        let selected = (cur_hz - hz).abs() < 0.1;
                        if ui.selectable_label(selected, format!("{hz:.0}Hz")).clicked() {
                            shared_clone
                                .lock()
                                .unwrap()
                                .commands
                                .push(AppCommand::SetScanHz(hz.clamp(MIN_SCAN_HZ, MAX_SCAN_HZ)));
                            wake_root = true;
                            ui.close();
                        }
                    }
                });

                ui.separator();
                ui.label("Kích thước bong bóng:");
                ui.horizontal(|ui| {
                    for (lbl, sz) in [("Nhỏ", 170.0f32), ("Vừa", 220.0), ("Lớn", 280.0)] {
                        let selected = (cur_dia - sz).abs() <= 10.0;
                        if ui.selectable_label(selected, lbl).clicked() {
                            shared_clone
                                .lock()
                                .unwrap()
                                .commands
                                .push(AppCommand::SetBubbleSize(sz));
                            wake_root = true;
                            ui.close();
                        }
                    }
                });

                ui.separator();
                if ui.button("Tắt tự động bong bóng").clicked() {
                    shared_clone
                        .lock()
                        .unwrap()
                        .commands
                        .push(AppCommand::DisableAutoBubble);
                    wake_root = true;
                    ui.close();
                }
                if ui.button("Thoát ứng dụng").clicked() {
                    shared_clone.lock().unwrap().commands.push(AppCommand::QuitApp);
                    wake_root = true;
                    ui.close();
                }
            });

            // Paint circular map content inside the yellow footprint ring
            let painter = ui.painter_at(rect);
            let need_tiles = paint_bubble_contents(&painter, rect, margin, &shared_clone);
            if wake_root || need_tiles {
                b_ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
    });
}

fn paint_bubble_contents(
    painter: &Painter,
    rect: Rect,
    margin: f32,
    shared: &Arc<Mutex<SharedMapView>>,
) -> bool {
    let center_ui = rect.center();
    let bubble_r = (rect.width().min(rect.height()) * 0.5 - margin).max(20.0);

    // Subtle dark outer shadow
    painter.circle_filled(
        center_ui + Vec2::new(0.0, 1.0),
        bubble_r + 3.0,
        Color32::from_rgba_unmultiplied(10, 12, 18, 150),
    );
    painter.circle_filled(center_ui, bubble_r, theme::BG_VOID);

    let mut st = shared.lock().unwrap();
    let world_center = st.player_pos.unwrap_or(st.center);
    let base_r = if st.player_pos.is_some() && st.player_footprint_r >= 20.0 {
        st.player_footprint_r
    } else {
        142.0
    };
    let world_r = (base_r / st.bubble_zoom_factor).max(24.0);
    let s = bubble_r as f64 / world_r;
    let ppp = painter.ctx().pixels_per_point() as f64;
    let tz = (14.0 + (s * ppp).max(1e-4).log2() + 0.5)
        .floor()
        .clamp(APPSAMPLE_MIN_Z as f64, APPSAMPLE_MAX_Z as f64) as i32;
    let scale_pow = 2.0f64.powi(APPSAMPLE_MAX_Z - tz);
    let tile_w = TILE_SIZE as f64 * scale_pow * APPSAMPLE_Z15_SCALE_X;
    let tile_h = TILE_SIZE as f64 * scale_pow * APPSAMPLE_Z15_SCALE_Y;
    let draw_w = (tile_w * s) as f32;
    let draw_h = (tile_h * s) as f32;
    let [ox, oy] = st.origin;

    let left = world_center[0] - world_r;
    let top = world_center[1] - world_r;
    let right = world_center[0] + world_r;
    let bottom = world_center[1] + world_r;

    let vis_left = left.max(-ox);
    let vis_right = right.min(st.total_size[0] - ox);
    let vis_top = top.max(-oy);
    let vis_bottom = bottom.min(st.total_size[1] - oy);

    let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    let tile_tint = if st.show_underground {
        Color32::from_gray(125)
    } else {
        Color32::WHITE
    };
    let mut missing_tiles = Vec::new();

    if vis_left < vis_right && vis_top < vis_bottom {
        let tx_min = ((vis_left - APPSAMPLE_ORIGIN_MX) / tile_w).floor() as i32;
        let tx_max = ((vis_right - APPSAMPLE_ORIGIN_MX) / tile_w).floor() as i32;
        let ty_min = ((APPSAMPLE_ORIGIN_MY - vis_bottom) / tile_h).floor() as i32;
        let ty_max = ((APPSAMPLE_ORIGIN_MY - vis_top) / tile_h).floor() as i32;

        // Circularly mask tiles & markers by checking bounding distance or painting clipped quads.
        // Note: egui::Painter clips cleanly to `clip_rect`, and the Win32 circular `SetWindowRgn` clips
        // the outer perimeter to an exact smooth circle matching the yellow border!
        for tx in tx_min..=tx_max {
            for ty in ty_min..=ty_max {
                let tile_mx = APPSAMPLE_ORIGIN_MX + tx as f64 * tile_w;
                let tile_my_top = APPSAMPLE_ORIGIN_MY - (ty + 1) as f64 * tile_h;
                let sx = center_ui.x + ((tile_mx - world_center[0]) * s) as f32;
                let sy = center_ui.y + ((tile_my_top - world_center[1]) * s) as f32;
                let tile_rect =
                    Rect::from_min_size(Pos2::new(sx, sy), Vec2::new(draw_w + 0.75, draw_h + 0.75));

                if let Some(tex) = st.tile_textures.get(&(tx, ty, tz)).cloned() {
                    painter.image(tex.id(), tile_rect, full_uv, tile_tint);
                } else {
                    let fb_info = st
                        .load_tile_fallback(tx, ty, tz)
                        .map(|(tex, uv)| (tex.id(), uv));
                    if let Some((tex_id, uv)) = fb_info {
                        painter.image(tex_id, tile_rect, uv, tile_tint);
                    } else {
                        painter.rect_filled(tile_rect, CornerRadius::ZERO, theme::BG_PANEL);
                    }
                    missing_tiles.push((tx, ty, tz));
                }
            }
        }
    }

    let mut had_missing = !missing_tiles.is_empty();
    for (tx, ty, tz) in missing_tiles {
        st.commands.push(AppCommand::RequestTile { tx, ty, tz });
    }

    // Underground floor overlays
    if st.show_underground && !st.underground_data.floors.is_empty() {
        let mut pending_overlay_reqs: Vec<AppCommand> = Vec::new();
        let floor_count = st.underground_data.floors.len();
        for fi in 0..floor_count {
            let (fid, f_depth, f_lx, f_ly, f_rx, f_ry) = {
                let fl = &st.underground_data.floors[fi];
                (fl.floor_id, fl.depth, fl.l_x, fl.l_y, fl.r_x, fl.r_y)
            };
            if st.underground_depth != 0 && f_depth != st.underground_depth {
                continue;
            }
            if f_rx < left || f_lx > right || f_ry < top || f_ly > bottom {
                continue;
            }
            if let Some(tex) = st.underground_textures.get(&fid) {
                let sx0 = center_ui.x + ((f_lx - world_center[0]) * s) as f32;
                let sy0 = center_ui.y + ((f_ly - world_center[1]) * s) as f32;
                let sx1 = center_ui.x + ((f_rx - world_center[0]) * s) as f32;
                let sy1 = center_ui.y + ((f_ry - world_center[1]) * s) as f32;
                let ov_rect = Rect::from_min_max(Pos2::new(sx0, sy0), Pos2::new(sx1, sy1));
                painter.image(tex.id(), ov_rect, full_uv, Color32::WHITE);
            } else {
                let url = st.underground_data.floors[fi].overlay_url.clone();
                pending_overlay_reqs.push(AppCommand::RequestUndergroundOverlay {
                    floor_id: fid,
                    url,
                });
            }
        }
        if !pending_overlay_reqs.is_empty() {
            had_missing = true;
            st.commands.extend(pending_overlay_reqs);
        }
    }

    // Markers inside circle
    if st.show_markers {
        let mut indices = Vec::new();
        if let Some(index) = &st.marker_index {
            index.query(left, top, right, bottom, &mut indices);
        }
        let icon_size = ((bubble_r * 0.26).round() as i32).clamp(18, 32);
        let mut drawn_markers = 0usize;
        let mut requested_markers: HashSet<(i64, bool)> = HashSet::new();
        let mut pending_marker_reqs: Vec<AppCommand> = Vec::new();
        for idx in indices {
            let (m_id, m_lid, m_x, m_y, m_area, m_ug) = {
                let m = &st.markers[idx];
                if !marker_matches_underground_filter(
                    m,
                    st.show_underground,
                    st.underground_depth,
                    &st.underground_data.floor_depth_by_id,
                ) {
                    continue;
                }
                (m.id, m.label_id, m.x, m.y, m.area_id, m.underground)
            };
            if st.filter_active && !st.visible_label_ids.contains(&m_lid) {
                continue;
            }
            if st.area_filter_active && !st.visible_area_ids.contains(&m_area) {
                continue;
            }
            let is_pinned = st.pinned_marker_ids.contains(&m_id);
            if is_pinned && !st.show_pinned_markers {
                continue;
            }
            let marker_tint = if is_pinned {
                Color32::from_rgba_unmultiplied(255, 255, 255, 95)
            } else {
                Color32::WHITE
            };
            let dx = ((m_x - world_center[0]) * s) as f32;
            let dy = ((m_y - world_center[1]) * s) as f32;
            if dx * dx + dy * dy > bubble_r * bubble_r {
                continue;
            }
            let msx = center_ui.x + dx;
            let msy = center_ui.y + dy;
            if let Some(tex) = st.marker_textures.get(&(m_lid, m_ug)) {
                let raw_sz = tex.resolution_vec2();
                let scale = if raw_sz.y > 0.0 {
                    icon_size as f32 / raw_sz.y
                } else {
                    1.0
                };
                let sz = raw_sz * scale;
                let tip_y = if m_ug { 1.0 } else { MARKER_PIN_TIP_Y };
                let m_rect = Rect::from_min_size(
                    Pos2::new(msx - sz.x * 0.5, msy - sz.y * tip_y),
                    sz,
                );
                painter.image(tex.id(), m_rect, full_uv, marker_tint);
            } else {
                if requested_markers.insert((m_lid, m_ug)) {
                    pending_marker_reqs.push(AppCommand::RequestMarkerTexture {
                        label_id: m_lid,
                        underground: m_ug,
                    });
                    had_missing = true;
                }
                let pin_w = (icon_size as f32 * st.marker_pin_aspect).round().max(1.0);
                painter.circle_filled(
                    Pos2::new(msx, msy - icon_size as f32 * 0.5),
                    pin_w * 0.35,
                    Color32::from_rgba_unmultiplied(56, 189, 248, if is_pinned { 95 } else { 255 }),
                );
            }
            drawn_markers += 1;
            if drawn_markers >= 350 {
                break;
            }
        }
        st.commands.extend(pending_marker_reqs);
    }

    // Active navigation route overlay (elastic player->next leg + fixed remaining route + rim pointer)
    if let Some(route) = &st.active_route {
        let style = RoutePaintStyle {
            clip_circle: Some((center_ui, (bubble_r - 4.0).max(12.0))),
            show_node_badges: true,
            show_offscreen_rim_pointer: true,
            line_width: 2.2,
            active_line_width: 2.6,
        };
        paint_route_overlay(
            painter,
            route,
            &st.pinned_marker_ids,
            st.player_pos,
            |wx, wy| {
                Pos2::new(
                    center_ui.x + ((wx - world_center[0]) * s) as f32,
                    center_ui.y + ((wy - world_center[1]) * s) as f32,
                )
            },
            &style,
        );
    }

    // Center player beacon
    painter.circle_filled(
        center_ui,
        11.0,
        Color32::from_rgba_unmultiplied(34, 197, 94, 70),
    );
    let tick_stroke = Stroke::new(1.4, Color32::from_rgba_unmultiplied(248, 250, 252, 225));
    painter.line_segment(
        [center_ui + Vec2::new(-10.0, 0.0), center_ui + Vec2::new(-6.0, 0.0)],
        tick_stroke,
    );
    painter.line_segment(
        [center_ui + Vec2::new(6.0, 0.0), center_ui + Vec2::new(10.0, 0.0)],
        tick_stroke,
    );
    painter.line_segment(
        [center_ui + Vec2::new(0.0, -10.0), center_ui + Vec2::new(0.0, -6.0)],
        tick_stroke,
    );
    painter.line_segment(
        [center_ui + Vec2::new(0.0, 6.0), center_ui + Vec2::new(0.0, 10.0)],
        tick_stroke,
    );
    painter.circle(
        center_ui,
        5.0,
        Color32::from_rgb(34, 197, 94),
        Stroke::new(2.0, Color32::from_rgba_unmultiplied(15, 23, 42, 240)),
    );
    painter.circle_stroke(
        center_ui,
        3.8,
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 235)),
    );

    // Antique-gold compass bezel
    painter.circle_stroke(
        center_ui,
        bubble_r,
        Stroke::new(4.8, Color32::from_rgba_unmultiplied(16, 18, 26, 240)),
    );
    painter.circle_stroke(
        center_ui,
        bubble_r,
        Stroke::new(2.5, theme::GOLD_PRIMARY),
    );
    painter.circle_stroke(
        center_ui,
        bubble_r - 3.6,
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(
                theme::GOLD_MUTED.r(),
                theme::GOLD_MUTED.g(),
                theme::GOLD_MUTED.b(),
                190,
            ),
        ),
    );

    // Cardinal bezel ticks; the north tick is replaced by the compass pointer.
    for direction in [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0)] {
        painter.line_segment(
            [
                center_ui + direction * (bubble_r - 4.0),
                center_ui + direction * (bubble_r + 1.0),
            ],
            Stroke::new(1.3, theme::GOLD_PRIMARY),
        );
    }

    let north = center_ui + Vec2::new(0.0, -bubble_r);
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(north.x, north.y - 5.5),
            Pos2::new(north.x + 5.5, north.y),
            Pos2::new(north.x, north.y + 5.5),
            Pos2::new(north.x - 5.5, north.y),
        ],
        theme::BG_VOID,
        Stroke::new(1.0, theme::GOLD_PRIMARY),
    ));
    theme::draw_diamond(painter, north, 3.0, theme::GOLD_BRIGHT);

    if st.is_live {
        let dot = center_ui
            + Vec2::new(
                (bubble_r - 1.0) * std::f32::consts::FRAC_1_SQRT_2,
                -(bubble_r - 1.0) * std::f32::consts::FRAC_1_SQRT_2,
            );
        painter.circle_filled(dot, 5.6, theme::BG_VOID);
        painter.circle_stroke(dot, 5.6, Stroke::new(1.2, theme::GOLD_PRIMARY));
        painter.circle_filled(dot, 3.3, theme::STATUS_LIVE_FG);
    }
    had_missing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_zoom_factor_scales_across_smooth_frames() {
        let frames = [18.0f32, 10.0, 6.0, 3.5, 1.5, 1.0];
        let total_pos: f64 = frames
            .iter()
            .map(|&dy| compute_bubble_zoom_factor(dy, 1.0, 40.0))
            .product();
        assert!((total_pos - 1.12).abs() < 1e-6, "got {total_pos}");

        let total_neg: f64 = frames
            .iter()
            .map(|&dy| compute_bubble_zoom_factor(-dy, 1.0, 40.0))
            .product();
        assert!((total_neg - (1.0 / 1.12)).abs() < 1e-6, "got {total_neg}");
    }

    #[test]
    fn paint_bubble_contents_runs_headlessly_and_produces_shapes() {
        let ctx = egui::Context::default();
        let mut view = SharedMapView::new(220.0, None, 2.0);
        view.player_pos = Some([100.0, 100.0]);
        view.active_route = Some(ActiveRoute {
            nodes: vec![
                crate::route::RouteNode {
                    marker_id: 1,
                    label_id: 10,
                    x: 130.0,
                    y: 110.0,
                    underground: false,
                    is_teleport: false,
                    completed: false,
                },
                crate::route::RouteNode {
                    marker_id: 2,
                    label_id: 10,
                    x: 400.0,
                    y: 120.0,
                    underground: false,
                    is_teleport: false,
                    completed: false,
                },
            ],
            total_initial_nodes: 2,
        });
        let shared = Arc::new(Mutex::new(view));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = ui.max_rect();
                let _ = paint_bubble_contents(ui.painter(), rect, 6.0, &shared);
            });
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "expected bubble painting to produce shapes");
    }

    #[test]
    fn compute_bubble_zoom_factor_handles_zero_nan_and_clamps() {
        assert!((compute_bubble_zoom_factor(0.0, 1.0, 40.0) - 1.0).abs() < 1e-9);
        assert!((compute_bubble_zoom_factor(f32::NAN, f32::NAN, 40.0) - 1.0).abs() < 1e-9);
        // Extreme positive scroll clamps to +4 notches
        let max_scroll = compute_bubble_zoom_factor(10000.0, 1.0, 40.0);
        assert!((max_scroll - BUBBLE_ZOOM_FACTOR_PER_NOTCH.powi(4)).abs() < 1e-6);
        // Pinch zoom_delta clamps to [0.5, 2.0]
        assert!((compute_bubble_zoom_factor(0.0, 10.0, 40.0) - 2.0).abs() < 1e-6);
        assert!((compute_bubble_zoom_factor(0.0, 0.1, 40.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn load_tile_fallback_computes_exact_child_uv_quadrants() {
        let ctx = egui::Context::default();
        let mut view = SharedMapView::new(100.0, None, 4.0);
        // Clamp bounds check in SharedMapView::new
        assert_eq!(view.bubble_diameter, 140.0);

        let tex = ctx.load_texture(
            "parent_tile",
            egui::ColorImage::filled([16, 16], Color32::GRAY),
            egui::TextureOptions::LINEAR,
        );
        view.tile_textures.put((1, 2, 12), tex);

        // Child tiles at z=13: (2..=3, 4..=5)
        let (_, uv_bl) = view.load_tile_fallback(2, 4, 13).expect("child (2,4)");
        assert_eq!(uv_bl, Rect::from_min_max(Pos2::new(0.0, 0.5), Pos2::new(0.5, 1.0)));

        let (_, uv_tr) = view.load_tile_fallback(3, 5, 13).expect("child (3,5)");
        assert_eq!(uv_tr, Rect::from_min_max(Pos2::new(0.5, 0.0), Pos2::new(1.0, 0.5)));

        // Below tile_min_z returns None
        assert!(view.load_tile_fallback(0, 0, APPSAMPLE_MIN_Z).is_none());
    }

    #[test]
    fn paint_bubble_contents_renders_live_underground_and_markers() {
        let ctx = egui::Context::default();
        let mut view = SharedMapView::new(240.0, Some([50.0, 60.0]), 6.0);
        view.is_live = true;
        view.show_underground = true;
        view.underground_depth = 1;
        view.player_pos = Some([0.0, 0.0]);
        view.player_footprint_r = 25.0;
        view.markers = Arc::new(vec![
            Marker {
                id: 1,
                label_id: 29,
                x: 10.0,
                y: 12.0,
                area_id: 1,
                underground: true,
                floor_id_num: Some(100),
                elevation: None,
            },
            Marker {
                id: 2,
                label_id: 29,
                x: 5000.0,
                y: 5000.0,
                area_id: 1,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
        ]);
        view.marker_index = Some(Arc::new(MarkerIndex::new(&view.markers, 512.0)));
        let shared = Arc::new(Mutex::new(view));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = ui.max_rect();
                let had_missing = paint_bubble_contents(ui.painter(), rect, 6.0, &shared);
                assert!(had_missing);
            });
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
