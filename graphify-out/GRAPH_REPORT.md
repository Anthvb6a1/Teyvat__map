# Graph Report - Teyvat__map  (2026-12-07)

## Corpus Check
- 35 files · ~242,041 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 3 file(s) not represented in the graph (top: (none) 1, .rc 1, .ico 1)

## Summary
- 1461 nodes · 3333 edges · 59 communities (51 shown, 8 thin omitted)
- Extraction: 95% EXTRACTED · 5% INFERRED · 0% AMBIGUOUS · INFERRED: 161 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Community Hubs (Navigation)
- Main App & Image Helpers
- Bird-Flight Route Navigation
- Win32 Window & Menu API
- Python Qt Map Widget
- OpenCV & Mmap Core
- Window Focus & Map Fetch
- Serialization & Gzip Compression
- Floating Bubble Win32 Region
- Python Qt Main Window
- Python Stdlib & PySide6
- File I/O & System Utils
- Egui Core UI Primitives
- Genshin Theme & Fonts
- Tile Prefetch CLI Script
- OpenCV SIFT & FLANN
- App & Map Config Constants
- Teyvat Minimap Locator
- API Endpoints & Atomics
- Python Minimap Locator Logic
- Map Overlay & HUD State
- Sidebar Actions & Regions
- Python Minimap Capture Script
- Core Architecture Concepts
- Genshin Sidebar Panels
- Vector UI Icon Set
- Genshin Vector Ornate Styling
- DXGI Desktop Duplication
- Async App Command Bus
- Underground Floor Locator
- Live Minimap Tracking Thread
- Screen Capture Target & ROI
- Python Qt Bubble Widget
- Async Asset Job Queue
- Cache Paths & Self-Check
- HTTP Client & Image Fetch
- User Settings Persistence
- Map Meta & Anchor Fetch
- Route Tab & Category Grid
- System Tray Window Proc
- GDI BitBlt Screen Capture
- System Tray Icon & Notify
- Genshin Process Enumeration
- Spot Kinds JSON Schema
- Marker Popup Actions
- Sidebar Label Cards
- Locator Status Badge States
- Dev Team & Agent Docs
- Point Info Formatting
- Spot Kinds Marker Index
- System Tray Events
- Sidebar Tab Navigation
- Python Live Track Worker
- Map Marker Pin Asset
- App Icon Branding Asset
- Locator Coordinate System
- Teyvat Map Crate Root

## God Nodes (most connected - your core abstractions)
1. `TeyvatMapApp` - 81 edges
2. `MapWindow` - 53 edges
3. `SidebarAction` - 50 edges
4. `MapWidget` - 43 edges
5. `TeyvatMinimapLocator` - 41 edges
6. `VectorIcon` - 27 edges
7. `StartupEvent` - 24 edges
8. `SidebarState` - 23 edges
9. `LocateResult` - 21 edges
10. `UndergroundLocator` - 21 edges

## Surprising Connections (you probably didn't know these)
- `Genshin Double-Bezel Minimap Bubble` --implements--> `Floating Chat-Head Bubble Mode`  [INFERRED]
  .dev-team/tickets/T-005.md → .ai/MAP.md
- `Sprint Backlog (T-001 to T-006)` --shares_data_with--> `Dev Team Sprint Board`  [INFERRED]
  TASKS.md → .dev-team/BOARD.md
- `run_self_check()` --calls--> `fetch_anchors()`  [INFERRED]
  src/app.rs → src/data.rs
- `run_self_check()` --calls--> `load_spot_kinds()`  [INFERRED]
  src/app.rs → src/data.rs
- `run_self_check()` --calls--> `locator_z0_to_map_xy()`  [INFERRED]
  src/app.rs → src/locator.rs

## Import Cycles
- 2-file cycle: `src/locator.rs -> src/underground_locator.rs -> src/locator.rs`
- 3-file cycle: `src/config.rs -> src/route.rs -> src/data.rs -> src/config.rs`

