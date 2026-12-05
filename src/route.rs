use crate::data::{marker_matches_underground_filter, Marker};
use crate::theme::{self, ANEMO_ACCENT, BG_VOID, GOLD_BRIGHT, GOLD_PRIMARY};
use eframe::egui::{Color32, FontId, Painter, Pos2, Shape, Stroke, Vec2};
use std::collections::{HashMap, HashSet};

pub const DEFAULT_ROUTE_NODE_COUNT: usize = 15;
pub const MIN_ROUTE_NODE_COUNT: usize = 1;
pub const MAX_ROUTE_NODE_COUNT: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct RouteNode {
    pub marker_id: i64,
    pub label_id: i64,
    pub x: f64,
    pub y: f64,
    pub underground: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveRoute {
    pub nodes: Vec<RouteNode>,
    pub total_initial_nodes: usize,
}

impl ActiveRoute {
    pub fn remaining_nodes<'a>(
        &'a self,
        pinned: &HashSet<i64>,
    ) -> Vec<(usize, &'a RouteNode)> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| !pinned.contains(&node.marker_id))
            .map(|(idx, node)| (idx + 1, node))
            .collect()
    }

    pub fn next_target<'a>(&'a self, pinned: &HashSet<i64>) -> Option<(usize, &'a RouteNode)> {
        self.nodes
            .iter()
            .enumerate()
            .find(|(_, node)| !pinned.contains(&node.marker_id))
            .map(|(idx, node)| (idx + 1, node))
    }

    pub fn completed_count(&self, pinned: &HashSet<i64>) -> usize {
        self.nodes
            .iter()
            .filter(|node| pinned.contains(&node.marker_id))
            .count()
    }

    pub fn is_completed(&self, pinned: &HashSet<i64>) -> bool {
        self.nodes
            .iter()
            .all(|node| pinned.contains(&node.marker_id))
    }

    pub fn remaining_path_length(
        &self,
        player_pos: Option<[f64; 2]>,
        pinned: &HashSet<i64>,
    ) -> f64 {
        let rem = self.remaining_nodes(pinned);
        if rem.is_empty() {
            return 0.0;
        }
        let mut total = 0.0;
        if let Some([px, py]) = player_pos {
            total += hypot2(px, py, rem[0].1.x, rem[0].1.y);
        }
        for pair in rem.windows(2) {
            total += hypot2(pair[0].1.x, pair[0].1.y, pair[1].1.x, pair[1].1.y);
        }
        total
    }

    pub fn distance_to_next(
        &self,
        player_pos: Option<[f64; 2]>,
        pinned: &HashSet<i64>,
    ) -> Option<f64> {
        let [px, py] = player_pos?;
        let (_, target) = self.next_target(pinned)?;
        Some(hypot2(px, py, target.x, target.y))
    }
}

#[inline]
fn dist_sq(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = ax - bx;
    let dy = ay - by;
    dx * dx + dy * dy
}

#[inline]
fn hypot2(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    dist_sq(ax, ay, bx, by).sqrt()
}

/// Collects markers currently visible on the map that belong to the selected navigation labels,
/// are unpinned, belong to an active region, and match the active surface/underground layer.
#[allow(clippy::too_many_arguments)]
pub fn collect_route_candidates(
    markers: &[Marker],
    show_markers: bool,
    route_label_ids: &HashSet<i64>,
    visible_label_ids: &HashSet<i64>,
    visible_area_ids: &HashSet<i64>,
    pinned_marker_ids: &HashSet<i64>,
    show_underground: bool,
    underground_depth: u8,
    floor_depth_by_id: &HashMap<i64, u8>,
) -> Vec<RouteNode> {
    if !show_markers || route_label_ids.is_empty() || visible_label_ids.is_empty() {
        return Vec::new();
    }
    markers
        .iter()
        .filter(|m| {
            route_label_ids.contains(&m.label_id)
                && visible_label_ids.contains(&m.label_id)
                && visible_area_ids.contains(&m.area_id)
                && !pinned_marker_ids.contains(&m.id)
                && marker_matches_underground_filter(
                    m,
                    show_underground,
                    underground_depth,
                    floor_depth_by_id,
                )
        })
        .map(|m| RouteNode {
            marker_id: m.id,
            label_id: m.label_id,
            x: m.x,
            y: m.y,
            underground: m.underground,
        })
        .collect()
}

