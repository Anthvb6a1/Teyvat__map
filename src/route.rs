use crate::data::{marker_matches_underground_filter, Marker};
use crate::theme::{
    self, ANEMO_ACCENT, BG_VOID, GOLD_BRIGHT, GOLD_PRIMARY, TELEPORT_ACCENT, TELEPORT_BRIGHT,
};
use eframe::egui::{Color32, FontId, Painter, Pos2, Shape, Stroke, Vec2};
use std::collections::{HashMap, HashSet};

pub const DEFAULT_ROUTE_NODE_COUNT: usize = 15;
pub const MIN_ROUTE_NODE_COUNT: usize = 1;
pub const MAX_ROUTE_NODE_COUNT: usize = 200;

pub const TELEPORT_WAYPOINT_LABEL_ID: i64 = 3;
pub const STATUE_OF_SEVEN_LABEL_ID: i64 = 2;
pub const DEFAULT_TELEPORT_COST: f64 = 60.0;
pub const MAX_TELEPORT_COST: f64 = 500.0;
pub const TELEPORT_ARRIVAL_RADIUS: f64 = 30.0;

#[inline]
pub fn is_teleport_or_statue_label(label_id: i64) -> bool {
    label_id == TELEPORT_WAYPOINT_LABEL_ID || label_id == STATUE_OF_SEVEN_LABEL_ID
}

#[derive(Debug, Clone, PartialEq)]
pub struct RouteNode {
    pub marker_id: i64,
    pub label_id: i64,
    pub x: f64,
    pub y: f64,
    pub underground: bool,
    pub is_teleport: bool,
    pub completed: bool,
}

impl RouteNode {
    #[inline]
    pub fn is_done(&self, pinned: &HashSet<i64>) -> bool {
        if self.is_teleport {
            self.completed
        } else {
            self.completed || pinned.contains(&self.marker_id)
        }
    }

    #[inline]
    pub fn is_special_teleport_target(&self) -> bool {
        self.is_teleport || is_teleport_or_statue_label(self.label_id)
    }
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
            .filter(|(_, node)| !node.is_done(pinned))
            .map(|(idx, node)| (idx + 1, node))
            .collect()
    }

    pub fn next_target<'a>(&'a self, pinned: &HashSet<i64>) -> Option<(usize, &'a RouteNode)> {
        self.nodes
            .iter()
            .enumerate()
            .find(|(_, node)| !node.is_done(pinned))
            .map(|(idx, node)| (idx + 1, node))
    }

    pub fn completed_count(&self, pinned: &HashSet<i64>) -> usize {
        self.nodes
            .iter()
            .filter(|node| node.is_done(pinned))
            .count()
    }

    pub fn item_count(&self) -> usize {
        self.nodes.iter().filter(|node| !node.is_teleport).count()
    }

    pub fn completed_item_count(&self, pinned: &HashSet<i64>) -> usize {
        self.nodes
            .iter()
            .filter(|node| !node.is_teleport && node.is_done(pinned))
            .count()
    }

    pub fn teleport_count(&self) -> usize {
        self.nodes.iter().filter(|node| node.is_teleport).count()
    }

    pub fn is_completed(&self, pinned: &HashSet<i64>) -> bool {
        self.nodes.iter().all(|node| node.is_done(pinned))
    }

    pub fn complete_next_teleport(&mut self, pinned: &HashSet<i64>) -> bool {
        if let Some(node) = self.nodes.iter_mut().find(|node| !node.is_done(pinned)) {
            if node.is_teleport {
                node.completed = true;
                return true;
            }
        }
        false
    }

    pub fn auto_complete_teleport_at(
        &mut self,
        player_pos: [f64; 2],
        pinned: &HashSet<i64>,
        arrival_radius: f64,
    ) -> bool {
        let r_sq = arrival_radius.max(0.0).powi(2);
        if let Some(node) = self.nodes.iter_mut().find(|node| !node.is_done(pinned)) {
            if node.is_teleport
                && dist_sq(player_pos[0], player_pos[1], node.x, node.y) <= r_sq
            {
                node.completed = true;
                return true;
            }
        }
        false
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
            if !rem[0].1.is_teleport {
                total += hypot2(px, py, rem[0].1.x, rem[0].1.y);
            }
        }
        for pair in rem.windows(2) {
            if !pair[1].1.is_teleport {
                total += hypot2(pair[0].1.x, pair[0].1.y, pair[1].1.x, pair[1].1.y);
            }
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
            is_teleport: false,
            completed: false,
        })
        .collect()
}