## Hyperedges (group relationships)
- **Hybrid 3-Tier Minimap Localization Pipeline** — ai_modules_locator_stationary_diff, ai_modules_locator_visual_odometry, ai_modules_locator_local_template, ai_modules_locator_global_sift_flann [EXTRACTED 1.00]
- **Genshin Impact UI Redesign Tickets** — architecture_genshin_design_tokens, dev_team_tickets_t_003_genshin_sidebar, dev_team_tickets_t_004_map_overlays, dev_team_tickets_t_005_genshin_bubble_bezel [EXTRACTED 1.00]
- **Copilot Dev Team Coordination System** — github_copilot_instructions_workflow, agent_bus_protocol, tasks_sprint_backlog, dev_team_board_sprint_board [EXTRACTED 1.00]

## Communities (59 total, 8 thin omitted)

### Community 0 - "Main App & Image Helpers"
Cohesion: 0.05
Nodes (40): bring_main_window_to_front(), color_image_to_rgba(), compose_marker_rgba(), downscale_icon_ci(), GlobalHotkeyEvent, PinNextNode, ToggleMap, hsl_to_rgb() (+32 more)

### Community 1 - "Bird-Flight Route Navigation"
Cohesion: 0.08
Nodes (48): marker_matches_underground_filter(), ActiveRoute, build_cheapest_insertion_route(), build_nn_route(), build_shortest_route(), build_shortest_route_with_teleports(), clip_segment_to_circle(), clip_segment_to_circle_trims_outside_ends() (+40 more)

### Community 3 - "Win32 Window & Menu API"
Cohesion: 0.04
Nodes (5): CMD_HIDE_TO_BUBBLE, CMD_QUIT, CMD_SHOW_MAP, TRAY_ICON_ID, WM_TRAYICON

### Community 4 - "Python Qt Map Widget"
Cohesion: 0.06
Nodes (8): IconSignals, IconWorker, _label_color(), MapWidget, walk(), MarkerIndex, TileSignals, TileWorker

### Community 5 - "OpenCV & Mmap Core"
Cohesion: 0.05
Nodes (36): DEFAULT_MAP_ORIGIN, LOCATOR_Z0_TILE_OFFSET_PX, point_group_cache_path(), AnchorPatch2x, blur5x5_u8(), bucketed_sift_preserves_low_contrast_subcells(), build_index_from_tiles(), CANVAS_H (+28 more)

### Community 6 - "Window Focus & Map Fetch"
Cohesion: 0.04
Nodes (14): compute_wheel_zoom_step(), find_main_hwnd(), HOTKEY_PIN_NEXT_ID, HOTKEY_TOGGLE_MAP_ID, is_pointer_on_foreground(), MAIN_WINDOW_TITLE, marker_icon_center_and_radius(), marker_icon_geometry_uses_surface_icon_center_and_size() (+6 more)

### Community 7 - "Serialization & Gzip Compression"
Cohesion: 0.07
Nodes (40): hoyolab_auth_path(), hoyomap_marks_cache_path(), USER_AGENT, auth_and_marks_cache_roundtrip(), clear_hoyolab_auth(), clear_hoyolab_auth_at(), extract_cookie_from_input(), extract_cookie_header_from_curl() (+32 more)

### Community 8 - "Floating Bubble Win32 Region"
Cohesion: 0.05
Nodes (14): BUBBLE_UNDERGROUND_TEXTURE_CAP, BUBBLE_WINDOW_TITLE, BUBBLE_ZOOM_FACTOR_PER_NOTCH, bubble_zoom_factor_scales_across_smooth_frames(), compute_bubble_zoom_factor(), MAIN_UNDERGROUND_TEXTURE_CAP, paint_bubble_contents(), paint_bubble_contents_runs_headlessly_and_produces_shapes() (+6 more)

### Community 10 - "Python Stdlib & PySide6"
Cohesion: 0.06
Nodes (18): Anchor, AnchorWorker, build_label_icon_map(), _extract_labels_from_parsed(), fetch_anchors(), fetch_markers(), load_user_settings(), main() (+10 more)

### Community 11 - "File I/O & System Utils"
Cohesion: 0.08
Nodes (28): log_dir(), log_file_path(), backup_log_path(), global_logger(), init(), install_panic_hook(), local_timestamp(), log() (+20 more)

### Community 12 - "Egui Core UI Primitives"
Cohesion: 0.09
Nodes (26): PointInfo, BG_PANEL_HUD, BG_SURFACE, BG_SURFACE_HOVER, serif_font(), serif_font_uses_genshin_serif_family(), STATUS_LIVE_BG, TEXT_MUTED (+18 more)