/// Counts currently visible, unpinned markers per `label_id` (respecting regions and layer filter).
#[allow(clippy::too_many_arguments)]
pub fn count_visible_unpinned_by_label(
    markers: &[Marker],
    show_markers: bool,
    visible_label_ids: &HashSet<i64>,
    visible_area_ids: &HashSet<i64>,
    pinned_marker_ids: &HashSet<i64>,
    show_underground: bool,
    underground_depth: u8,
    floor_depth_by_id: &HashMap<i64, u8>,
) -> HashMap<i64, usize> {
    let mut counts: HashMap<i64, usize> = HashMap::new();
    if !show_markers || visible_label_ids.is_empty() {
        return counts;
    }
    for m in markers {
        if visible_label_ids.contains(&m.label_id)
            && visible_area_ids.contains(&m.area_id)
            && !pinned_marker_ids.contains(&m.id)
            && marker_matches_underground_filter(
                m,
                show_underground,
                underground_depth,
                floor_depth_by_id,
            )
        {
            *counts.entry(m.label_id).or_default() += 1;
        }
    }
    counts
}

struct DistLookup {
    xs: Vec<f64>,
    ys: Vec<f64>,
    matrix: Option<Vec<f64>>,
    n: usize,
}

impl DistLookup {
    fn new(nodes: &[RouteNode]) -> Self {
        let n = nodes.len();
        let xs: Vec<f64> = nodes.iter().map(|c| c.x).collect();
        let ys: Vec<f64> = nodes.iter().map(|c| c.y).collect();
        let matrix = if n <= 512 {
            let mut m = vec![0.0f64; n * n];
            for i in 0..n {
                for j in (i + 1)..n {
                    let d = hypot2(xs[i], ys[i], xs[j], ys[j]);
                    m[i * n + j] = d;
                    m[j * n + i] = d;
                }
            }
            Some(m)
        } else {
            None
        };
        Self { xs, ys, matrix, n }
    }

    #[inline]
    fn dist(&self, a: usize, b: usize) -> f64 {
        if let Some(m) = &self.matrix {
            m[a * self.n + b]
        } else {
            hypot2(self.xs[a], self.ys[a], self.xs[b], self.ys[b])
        }
    }

    fn path_len(&self, route: &[usize]) -> f64 {
        route.windows(2).map(|w| self.dist(w[0], w[1])).sum()
    }
}

fn build_nn_route(dist: &DistLookup, start: usize, k: usize, allowed: Option<&[bool]>) -> Vec<usize> {
    let mut visited = vec![false; dist.n];
    visited[start] = true;
    let mut route = Vec::with_capacity(k);
    route.push(start);
    let mut cur = start;
    while route.len() < k {
        let mut best_u = None;
        let mut best_d = f64::INFINITY;
        for u in 0..dist.n {
            if visited[u] {
                continue;
            }
            if let Some(mask) = allowed {
                if !mask[u] {
                    continue;
                }
            }
            let d = dist.dist(cur, u);
            if d < best_d {
                best_d = d;
                best_u = Some(u);
            }
        }
        match best_u {
            Some(u) => {
                visited[u] = true;
                route.push(u);
                cur = u;
            }
            None => break,
        }
    }
    route
}

fn build_cheapest_insertion_route(dist: &DistLookup, start: usize, k: usize) -> Vec<usize> {
    let mut visited = vec![false; dist.n];
    visited[start] = true;
    let mut route = Vec::with_capacity(k);
    route.push(start);

    while route.len() < k {
        let len = route.len();
        let mut best_u = None;
        let mut best_pos = len;
        let mut best_delta = f64::INFINITY;

        for u in 0..dist.n {
            if visited[u] {
                continue;
            }
            // Append at end
            let tail_delta = dist.dist(route[len - 1], u);
            if tail_delta < best_delta {
                best_delta = tail_delta;
                best_u = Some(u);
                best_pos = len;
            }
            // Insert between route[pos - 1] and route[pos] for pos in 1..len (index 0 stays locked)
            for pos in 1..len {
                let a = route[pos - 1];
                let b = route[pos];
                let delta = dist.dist(a, u) + dist.dist(u, b) - dist.dist(a, b);
                if delta < best_delta {
                    best_delta = delta;
                    best_u = Some(u);
                    best_pos = pos;
                }
            }
        }

        match best_u {
            Some(u) => {
                visited[u] = true;
                route.insert(best_pos, u);
            }
            None => break,
        }
    }
    route
}

/// Open-path 2-opt keeping `route[0]` strictly locked.
fn improve_2opt_locked_start(dist: &DistLookup, route: &mut [usize]) -> bool {
    let k = route.len();
    if k < 3 {
        return false;
    }
    let mut any_improved = false;
    let eps = 1e-9;

    for _ in 0..64 {
        let mut improved = false;
        for i in 1..(k - 1) {
            let a = route[i - 1];
            for j in (i + 1)..k {
                let b = route[i];
                let c = route[j];
                let old_cost = if j + 1 < k {
                    dist.dist(a, b) + dist.dist(c, route[j + 1])
                } else {
                    dist.dist(a, b)
                };
                let new_cost = if j + 1 < k {
                    dist.dist(a, c) + dist.dist(b, route[j + 1])
                } else {
                    dist.dist(a, c)
                };
                if new_cost + eps < old_cost {
                    route[i..=j].reverse();
                    improved = true;
                    any_improved = true;
                }
            }
        }
        if !improved {
            break;
        }
    }
    any_improved
}

