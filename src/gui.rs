use crate::analysis::{self, GraphAnalysis};
use crate::core::defs::GraphNode;
use crate::gui::camera::Camera;
use crate::layout::{self, LayoutType};
use eframe::egui;
use egui::{
    Align, Align2, Color32, FontId, Frame, Key, Layout, Margin, Modifiers, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, Theme, Ui, Vec2, collapsing_header::CollapsingState, pos2,
    vec2,
};
use egui_phosphor::regular as icons;
use petgraph::{Graph, graph::NodeIndex};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod camera;
mod culling;
mod explorer;
mod hit_test;
mod theme;
mod widgets;

use culling::segment_intersects_rect;
use explorer::{FileTree, TreeEntry};
use theme::Palette;
use widgets::RowIcon;

/// Computes the point where a directed edge from `from` to `to` should terminate so it
/// touches the boundary of the target node (a circle of `radius` centered at
/// `to`) instead of piercing through to its center.
fn edge_tip_at_node_boundary(from: Pos2, to: Pos2, radius: f32) -> Pos2 {
    let delta = to - from;
    if delta.length_sq() <= f32::EPSILON {
        return to;
    }
    to - delta.normalized() * radius
}

/// Documentation site opened from the activity bar.
pub const DOCS_URL: &str = "https://tarolling.github.io/seiri/";

/// World-space point layouts are centered on.
const WORLD_CENTER: f32 = 500.0;
/// Minimum world-space extent of a layout; smaller layouts are scaled up to it.
const TARGET_LAYOUT_SIZE: f32 = 800.0;
/// World-space distance between background grid dots.
const GRID_SPACING: f32 = 50.0;
/// Smallest on-screen distance between grid dots before the grid coarsens.
const MIN_GRID_SCREEN_SPACING: f32 = 18.0;

/// Maps raw layout positions into world space, centered on `WORLD_CENTER` and
/// scaled up (never down) so the layout spans at least `TARGET_LAYOUT_SIZE`.
/// Returns the world positions and their bounding box.
fn fit_layout_to_world(
    raw_positions: &HashMap<NodeIndex, (f32, f32)>,
) -> (HashMap<NodeIndex, Pos2>, Rect) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(x, y) in raw_positions.values() {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }

    let max_dim = (max_x - min_x).max(max_y - min_y);
    let scale = if max_dim > f32::EPSILON {
        (TARGET_LAYOUT_SIZE / max_dim).max(1.0)
    } else {
        // in case of insignificant bounds
        1.0
    };
    let center_x = (min_x + max_x) / 2.0;
    let center_y = (min_y + max_y) / 2.0;

    let positions: HashMap<NodeIndex, Pos2> = raw_positions
        .iter()
        .map(|(&node, &(x, y))| {
            let world = pos2(
                (x - center_x) * scale + WORLD_CENTER,
                (y - center_y) * scale + WORLD_CENTER,
            );
            (node, world)
        })
        .collect();

    let bounds = bounding_rect(positions.values().copied());

    (positions, bounds)
}

/// Bounding box of `points`, or a zero-size rect at `WORLD_CENTER` if there are none.
fn bounding_rect(points: impl Iterator<Item = Pos2>) -> Rect {
    let bounds = points.fold(Rect::NOTHING, |rect, p| {
        rect.union(Rect::from_min_max(p, p))
    });
    if bounds.is_finite() {
        bounds
    } else {
        Rect::from_min_max(
            pos2(WORLD_CENTER, WORLD_CENTER),
            pos2(WORLD_CENTER, WORLD_CENTER),
        )
    }
}

/// Build a petgraph mirroring the real dependency edges between `graph_nodes`,
/// resolving each edge's file path to its target's actual index rather than
/// assuming an edge's position within its source node's edge list matches the
/// target's index in `graph_nodes`.
fn build_dependency_graph(graph_nodes: &[GraphNode]) -> Graph<(), ()> {
    let mut graph = Graph::new();
    let node_indices: Vec<NodeIndex> = graph_nodes.iter().map(|_| graph.add_node(())).collect();

    let path_to_index: HashMap<&PathBuf, usize> = graph_nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.data().file(), i))
        .collect();

    for (from_idx, node) in graph_nodes.iter().enumerate() {
        for edge_file in node.edges() {
            if let Some(&to_idx) = path_to_index.get(edge_file) {
                graph.add_edge(node_indices[from_idx], node_indices[to_idx], ());
            }
        }
    }

    graph
}

/// Maps every node's file path to its index in `graph_nodes`.
fn index_nodes_by_file(graph_nodes: &[GraphNode]) -> HashMap<PathBuf, usize> {
    let mut index = HashMap::with_capacity(graph_nodes.len());
    for (i, node) in graph_nodes.iter().enumerate() {
        index.entry(node.data().file().clone()).or_insert(i);
    }
    index
}

/// View shown in the side bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SideView {
    Explorer,
    Analysis,
}

/// Workbench action bound to a keyboard shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shortcut {
    ToggleSidebar,
    ClearSelection,
    FitView,
}

/// Maps a key press to the shortcut it triggers, if any.
fn shortcut_for(key: Key, modifiers: Modifiers) -> Option<Shortcut> {
    match key {
        Key::B if modifiers.command && !modifiers.shift && !modifiers.alt => {
            Some(Shortcut::ToggleSidebar)
        }
        Key::Escape if modifiers.is_none() => Some(Shortcut::ClearSelection),
        Key::F if modifiers.is_none() => Some(Shortcut::FitView),
        _ => None,
    }
}

const LAYOUTS: [LayoutType; 3] = [
    LayoutType::ForceDirected,
    LayoutType::Circular,
    LayoutType::Sugiyama,
];

fn layout_name(layout: LayoutType) -> &'static str {
    match layout {
        LayoutType::ForceDirected => "Force-Directed",
        LayoutType::Circular => "Circular",
        LayoutType::Sugiyama => "Sugiyama",
    }
}

/// The layout after `layout` in [`LAYOUTS`], wrapping around.
fn next_layout(layout: LayoutType) -> LayoutType {
    let position = LAYOUTS.iter().position(|&l| l == layout).unwrap_or(0);
    LAYOUTS[(position + 1) % LAYOUTS.len()]
}