### Community 13 - "Genshin Theme & Fonts"
Cohesion: 0.07
Nodes (34): ANEMO_ACCENT, BG_PANEL, BG_SURFACE_ACTIVE, BG_VOID, BORDER_SUBTLE, contrast_ratio(), GOLD_BRIGHT, GOLD_MUTED (+26 more)

### Community 14 - "Tile Prefetch CLI Script"
Cohesion: 0.09
Nodes (14): _expand_children(), fetch_map_meta(), _get_session(), grid_dimensions(), _is_cached_valid(), main(), parse_args(), _probe_ancestor_tile() (+6 more)

### Community 15 - "OpenCV SIFT & FLANN"
Cohesion: 0.08
Nodes (19): underground_overlays_cache_dir(), fnv1a_64(), underground_overlay_cache_path(), UndergroundData, UndergroundFloor, bucket_floor_keypoints(), bucket_floor_keypoints_preserves_sparse_regions_on_large_floor(), compute_underground_fingerprint() (+11 more)

### Community 16 - "App & Map Config Constants"
Cohesion: 0.06
Nodes (31): API_BASE, APPSAMPLE_EASYBREEZE_OFFSET_X, APPSAMPLE_EASYBREEZE_OFFSET_Y, APPSAMPLE_INAZUMA_OFFSET_X, APPSAMPLE_INAZUMA_OFFSET_Y, APPSAMPLE_MAX_Z, APPSAMPLE_MIN_Z, APPSAMPLE_ORIGIN_MX (+23 more)

### Community 17 - "Teyvat Minimap Locator"
Cohesion: 0.20
Nodes (6): ExtractedMinimap, find_cyan_arrow_centroid(), LocateResult, LocateTimings, mat_from_u8_slice(), TeyvatMinimapLocator

### Community 18 - "API Endpoints & Atomics"
Cohesion: 0.08
Nodes (27): API_ANCHORS, API_INFO, API_POINT_GROUP, API_POINT_INFO, APPSAMPLE_TILE_BASE, appsample_tile_cache_dir(), CACHE_TTL_SECS, FALLBACK_MAX_Z (+19 more)

### Community 19 - "Python Minimap Locator Logic"
Cohesion: 0.12
Nodes (6): has_valid_index(), read_image_unicode(), resolve_index_dir(), stitch_all_zooms_to_z1(), TeyvatMinimapLocator, LocatorInitWorker

### Community 20 - "Map Overlay & HUD State"
Cohesion: 0.09
Nodes (28): underground_depth_label(), button_and_slider_actions_are_emitted_on_activation(), draw_map_overlays(), MapOverlayState, overlay_hover_tracking_covers_dock_and_info_but_not_empty_canvas(), OverlayAction, EnterBubble, FitMap (+20 more)

### Community 21 - "Sidebar Actions & Regions"
Cohesion: 0.07
Nodes (29): draw_regions(), SidebarAction, BuildIndex, BuildRoute, ClearAreas, ClearHoyomapCookie, ClearRoute, ClearRouteLabels (+21 more)

### Community 22 - "Python Minimap Capture Script"
Cohesion: 0.09
Nodes (8): _BITMAPINFO, _BITMAPINFOHEADER, build_index(), capture_game_hud_roi(), extract_sift_grid(), _find_genshin_client_rect(), locator_z0_to_map_xy(), IndexBuildWorker

### Community 23 - "Core Architecture Concepts"
Cohesion: 0.09
Nodes (19): Bird-Flight Route Navigation, Floating Chat-Head Bubble Mode, Genshin Vector Theme System, One-Way HoYoMap Sync, Hybrid 3-Tier Minimap Locator, 3-Tier Screen Capture Pipeline, Teyvat Map Desktop Application, Automatic Underground Layer Switching (+11 more)

### Community 24 - "Genshin Sidebar Panels"
Cohesion: 0.25
Nodes (19): action_button(), draw_genshin_sidebar(), draw_header(), draw_hoyomap_sync_controls(), draw_live_strip(), draw_locator_tab(), draw_markers_tab(), draw_route_search_bar() (+11 more)

### Community 25 - "Vector UI Icon Set"
Cohesion: 0.10
Nodes (21): VectorIcon, Bubble, ChevronLeft, ChevronRight, Close, Compass, Crosshair, ExternalLink (+13 more)