/// Open-path Or-opt (relocate segments of length 1 or 2) keeping `route[0]` strictly locked.
fn improve_or_opt_locked_start(dist: &DistLookup, route: &mut Vec<usize>) -> bool {
    let k = route.len();
    if k < 4 {
        return false;
    }
    let mut any_improved = false;
    let eps = 1e-9;

    for _ in 0..24 {
        let mut improved = false;
        for seg_len in [1usize, 2usize] {
            if k <= seg_len + 1 {
                continue;
            }
            let mut i = 1;
            while i + seg_len <= k {
                let prev = route[i - 1];
                let first = route[i];
                let last = route[i + seg_len - 1];
                let next_opt = if i + seg_len < k {
                    Some(route[i + seg_len])
                } else {
                    None
                };

                let remove_delta = match next_opt {
                    Some(next) => {
                        dist.dist(prev, next) - dist.dist(prev, first) - dist.dist(last, next)
                    }
                    None => -dist.dist(prev, first),
                };

                // Try inserting the segment at every valid position in the remaining sequence
                let mut best_gain = 0.0f64;
                let mut best_insert: Option<(usize, bool)> = None;
                let rem_len = k - seg_len;

                for pos in 1..=rem_len {
                    if pos == i {
                        continue;
                    }
                    // Map pos in reduced sequence back to nodes in `route`
                    let map_idx = |r_idx: usize| -> usize {
                        if r_idx < i {
                            route[r_idx]
                        } else {
                            route[r_idx + seg_len]
                        }
                    };
                    let before = map_idx(pos - 1);
                    let after_opt = if pos < rem_len {
                        Some(map_idx(pos))
                    } else {
                        None
                    };

                    let orientations: [(usize, usize, bool); 2] = if seg_len == 1 {
                        [(first, last, false), (first, last, false)]
                    } else {
                        [(first, last, false), (last, first, true)]
                    };
                    let orient_count = if seg_len == 1 { 1 } else { 2 };

                    for &(s_first, s_last, reversed) in &orientations[..orient_count] {
                        let insert_delta = match after_opt {
                            Some(after) => {
                                dist.dist(before, s_first)
                                    + dist.dist(s_last, after)
                                    - dist.dist(before, after)
                            }
                            None => dist.dist(before, s_first),
                        };
                        let total_delta = remove_delta + insert_delta;
                        if total_delta + eps < best_gain {
                            best_gain = total_delta;
                            best_insert = Some((pos, reversed));
                        }
                    }
                }

                if let Some((insert_pos, reversed)) = best_insert {
                    let mut seg: Vec<usize> = route.drain(i..(i + seg_len)).collect();
                    if reversed {
                        seg.reverse();
                    }
                    for (offset, node) in seg.into_iter().enumerate() {
                        route.insert(insert_pos + offset, node);
                    }
                    improved = true;
                    any_improved = true;
                } else {
                    i += 1;
                }
            }
        }
        if !improved {
            break;
        }
    }
    any_improved
}

fn polish_intra_route(dist: &DistLookup, route: &mut Vec<usize>) {
    for _ in 0..8 {
        let a = improve_2opt_locked_start(dist, route);
        let b = improve_or_opt_locked_start(dist, route);
        if !a && !b {
            break;
        }
    }
}