/// Collects available Teleport Waypoints and/or Statues of the Seven in the active regions & layer.
pub fn collect_route_teleports(
    markers: &[Marker],
    use_teleports: bool,
    use_statues: bool,
    visible_area_ids: &HashSet<i64>,
    show_underground: bool,
    underground_depth: u8,
    floor_depth_by_id: &HashMap<i64, u8>,
) -> Vec<RouteNode> {
    if (!use_teleports && !use_statues) || visible_area_ids.is_empty() {
        return Vec::new();
    }
    markers
        .iter()
        .filter(|m| {
            let matches_kind = (use_teleports && m.label_id == TELEPORT_WAYPOINT_LABEL_ID)
                || (use_statues && m.label_id == STATUE_OF_SEVEN_LABEL_ID);
            matches_kind
                && visible_area_ids.contains(&m.area_id)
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
            is_teleport: true,
            completed: false,
        })
        .collect()
}

/// Counts available `(teleport_waypoints, statues_of_the_seven)` in the active regions & layer.
pub fn count_route_teleports(
    markers: &[Marker],
    visible_area_ids: &HashSet<i64>,
    show_underground: bool,
    underground_depth: u8,
    floor_depth_by_id: &HashMap<i64, u8>,
) -> (usize, usize) {
    if visible_area_ids.is_empty() {
        return (0, 0);
    }
    let mut teleports = 0usize;
    let mut statues = 0usize;
    for m in markers {
        if (m.label_id == TELEPORT_WAYPOINT_LABEL_ID || m.label_id == STATUE_OF_SEVEN_LABEL_ID)
            && visible_area_ids.contains(&m.area_id)
            && marker_matches_underground_filter(
                m,
                show_underground,
                underground_depth,
                floor_depth_by_id,
            )
        {
            if m.label_id == TELEPORT_WAYPOINT_LABEL_ID {
                teleports += 1;
            } else {
                statues += 1;
            }
        }
    }
    (teleports, statues)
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

fn nearest_teleport(x: f64, y: f64, teleports: &[RouteNode]) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (idx, tp) in teleports.iter().enumerate() {
        let d2 = dist_sq(x, y, tp.x, tp.y);
        let better = match best {
            None => true,
            Some((b_idx, b_d2)) => {
                d2 < b_d2
                    || ((d2 - b_d2).abs() <= 1e-12 && tp.marker_id < teleports[b_idx].marker_id)
            }
        };
        if better {
            best = Some((idx, d2));
        }
    }
    best.map(|(idx, d2)| (idx, d2.sqrt()))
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

/// Open-path 2-opt keeping `route[0]` strictly locked (exact for both symmetric and asymmetric costs).
fn improve_2opt_locked_start(dist: &DistLookup, route: &mut [usize]) -> bool {
    let k = route.len();
    if k < 3 {
        return false;
    }
    let mut any_improved = false;
    let eps = 1e-9;

    for _ in 0..64 {
        let mut fwd = vec![0.0f64; k];
        let mut bwd = vec![0.0f64; k];
        for t in 0..(k - 1) {
            fwd[t + 1] = fwd[t] + dist.dist(route[t], route[t + 1]);
            bwd[t + 1] = bwd[t] + dist.dist(route[t + 1], route[t]);
        }

        let mut best_delta = 0.0f64;
        let mut best_ij: Option<(usize, usize)> = None;
        for i in 1..(k - 1) {
            let a = route[i - 1];
            let b = route[i];
            for j in (i + 1)..k {
                let c = route[j];
                let old_boundary = dist.dist(a, b)
                    + if j + 1 < k {
                        dist.dist(c, route[j + 1])
                    } else {
                        0.0
                    };
                let new_boundary = dist.dist(a, c)
                    + if j + 1 < k {
                        dist.dist(b, route[j + 1])
                    } else {
                        0.0
                    };
                let old_internal = fwd[j] - fwd[i];
                let new_internal = bwd[j] - bwd[i];
                let delta = (new_boundary + new_internal) - (old_boundary + old_internal);
                if delta + eps < best_delta {
                    best_delta = delta;
                    best_ij = Some((i, j));
                }
            }
        }
        if let Some((i, j)) = best_ij {
            route[i..=j].reverse();
            any_improved = true;
        } else {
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
                        let internal_delta = if seg_len == 2 && reversed {
                            dist.dist(last, first) - dist.dist(first, last)
                        } else {
                            0.0
                        };
                        let total_delta = remove_delta + insert_delta + internal_delta;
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

/// Builds a fixed shortest bird-eye route of up to `target_count` item nodes, optionally inserting
/// Teleport Waypoints / Statues of the Seven wherever teleporting shortens effective travel cost.
#[cfg(test)]
pub fn build_shortest_route(
    player_pos: [f64; 2],
    candidates: &[RouteNode],
    target_count: usize,
) -> Option<ActiveRoute> {
    build_shortest_route_with_teleports(player_pos, candidates, &[], target_count, DEFAULT_TELEPORT_COST)
}

#[inline]
fn should_teleport_leg(
    from_x: f64,
    from_y: f64,
    to_x: f64,
    to_y: f64,
    tp: &RouteNode,
    tp_dist: f64,
    tp_cost: f64,
) -> bool {
    let direct = hypot2(from_x, from_y, to_x, to_y);
    tp_cost + tp_dist < direct
        && dist_sq(from_x, from_y, tp.x, tp.y) > TELEPORT_ARRIVAL_RADIUS * TELEPORT_ARRIVAL_RADIUS
}

/// Builds a fixed shortest bird-eye route of up to `target_count` item nodes starting from the item
/// nearest to `player_pos`, then inserts Teleport Waypoint / Statue of the Seven stops along any
/// leg `A -> B` where teleporting to `C` reaches `B` faster (`tp_cost + dist(C, B) < dist(A, B)`).
pub fn build_shortest_route_with_teleports(
    player_pos: [f64; 2],
    candidates: &[RouteNode],
    teleports: &[RouteNode],
    target_count: usize,
    teleport_cost: f64,
) -> Option<ActiveRoute> {
    if candidates.is_empty() || target_count == 0 {
        return None;
    }
    let k = target_count
        .clamp(MIN_ROUTE_NODE_COUNT, MAX_ROUTE_NODE_COUNT)
        .min(candidates.len());
    let tp_cost = if teleport_cost.is_finite() {
        teleport_cost.max(0.0)
    } else {
        DEFAULT_TELEPORT_COST
    };

    // 1. Strictly select Node 1 as the item marker nearest to the player's current position.
    let (start_cand_idx, _) = candidates.iter().enumerate().min_by(|(_, a), (_, b)| {
        let da = dist_sq(player_pos[0], player_pos[1], a.x, a.y);
        let db = dist_sq(player_pos[0], player_pos[1], b.x, b.y);
        da.total_cmp(&db).then_with(|| a.marker_id.cmp(&b.marker_id))
    })?;

    let item_route: Vec<RouteNode> = if k == 1 {
        vec![candidates[start_cand_idx].clone()]
    } else {
        // 2. Cap working pool while keeping all nearby clusters intact.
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
        // Index 0 in `pool` is always the locked start item node.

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

        best_route.into_iter().map(|i| pool[i].clone()).collect()
    };

    // 3. Post-process each leg A -> B: insert teleport C between A and B if teleporting to C
    //    reaches B faster than walking directly from A to B.
    let mut nodes: Vec<RouteNode> = Vec::with_capacity(item_route.len() + 8);
    let mut prev_x = player_pos[0];
    let mut prev_y = player_pos[1];
    for cur in item_route {
        if !teleports.is_empty() {
            if let Some((tp_idx, tp_dist)) = nearest_teleport(cur.x, cur.y, teleports) {
                let tp = &teleports[tp_idx];
                if should_teleport_leg(prev_x, prev_y, cur.x, cur.y, tp, tp_dist, tp_cost) {
                    let mut tp_node = tp.clone();
                    tp_node.is_teleport = true;
                    tp_node.completed = false;
                    nodes.push(tp_node);
                }
            }
        }
        let mut item = cur;
        item.is_teleport = false;
        item.completed = false;
        prev_x = item.x;
        prev_y = item.y;
        nodes.push(item);
    }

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

fn draw_double_chevron_arrow(
    painter: &Painter,
    a: Pos2,
    b: Pos2,
    size: f32,
    fill: Color32,
    inner_fill: Color32,
) {
    let diff = b - a;
    let len = diff.length();
    if len < size * 4.2 {
        return;
    }
    let dir = diff / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let mid = a + diff * 0.5;
    for offset in [-size * 0.55, size * 0.45] {
        let c = mid + dir * offset;
        let tip = c + dir * (size * 0.65);
        let left = c - dir * (size * 0.48) + perp * (size * 0.60);
        let right = c - dir * (size * 0.48) - perp * (size * 0.60);
        painter.add(Shape::convex_polygon(
            vec![tip, left, right],
            fill,
            Stroke::new(1.1, Color32::from_rgba_unmultiplied(16, 18, 26, 230)),
        ));
        let inner_tip = c + dir * (size * 0.42);
        let inner_l = c - dir * (size * 0.25) + perp * (size * 0.25);
        let inner_r = c - dir * (size * 0.25) - perp * (size * 0.25);
        painter.add(Shape::convex_polygon(
            vec![inner_tip, inner_l, inner_r],
            inner_fill,
            Stroke::NONE,
        ));
    }
}

fn draw_teleport_star(painter: &Painter, center: Pos2, r: f32, fill: Color32) {
    let w = r * 0.34;
    let v_pts = vec![
        center + Vec2::new(0.0, -r),
        center + Vec2::new(w, 0.0),
        center + Vec2::new(0.0, r),
        center + Vec2::new(-w, 0.0),
    ];
    let h_pts = vec![
        center + Vec2::new(-r, 0.0),
        center + Vec2::new(0.0, w),
        center + Vec2::new(r, 0.0),
        center + Vec2::new(0.0, -w),
    ];
    painter.add(Shape::convex_polygon(v_pts, fill, Stroke::NONE));
    painter.add(Shape::convex_polygon(h_pts, fill, Stroke::NONE));
}

fn draw_diamond_marker(painter: &Painter, center: Pos2, r: f32, fill: Color32, stroke: Stroke) {
    let pts = vec![
        center + Vec2::new(0.0, -r),
        center + Vec2::new(r, 0.0),
        center + Vec2::new(0.0, r),
        center + Vec2::new(-r, 0.0),
    ];
    painter.add(Shape::convex_polygon(pts, fill, stroke));
}

fn draw_node_badge(
    painter: &Painter,
    pos: Pos2,
    order_num: usize,
    is_next: bool,
    is_teleport: bool,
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
    let (fill, border, text_color) = if is_next && is_teleport {
        (TELEPORT_ACCENT, TELEPORT_BRIGHT, Color32::WHITE)
    } else if is_next {
        (ANEMO_ACCENT, GOLD_BRIGHT, Color32::from_rgb(14, 22, 28))
    } else if is_teleport {
        (Color32::from_rgb(56, 18, 24), TELEPORT_ACCENT, TELEPORT_BRIGHT)
    } else {
        (BG_VOID, GOLD_PRIMARY, GOLD_BRIGHT)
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

    let next_is_teleport = remaining[0].1.is_special_teleport_target();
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
    let tele_leg_stroke = Stroke::new(
        style.line_width,
        Color32::from_rgba_unmultiplied(
            TELEPORT_ACCENT.r(),
            TELEPORT_ACCENT.g(),
            TELEPORT_ACCENT.b(),
            235,
        ),
    );
    let active_color = if next_is_teleport {
        TELEPORT_ACCENT
    } else {
        ANEMO_ACCENT
    };
    let active_width = if next_is_teleport {
        style.active_line_width + 0.5
    } else {
        style.active_line_width
    };
    let active_casing = Stroke::new(active_width + 2.6, casing_color);
    let active_stroke = Stroke::new(active_width, active_color);

    let screen_pts: Vec<(usize, Pos2, bool)> = remaining
        .iter()
        .map(|(order_num, node)| {
            (
                *order_num,
                world_to_screen(node.x, node.y),
                node.is_special_teleport_target(),
            )
        })
        .collect();

    // 1. Fixed remaining segments: u_1 -> u_2 -> ... -> u_m
    for pair in screen_pts.windows(2) {
        let a = pair[0].1;
        let b = pair[1].1;
        let leg_is_teleport = pair[1].2;
        let seg = match style.clip_circle {
            Some((center, r)) => clip_segment_to_circle(a, b, center, r),
            None => Some((a, b)),
        };
        if let Some((ca, cb)) = seg {
            let arrow_sz = if style.clip_circle.is_some() { 5.2 } else { 6.5 };
            if leg_is_teleport {
                draw_dashed_segment(painter, ca, cb, 6.0, 5.0, fixed_casing, tele_leg_stroke);
                draw_midpoint_arrow(painter, ca, cb, arrow_sz, TELEPORT_ACCENT);
            } else {
                painter.line_segment([ca, cb], fixed_casing);
                painter.line_segment([ca, cb], fixed_stroke);
                draw_midpoint_arrow(painter, ca, cb, arrow_sz, GOLD_BRIGHT);
            }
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
                if next_is_teleport {
                    (8.5, 4.5)
                } else {
                    (7.0, 5.0)
                }
            } else if next_is_teleport {
                (11.0, 5.5)
            } else {
                (10.0, 6.0)
            };
            if next_is_teleport {
                painter.line_segment(
                    [ca, cb],
                    Stroke::new(
                        active_width + 5.5,
                        Color32::from_rgba_unmultiplied(
                            TELEPORT_ACCENT.r(),
                            TELEPORT_ACCENT.g(),
                            TELEPORT_ACCENT.b(),
                            58,
                        ),
                    ),
                );
            }
            draw_dashed_segment(painter, ca, cb, dash, gap, active_casing, active_stroke);
            let arrow_sz = if style.clip_circle.is_some() { 5.8 } else { 7.5 };
            if next_is_teleport {
                draw_double_chevron_arrow(
                    painter,
                    ca,
                    cb,
                    arrow_sz,
                    TELEPORT_ACCENT,
                    TELEPORT_BRIGHT,
                );
            } else {
                draw_midpoint_arrow(painter, ca, cb, arrow_sz, ANEMO_ACCENT);
            }
        }
    }

    // 3. Target highlight & numbered node badges
    let compact = style.clip_circle.is_some();
    for (idx, &(order_num, pos, node_is_tele)) in screen_pts.iter().enumerate() {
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
            if next_is_teleport {
                painter.circle_filled(
                    pos,
                    halo_r + 4.0,
                    Color32::from_rgba_unmultiplied(
                        TELEPORT_ACCENT.r(),
                        TELEPORT_ACCENT.g(),
                        TELEPORT_ACCENT.b(),
                        46,
                    ),
                );
                painter.circle_stroke(
                    pos,
                    halo_r + 3.0,
                    Stroke::new(
                        1.4,
                        Color32::from_rgba_unmultiplied(
                            TELEPORT_BRIGHT.r(),
                            TELEPORT_BRIGHT.g(),
                            TELEPORT_BRIGHT.b(),
                            185,
                        ),
                    ),
                );
                painter.circle_stroke(pos, halo_r, Stroke::new(2.2, TELEPORT_ACCENT));
                let tick_r = halo_r + 5.5;
                for d in [
                    Vec2::new(1.0, 0.0),
                    Vec2::new(-1.0, 0.0),
                    Vec2::new(0.0, 1.0),
                    Vec2::new(0.0, -1.0),
                ] {
                    draw_diamond_marker(
                        painter,
                        pos + d * tick_r,
                        2.3,
                        TELEPORT_BRIGHT,
                        Stroke::new(0.8, TELEPORT_ACCENT),
                    );
                }
            } else {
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
                painter.circle_stroke(pos, halo_r, Stroke::new(2.0, ANEMO_ACCENT));
            }
        } else if node_is_tele {
            draw_diamond_marker(
                painter,
                pos,
                if compact { 5.0 } else { 6.2 },
                TELEPORT_ACCENT,
                Stroke::new(1.2, Color32::from_rgba_unmultiplied(14, 17, 26, 230)),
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
            draw_node_badge(painter, pos, order_num, is_next, node_is_tele, compact);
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
                if next_is_teleport {
                    // Glowing crimson halo + winged chevron + 4-point Genshin waypoint star medallion
                    painter.circle_filled(
                        center + dir * (rim_r - 8.0),
                        13.5,
                        Color32::from_rgba_unmultiplied(
                            TELEPORT_ACCENT.r(),
                            TELEPORT_ACCENT.g(),
                            TELEPORT_ACCENT.b(),
                            60,
                        ),
                    );
                    let tip = center + dir * (rim_r - 0.5);
                    let left_wing = center + dir * (rim_r - 14.0) + perp * 8.2;
                    let right_wing = center + dir * (rim_r - 14.0) - perp * 8.2;
                    let inner_notch = center + dir * (rim_r - 10.2);

                    // Dark casing behind winged chevron
                    painter.add(Shape::convex_polygon(
                        vec![
                            tip + dir * 1.2,
                            left_wing + perp * 1.4 - dir * 1.0,
                            inner_notch - dir * 1.2,
                        ],
                        BG_VOID,
                        Stroke::NONE,
                    ));
                    painter.add(Shape::convex_polygon(
                        vec![
                            tip + dir * 1.2,
                            inner_notch - dir * 1.2,
                            right_wing - perp * 1.4 - dir * 1.0,
                        ],
                        BG_VOID,
                        Stroke::NONE,
                    ));
                    // Crimson chevron wings
                    painter.add(Shape::convex_polygon(
                        vec![tip, left_wing, inner_notch],
                        TELEPORT_ACCENT,
                        Stroke::new(0.8, TELEPORT_BRIGHT),
                    ));
                    painter.add(Shape::convex_polygon(
                        vec![tip, inner_notch, right_wing],
                        TELEPORT_ACCENT,
                        Stroke::new(0.8, TELEPORT_BRIGHT),
                    ));
                    // Inner bright core tip
                    painter.add(Shape::convex_polygon(
                        vec![
                            center + dir * (rim_r - 2.6),
                            center + dir * (rim_r - 9.0) + perp * 2.6,
                            center + dir * (rim_r - 9.0) - perp * 2.6,
                        ],
                        TELEPORT_BRIGHT,
                        Stroke::NONE,
                    ));

                    // Waypoint star medallion just inside the chevron
                    let badge_c = center + dir * (rim_r - 21.0);
                    painter.circle_filled(badge_c, 7.6, BG_VOID);
                    painter.circle_stroke(badge_c, 7.2, Stroke::new(1.5, TELEPORT_ACCENT));
                    draw_teleport_star(painter, badge_c, 4.8, TELEPORT_BRIGHT);
                } else {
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
            is_teleport: false,
            completed: false,
        }
    }

    fn tp_node(id: i64, label_id: i64, x: f64, y: f64) -> RouteNode {
        RouteNode {
            marker_id: id,
            label_id,
            x,
            y,
            underground: false,
            is_teleport: true,
            completed: false,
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

    #[test]
    fn teleport_inserts_into_existing_item_route_without_changing_item_order() {
        // Player at (0, 0), items form route 1(10,0) -> 2(300,0) -> 3(320,0).
        // Distant decoy 4(5000,10) is next to a teleporter, yet item selection stays local 1 -> 2 -> 3!
        // Teleport C(290,0) lies near B(300,0), so leg 1 -> 2 becomes 1 -> C -> 2, while 2 -> 3 walks directly (dist 20).
        let candidates = vec![
            node(1, 10.0, 0.0),
            node(2, 300.0, 0.0),
            node(3, 320.0, 0.0),
            node(4, 5000.0, 10.0),
        ];
        let teleports = vec![
            tp_node(9001, TELEPORT_WAYPOINT_LABEL_ID, 290.0, 0.0),
            tp_node(9002, TELEPORT_WAYPOINT_LABEL_ID, 5000.0, 0.0),
        ];

        let walk_only = build_shortest_route([0.0, 0.0], &candidates, 3).expect("walk route");
        let walk_ids: Vec<i64> = walk_only.nodes.iter().map(|n| n.marker_id).collect();
        assert_eq!(walk_ids, vec![1, 2, 3]);

        let with_tp = build_shortest_route_with_teleports(
            [0.0, 0.0],
            &candidates,
            &teleports,
            3,
            DEFAULT_TELEPORT_COST,
        )
        .expect("tp route");
        let ids: Vec<i64> = with_tp.nodes.iter().map(|n| n.marker_id).collect();
        assert_eq!(ids, vec![1, 9001, 2, 3]);
        assert!(!with_tp.nodes[0].is_teleport);
        assert!(with_tp.nodes[1].is_teleport);
        assert_eq!(with_tp.item_count(), 3);
        assert_eq!(with_tp.teleport_count(), 1);
        // Walking distance: 10 (player->1) + 0 (tele->9001) + 10 (9001->2) + 20 (2->3) = 40
        let walk_dist = with_tp.remaining_path_length(Some([0.0, 0.0]), &HashSet::new());
        assert!((walk_dist - 40.0).abs() < 1e-6, "got {walk_dist}");
    }

    #[test]
    fn route_still_starts_from_nearest_item_even_with_far_statue() {
        // Player at (0, 0), nearest item is 1(400, 0), item 2 is (4000, 15) next to Statue 888(4000, 0).
        // Route must still start from item 1 (nearest to player), then insert Statue 888 before item 2.
        let candidates = vec![node(1, 400.0, 0.0), node(2, 4000.0, 15.0)];
        let teleports = vec![tp_node(888, STATUE_OF_SEVEN_LABEL_ID, 4000.0, 0.0)];
        let route = build_shortest_route_with_teleports(
            [0.0, 0.0],
            &candidates,
            &teleports,
            2,
            DEFAULT_TELEPORT_COST,
        )
        .expect("route");
        let ids: Vec<i64> = route.nodes.iter().map(|n| n.marker_id).collect();
        assert_eq!(ids, vec![1, 888, 2]);
        assert!(!route.nodes[0].is_special_teleport_target());
        assert!(route.nodes[1].is_special_teleport_target());
    }

    #[test]
    fn teleport_can_assist_reaching_nearest_first_item_when_player_is_far() {
        // Player at (0, 0), nearest item is 1(400, 0), Statue 888 is at (390, 0) near item 1.
        let candidates = vec![node(1, 400.0, 0.0), node(2, 420.0, 0.0)];
        let teleports = vec![tp_node(888, STATUE_OF_SEVEN_LABEL_ID, 390.0, 0.0)];
        let route = build_shortest_route_with_teleports(
            [0.0, 0.0],
            &candidates,
            &teleports,
            2,
            DEFAULT_TELEPORT_COST,
        )
        .expect("route");
        let ids: Vec<i64> = route.nodes.iter().map(|n| n.marker_id).collect();
        assert_eq!(ids, vec![888, 1, 2]);
        assert!(route.nodes[0].is_special_teleport_target());
    }

    #[test]
    fn teleport_step_completes_without_pinning_waypoint() {
        let candidates = vec![node(1, 10.0, 0.0), node(2, 5000.0, 10.0)];
        let teleports = vec![tp_node(9001, TELEPORT_WAYPOINT_LABEL_ID, 5000.0, 0.0)];
        let mut route = build_shortest_route_with_teleports(
            [0.0, 0.0],
            &candidates,
            &teleports,
            2,
            DEFAULT_TELEPORT_COST,
        )
        .expect("route");
        let mut pinned = HashSet::new();
        pinned.insert(1);

        // Next target is teleport 9001
        assert_eq!(route.next_target(&pinned).map(|(_, n)| n.marker_id), Some(9001));
        assert!(!route.auto_complete_teleport_at([10.0, 0.0], &pinned, TELEPORT_ARRIVAL_RADIUS));

        // Arriving near 9001 auto-completes it without touching `pinned`
        assert!(route.auto_complete_teleport_at([5005.0, -5.0], &pinned, TELEPORT_ARRIVAL_RADIUS));
        assert!(!pinned.contains(&9001));
        assert_eq!(route.next_target(&pinned).map(|(_, n)| n.marker_id), Some(2));

        // Also manual complete_next_teleport works cleanly
        let mut route2 = build_shortest_route_with_teleports(
            [0.0, 0.0],
            &candidates,
            &teleports,
            2,
            DEFAULT_TELEPORT_COST,
        )
        .expect("route2");
        assert!(route2.complete_next_teleport(&pinned));
        assert_eq!(route2.next_target(&pinned).map(|(_, n)| n.marker_id), Some(2));
    }

    #[test]
    fn collect_route_teleports_filters_kind_region_and_layer() {
        let mk = |id: i64, label_id: i64, area_id: i64, underground: bool| Marker {
            id,
            label_id,
            x: id as f64 * 10.0,
            y: 0.0,
            area_id,
            underground,
            floor_id_num: None,
            elevation: None,
        };
        let markers = vec![
            mk(1, TELEPORT_WAYPOINT_LABEL_ID, 1, false),
            mk(2, STATUE_OF_SEVEN_LABEL_ID, 1, false),
            mk(3, TELEPORT_WAYPOINT_LABEL_ID, 2, false),
            mk(4, TELEPORT_WAYPOINT_LABEL_ID, 1, true),
            mk(5, 100, 1, false),
        ];
        let areas = HashSet::from([1]);
        let depths = HashMap::new();

        let (tp_cnt, st_cnt) = count_route_teleports(&markers, &areas, false, 1, &depths);
        assert_eq!((tp_cnt, st_cnt), (1, 1));

        let both = collect_route_teleports(&markers, true, true, &areas, false, 1, &depths);
        assert_eq!(both.iter().map(|n| n.marker_id).collect::<Vec<_>>(), vec![1, 2]);

        let only_statue = collect_route_teleports(&markers, false, true, &areas, false, 1, &depths);
        assert_eq!(
            only_statue.iter().map(|n| n.marker_id).collect::<Vec<_>>(),
            vec![2]
        );
    }

    #[test]
    fn symmetric_2opt_never_worsens_route() {
        let nodes = vec![
            node(0, 0.0, 0.0),
            node(1, 200.0, 0.0),
            node(2, 220.0, 10.0),
            node(3, 5000.0, 0.0),
            node(4, 5020.0, 0.0),
            node(5, 240.0, 0.0),
        ];
        let dist = DistLookup::new(&nodes);
        let mut route = vec![0, 1, 3, 2, 4, 5];
        let before = dist.path_len(&route);
        improve_2opt_locked_start(&dist, &mut route);
        let after = dist.path_len(&route);
        assert!(after <= before + 1e-9, "after {after} > before {before}");
    }

    #[test]
    fn paint_route_overlay_renders_special_red_teleport_indicator_headlessly() {
        let ctx = eframe::egui::Context::default();
        let route = ActiveRoute {
            nodes: vec![
                tp_node(9001, TELEPORT_WAYPOINT_LABEL_ID, 500.0, 100.0),
                node(1, 520.0, 110.0),
            ],
            total_initial_nodes: 2,
        };
        let pinned = HashSet::new();
        let mut output = ctx.run_ui(eframe::egui::RawInput::default(), |ctx| {
            eframe::egui::CentralPanel::default().show(ctx, |ui| {
                let style = RoutePaintStyle {
                    clip_circle: Some((Pos2::new(110.0, 110.0), 100.0)),
                    show_node_badges: true,
                    show_offscreen_rim_pointer: true,
                    line_width: 2.2,
                    active_line_width: 2.6,
                };
                paint_route_overlay(
                    ui.painter(),
                    &route,
                    &pinned,
                    Some([110.0, 110.0]),
                    |wx, wy| Pos2::new(wx as f32, wy as f32),
                    &style,
                );
            });
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn active_route_progress_teleport_completion_and_distances_work() {
        let mut route = ActiveRoute {
            nodes: vec![
                tp_node(9001, TELEPORT_WAYPOINT_LABEL_ID, 100.0, 0.0),
                node(1, 130.0, 0.0),
                node(2, 130.0, 40.0),
            ],
            total_initial_nodes: 3,
        };
        let mut pinned = HashSet::new();

        assert_eq!(route.item_count(), 2);
        assert_eq!(route.teleport_count(), 1);
        assert_eq!(route.completed_count(&pinned), 0);
        assert_eq!(route.completed_item_count(&pinned), 0);
        assert!(!route.is_completed(&pinned));
        assert_eq!(route.next_target(&pinned).unwrap().0, 1);

        // Teleport not completed when player is outside arrival radius
        assert!(!route.auto_complete_teleport_at([0.0, 0.0], &pinned, 30.0));
        // Inside exact boundary completes teleport
        assert!(route.auto_complete_teleport_at([70.0, 0.0], &pinned, 30.0));
        assert_eq!(route.completed_count(&pinned), 1);
        assert_eq!(route.completed_item_count(&pinned), 0);

        // Next target is now item node 1 (order 2)
        assert_eq!(route.next_target(&pinned).unwrap().0, 2);
        // Non-teleport cannot be completed via complete_next_teleport
        assert!(!route.complete_next_teleport(&pinned));

        let d_next = route.distance_to_next(Some([100.0, 0.0]), &pinned).unwrap();
        assert!((d_next - 30.0).abs() < 1e-6);
        let rem_len = route.remaining_path_length(Some([100.0, 0.0]), &pinned);
        assert!((rem_len - 70.0).abs() < 1e-6);
        let rem_no_player = route.remaining_path_length(None, &pinned);
        assert!((rem_no_player - 40.0).abs() < 1e-6);

        pinned.insert(1);
        pinned.insert(2);
        assert!(route.is_completed(&pinned));
        assert_eq!(route.remaining_path_length(Some([0.0, 0.0]), &pinned), 0.0);
        assert!(route.distance_to_next(Some([0.0, 0.0]), &pinned).is_none());
    }

    #[test]
    fn count_route_teleports_and_visible_unpinned_respect_filters() {
        let markers = vec![
            Marker {
                id: 1,
                label_id: TELEPORT_WAYPOINT_LABEL_ID,
                x: 0.0,
                y: 0.0,
                area_id: 1,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
            Marker {
                id: 2,
                label_id: STATUE_OF_SEVEN_LABEL_ID,
                x: 10.0,
                y: 10.0,
                area_id: 1,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
            Marker {
                id: 3,
                label_id: 29,
                x: 20.0,
                y: 20.0,
                area_id: 1,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
            Marker {
                id: 4,
                label_id: 29,
                x: 30.0,
                y: 30.0,
                area_id: 1,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
            Marker {
                id: 5,
                label_id: 29,
                x: 40.0,
                y: 40.0,
                area_id: 2,
                underground: false,
                floor_id_num: None,
                elevation: None,
            },
        ];
        let areas = HashSet::from([1]);
        let depths = HashMap::new();
        assert_eq!(
            count_route_teleports(&markers, &areas, false, 1, &depths),
            (1, 1)
        );
        assert_eq!(
            count_route_teleports(&markers, &HashSet::new(), false, 1, &depths),
            (0, 0)
        );

        let visible_labels = HashSet::from([29]);
        let pinned = HashSet::from([4]);
        let counts = count_visible_unpinned_by_label(
            &markers,
            true,
            &visible_labels,
            &areas,
            &pinned,
            false,
            1,
            &depths,
        );
        assert_eq!(counts.get(&29), Some(&1));

        let hidden = count_visible_unpinned_by_label(
            &markers,
            false,
            &visible_labels,
            &areas,
            &pinned,
            false,
            1,
            &depths,
        );
        assert!(hidden.is_empty());
    }

    #[test]
    fn high_teleport_cost_avoids_unnecessary_teleport_and_paint_handles_completed_nodes() {
        let items = vec![node(1, 0.0, 0.0), node(2, 500.0, 0.0)];
        let teleports = vec![tp_node(9001, TELEPORT_WAYPOINT_LABEL_ID, 490.0, 0.0)];

        // Direct walk from 0 -> 500 is 500 px; teleport cost 500 + 10 > 500 so no teleport inserted
        let no_tp =
            build_shortest_route_with_teleports([0.0, 0.0], &items, &teleports, 2, 500.0)
                .expect("route");
        assert_eq!(no_tp.teleport_count(), 0);

        // With low teleport cost 10, leg (0,0)->(500,0) inserts teleport at (490,0)
        let with_tp =
            build_shortest_route_with_teleports([0.0, 0.0], &items, &teleports, 2, 10.0)
                .expect("route");
        assert!(with_tp.teleport_count() >= 1);

        let ctx = eframe::egui::Context::default();
        let pinned = HashSet::from([1]);
        let mut output = ctx.run_ui(eframe::egui::RawInput::default(), |ctx| {
            eframe::egui::CentralPanel::default().show(ctx, |ui| {
                let style = RoutePaintStyle {
                    clip_circle: None,
                    show_node_badges: true,
                    show_offscreen_rim_pointer: false,
                    line_width: 2.0,
                    active_line_width: 3.0,
                };
                paint_route_overlay(
                    ui.painter(),
                    &with_tp,
                    &pinned,
                    Some([0.0, 0.0]),
                    |wx, wy| Pos2::new(wx as f32, wy as f32),
                    &style,
                );
            });
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