### Community 26 - "Genshin Vector Ornate Styling"
Cohesion: 0.15
Nodes (12): apply_genshin_theme(), draw_corner_ornaments(), draw_diamond(), draw_four_point_star(), draw_ornate_divider(), draw_vector_icon(), genshin_card_frame(), genshin_hud_frame() (+4 more)

### Community 27 - "DXGI Desktop Duplication"
Cohesion: 0.13
Nodes (8): DxgiCaptureResult, Err, Frame, Timeout, DxgiDuplicator, f16_to_f32(), FrameReleaseGuard, linear_to_srgb_u8()

### Community 28 - "Async App Command Bus"
Cohesion: 0.12
Nodes (17): AppCommand, BubbleMoved, ClearRoute, DisableAutoBubble, PinNextRouteNode, QuitApp, RequestMarkerTexture, RequestTile (+9 more)

### Community 29 - "Underground Floor Locator"
Cohesion: 0.22
Nodes (4): TrackingSession, UndergroundFloorHit, synthetic_floor_local_template_matches_including_near_edge(), UndergroundLocator

### Community 30 - "Live Minimap Tracking Thread"
Cohesion: 0.15
Nodes (4): LiveTracker, TrackerEvent, Located, Status

### Community 31 - "Screen Capture Target & ROI"
Cohesion: 0.24
Nodes (11): CapturedHud, CaptureOutcome, Frame, Unchanged, CaptureTarget, compute_roi_size(), EnumState, find_genshin_target() (+3 more)

### Community 33 - "Async Asset Job Queue"
Cohesion: 0.14
Nodes (9): AssetJob, Icon, Tile, UndergroundOverlay, AssetResult, Icon, Tile, UndergroundOverlay (+1 more)

### Community 34 - "Cache Paths & Self-Check"
Cohesion: 0.29
Nodes (11): run_capture_test(), run_self_check(), base_dir(), cache_root(), default_cache_index_dir(), has_valid_index(), home_dir(), resolve_index_dir() (+3 more)

### Community 35 - "HTTP Client & Image Fetch"
Cohesion: 0.29
Nodes (8): underground_marker_path(), build_http_client(), decode_point_image_bytes(), decode_rgba_bytes(), fetch_or_load_point_image(), load_color_image_from_path(), load_or_fetch_underground_marker(), write_atomic()

### Community 36 - "User Settings Persistence"
Cohesion: 0.27
Nodes (8): load_user_settings(), load_user_settings_from(), old_json_defaults_sidebar_open_and_debug_hud(), save_user_settings_to(), settings_clamps_scan_hz(), settings_roundtrip_preserves_scan_hz_and_extra(), user_settings_path(), UserSettings

### Community 37 - "Map Meta & Anchor Fetch"
Cohesion: 0.18
Nodes (8): anchors_cache_path(), Anchor, fetch_anchors(), fetch_map_meta(), fetch_underground_data(), MapMeta, parse_underground_data(), underground_data_parses_depths_and_filters_markers()

### Community 38 - "Route Tab & Category Grid"
Cohesion: 0.23
Nodes (11): compact_link(), count_active_in_group(), counts_visible_labels_in_filtered_group(), disclosure_button(), draw_category_grid(), draw_route_category_grid(), draw_route_tab(), SetRouteNodeCount (+3 more)

### Community 39 - "System Tray Window Proc"
Cohesion: 0.24
Nodes (5): emit_event(), show_context_menu(), tray_wndproc(), TrayHandle, wide_null()

### Community 40 - "GDI BitBlt Screen Capture"
Cohesion: 0.33
Nodes (4): alloc_bgr_mat(), capture_gdi_bitblt_roi(), capture_print_window_roi(), GdiCaptureCache

### Community 41 - "System Tray Icon & Notify"
Cohesion: 0.29
Nodes (4): load_tray_icon(), make_nid(), spawn_tray_icon(), TrayThreadState

### Community 42 - "Genshin Process Enumeration"
Cohesion: 0.25
Nodes (3): enum_genshin_proc(), HandleGuard, query_process_exe_name()

### Community 43 - "Spot Kinds JSON Schema"
Cohesion: 0.25
Nodes (8): RawExtAttrsMap, RawLabel, RawPoint, RawPointGroup, SpotKindsData, SpotKindsRoot, Direct, Wrapped