/// Inter-route subset optimization: swaps a non-start node out of the route and inserts a better
/// outside candidate into the optimal position (still keeping `route[0]` locked).
fn improve_subset_swap_locked_start(dist: &DistLookup, route: &mut Vec<usize>) {
    let k = route.len();
    if k < 2 || k >= dist.n {
        return;
    }
    let eps = 1e-9;
    let mut in_route = vec![false; dist.n];
    for &idx in route.iter() {
        in_route[idx] = true;
    }

    for _ in 0..40 {
        // Rank outside nodes by cheapest insertion cost into current route
        let mut ranked_outside: Vec<(f64, usize)> = Vec::with_capacity(dist.n - k);
        for u in 0..dist.n {
            if in_route[u] {
                continue;
            }
            let mut min_ins = dist.dist(route[k - 1], u);
            for pos in 1..k {
                let a = route[pos - 1];
                let b = route[pos];
                let delta = dist.dist(a, u) + dist.dist(u, b) - dist.dist(a, b);
                if delta < min_ins {
                    min_ins = delta;
                }
            }
            ranked_outside.push((min_ins, u));
        }
        ranked_outside.sort_by(|a, b| a.0.total_cmp(&b.0));
        let top_m = ranked_outside.len().min(48);

        let mut best_delta = 0.0f64;
        let mut best_move: Option<(usize, usize, usize)> = None; // (out_idx, in_node, insert_pos_after_remove)

        // 1) Direct 1-for-1 in-place replacement against all outside nodes (O(k * |outside|))
        for out_idx in 1..k {
            let prev = route[out_idx - 1];
            let cur = route[out_idx];
            let next_opt = if out_idx + 1 < k {
                Some(route[out_idx + 1])
            } else {
                None
            };
            let cur_cost = match next_opt {
                Some(next) => dist.dist(prev, cur) + dist.dist(cur, next),
                None => dist.dist(prev, cur),
            };
            for &(_, u) in &ranked_outside {
                let new_cost = match next_opt {
                    Some(next) => dist.dist(prev, u) + dist.dist(u, next),
                    None => dist.dist(prev, u),
                };
                let delta = new_cost - cur_cost;
                if delta + eps < best_delta {
                    best_delta = delta;
                    best_move = Some((out_idx, u, out_idx));
                }
            }
        }

        // 2) Full remove-anywhere + insert-anywhere for top M promising outside nodes
        for out_idx in 1..k {
            let prev = route[out_idx - 1];
            let cur = route[out_idx];
            let next_opt = if out_idx + 1 < k {
                Some(route[out_idx + 1])
            } else {
                None
            };
            let remove_delta = match next_opt {
                Some(next) => {
                    dist.dist(prev, next) - dist.dist(prev, cur) - dist.dist(cur, next)
                }
                None => -dist.dist(prev, cur),
            };
            let rem_len = k - 1;
            let map_idx = |r_idx: usize| -> usize {
                if r_idx < out_idx {
                    route[r_idx]
                } else {
                    route[r_idx + 1]
                }
            };

            for &(_, u) in &ranked_outside[..top_m] {
                // Append at end of reduced path
                let tail_node = map_idx(rem_len - 1);
                let tail_delta = remove_delta + dist.dist(tail_node, u);
                if tail_delta + eps < best_delta {
                    best_delta = tail_delta;
                    best_move = Some((out_idx, u, rem_len));
                }
                // Insert between consecutive nodes in reduced path
                for pos in 1..rem_len {
                    let a = map_idx(pos - 1);
                    let b = map_idx(pos);
                    let total_delta =
                        remove_delta + dist.dist(a, u) + dist.dist(u, b) - dist.dist(a, b);
                    if total_delta + eps < best_delta {
                        best_delta = total_delta;
                        best_move = Some((out_idx, u, pos));
                    }
                }
            }
        }

        if let Some((out_idx, u, insert_pos)) = best_move {
            let removed = route.remove(out_idx);
            in_route[removed] = false;
            route.insert(insert_pos, u);
            in_route[u] = true;
            polish_intra_route(dist, route);
        } else {
            break;
        }
    }
}