fn language_color(node: &GraphNode) -> Color32 {
    Color32::from_hex(node.data().language().color()).unwrap_or(Color32::GRAY)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub struct SeiriGraph {
    pub graph_nodes: Vec<GraphNode>,

    // File path -> index into `graph_nodes`, so edge targets resolve in O(1)
    // instead of scanning every node for each edge drawn.
    file_to_index: HashMap<PathBuf, usize>,
    /// Number of edges whose target is a node in the graph.
    edge_count: usize,

    // Workbench state
    project_root: Option<PathBuf>,
    file_tree: FileTree,
    explorer_filter: String,
    /// The last filter query and the tree it produced.
    filter_cache: Option<(String, FileTree)>,
    side_view: SideView,
    sidebar_visible: bool,

    // View state
    camera: Camera,

    // Node layout
    node_positions: Vec<Vec2>,
    layout_type: LayoutType,

    // Interaction state
    selected_node: Option<usize>,
    hovered_node: Option<usize>,

    // Visual settings
    min_node_radius: f32,
    max_node_radius: f32,
    show_labels: bool,
    show_dependencies: bool,

    // Node size calculation
    min_loc: u32,
    max_loc: u32,

    // Graph analysis
    graph_analysis: Option<GraphAnalysis>,
    /// Modularity of the partition that groups files by parent directory.
    directory_modularity: Option<f64>,
}

impl SeiriGraph {
    pub fn new(graph_nodes: Vec<GraphNode>) -> Self {
        let n = graph_nodes.len();

        // Calculate min/max LOC
        let min_loc = graph_nodes
            .iter()
            .map(|n| n.data().loc())
            .min()
            .unwrap_or(0);
        let max_loc = graph_nodes
            .iter()
            .map(|n| n.data().loc())
            .max()
            .unwrap_or(0);

        let file_to_index = index_nodes_by_file(&graph_nodes);
        let edge_count = graph_nodes
            .iter()
            .flat_map(|node| node.edges())
            .filter(|edge| file_to_index.contains_key(*edge))
            .count();
        let paths: Vec<PathBuf> = graph_nodes
            .iter()
            .map(|node| node.data().file().clone())
            .collect();
        let file_tree = FileTree::from_paths(&paths, None);

        let mut app = Self {
            graph_nodes,
            file_to_index,
            edge_count,
            project_root: None,
            file_tree,
            explorer_filter: String::new(),
            filter_cache: None,
            side_view: SideView::Explorer,
            sidebar_visible: true,
            camera: Camera::default(),
            node_positions: vec![Vec2::ZERO; n],
            layout_type: LayoutType::default(),
            selected_node: None,
            hovered_node: None,
            min_node_radius: 20.0,
            max_node_radius: 40.0,
            show_labels: true,
            show_dependencies: true,
            min_loc,
            max_loc,
            graph_analysis: None,
            directory_modularity: None,
        };
        app.initialize_positions();
        app
    }

    /// Roots the explorer tree and displayed paths at `root`.
    pub fn with_project_root(mut self, root: &Path) -> Self {
        let paths: Vec<PathBuf> = self
            .graph_nodes
            .iter()
            .map(|node| node.data().file().clone())
            .collect();
        self.file_tree = FileTree::from_paths(&paths, Some(root));
        self.filter_cache = None;
        self.project_root = Some(root.to_path_buf());
        self
    }

    fn initialize_positions(&mut self) {
        let n = self.graph_nodes.len();
        if n == 0 {
            return;
        }

        // Build a graph mirroring the real dependency edges for layout
        let graph = build_dependency_graph(&self.graph_nodes);
        let node_indices: Vec<NodeIndex> = graph.node_indices().collect();

        // Get layout positions
        let layout = layout::create_layout(self.layout_type);
        let raw_positions = layout.layout(&graph);
        let (world_positions, bounds) = fit_layout_to_world(&raw_positions);

        for (i, node_idx) in node_indices.iter().enumerate() {
            if let Some(&world) = world_positions.get(node_idx) {
                self.node_positions[i] = world.to_vec2();
            }
        }

        // Analyze graph structure
        self.graph_analysis = Some(GraphAnalysis::analyze_graph(&graph));
        let directories = analysis::partition_by_parent_dir(
            self.graph_nodes
                .iter()
                .map(|node| node.data().file().as_path()),
        );
        self.directory_modularity = Some(analysis::modularity(&graph, &directories));

        // Reset camera and zoom to frame the layout
        self.camera.frame(bounds);
    }

    fn set_layout(&mut self, layout: LayoutType) {
        if layout != self.layout_type {
            self.layout_type = layout;
            self.initialize_positions();
        }
    }

    /// Zooms and pans so every node is in view.
    fn fit_view(&mut self) {
        if self.node_positions.is_empty() {
            self.camera.reset();
            return;
        }
        let bounds = bounding_rect(self.node_positions.iter().map(|p| p.to_pos2()));
        self.camera.frame(bounds);
    }

    /// Selects node `index` and centers the camera on it.
    fn reveal_node(&mut self, index: usize) {
        self.selected_node = Some(index);
        self.camera.center_on(self.node_positions[index].to_pos2());
    }

    fn toggle_side_view(&mut self, view: SideView) {
        if self.sidebar_visible && self.side_view == view {
            self.sidebar_visible = false;
        } else {
            self.side_view = view;
            self.sidebar_visible = true;
        }
    }

    fn apply_shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::ToggleSidebar => self.sidebar_visible = !self.sidebar_visible,
            Shortcut::ClearSelection => self.selected_node = None,
            Shortcut::FitView => self.fit_view(),
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() {
            return;
        }
        let shortcuts: Vec<Shortcut> = ctx.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } => shortcut_for(*key, *modifiers),
                    _ => None,
                })
                .collect()
        });
        for shortcut in shortcuts {
            self.apply_shortcut(shortcut);
        }
    }

    /// Name shown for the project: its root directory, or "seiri" if unknown.
    fn project_name(&self) -> &str {
        if self.file_tree.root_name.is_empty() {
            "seiri"
        } else {
            &self.file_tree.root_name
        }
    }

    /// `path` relative to the project root when it lies under it.
    fn display_path(&self, path: &Path) -> String {
        self.project_root
            .as_deref()
            .and_then(|root| path.strip_prefix(root).ok())
            .unwrap_or(path)
            .display()
            .to_string()
    }

    /// True if node `index` belongs to the largest dependency cycle.
    fn in_largest_cycle(&self, index: usize) -> bool {
        self.graph_analysis.as_ref().is_some_and(|analysis| {
            analysis.largest_scc_size > 1 && analysis.is_in_largest_scc(NodeIndex::new(index))
        })
    }

    /// Indices of nodes that import `index` or are imported by it.
    fn neighbors(&self, index: usize) -> HashSet<usize> {
        let target = self.graph_nodes[index].data().file();
        let outgoing = self.graph_nodes[index]
            .edges()
            .iter()
            .filter_map(|edge| self.file_to_index.get(edge).copied());
        let incoming = self
            .graph_nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.edges().contains(target))
            .map(|(i, _)| i);
        outgoing.chain(incoming).collect()
    }

    /// Screen-space render radius of node `index`, accounting for LOC/betweenness sizing and
    /// the current camera zoom. Shared by edge anchoring and node drawing so both agree on
    /// where a node's boundary actually is.
    fn node_screen_radius(&self, index: usize) -> f32 {
        let betweenness_score = self
            .graph_analysis
            .as_ref()
            .and_then(|analysis| analysis.get_betweenness_centrality(NodeIndex::new(index)));
        let base_radius = self.graph_nodes[index].calculate_size(
            self.min_loc,
            self.max_loc,
            self.min_node_radius,
            self.max_node_radius,
            betweenness_score,
        );
        base_radius * self.camera.zoom_level()
    }

    /// Screen-space width of the node border stroke at the current zoom.
    fn node_border_width(&self) -> f32 {
        2.0 * self.camera.zoom_level().sqrt()
    }

    /// Index of the topmost node drawn under screen position `cursor`, including its border.
    fn node_at_screen_pos(&self, cursor: Pos2, canvas_rect: &Rect) -> Option<usize> {
        let border_half_width = self.node_border_width() / 2.0;
        let nodes = (0..self.graph_nodes.len()).map(|i| {
            let center = self
                .camera
                .world_to_screen(self.node_positions[i].to_pos2(), canvas_rect);
            (center, self.node_screen_radius(i) + border_half_width)
        });
        hit_test::topmost_node_at(cursor, nodes)
    }

    ////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////
    // Canvas
    ////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////

    /// Draws the dot grid that pans and zooms with the camera.
    fn draw_grid(&self, painter: &egui::Painter, canvas_rect: &Rect, p: &Palette) {
        let origin = self.camera.world_to_screen(Pos2::ZERO, canvas_rect);
        let unit = self
            .camera
            .world_to_screen(pos2(GRID_SPACING, 0.0), canvas_rect)
            .x
            - origin.x;
        if !unit.is_finite() || unit <= 0.0 {
            return;
        }
        let mut step = unit;
        while step < MIN_GRID_SCREEN_SPACING {
            step *= 2.0;
        }

        let first = |origin: f32, min: f32| origin + ((min - origin) / step).ceil() * step;
        let mut x = first(origin.x, canvas_rect.left());
        while x <= canvas_rect.right() {
            let mut y = first(origin.y, canvas_rect.top());
            while y <= canvas_rect.bottom() {
                painter.rect_filled(
                    Rect::from_center_size(pos2(x, y), vec2(1.5, 1.5)),
                    0.0,
                    p.canvas_grid,
                );
                y += step;
            }
            x += step;
        }
    }

    fn draw_graph(&self, ui: &Ui, canvas_rect: &Rect, p: &Palette) {
        let painter = ui.painter_at(*canvas_rect);
        self.draw_grid(&painter, canvas_rect, p);

        let zoom = self.camera.zoom_level();
        let zoom_scale = zoom.sqrt();
        // The selected node, or else the hovered one, highlights its neighborhood.
        let focus = self.selected_node.or(self.hovered_node);
        let neighbors = focus.map(|index| self.neighbors(index));
        let is_dimmed = |index: usize| {
            neighbors
                .as_ref()
                .is_some_and(|neighbors| Some(index) != focus && !neighbors.contains(&index))
        };

        // Edges first (behind nodes); edges touching the focus node go on top.
        if self.show_dependencies {
            let mut highlighted = Vec::new();
            for (i, node) in self.graph_nodes.iter().enumerate() {
                let from_pos = self
                    .camera
                    .world_to_screen(self.node_positions[i].to_pos2(), canvas_rect);

                for edge_file in node.edges() {
                    let Some(&j) = self.file_to_index.get(edge_file) else {
                        continue;
                    };
                    let to_pos = self
                        .camera
                        .world_to_screen(self.node_positions[j].to_pos2(), canvas_rect);

                    // Draw if any part of the edge passes through the canvas, not just
                    // when an endpoint happens to land inside it.
                    if !segment_intersects_rect(from_pos, to_pos, *canvas_rect) {
                        continue;
                    }

                    // Anchor the arrow tip to the target node's boundary rather than its center.
                    let tip =
                        edge_tip_at_node_boundary(from_pos, to_pos, self.node_screen_radius(j));
                    match focus {
                        Some(f) if f == i || f == j => highlighted.push((from_pos, tip)),
                        Some(_) => draw_edge(&painter, from_pos, tip, 1.0, p.edge_dim, zoom_scale),
                        None => draw_edge(&painter, from_pos, tip, 1.5, p.edge, zoom_scale),
                    }
                }
            }
            for (from_pos, tip) in highlighted {
                draw_edge(&painter, from_pos, tip, 2.0, p.edge_highlight, zoom_scale);
            }
        }

        // Nodes
        let mut labels = Vec::new();
        for (i, node) in self.graph_nodes.iter().enumerate() {
            let screen_pos = self
                .camera
                .world_to_screen(self.node_positions[i].to_pos2(), canvas_rect);

            // Only draw visible nodes
            let node_radius = self.node_screen_radius(i);
            if !canvas_rect.expand(node_radius).contains(screen_pos) {
                continue;
            }

            let dimmed = is_dimmed(i);
            let mut fill = language_color(node);
            if dimmed {
                fill = fill.gamma_multiply(0.3);
            }
            painter.circle_filled(screen_pos, node_radius, fill);

            let border = if self.in_largest_cycle(i) {
                Stroke::new(2.0 * zoom_scale, p.error)
            } else {
                Stroke::new(1.5 * zoom_scale, p.node_border)
            };
            painter.circle_stroke(screen_pos, node_radius, border);

            if Some(i) == self.selected_node {
                painter.circle_stroke(
                    screen_pos,
                    node_radius + 4.0 * zoom_scale,
                    Stroke::new(2.0, p.accent),
                );
            } else if Some(i) == self.hovered_node {
                painter.circle_stroke(
                    screen_pos,
                    node_radius + 3.0 * zoom_scale,
                    Stroke::new(1.5, p.fg_muted),
                );
            }

            if self.show_labels && zoom > 0.3 {
                labels.push((i, screen_pos, node_radius, dimmed));
            }
        }

        // Labels last, so they sit above neighboring nodes.
        let font = FontId::proportional((12.0 * zoom).clamp(10.0, 14.0));
        for (i, screen_pos, node_radius, dimmed) in labels {
            let Some(name) = self.graph_nodes[i]
                .data()
                .file()
                .file_stem()
                .and_then(|s| s.to_str())
            else {
                continue;
            };
            let text_color = if dimmed { p.fg_muted } else { p.fg };
            let galley = painter.layout_no_wrap(name.to_owned(), font.clone(), text_color);
            let size = galley.size() + vec2(10.0, 4.0);
            let rect = Rect::from_min_size(
                pos2(
                    screen_pos.x - size.x / 2.0,
                    screen_pos.y + node_radius + 4.0,
                ),
                size,
            );
            let (fill, stroke) = if dimmed {
                (
                    p.label_bg.gamma_multiply(0.6),
                    p.panel_border.gamma_multiply(0.6),
                )
            } else {
                (p.label_bg, p.panel_border)
            };
            painter.rect_filled(rect, 4.0, fill);
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, stroke),
                egui::StrokeKind::Inside,
            );
            painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
        }
    }

    ////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////
    // Interaction Handling
    ////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////

    fn handle_interaction(&mut self, ui: &mut Ui, response: &mut Response, canvas_rect: &Rect) {
        self.handle_hover(response, canvas_rect);
        self.handle_zoom(ui, response, canvas_rect);
        self.handle_pan(response, canvas_rect);
        self.handle_click(response, canvas_rect);
    }

    /// Handle highlighting of nodes hovered over.
    fn handle_hover(&mut self, response: &mut Response, canvas_rect: &Rect) {
        let hovered = response
            .hover_pos()
            .filter(|_| response.hovered())
            .and_then(|cursor_pos| self.node_at_screen_pos(cursor_pos, canvas_rect));

        if hovered != self.hovered_node {
            self.hovered_node = hovered;
            response.mark_changed();
        }
    }

    /// Handle zoom via mouse scroll.
    fn handle_zoom(&mut self, ui: &mut Ui, response: &mut Response, canvas_rect: &Rect) {
        if !response.hovered() {
            return;
        }

        let scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_delta == 0.0 {
            return;
        }

        if let Some(cursor_pos) = response.hover_pos() {
            let zoom_factor = 1.0 + scroll_delta * 0.001;
            self.camera.zoom_at(zoom_factor, cursor_pos, canvas_rect);
            response.mark_changed();
        }
    }

    /// Handle pan interaction for viewport panning and node movement.
    fn handle_pan(&mut self, response: &mut Response, canvas_rect: &Rect) {
        if !response.dragged() {
            return;
        }

        let drag_delta = response.drag_delta();

        // Pick the dragged node once, from where the press began, so the drag doesn't jump to
        // other nodes the cursor passes over.
        if response.drag_started()
            && let Some(press_pos) = response.ctx.input(|i| i.pointer.press_origin())
            && let Some(node) = self.node_at_screen_pos(press_pos, canvas_rect)
        {
            response.dnd_set_drag_payload(node);
        }

        if let Some(cursor_pos) = response.hover_pos() {
            let world_mouse = self.camera.screen_to_world(cursor_pos, canvas_rect);

            if let Some(node) = response.dnd_hover_payload::<usize>() {
                self.node_positions[*node] = world_mouse.to_vec2();
            } else {
                response.dnd_release_payload::<usize>();
                self.camera.pan(drag_delta, canvas_rect);
            }
        } else {
            response.dnd_release_payload::<usize>();
            self.camera.pan(drag_delta, canvas_rect);
        }

        response.mark_changed();
    }

    /// Handle click interaction for node selection/deselection.
    fn handle_click(&mut self, response: &mut Response, canvas_rect: &Rect) {
        if !(response.clicked() || response.double_clicked()) {
            return;
        }

        if let Some(click_pos) = response.interact_pointer_pos() {
            self.selected_node = self.node_at_screen_pos(click_pos, canvas_rect);
        }

        response.mark_changed();
    }

    ////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////
    // Workbench
    ////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////

    /// Lays out the whole workbench inside `ui`.
    pub fn show(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui.ctx());
        self.handle_shortcuts(&ui.ctx().clone());

        egui::Panel::bottom("statusbar")
            .exact_size(widgets::STATUS_BAR_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(p.statusbar_bg))
            .show(ui, |ui| self.render_status_bar(ui));

        egui::Panel::left("activitybar")
            .exact_size(widgets::ACTIVITY_BAR_WIDTH)
            .resizable(false)
            .frame(Frame::NONE.fill(p.activity_bg))
            .show(ui, |ui| self.render_activity_bar(ui));

        if self.sidebar_visible {
            egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(260.0)
                .size_range(180.0..=600.0)
                .frame(Frame::NONE.fill(p.sidebar_bg))
                .show(ui, |ui| match self.side_view {
                    SideView::Explorer => self.render_explorer(ui),
                    SideView::Analysis => self.render_analysis_panel(ui),
                });
        }

        if let Some(selected_idx) = self.selected_node {
            egui::Panel::right("details")
                .resizable(true)
                .default_size(320.0)
                .size_range(220.0..=640.0)
                .frame(Frame::NONE.fill(p.sidebar_bg))
                .show(ui, |ui| self.render_details_panel(ui, selected_idx));
        }

        egui::Panel::top("editor_tabs")
            .exact_size(widgets::TAB_BAR_HEIGHT)
            .resizable(false)
            .frame(Frame::NONE.fill(p.sidebar_bg))
            .show(ui, |ui| self.render_tab_bar(ui));

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.editor_bg))
            .show(ui, |ui| self.render_viewport(ui));
    }

    fn render_activity_bar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for (view, glyph, label) in [
            (SideView::Explorer, icons::FILES, "Explorer"),
            (SideView::Analysis, icons::CHART_BAR, "Analysis"),
        ] {
            let active = self.sidebar_visible && self.side_view == view;
            if widgets::activity_button(ui, glyph, active, label).clicked() {
                self.toggle_side_view(view);
            }
        }

        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            if widgets::activity_button(ui, icons::BOOK_OPEN, false, "Documentation").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(DOCS_URL));
            }
        });
    }

    fn render_status_bar(&mut self, ui: &mut Ui) {
        let dark = ui.visuals().dark_mode;
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        let mut show_view = None;
        let mut fit = false;
        let mut cycle_layout = false;
        let mut toggle_theme = false;

        ui.allocate_ui_with_layout(
            ui.available_size(),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add_space(4.0);
                if widgets::status_item(ui, Some(icons::GRAPH), self.project_name(), "Project")
                    .clicked()
                {
                    show_view = Some(SideView::Explorer);
                }
                widgets::status_item(
                    ui,
                    Some(icons::FILES),
                    &self.graph_nodes.len().to_string(),
                    "Files in the graph",
                );
                widgets::status_item(
                    ui,
                    Some(icons::FLOW_ARROW),
                    &self.edge_count.to_string(),
                    "Resolved local imports",
                );
                if let Some(analysis) = &self.graph_analysis {
                    if analysis.largest_scc_size > 1
                        && widgets::status_item(
                            ui,
                            Some(icons::WARNING),
                            &analysis.largest_scc_size.to_string(),
                            "Files in the largest dependency cycle",
                        )
                        .clicked()
                    {
                        show_view = Some(SideView::Analysis);
                    }
                    if widgets::status_item(
                        ui,
                        None,
                        &format!("Q {:.2}", analysis.modularity),
                        "Louvain modularity",
                    )
                    .clicked()
                    {
                        show_view = Some(SideView::Analysis);
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(4.0);
                    let theme_glyph = if dark { icons::SUN } else { icons::MOON };
                    toggle_theme =
                        widgets::status_item(ui, Some(theme_glyph), "", "Toggle theme").clicked();
                    fit = widgets::status_item(
                        ui,
                        None,
                        &format!("{:.0}%", self.camera.zoom_level() * 100.0),
                        "Zoom level (click to fit)",
                    )
                    .clicked();
                    cycle_layout = widgets::status_item(
                        ui,
                        Some(icons::TREE_STRUCTURE),
                        layout_name(self.layout_type),
                        "Layout (click to switch)",
                    )
                    .clicked();
                });
            },
        );

        if let Some(view) = show_view {
            self.side_view = view;
            self.sidebar_visible = true;
        }
        if fit {
            self.fit_view();
        }
        if cycle_layout {
            self.set_layout(next_layout(self.layout_type));
        }
        if toggle_theme {
            ui.ctx()
                .set_theme(if dark { Theme::Light } else { Theme::Dark });
        }
    }

    fn render_tab_bar(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui.ctx());
        let full = ui.max_rect();

        // The single editor tab, styled as VS Code's active tab.
        let icon =
            ui.painter()
                .layout_no_wrap(icons::GRAPH.to_owned(), theme::icon_font(14.0), p.accent);
        let galley = ui.painter().layout_no_wrap(
            self.project_name().to_owned(),
            FontId::proportional(13.0),
            p.fg_strong,
        );
        let tab_rect = Rect::from_min_size(
            full.min,
            vec2(
                icon.size().x + 6.0 + galley.size().x + 32.0,
                widgets::TAB_BAR_HEIGHT,
            ),
        );
        let painter = ui.painter();
        painter.rect_filled(tab_rect, 0.0, p.editor_bg);
        painter.line_segment(
            [tab_rect.left_top(), tab_rect.right_top()],
            Stroke::new(1.0, p.accent),
        );
        painter.line_segment(
            [tab_rect.right_top(), tab_rect.right_bottom()],
            Stroke::new(1.0, p.panel_border),
        );
        let icon_width = icon.size().x;
        painter.galley(
            pos2(
                tab_rect.left() + 16.0,
                tab_rect.center().y - icon.size().y / 2.0,
            ),
            icon,
            p.accent,
        );
        painter.galley(
            pos2(
                tab_rect.left() + 16.0 + icon_width + 6.0,
                tab_rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            p.fg_strong,
        );

        let mut layout_choice = self.layout_type;
        let mut fit = false;
        ui.allocate_ui_with_layout(full.size(), Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            egui::ComboBox::from_id_salt("layout_picker")
                .selected_text(layout_name(self.layout_type))
                .width(130.0)
                .show_ui(ui, |ui| {
                    for layout in LAYOUTS {
                        ui.selectable_value(&mut layout_choice, layout, layout_name(layout));
                    }
                })
                .response
                .widget_info(|| {
                    let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Layout");
                    info.current_text_value = Some(layout_name(self.layout_type).to_owned());
                    info
                });
            ui.add_space(6.0);
            fit = widgets::icon_button(ui, icons::CORNERS_OUT, false, "Fit to view (F)").clicked();
            if widgets::icon_button(
                ui,
                icons::FLOW_ARROW,
                self.show_dependencies,
                "Show dependencies",
            )
            .clicked()
            {
                self.show_dependencies = !self.show_dependencies;
            }
            if widgets::icon_button(ui, icons::TEXT_T, self.show_labels, "Show labels").clicked() {
                self.show_labels = !self.show_labels;
            }
        });

        self.set_layout(layout_choice);
        if fit {
            self.fit_view();
        }
    }

    fn render_explorer(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui.ctx());
        widgets::pane_title(ui, "Explorer", |_| {});

        Frame::NONE
            .inner_margin(Margin {
                left: 10,
                right: 10,
                top: 0,
                bottom: 6,
            })
            .show(ui, |ui| {
                widgets::search_field(
                    ui,
                    "explorer_filter",
                    &mut self.explorer_filter,
                    "Filter files",
                );
            });

        let query = self.explorer_filter.trim();
        if query.is_empty() {
            self.filter_cache = None;
        } else if self
            .filter_cache
            .as_ref()
            .is_none_or(|(cached, _)| cached != query)
        {
            self.filter_cache = Some((query.to_owned(), self.file_tree.filter(query)));
        }
        let filtering = self.filter_cache.is_some();
        let tree = match &self.filter_cache {
            Some((_, filtered)) => filtered,
            None => &self.file_tree,
        };

        let mut clicked = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let root_name = if tree.root_name.is_empty() {
                "Files"
            } else {
                &tree.root_name
            };
            widgets::section(
                ui,
                "explorer_root",
                root_name,
                Some(tree.file_count()),
                true,
                |ui| {
                    if tree.entries.is_empty() {
                        widgets::hint(ui, "No files match the filter.");
                    }
                    let view = TreeView {
                        nodes: &self.graph_nodes,
                        selected: self.selected_node,
                        force_open: filtering,
                        palette: p,
                    };
                    render_tree(ui, &tree.entries, 0, &view, &mut clicked);
                },
            );
        });

        if let Some(index) = clicked {
            self.reveal_node(index);
        }
    }

    fn render_analysis_panel(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui.ctx());
        widgets::pane_title(ui, "Analysis", |_| {});

        let Some(analysis) = &self.graph_analysis else {
            widgets::hint(ui, "No files to analyze.");
            return;
        };

        let mut clicked = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            widgets::section(ui, "overview", "Overview", None, true, |ui| {
                widgets::property_row(ui, "Files", self.graph_nodes.len().to_string());
                widgets::property_row(ui, "Dependencies", self.edge_count.to_string());
                widgets::property_row(
                    ui,
                    "Strongly connected components",
                    analysis.scc_sizes.len().to_string(),
                );
            });

            let cycle_files = if analysis.largest_scc_size > 1 {
                analysis.largest_scc_size
            } else {
                0
            };
            widgets::section(
                ui,
                "cycles",
                "Dependency Cycles",
                Some(cycle_files),
                true,
                |ui| {
                    if cycle_files == 0 {
                        widgets::hint(ui, "No import cycles. The graph is acyclic.");
                        return;
                    }
                    widgets::hint(ui, "Files in the largest strongly connected component:");
                    let mut members: Vec<usize> = analysis
                        .largest_scc_nodes
                        .iter()
                        .map(|node| node.index())
                        .collect();
                    members.sort_by_key(|&i| file_name(self.graph_nodes[i].data().file()));
                    for index in members {
                        let name = file_name(self.graph_nodes[index].data().file());
                        let icon = RowIcon {
                            glyph: icons::WARNING,
                            color: p.error,
                        };
                        if widgets::list_row(
                            ui,
                            0,
                            None,
                            Some(icon),
                            &name,
                            None,
                            Some(index) == self.selected_node,
                        )
                        .clicked()
                        {
                            clicked = Some(index);
                        }
                    }

                    let mut size_dist: HashMap<usize, usize> = HashMap::new();
                    for &size in analysis.scc_sizes.iter().filter(|&&size| size > 1) {
                        *size_dist.entry(size).or_insert(0) += 1;
                    }
                    let mut sizes: Vec<_> = size_dist.into_iter().collect();
                    sizes.sort_by_key(|&(size, _)| std::cmp::Reverse(size));
                    ui.add_space(4.0);
                    for (size, count) in sizes {
                        widgets::property_row(
                            ui,
                            &format!("Cycles of {size} files"),
                            count.to_string(),
                        );
                    }
                },
            );

            widgets::section(ui, "chokepoints", "Chokepoints", None, true, |ui| {
                widgets::hint(ui, "Highest betweenness centrality.");
                let mut nodes: Vec<_> = (0..self.graph_nodes.len())
                    .filter_map(|idx| {
                        analysis
                            .get_betweenness_centrality(NodeIndex::new(idx))
                            .map(|score| (idx, score))
                    })
                    .collect();
                nodes.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

                for (index, score) in nodes.into_iter().take(5) {
                    let node = &self.graph_nodes[index];
                    let icon = RowIcon {
                        glyph: icons::FILE_CODE,
                        color: language_color(node),
                    };
                    if widgets::list_row(
                        ui,
                        0,
                        None,
                        Some(icon),
                        &file_name(node.data().file()),
                        Some(&format!("{score:.3}")),
                        Some(index) == self.selected_node,
                    )
                    .clicked()
                    {
                        clicked = Some(index);
                    }
                }
            });

            widgets::section(ui, "modularity", "Modularity", None, true, |ui| {
                widgets::property_row(ui, "Louvain Q", format!("{:.3}", analysis.modularity));
                if let Some(directory_q) = self.directory_modularity {
                    widgets::property_row(ui, "Directory Q", format!("{directory_q:.3}"));
                }
                widgets::property_row(ui, "Communities", analysis.community_count.to_string());
                widgets::hint(ui, "Q above ~0.3 usually indicates clear module structure.");
            });

            widgets::section(
                ui,
                "communities",
                "Communities",
                Some(analysis.community_count),
                false,
                |ui| {
                    let mut sizes = vec![0usize; analysis.community_count];
                    for &community in &analysis.communities {
                        sizes[community] += 1;
                    }
                    let mut sizes: Vec<_> = sizes.into_iter().enumerate().collect();
                    sizes.sort_by_key(|&(community, size)| (std::cmp::Reverse(size), community));
                    for (community, size) in sizes {
                        widgets::property_row(
                            ui,
                            &format!("#{community}"),
                            format!("{size} files"),
                        );
                    }
                },
            );
        });

        if let Some(index) = clicked {
            self.reveal_node(index);
        }
    }

    fn render_details_panel(&mut self, ui: &mut Ui, selected_idx: usize) {
        let p = Palette::of(ui.ctx());
        let node = &self.graph_nodes[selected_idx];
        let data = node.data();
        let lang_color = language_color(node);

        let mut close = false;
        let mut clicked = None;

        widgets::pane_title(ui, "Details", |ui| {
            close = widgets::icon_button(ui, icons::X, false, "Close details").clicked();
        });

        Frame::NONE
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 0,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(icons::FILE_CODE)
                            .font(theme::icon_font(18.0))
                            .color(lang_color),
                    );
                    ui.label(
                        RichText::new(file_name(data.file()))
                            .font(theme::semibold(15.0))
                            .color(p.fg_strong),
                    );
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(self.display_path(data.file()))
                        .font(FontId::monospace(11.5))
                        .color(p.fg_muted),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    widgets::chip(ui, data.language().to_string(), lang_color);
                    if self.in_largest_cycle(selected_idx) {
                        widgets::chip(ui, "in cycle", p.error);
                    }
                });
            });

        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            widgets::section(ui, "details_properties", "Properties", None, true, |ui| {
                widgets::property_row(ui, "Lines", data.loc().to_string());
                if let Some(analysis) = &self.graph_analysis {
                    let index = NodeIndex::new(selected_idx);
                    if let Some(score) = analysis.get_betweenness_centrality(index) {
                        widgets::property_row(ui, "Betweenness", format!("{score:.3}"));
                    }
                    if let Some(community) = analysis.get_community(index) {
                        widgets::property_row(ui, "Community", format!("#{community}"));
                    }
                    if let Some(size) = analysis.get_scc_size(index).filter(|&s| s > 1) {
                        widgets::property_row(ui, "Cycle size", size.to_string());
                    }
                }
            });

            let incoming: Vec<usize> = self
                .graph_nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.edges().contains(data.file()))
                .map(|(i, _)| i)
                .collect();
            let outgoing: Vec<usize> = node
                .edges()
                .iter()
                .filter_map(|edge| self.file_to_index.get(edge).copied())
                .collect();

            for (id, title, indices) in [
                ("details_incoming", "Imported By", &incoming),
                ("details_outgoing", "Imports", &outgoing),
            ] {
                widgets::section(ui, id, title, Some(indices.len()), true, |ui| {
                    if indices.is_empty() {
                        widgets::hint(ui, "None.");
                    }
                    for &index in indices {
                        let dep = &self.graph_nodes[index];
                        let icon = RowIcon {
                            glyph: icons::FILE_CODE,
                            color: language_color(dep),
                        };
                        if widgets::list_row(
                            ui,
                            0,
                            None,
                            Some(icon),
                            &file_name(dep.data().file()),
                            None,
                            false,
                        )
                        .on_hover_text(self.display_path(dep.data().file()))
                        .clicked()
                        {
                            clicked = Some(index);
                        }
                    }
                });
            }

            let symbol_rows =
                |ui: &mut Ui, names: &HashSet<String>, glyph: &str, color: Color32| {
                    let mut names: Vec<&String> = names.iter().collect();
                    names.sort_unstable();
                    for name in names {
                        widgets::list_row(
                            ui,
                            0,
                            None,
                            Some(RowIcon { glyph, color }),
                            name,
                            None,
                            false,
                        );
                    }
                };
            if !data.functions().is_empty() {
                widgets::section(
                    ui,
                    "details_functions",
                    "Functions",
                    Some(data.functions().len()),
                    false,
                    |ui| symbol_rows(ui, data.functions(), icons::CUBE, p.symbol_function),
                );
            }
            if !data.containers().is_empty() {
                widgets::section(
                    ui,
                    "details_containers",
                    "Containers",
                    Some(data.containers().len()),
                    false,
                    |ui| symbol_rows(ui, data.containers(), icons::BRACKETS_CURLY, p.symbol_class),
                );
            }

            if !data.imports().is_empty() {
                let (mut local, mut external): (Vec<_>, Vec<_>) =
                    data.imports().iter().partition(|imp| imp.is_local());
                local.sort_unstable_by_key(|imp| imp.path());
                external.sort_unstable_by_key(|imp| imp.path());
                widgets::section(
                    ui,
                    "details_import_paths",
                    "Import Statements",
                    Some(data.imports().len()),
                    false,
                    |ui| {
                        for (imports, glyph, label) in [
                            (&local, icons::ARROW_SQUARE_IN, "local"),
                            (&external, icons::PACKAGE, "external"),
                        ] {
                            for import in imports {
                                widgets::list_row(
                                    ui,
                                    0,
                                    None,
                                    Some(RowIcon {
                                        glyph,
                                        color: p.fg_muted,
                                    }),
                                    import.path(),
                                    Some(label),
                                    false,
                                );
                            }
                        }
                    },
                );
            }
        });

        if close {
            self.selected_node = None;
        } else if let Some(index) = clicked {
            self.reveal_node(index);
        }
    }

    /// Render the main graph view
    fn render_viewport(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui.ctx());
        let (canvas_rect, mut response) =
            ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());

        if self.graph_nodes.is_empty() {
            let painter = ui.painter_at(canvas_rect);
            let center = canvas_rect.center();
            painter.text(
                center - vec2(0.0, 28.0),
                Align2::CENTER_CENTER,
                icons::GRAPH,
                theme::icon_font(56.0),
                p.fg_muted.gamma_multiply(0.6),
            );
            painter.text(
                center + vec2(0.0, 20.0),
                Align2::CENTER_CENTER,
                "No files found to display",
                theme::semibold(15.0),
                p.fg,
            );
            painter.text(
                center + vec2(0.0, 42.0),
                Align2::CENTER_CENTER,
                "Run seiri on a directory with Rust, Python, TypeScript or C++ files.",
                FontId::proportional(12.0),
                p.fg_muted,
            );
            return;
        }

        self.handle_interaction(ui, &mut response, &canvas_rect);
        self.draw_graph(ui, &canvas_rect, p);
    }
}