### Community 44 - "Marker Popup Actions"
Cohesion: 0.25
Nodes (8): MarkerPopupAction, Close, OpenApiLink, OpenImageLightbox, RetryImage, RetryInfo, TogglePin, MarkerPopupOutput

### Community 45 - "Sidebar Label Cards"
Cohesion: 0.29
Nodes (8): draw_label_card(), draw_route_label_card(), ToggleLabel, ToggleRouteLabel, SidebarFilterGroup, SidebarFilterItem, truncate_chars(), truncation_preserves_multibyte_vietnamese()

### Community 46 - "Locator Status Badge States"
Cohesion: 0.29
Nodes (7): LocatorBadgeState, Building, Error, Live, Loading, Missing, Ready

### Community 47 - "Dev Team & Agent Docs"
Cohesion: 0.33
Nodes (4): AGENT_BUS Coordination Protocol, Teyvat Map Architecture, Dev Team Sprint Board, Sprint Backlog (T-001 to T-006)

### Community 49 - "Point Info Formatting"
Cohesion: 0.50
Nodes (5): elevation_label(), fetch_point_info(), point_info_helpers_format_url_elevation_and_content(), point_info_url(), sanitize_point_content()

### Community 50 - "Spot Kinds Marker Index"
Cohesion: 0.40
Nodes (4): LabelInfo, load_spot_kinds(), Marker, MarkerIndex

### Community 51 - "System Tray Events"
Cohesion: 0.40
Nodes (5): TrayEvent, HideToBubble, Quit, ShowMap, ToggleOrRestore

### Community 52 - "Sidebar Tab Navigation"
Cohesion: 0.40
Nodes (5): draw_tab_button(), SidebarTab, Locator, Markers, Route

### Community 54 - "Map Marker Pin Asset"
Cohesion: 0.67
Nodes (4): Dark Circular Pin Interior, Gold Border Ring and Pointer Tip, Map Marker Pin Frame, Interactive Map Marker Base Asset

### Community 55 - "App Icon Branding Asset"
Cohesion: 0.67
Nodes (4): App Icon (Paimon Profile), Minimalist Flat Vector Sticker Style, Paimon (Genshin Impact), Teyvat Map App Branding

## Knowledge Gaps
- **133 isolated node(s):** `teyvat_map`, `ToggleMap`, `PinNextNode`, `UndergroundData`, `LocatorReady` (+128 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 475 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **8 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `TeyvatMapApp` connect `Main App & Image Helpers` to `Async Asset Job Queue`, `Bird-Flight Route Navigation`, `Cache Paths & Self-Check`, `User Settings Persistence`, `Map Meta & Anchor Fetch`, `Window Focus & Map Fetch`, `Serialization & Gzip Compression`, `Floating Bubble Win32 Region`, `System Tray Window Proc`, `Egui Core UI Primitives`, `Sidebar Label Cards`, `OpenCV SIFT & FLANN`, `Spot Kinds Marker Index`, `System Tray Events`, `Sidebar Tab Navigation`, `Genshin Sidebar Panels`, `Live Minimap Tracking Thread`?**
  _High betweenness centrality (0.051) - this node is a cross-community bridge._
- **What connects `teyvat_map`, `ToggleMap`, `PinNextNode` to the rest of the system?**
  _133 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Main App & Image Helpers` be split into smaller, more focused modules?**
  _Cohesion score 0.05343993267410057 - nodes in this community are weakly interconnected._
- **Why does `SidebarAction` connect `Sidebar Actions & Regions` to `Genshin Sidebar Panels`, `Route Tab & Category Grid`, `Sidebar Label Cards`, `Window Focus & Map Fetch`?**
  _High betweenness centrality (0.036) - this node is a cross-community bridge._
- **Should `Bird-Flight Route Navigation` be split into smaller, more focused modules?**
  _Cohesion score 0.08450704225352113 - nodes in this community are weakly interconnected._
- **Why does `VectorIcon` connect `Vector UI Icon Set` to `Egui Core UI Primitives`, `Genshin Theme & Fonts`, `Sidebar Tab Navigation`, `Genshin Sidebar Panels`, `Genshin Vector Ornate Styling`?**
  _High betweenness centrality (0.035) - this node is a cross-community bridge._
- **Should `Win32 GDI Graphics Primitives` be split into smaller, more focused modules?**
  _Cohesion score 0.031746031746031744 - nodes in this community are weakly interconnected._