/// Builds a fixed shortest bird-eye route of up to `target_count` nodes where the first node is
/// strictly locked to the candidate nearest to `player_pos`.
pub fn build_shortest_route(
    player_pos: [f64; 2],
    candidates: &[RouteNode],
    target_count: usize,
) -> Option<ActiveRoute> {
    if candidates.is_empty() || target_count == 0 {
        return None;
    }
    let k = target_count
        .clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT)
        .min(candidates.len());

    // 1. Strictly select Node 1 as the marker nearest to the player's current position.
    let (start_cand_idx, _) = candidates.iter().enumerate().min_by(|(_, a), (_, b)| {
        let da = dist_sq(player_pos[0], player_pos[1], a.x, a.y);
        let db = dist_sq(player_pos[0], player_pos[1], b.x, b.y);
        da.total_cmp(&db).then_with(|| a.marker_id.cmp(&b.marker_id))
    })?;

    if k == 1 {
        return Some(ActiveRoute {
            nodes: vec![candidates[start_cand_idx].clone()],
            total_initial_nodes: 1,
        });
    }

    // 2. Cap working pool for extreme candidate counts while keeping all nearby clusters intact.
    let pool_cap = (k * 8).clamp(400, 1200);
    let pool: Vec<RouteNode> = if candidates.len() <= pool_cap {
        let mut p = Vec::with_capacity(candidates.len());
        p.push(candidates[start_cand_idx].clone());
        for (idx, c) in candidates.iter().enumerate() {
            if idx != start_cand_idx {
                p.push(c.clone());
            }
        }
        p
    } else {
        let start_node = &candidates[start_cand_idx];
        let mut others: Vec<(f64, usize)> = candidates
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != start_cand_idx)
            .map(|(idx, c)| (dist_sq(start_node.x, start_node.y, c.x, c.y), idx))
            .collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut p = Vec::with_capacity(pool_cap);
        p.push(start_node.clone());
        for &(_, idx) in others.iter().take(pool_cap - 1) {
            p.push(candidates[idx].clone());
        }
        p
    };

    let dist = DistLookup::new(&pool);
    // Index 0 in `pool` is always the locked start node.

    // Phase 1 + Phase 2: Multi-start constructions polished with 2-opt & Or-opt
    let mut route_nn = build_nn_route(&dist, 0, k, None);
    polish_intra_route(&dist, &mut route_nn);

    let mut route_ci = build_cheapest_insertion_route(&dist, 0, k);
    polish_intra_route(&dist, &mut route_ci);

    let mut best_route = if dist.path_len(&route_ci) < dist.path_len(&route_nn) {
        route_ci
    } else {
        route_nn
    };

    // Third start: closest K nodes to start, ordered with NN + polish
    if k < pool.len() {
        let mut by_start_dist: Vec<(f64, usize)> = (1..pool.len())
            .map(|i| (dist.dist(0, i), i))
            .collect();
        by_start_dist.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut mask = vec![false; pool.len()];
        mask[0] = true;
        for &(_, idx) in by_start_dist.iter().take(k - 1) {
            mask[idx] = true;
        }
        let mut route_rad = build_nn_route(&dist, 0, k, Some(&mask));
        polish_intra_route(&dist, &mut route_rad);
        if dist.path_len(&route_rad) < dist.path_len(&best_route) {
            best_route = route_rad;
        }
    }

    // Phase 3: Subset optimization (swap-out / insert-in) with locked start node
    improve_subset_swap_locked_start(&dist, &mut best_route);

    debug_assert_eq!(best_route.first().copied(), Some(0));
    debug_assert_eq!(best_route.len(), k);

    let nodes: Vec<RouteNode> = best_route.into_iter().map(|i| pool[i].clone()).collect();
    let total_initial_nodes = nodes.len();
    Some(ActiveRoute {
        nodes,
        total_initial_nodes,
    })
}

// ---------------------------------------------------------------------------
// Shared Route Overlay Rendering (Main Map & Floating Bubble)
// ---------------------------------------------------------------------------

pub struct RoutePaintStyle {
    pub clip_circle: Option<(Pos2, f32)>,
    pub show_node_badges: bool,
    pub show_offscreen_rim_pointer: bool,
    pub line_width: f32,
    pub active_line_width: f32,
}

/// Clips segment `[a, b]` against a circle `(center, radius)`. Returns `None` if completely outside.
pub fn clip_segment_to_circle(a: Pos2, b: Pos2, center: Pos2, radius: f32) -> Option<(Pos2, Pos2)> {
    let r = radius.max(0.0);
    let d = b - a;
    let f = a - center;
    let aa = d.length_sq();
    if aa <= 1e-6 {
        return if f.length_sq() <= r * r {
            Some((a, b))
        } else {
            None
        };
    }
    let bb = 2.0 * f.dot(d);
    let cc = f.length_sq() - r * r;
    let disc = bb * bb - 4.0 * aa * cc;
    if disc < 0.0 {
        return None;
    }
    let sqrt_disc = disc.sqrt();
    let t0 = ((-bb - sqrt_disc) / (2.0 * aa)).clamp(0.0, 1.0);
    let t1 = ((-bb + sqrt_disc) / (2.0 * aa)).clamp(0.0, 1.0);
    if t1 <= t0 + 1e-5 {
        return None;
    }
    Some((a + d * t0, a + d * t1))
}

fn draw_dashed_segment(
    painter: &Painter,
    a: Pos2,
    b: Pos2,
    dash_len: f32,
    gap_len: f32,
    casing: Stroke,
    stroke: Stroke,
) {
    let diff = b - a;
    let total = diff.length();
    if total < 1.0 {
        return;
    }
    let dir = diff / total;
    let step = (dash_len + gap_len).max(2.0);
    let mut t = 0.0;
    while t < total {
        let end = (t + dash_len).min(total);
        let p0 = a + dir * t;
        let p1 = a + dir * end;
        painter.line_segment([p0, p1], casing);
        painter.line_segment([p0, p1], stroke);
        t += step;
    }
}

fn draw_midpoint_arrow(painter: &Painter, a: Pos2, b: Pos2, size: f32, fill: Color32) {
    let diff = b - a;
    let len = diff.length();
    if len < size * 4.0 {
        return;
    }
    let dir = diff / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let mid = a + diff * 0.5;
    let tip = mid + dir * (size * 0.65);
    let left = mid - dir * (size * 0.55) + perp * (size * 0.52);
    let right = mid - dir * (size * 0.55) - perp * (size * 0.52);
    painter.add(Shape::convex_polygon(
        vec![tip, left, right],
        fill,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(16, 18, 26, 220)),
    ));
}