/// Draws an edge from `from` ending in an arrowhead at `tip`.
fn draw_edge(
    painter: &egui::Painter,
    from: Pos2,
    tip: Pos2,
    width: f32,
    color: Color32,
    scale: f32,
) {
    let delta = tip - from;
    if delta.length_sq() <= f32::EPSILON {
        return;
    }
    let dir = delta.normalized();
    let head_length = (9.0 * scale).min(delta.length());
    let head_half_width = 4.5 * scale;
    let base = tip - dir * head_length;
    let normal = vec2(-dir.y, dir.x);

    painter.line_segment([from, base], Stroke::new(width * scale, color));
    painter.add(egui::Shape::convex_polygon(
        vec![
            tip,
            base + normal * head_half_width,
            base - normal * head_half_width,
        ],
        color,
        Stroke::NONE,
    ));
}

/// Read-only data the explorer tree needs while rendering.
struct TreeView<'a> {
    nodes: &'a [GraphNode],
    selected: Option<usize>,
    /// Show every directory expanded (while filtering).
    force_open: bool,
    palette: &'a Palette,
}

/// Renders `entries` as tree rows; a clicked file's node index is written to `clicked`.
fn render_tree(
    ui: &mut Ui,
    entries: &[TreeEntry],
    depth: usize,
    view: &TreeView<'_>,
    clicked: &mut Option<usize>,
) {
    let p = view.palette;
    for entry in entries {
        match entry {
            TreeEntry::Dir(dir) => {
                let id = ui.make_persistent_id(("explorer_dir", &dir.rel_path));
                let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, depth == 0);
                let open = view.force_open || state.is_open();
                let icon = RowIcon {
                    glyph: if open {
                        icons::FOLDER_OPEN
                    } else {
                        icons::FOLDER
                    },
                    color: p.fg_muted,
                };
                let response =
                    widgets::list_row(ui, depth, Some(open), Some(icon), &dir.name, None, false);
                if response.clicked() && !view.force_open {
                    state.toggle(ui);
                    state.store(ui.ctx());
                }
                if open {
                    render_tree(ui, &dir.children, depth + 1, view, clicked);
                }
            }
            TreeEntry::File(file) => {
                let node = &view.nodes[file.node_index];
                let icon = RowIcon {
                    glyph: icons::FILE_CODE,
                    color: language_color(node),
                };
                let response = widgets::list_row(
                    ui,
                    depth,
                    None,
                    Some(icon),
                    &file.name,
                    None,
                    view.selected == Some(file.node_index),
                )
                .on_hover_text(format!(
                    "{}\n{} lines",
                    file.rel_path,
                    node.data().loc()
                ));
                if response.clicked() {
                    *clicked = Some(file.node_index);
                }
            }
        }
    }
}

impl eframe::App for SeiriGraph {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

/// Opens the interactive graph window for `graph_nodes` found under `project_root`.
pub fn run_gui(graph_nodes: Vec<GraphNode>, project_root: &Path) -> eframe::Result<()> {
    let app = SeiriGraph::new(graph_nodes).with_project_root(project_root);
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 500.0])
            .with_resizable(true)
            .with_title(format!("{} - seiri", app.project_name())),
        ..Default::default()
    };

    eframe::run_native(
        "seiri",
        native_options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- edge_tip_at_node_boundary (arrows point at node edge, not center) ---

    #[test]
    fn arrow_tip_is_pulled_back_by_node_radius_along_edge_direction() {
        let from = pos2(0.0, 0.0);
        let to = pos2(100.0, 0.0);
        let tip = edge_tip_at_node_boundary(from, to, 20.0);
        assert!((tip.x - 80.0).abs() < 1e-4);
        assert!((tip.y - 0.0).abs() < 1e-4);
    }

    #[test]
    fn arrow_tip_scales_with_node_radius() {
        let from = pos2(0.0, 0.0);
        let to = pos2(0.0, 100.0);
        let small = edge_tip_at_node_boundary(from, to, 5.0);
        let large = edge_tip_at_node_boundary(from, to, 40.0);
        // A larger target node should pull the arrow tip back further from center.
        assert!(large.y < small.y);
        assert!((small.y - 95.0).abs() < 1e-4);
        assert!((large.y - 60.0).abs() < 1e-4);
    }

    #[test]
    fn arrow_tip_falls_back_to_center_for_coincident_nodes() {
        let p = pos2(10.0, 10.0);
        let tip = edge_tip_at_node_boundary(p, p, 20.0);
        assert_eq!(tip, p);
    }

    // --- build_dependency_graph (layout must see the real dependency targets) ---

    use crate::core::defs::{FileNode, Language};

    fn make_node(path: &str, deps: &[&str]) -> GraphNode {
        let file_node = FileNode::new(
            PathBuf::from(path),
            0,
            Language::Rust,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        GraphNode::new(file_node, deps.iter().map(PathBuf::from).collect())
    }

    // node 0 has a single dependency on node 2. The buggy implementation
    // wired edges by the dependency's position within its source node's own
    // edge list (always 0 here) rather than the target's real index, which
    // would incorrectly self-loop node 0 instead of pointing at node 2.
    #[test]
    fn build_dependency_graph_resolves_edges_by_target_file_not_by_list_position() {
        let graph_nodes = vec![
            make_node("a.rs", &["c.rs"]),
            make_node("b.rs", &[]),
            make_node("c.rs", &[]),
        ];

        let graph = build_dependency_graph(&graph_nodes);

        assert!(
            graph.contains_edge(NodeIndex::new(0), NodeIndex::new(2)),
            "edge should point at the real target (c.rs, index 2), not the edge's list position (index 0)"
        );
        assert!(!graph.contains_edge(NodeIndex::new(0), NodeIndex::new(0)));
        assert_eq!(graph.edge_count(), 1);
    }

    #[test]
    fn build_dependency_graph_resolves_multiple_edges_independently() {
        // b depends on both a (index 0) and c (index 2); with the buggy
        // list-position logic this would wire b->a (index 0, correct by
        // coincidence) and b->b (index 1, wrong: should be b->c).
        let graph_nodes = vec![
            make_node("a.rs", &[]),
            make_node("b.rs", &["a.rs", "c.rs"]),
            make_node("c.rs", &[]),
        ];

        let graph = build_dependency_graph(&graph_nodes);

        assert!(graph.contains_edge(NodeIndex::new(1), NodeIndex::new(0)));
        assert!(graph.contains_edge(NodeIndex::new(1), NodeIndex::new(2)));
        assert!(!graph.contains_edge(NodeIndex::new(1), NodeIndex::new(1)));
        assert_eq!(graph.edge_count(), 2);
    }

    // --- file_to_index (edge drawing must resolve targets without scanning nodes) ---

    #[test]
    fn file_to_index_indexes_every_node_and_resolves_every_edge_target() {
        let graph_nodes = vec![
            make_node("a.rs", &["c.rs"]),
            make_node("b.rs", &["a.rs", "c.rs"]),
            make_node("c.rs", &[]),
        ];

        let app = SeiriGraph::new(graph_nodes);

        assert_eq!(app.file_to_index.len(), app.graph_nodes.len());
        for (i, node) in app.graph_nodes.iter().enumerate() {
            assert_eq!(
                app.file_to_index.get(node.data().file()),
                Some(&i),
                "{} should map to index {i}",
                node.data().file().display()
            );
        }

        // Every edge must resolve to the node whose file it names, matching what
        // the old linear scan produced.
        for node in &app.graph_nodes {
            for edge in node.edges() {
                let target = app
                    .file_to_index
                    .get(edge)
                    .copied()
                    .unwrap_or_else(|| panic!("{} is not indexed", edge.display()));
                assert_eq!(app.graph_nodes[target].data().file(), edge);
            }
        }
    }

    #[test]
    fn file_to_index_is_empty_for_no_nodes() {
        let app = SeiriGraph::new(Vec::new());

        assert!(app.file_to_index.is_empty());
    }

    // --- directory_modularity ---

    #[test]
    fn directory_modularity_scores_partition_by_parent_directory() {
        // two directories whose files form import triangles, joined by one cross-directory import
        let graph_nodes = vec![
            make_node("a/x.rs", &["a/y.rs"]),
            make_node("a/y.rs", &["a/z.rs"]),
            make_node("a/z.rs", &["a/x.rs", "b/x.rs"]),
            make_node("b/x.rs", &["b/y.rs"]),
            make_node("b/y.rs", &["b/z.rs"]),
            make_node("b/z.rs", &["b/x.rs"]),
        ];

        let app = SeiriGraph::new(graph_nodes);

        let q = app
            .directory_modularity
            .expect("computed for a non-empty graph");
        assert!((q - 5.0 / 14.0).abs() < 1e-10, "got {q}");
    }

    #[test]
    fn directory_modularity_is_absent_for_no_nodes() {
        let app = SeiriGraph::new(Vec::new());

        assert_eq!(app.directory_modularity, None);
    }

    // --- fit_layout_to_world ---

    #[test]
    fn fit_layout_never_shrinks_large_layouts() {
        let a = NodeIndex::new(0);
        let b = NodeIndex::new(1);
        let raw = HashMap::from([(a, (0.0, 0.0)), (b, (3000.0, 0.0))]);

        let (positions, bounds) = fit_layout_to_world(&raw);

        assert!((positions[&b].x - positions[&a].x - 3000.0).abs() < 1e-3);
        assert!((bounds.width() - 3000.0).abs() < 1e-3);
        assert!((bounds.center().x - 500.0).abs() < 1e-3);
        assert!((bounds.center().y - 500.0).abs() < 1e-3);
    }

    #[test]
    fn fit_layout_scales_small_layouts_to_target() {
        let a = NodeIndex::new(0);
        let b = NodeIndex::new(1);
        let raw = HashMap::from([(a, (-100.0, 0.0)), (b, (100.0, 50.0))]);

        let (positions, bounds) = fit_layout_to_world(&raw);

        assert!((positions[&a] - pos2(100.0, 400.0)).length() < 1e-3);
        assert!((positions[&b] - pos2(900.0, 600.0)).length() < 1e-3);
        assert!((bounds.width() - 800.0).abs() < 1e-3);
    }

    #[test]
    fn fit_layout_of_single_point_is_finite() {
        let a = NodeIndex::new(0);
        let raw = HashMap::from([(a, (42.0, -7.0))]);

        let (positions, bounds) = fit_layout_to_world(&raw);

        assert_eq!(positions[&a], pos2(500.0, 500.0));
        assert!(bounds.is_finite());
    }

    // --- initialize_positions (degenerate layout bounding box must not produce NaN) ---

    #[test]
    fn single_node_layout_does_not_produce_nan_positions() {
        let graph_nodes = vec![make_node("a.rs", &[])];

        let app = SeiriGraph::new(graph_nodes);

        assert!(app.node_positions[0].x.is_finite());
        assert!(app.node_positions[0].y.is_finite());
    }

    // --- shortcuts and layout cycling ---

    #[test]
    fn shortcut_for_maps_workbench_keys() {
        assert_eq!(
            shortcut_for(Key::B, Modifiers::COMMAND),
            Some(Shortcut::ToggleSidebar)
        );
        assert_eq!(
            shortcut_for(Key::Escape, Modifiers::NONE),
            Some(Shortcut::ClearSelection)
        );
        assert_eq!(
            shortcut_for(Key::F, Modifiers::NONE),
            Some(Shortcut::FitView)
        );
    }

    #[test]
    fn shortcut_for_ignores_other_modifier_combinations() {
        assert_eq!(shortcut_for(Key::B, Modifiers::NONE), None);
        assert_eq!(
            shortcut_for(Key::B, Modifiers::COMMAND | Modifiers::SHIFT),
            None
        );
        assert_eq!(shortcut_for(Key::F, Modifiers::COMMAND), None);
        assert_eq!(shortcut_for(Key::A, Modifiers::NONE), None);
    }

    #[test]
    fn next_layout_cycles_through_every_layout() {
        let mut layout = LayoutType::ForceDirected;
        let mut seen = Vec::new();
        for _ in 0..LAYOUTS.len() {
            layout = next_layout(layout);
            seen.push(layout);
        }
        assert_eq!(layout, LayoutType::ForceDirected);
        for expected in LAYOUTS {
            assert!(seen.contains(&expected), "{expected:?} never reached");
        }
    }

    // --- workbench state ---

    fn sample_app() -> SeiriGraph {
        let graph_nodes = vec![
            make_node("proj/src/a.rs", &["proj/src/b.rs"]),
            make_node("proj/src/b.rs", &["proj/src/a.rs"]),
            make_node("proj/lib.rs", &["proj/src/a.rs"]),
        ];
        SeiriGraph::new(graph_nodes).with_project_root(Path::new("proj"))
    }

    #[test]
    fn with_project_root_names_project_and_shortens_paths() {
        let app = sample_app();

        assert_eq!(app.project_name(), "proj");
        assert_eq!(
            app.display_path(Path::new("proj/src/a.rs")),
            Path::new("src/a.rs").display().to_string()
        );
    }

    #[test]
    fn project_name_falls_back_without_shared_root() {
        let app = SeiriGraph::new(vec![make_node("a.rs", &[]), make_node("b/c.rs", &[])]);

        assert_eq!(app.project_name(), "seiri");
    }

    #[test]
    fn edge_count_only_counts_edges_to_known_nodes() {
        let app = SeiriGraph::new(vec![
            make_node("a.rs", &["b.rs", "missing.rs"]),
            make_node("b.rs", &[]),
        ]);

        assert_eq!(app.edge_count, 1);
    }

    #[test]
    fn neighbors_include_importers_and_imports() {
        let app = sample_app();

        assert_eq!(app.neighbors(0), HashSet::from([1, 2]));
        assert_eq!(app.neighbors(2), HashSet::from([0]));
    }

    #[test]
    fn in_largest_cycle_requires_a_real_cycle() {
        let cyclic = sample_app();
        assert!(cyclic.in_largest_cycle(0));
        assert!(cyclic.in_largest_cycle(1));
        assert!(!cyclic.in_largest_cycle(2));

        let acyclic = SeiriGraph::new(vec![make_node("a.rs", &["b.rs"]), make_node("b.rs", &[])]);
        assert!(!acyclic.in_largest_cycle(0));
        assert!(!acyclic.in_largest_cycle(1));
    }

    #[test]
    fn toggle_side_view_hides_sidebar_when_active_view_is_toggled() {
        let mut app = sample_app();
        assert!(app.sidebar_visible);

        app.toggle_side_view(SideView::Analysis);
        assert_eq!(app.side_view, SideView::Analysis);
        assert!(app.sidebar_visible);

        app.toggle_side_view(SideView::Analysis);
        assert!(!app.sidebar_visible);

        app.toggle_side_view(SideView::Explorer);
        assert_eq!(app.side_view, SideView::Explorer);
        assert!(app.sidebar_visible);
    }

    #[test]
    fn reveal_node_selects_and_centers_camera() {
        let mut app = sample_app();
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));

        app.reveal_node(2);

        assert_eq!(app.selected_node, Some(2));
        let screen = app
            .camera
            .world_to_screen(app.node_positions[2].to_pos2(), &canvas);
        assert!((screen - canvas.center()).length() < 1e-2);
    }

    #[test]
    fn set_layout_recomputes_positions_only_on_change() {
        let mut app = sample_app();
        app.node_positions[0] = vec2(-9999.0, -9999.0);

        app.set_layout(LayoutType::ForceDirected);
        assert_eq!(app.node_positions[0], vec2(-9999.0, -9999.0));

        app.set_layout(LayoutType::Circular);
        assert_eq!(app.layout_type, LayoutType::Circular);
        assert_ne!(app.node_positions[0], vec2(-9999.0, -9999.0));
    }

    #[test]
    fn bounding_rect_of_no_points_is_finite() {
        assert!(bounding_rect(std::iter::empty()).is_finite());
    }

    // --- rendered workbench (headless) ---

    mod ui {
        use super::*;
        use egui_kittest::{Harness, kittest::Queryable};

        fn harness(app: SeiriGraph, theme: Theme) -> Harness<'static, SeiriGraph> {
            let mut harness = Harness::builder()
                .with_size(vec2(1280.0, 800.0))
                .with_theme(theme)
                .with_context_setup(theme::install)
                .build_ui_state(|ui, app: &mut SeiriGraph| app.show(ui), app);
            harness.run();
            harness
        }

        #[test]
        fn renders_workbench_in_both_themes() {
            for theme in [Theme::Dark, Theme::Light] {
                let mut harness = harness(sample_app(), theme);
                harness.state_mut().selected_node = Some(0);
                harness.state_mut().side_view = SideView::Analysis;
                harness.run();

                harness.get_by_label("Explorer");
                harness.get_by_label("Analysis");
                harness.get_by_label("Close details");
                assert_eq!(harness.ctx.theme(), theme);
            }
        }

        #[test]
        fn renders_empty_graph() {
            let mut harness = harness(SeiriGraph::new(Vec::new()), Theme::Dark);
            harness.run();

            assert!(harness.state().graph_nodes.is_empty());
        }

        #[test]
        fn clicking_explorer_file_selects_it_and_opens_details() {
            let mut harness = harness(sample_app(), Theme::Dark);

            harness.get_by_label("b.rs").click();
            harness.run();

            assert_eq!(harness.state().selected_node, Some(1));
            harness.get_by_label("Close details");
        }

        #[test]
        fn close_details_clears_selection() {
            let mut harness = harness(sample_app(), Theme::Dark);
            harness.state_mut().selected_node = Some(0);
            harness.run();

            harness.get_by_label("Close details").click();
            harness.run();

            assert_eq!(harness.state().selected_node, None);
            assert!(harness.query_by_label("Close details").is_none());
        }

        #[test]
        fn status_bar_toggles_theme() {
            let mut harness = harness(sample_app(), Theme::Dark);

            harness.get_by_label("Toggle theme").click();
            harness.run();
            assert_eq!(harness.ctx.theme(), Theme::Light);

            harness.get_by_label("Toggle theme").click();
            harness.run();
            assert_eq!(harness.ctx.theme(), Theme::Dark);
        }

        #[test]
        fn status_bar_cycles_layout() {
            let mut harness = harness(sample_app(), Theme::Dark);

            harness.get_by_label("Layout (click to switch)").click();
            harness.run();

            assert_eq!(
                harness.state().layout_type,
                next_layout(LayoutType::default())
            );
        }

        #[test]
        fn activity_bar_switches_and_hides_side_bar() {
            let mut harness = harness(sample_app(), Theme::Dark);

            harness.get_by_label("Analysis").click();
            harness.run();
            assert_eq!(harness.state().side_view, SideView::Analysis);
            assert!(harness.state().sidebar_visible);

            harness.get_by_label("Analysis").click();
            harness.run();
            assert!(!harness.state().sidebar_visible);
        }

        #[test]
        fn activity_bar_opens_documentation() {
            let mut harness = harness(sample_app(), Theme::Dark);

            harness.get_by_label("Documentation").click();
            // `step` keeps the output of the click's frame, which `run` would overwrite.
            harness.step();

            let opened: Vec<&str> = harness
                .output()
                .platform_output
                .commands
                .iter()
                .filter_map(|command| match command {
                    egui::OutputCommand::OpenUrl(open_url) => Some(open_url.url.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(opened, [DOCS_URL]);
            assert_eq!(harness.state().side_view, SideView::Explorer);
            assert!(harness.state().sidebar_visible);
        }

        #[test]
        fn keyboard_shortcuts_toggle_sidebar_and_clear_selection() {
            let mut harness = harness(sample_app(), Theme::Dark);
            harness.state_mut().selected_node = Some(0);
            harness.run();

            harness.key_press_modifiers(Modifiers::COMMAND, Key::B);
            harness.run();
            assert!(!harness.state().sidebar_visible);

            harness.key_press(Key::Escape);
            harness.run();
            assert_eq!(harness.state().selected_node, None);
        }

        #[test]
        fn explorer_filter_hides_non_matching_files() {
            let mut harness = harness(sample_app(), Theme::Dark);
            harness.state_mut().explorer_filter = "lib".to_owned();
            harness.run();

            harness.get_by_label("lib.rs");
            assert!(harness.query_by_label("a.rs").is_none());
        }

        #[test]
        fn toolbar_toggles_labels_and_dependencies() {
            let mut harness = harness(sample_app(), Theme::Dark);

            harness.get_by_label("Show labels").click();
            harness.get_by_label("Show dependencies").click();
            harness.run();

            assert!(!harness.state().show_labels);
            assert!(!harness.state().show_dependencies);
        }
    }
}