fn draw_node_badge(
    painter: &Painter,
    pos: Pos2,
    order_num: usize,
    is_next: bool,
    compact: bool,
) {
    let radius = if compact {
        if is_next { 8.5 } else { 7.0 }
    } else if is_next {
        11.0
    } else {
        9.0
    };
    let badge_pos = pos + Vec2::new(0.0, if compact { 0.0 } else { 10.0 });
    let fill = if is_next { ANEMO_ACCENT } else { BG_VOID };
    let border = if is_next { GOLD_BRIGHT } else { GOLD_PRIMARY };
    let text_color = if is_next {
        Color32::from_rgb(14, 22, 28)
    } else {
        GOLD_BRIGHT
    };

    painter.circle_filled(
        badge_pos,
        radius + 1.4,
        Color32::from_rgba_unmultiplied(12, 15, 22, 210),
    );
    painter.circle(badge_pos, radius, fill, Stroke::new(1.4, border));

    let font_size = if compact { 9.0 } else { 10.5 };
    let galley = painter.layout_no_wrap(
        order_num.to_string(),
        FontId::proportional(font_size),
        text_color,
    );
    painter.galley(badge_pos - galley.size() * 0.5, galley, text_color);
}

/// Paints the active fixed route + live elastic line from `player_pos` to the next unpinned node.
pub fn paint_route_overlay<F>(
    painter: &Painter,
    route: &ActiveRoute,
    pinned: &HashSet<i64>,
    player_pos: Option<[f64; 2]>,
    world_to_screen: F,
    style: &RoutePaintStyle,
) where
    F: Fn(f64, f64) -> Pos2,
{
    let remaining = route.remaining_nodes(pinned);
    if remaining.is_empty() {
        return;
    }

    let casing_color = Color32::from_rgba_unmultiplied(14, 17, 26, 215);
    let fixed_casing = Stroke::new(style.line_width + 2.4, casing_color);
    let fixed_stroke = Stroke::new(
        style.line_width,
        Color32::from_rgba_unmultiplied(
            GOLD_BRIGHT.r(),
            GOLD_BRIGHT.g(),
            GOLD_BRIGHT.b(),
            235,
        ),
    );
    let active_casing = Stroke::new(style.active_line_width + 2.6, casing_color);
    let active_stroke = Stroke::new(style.active_line_width, ANEMO_ACCENT);

    let screen_pts: Vec<(usize, Pos2)> = remaining
        .iter()
        .map(|(order_num, node)| (*order_num, world_to_screen(node.x, node.y)))
        .collect();

    // 1. Fixed remaining segments: u_1 -> u_2 -> ... -> u_m
    for pair in screen_pts.windows(2) {
        let a = pair[0].1;
        let b = pair[1].1;
        let seg = match style.clip_circle {
            Some((center, r)) => clip_segment_to_circle(a, b, center, r),
            None => Some((a, b)),
        };
        if let Some((ca, cb)) = seg {
            painter.line_segment([ca, cb], fixed_casing);
            painter.line_segment([ca, cb], fixed_stroke);
            let arrow_sz = if style.clip_circle.is_some() { 5.2 } else { 6.5 };
            draw_midpoint_arrow(painter, ca, cb, arrow_sz, GOLD_BRIGHT);
        }
    }

    // 2. Live elastic segment: player_pos -> u_1
    let next_screen = screen_pts[0].1;
    if let Some([px, py]) = player_pos {
        let player_screen = world_to_screen(px, py);
        let seg = match style.clip_circle {
            Some((center, r)) => clip_segment_to_circle(player_screen, next_screen, center, r),
            None => Some((player_screen, next_screen)),
        };
        if let Some((ca, cb)) = seg {
            let (dash, gap) = if style.clip_circle.is_some() {
                (7.0, 5.0)
            } else {
                (10.0, 6.0)
            };
            draw_dashed_segment(painter, ca, cb, dash, gap, active_casing, active_stroke);
            let arrow_sz = if style.clip_circle.is_some() { 5.8 } else { 7.5 };
            draw_midpoint_arrow(painter, ca, cb, arrow_sz, ANEMO_ACCENT);
        }
    }

    // 3. Target highlight & numbered node badges
    let compact = style.clip_circle.is_some();
    for (idx, &(order_num, pos)) in screen_pts.iter().enumerate() {
        let is_next = idx == 0;
        let inside = match style.clip_circle {
            Some((center, r)) => (pos - center).length_sq() <= (r - 4.0).max(0.0).powi(2),
            None => true,
        };
        if !inside {
            continue;
        }
        if is_next {
            let halo_r = if compact { 12.0 } else { 17.0 };
            painter.circle_filled(
                pos,
                halo_r,
                Color32::from_rgba_unmultiplied(
                    ANEMO_ACCENT.r(),
                    ANEMO_ACCENT.g(),
                    ANEMO_ACCENT.b(),
                    52,
                ),
            );
            painter.circle_stroke(
                pos,
                halo_r,
                Stroke::new(2.0, ANEMO_ACCENT),
            );
        } else {
            painter.circle_filled(
                pos,
                if compact { 4.2 } else { 5.0 },
                Color32::from_rgba_unmultiplied(14, 17, 26, 220),
            );
            painter.circle_filled(
                pos,
                if compact { 2.8 } else { 3.4 },
                GOLD_BRIGHT,
            );
        }
        if style.show_node_badges {
            draw_node_badge(painter, pos, order_num, is_next, compact);
        }
    }

    // 4. Off-screen directional pointer on bubble inner rim when u_1 is outside the circle
    if style.show_offscreen_rim_pointer {
        if let Some((center, clip_r)) = style.clip_circle {
            let delta = next_screen - center;
            let dist = delta.length();
            if dist > (clip_r - 8.0).max(4.0) {
                let dir = delta / dist;
                let perp = Vec2::new(-dir.y, dir.x);
                let rim_r = (clip_r - 2.5).max(8.0);
                let tip = center + dir * rim_r;
                let base = center + dir * (rim_r - 10.0);
                let left = base + perp * 6.0;
                let right = base - perp * 6.0;
                painter.add(Shape::convex_polygon(
                    vec![tip, left, right],
                    ANEMO_ACCENT,
                    Stroke::new(1.5, theme::BG_VOID),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: i64, x: f64, y: f64) -> RouteNode {
        RouteNode {
            marker_id: id,
            label_id: 100,
            x,
            y,
            underground: false,
        }
    }

    #[test]
    fn first_node_is_always_nearest_to_player() {
        let candidates = vec![
            node(1, 100.0, 0.0),
            node(2, 12.0, 5.0), // nearest to (10, 0)
            node(3, 50.0, 0.0),
            node(4, 15.0, 0.0), // distance 5 vs node 2 distance sqrt(29) ~ 5.38
        ];
        // Distance to (10, 0): node 4 is 5.0, node 2 is sqrt(29) ~ 5.385
        let route = build_shortest_route([10.0, 0.0], &candidates, 3).expect("route");
        assert_eq!(route.nodes.len(), 3);
        assert_eq!(route.nodes[0].marker_id, 4);
    }

    #[test]
    fn subset_optimization_prefers_dense_cluster_over_radius_trap() {
        // Player at (0, 0), locked start node 1 at (1, 0).
        // West has 1 slightly closer decoy at (-18, 0).
        // East has a tight cluster of 4 nodes at (22, 0), (23, 0), (24, 0), (25, 0).
        // For k = 4, optimal is 1 -> 22 -> 23 -> 24 (length 23) rather than going West to -18!
        let candidates = vec![
            node(1, 1.0, 0.0),
            node(2, -18.0, 0.0),
            node(3, 22.0, 0.0),
            node(4, 23.0, 0.0),
            node(5, 24.0, 0.0),
            node(6, 25.0, 0.0),
        ];
        let route = build_shortest_route([0.0, 0.0], &candidates, 4).expect("route");
        assert_eq!(route.nodes[0].marker_id, 1);
        let ids: Vec<i64> = route.nodes.iter().map(|n| n.marker_id).collect();
        assert!(
            !ids.contains(&2),
            "should skip isolated west decoy and take dense east cluster, got {ids:?}"
        );
        let len = route.remaining_path_length(None, &HashSet::new());
        assert!((len - 23.0).abs() < 1e-6, "expected length 23.0, got {len}");
    }

    #[test]
    fn uncrosses_path_while_keeping_start_locked() {
        // Square with start at bottom-left (0, 0), optimal open path around perimeter = 30.0
        let candidates = vec![
            node(1, 0.0, 0.0),
            node(2, 10.0, 10.0),
            node(3, 10.0, 0.0),
            node(4, 0.0, 10.0),
        ];
        let route = build_shortest_route([0.0, 0.0], &candidates, 4).expect("route");
        assert_eq!(route.nodes[0].marker_id, 1);
        let len = route.remaining_path_length(None, &HashSet::new());
        assert!((len - 30.0).abs() < 1e-6, "expected perimeter 30.0, got {len}");
    }

    #[test]
    fn route_stays_fixed_when_pinning_and_completes_on_last_node() {
        let candidates = vec![node(10, 0.0, 0.0), node(20, 10.0, 0.0), node(30, 20.0, 0.0)];
        let route = build_shortest_route([0.0, 0.0], &candidates, 3).expect("route");
        let mut pinned = HashSet::new();

        assert_eq!(route.next_target(&pinned).map(|(i, n)| (i, n.marker_id)), Some((1, 10)));
        assert!(!route.is_completed(&pinned));

        // Pin node 20 out-of-order: node 10 stays target #1, order of remaining stays [10, 30]
        pinned.insert(20);
        let rem_ids: Vec<i64> = route
            .remaining_nodes(&pinned)
            .into_iter()
            .map(|(_, n)| n.marker_id)
            .collect();
        assert_eq!(rem_ids, vec![10, 30]);
        assert_eq!(route.next_target(&pinned).map(|(_, n)| n.marker_id), Some(10));

        // Pin node 10 -> advances directly to node 30
        pinned.insert(10);
        assert_eq!(route.next_target(&pinned).map(|(_, n)| n.marker_id), Some(30));
        assert!(!route.is_completed(&pinned));

        // Pin final node 30 -> route completed
        pinned.insert(30);
        assert!(route.is_completed(&pinned));
        assert!(route.next_target(&pinned).is_none());
    }

    #[test]
    fn handles_fewer_candidates_than_target_and_empty() {
        assert!(build_shortest_route([0.0, 0.0], &[], 10).is_none());
        let candidates = vec![node(1, 5.0, 0.0), node(2, 15.0, 0.0)];
        let route = build_shortest_route([0.0, 0.0], &candidates, 50).expect("route");
        assert_eq!(route.nodes.len(), 2);
        assert_eq!(route.total_initial_nodes, 2);
    }

    #[test]
    fn clip_segment_to_circle_trims_outside_ends() {
        let center = Pos2::new(100.0, 100.0);
        let (a, b) = clip_segment_to_circle(
            Pos2::new(100.0, 100.0),
            Pos2::new(200.0, 100.0),
            center,
            50.0,
        )
        .expect("clipped");
        assert!((a.x - 100.0).abs() < 1e-3);
        assert!((b.x - 150.0).abs() < 1e-3);
    }

    #[test]
    fn collect_candidates_filters_visibility_region_pins_and_underground() {
        let mk = |id: i64, label_id: i64, area_id: i64, underground: bool| Marker {
            id,
            label_id,
            x: id as f64 * 10.0,
            y: 0.0,
            area_id,
            underground,
            floor_id: None,
            floor_id_num: None,
            elevation: None,
        };
        let markers = vec![
            mk(1, 10, 1, false), // valid
            mk(2, 10, 1, false), // pinned -> excluded
            mk(3, 10, 2, false), // other region -> excluded
            mk(4, 20, 1, false), // hidden on map -> excluded
            mk(5, 10, 1, true),  // underground while surface mode -> excluded
            mk(6, 30, 1, false), // visible on map, but not selected for route -> excluded
        ];
        let route_labels = HashSet::from([10, 20]);
        let visible_labels = HashSet::from([10, 30]);
        let visible_areas = HashSet::from([1]);
        let pinned = HashSet::from([2]);
        let floor_depths = HashMap::new();

        let cands = collect_route_candidates(
            &markers,
            true,
            &route_labels,
            &visible_labels,
            &visible_areas,
            &pinned,
            false,
            1,
            &floor_depths,
        );
        let ids: Vec<i64> = cands.iter().map(|c| c.marker_id).collect();
        assert_eq!(ids, vec![1]);

        let hidden_cands = collect_route_candidates(
            &markers,
            false,
            &route_labels,
            &visible_labels,
            &visible_areas,
            &pinned,
            false,
            1,
            &floor_depths,
        );
        assert!(hidden_cands.is_empty());
    }

    #[test]
    fn solver_scales_cleanly_to_500_candidates() {
        let mut candidates = Vec::with_capacity(500);
        for i in 0..500 {
            let x = ((i * 73) % 500) as f64;
            let y = ((i * 137) % 500) as f64;
            candidates.push(node(i as i64 + 1, x, y));
        }
        let route = build_shortest_route([250.0, 250.0], &candidates, 40).expect("route");
        assert_eq!(route.nodes.len(), 40);
        let nearest = candidates
            .iter()
            .min_by(|a, b| {
                dist_sq(250.0, 250.0, a.x, a.y)
                    .total_cmp(&dist_sq(250.0, 250.0, b.x, b.y))
                    .then_with(|| a.marker_id.cmp(&b.marker_id))
            })
            .unwrap();
        assert_eq!(route.nodes[0].marker_id, nearest.marker_id);
    }
}
