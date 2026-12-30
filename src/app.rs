//! Application state, frame orchestration, geometry and hit testing.
//!
//! Behaviour is split across child modules:
//! - [`chrome`]: top bar and document sidebar
//! - [`interaction`]: pointer and keyboard state machine
//! - [`render`]: canvas painting, hover state and cursor

use std::collections::BTreeSet;

use eframe::egui::{self, Frame, Id, Key, PointerButton, Pos2, Rect, Ui, Vec2, pos2, vec2};

use crate::canvas;
use crate::model::{Diagram, NODE_WIDTH, Node, NodeId};
use crate::theme;

mod chrome;
mod interaction;
mod render;
#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// Layout constants
// ---------------------------------------------------------------------------

const TOPBAR_HEIGHT: f32 = 64.0;
const DOC_PANEL_WIDTH: f32 = 360.0;

const PORT_HIT_RADIUS: f32 = 12.0;

const ACTION_SIZE: f32 = 34.0;
const ACTION_GAP: f32 = 6.0;
const ACTION_HIT_SLOP: f32 = 2.0;
const ACTION_GAP_ABOVE: f32 = 10.0;
const NODE_TOP_CLEARANCE: f32 = 56.0;

const MIN_ZOOM: f32 = 0.45;
const MAX_ZOOM: f32 = 2.0;

// ---------------------------------------------------------------------------
// View transform
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct View {
    pan: Vec2,
    zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl View {
    fn world_to_screen(self, canvas: Rect, pos: Pos2) -> Pos2 {
        canvas.min + self.pan + pos.to_vec2() * self.zoom
    }

    fn screen_to_world(self, canvas: Rect, pos: Pos2) -> Pos2 {
        (((pos - canvas.min) - self.pan) / self.zoom).to_pos2()
    }

    fn zoom_about(&mut self, canvas: Rect, cursor: Pos2, factor: f32) {
        let new_zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - self.zoom).abs() < 1e-5 {
            return;
        }
        let world_under_cursor = ((cursor - canvas.min) - self.pan) / self.zoom;
        self.pan = (cursor - canvas.min) - world_under_cursor * new_zoom;
        self.zoom = new_zoom;
    }
}

// ---------------------------------------------------------------------------
// Input & pointer state
// ---------------------------------------------------------------------------

/// Everything the canvas needs from egui for one frame, read in one place.
#[derive(Clone, Copy, Debug)]
struct CanvasInput {
    now: f64,
    pointer: Option<Pos2>,
    press_pos: Option<Pos2>,
    release_pos: Option<Pos2>,
    primary_pressed: bool,
    primary_down: bool,
    primary_released: bool,
    middle_pressed: bool,
    middle_down: bool,
    middle_released: bool,
    space_down: bool,
    shift_down: bool,
    scroll_delta: Vec2,
    zoom_delta: f32,
    reset_view: bool,
}

impl CanvasInput {
    fn read(ctx: &egui::Context) -> Self {
        ctx.input(|input| {
            let pointer = input.pointer.latest_pos();
            let primary_pressed = input.pointer.primary_pressed();
            let primary_released = input.pointer.primary_released();
            let press_pos = if primary_pressed {
                input.pointer.press_origin().or(pointer)
            } else {
                None
            };
            let release_pos = if primary_released { pointer } else { None };
            Self {
                now: input.time,
                pointer,
                press_pos,
                release_pos,
                primary_pressed,
                primary_down: input.pointer.primary_down(),
                primary_released,
                middle_pressed: input.pointer.button_pressed(PointerButton::Middle),
                middle_down: input.pointer.button_down(PointerButton::Middle),
                middle_released: input.pointer.button_released(PointerButton::Middle),
                space_down: input.key_down(Key::Space),
                shift_down: input.modifiers.shift,
                scroll_delta: input.smooth_scroll_delta,
                zoom_delta: input.zoom_delta(),
                reset_view: input.modifiers.command && input.key_pressed(Key::Num0),
            }
        })
    }

    fn pointer_inside(&self, rect: Rect) -> Option<Pos2> {
        self.pointer.filter(|pos| rect.contains(*pos))
    }

    fn press_inside(&self, rect: Rect) -> Option<Pos2> {
        self.press_pos.filter(|pos| rect.contains(*pos))
    }
}

#[derive(Clone, Copy, Debug)]
struct CanvasClick {
    at: f64,
    pos: Pos2,
}

// ---------------------------------------------------------------------------
// Interaction state machine
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ActionKind {
    Document,
    Delete,
}

impl ActionKind {
    const ALL: [Self; 2] = [Self::Document, Self::Delete];

    fn tooltip(self, doc_open: bool) -> &'static str {
        match self {
            Self::Document if doc_open => "Close document",
            Self::Document => "Open document",
            Self::Delete => "Delete box",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ActionButtons {
    node: NodeId,
    doc: Rect,
    delete: Rect,
}

impl ActionButtons {
    fn rect_for(self, kind: ActionKind) -> Rect {
        match kind {
            ActionKind::Document => self.doc,
            ActionKind::Delete => self.delete,
        }
    }

    fn hit(self, pos: Pos2) -> Option<ActionKind> {
        ActionKind::ALL
            .into_iter()
            .find(|&kind| self.rect_for(kind).expand(ACTION_HIT_SLOP).contains(pos))
    }
}

#[derive(Clone, Copy, Debug)]
struct PressedAction {
    kind: ActionKind,
    node: NodeId,
    rect: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanButton {
    Primary,
    Middle,
}

#[derive(Clone, Debug)]
struct MarqueeDrag {
    start: Pos2,
    base: BTreeSet<NodeId>,
}

#[derive(Clone, Debug)]
struct NodeDrag {
    press_origin: Pos2,
    origins: Vec<(NodeId, Pos2)>,
    clicked: NodeId,
    collapse_on_click: bool,
    moved: bool,
}

#[derive(Clone, Debug)]
enum Interaction {
    Idle,
    PendingCanvas(MarqueeDrag),
    Marquee(MarqueeDrag),
    DraggingNodes(NodeDrag),
    DraggingEdge {
        source: NodeId,
        cursor: Pos2,
        hover_target: Option<NodeId>,
    },
    Panning {
        button: PanButton,
        last: Pos2,
    },
}

impl Interaction {
    fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }
}

// ---------------------------------------------------------------------------
// Application state
// ---------------------------------------------------------------------------

pub struct TrackApp {
    diagram: Diagram,
    selection: BTreeSet<NodeId>,
    doc_node: Option<NodeId>,
    doc_focus_pending: bool,
    doc_editor_id: Id,
    view: View,
    interaction: Interaction,
    pressed_action: Option<PressedAction>,
    caret_epoch: f64,
    last_canvas_click: Option<CanvasClick>,
    last_canvas_rect: Option<Rect>,
}

impl Default for TrackApp {
    fn default() -> Self {
        Self {
            diagram: Diagram::new(),
            selection: BTreeSet::new(),
            doc_node: None,
            doc_focus_pending: false,
            doc_editor_id: Id::unique("track_document_editor"),
            view: View::default(),
            interaction: Interaction::Idle,
            pressed_action: None,
            caret_epoch: 0.0,
            last_canvas_click: None,
            last_canvas_rect: None,
        }
    }
}

impl TrackApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        Self::default()
    }

    /// Build the whole application UI into the given root `Ui`.
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        self.close_stale_document();

        egui::Panel::top("track_header")
            .exact_size(TOPBAR_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show(ui, |ui| self.top_bar(ui));

        if self.doc_node.is_some() {
            egui::Panel::right("track_document_panel")
                .exact_size(DOC_PANEL_WIDTH)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE)
                .show(ui, |ui| self.document_panel(ui));
        }

        egui::CentralPanel::no_frame().show(ui, |ui| self.canvas_ui(ui));
    }

    fn close_stale_document(&mut self) {
        if let Some(doc_node) = self.doc_node
            && !self.diagram.has_node(doc_node)
        {
            self.doc_node = None;
            self.doc_focus_pending = false;
        }
    }

    fn close_document(&mut self, ctx: &egui::Context) {
        ctx.memory_mut(|memory| memory.surrender_focus(self.doc_editor_id));
        self.doc_node = None;
        self.doc_focus_pending = false;
    }

    // -----------------------------------------------------------------------
    // Geometry & hit testing
    // -----------------------------------------------------------------------

    fn node_screen_rect(&self, canvas: Rect, node: &Node) -> Rect {
        Rect::from_min_size(
            self.view.world_to_screen(canvas, node.pos),
            node.size * self.view.zoom,
        )
    }

    fn measure_nodes(&mut self, ctx: &egui::Context) {
        let zoom = self.view.zoom;
        let doc_node = self.doc_node;
        for node in &mut self.diagram.nodes {
            let layout = canvas::layout_node_text(ctx, node, doc_node == Some(node.id), zoom);
            node.size = vec2(NODE_WIDTH, layout.desired_height / zoom);
        }
    }

    fn single_selected(&self) -> Option<NodeId> {
        let mut ids = self.selection.iter().copied();
        let first = ids.next()?;
        ids.next().is_none().then_some(first)
    }

    fn select_only(&mut self, id: NodeId) {
        self.selection.clear();
        self.selection.insert(id);
    }

    fn selected_node_origins(&self) -> Vec<(NodeId, Pos2)> {
        self.selection
            .iter()
            .filter_map(|id| self.diagram.node(*id).map(|node| (*id, node.pos)))
            .collect()
    }

    fn node_at(&self, canvas: Rect, pos: Pos2) -> Option<NodeId> {
        self.diagram
            .nodes
            .iter()
            .rev()
            .find(|node| self.node_screen_rect(canvas, node).contains(pos))
            .map(|node| node.id)
    }

    fn node_at_with_port(&self, canvas: Rect, pos: Pos2) -> Option<NodeId> {
        self.diagram
            .nodes
            .iter()
            .rev()
            .find(|node| {
                let rect = self.node_screen_rect(canvas, node);
                rect.contains(pos) || pos.distance(rect.right_center()) <= PORT_HIT_RADIUS
            })
            .map(|node| node.id)
    }

    fn port_hit(&self, canvas: Rect, pos: Pos2) -> Option<NodeId> {
        let id = self.node_at_with_port(canvas, pos)?;
        let node = self.diagram.node(id)?;
        let rect = self.node_screen_rect(canvas, node);
        (pos.distance(rect.right_center()) <= PORT_HIT_RADIUS).then_some(id)
    }

    fn valid_edge_target(&self, canvas: Rect, pos: Pos2, source: NodeId) -> Option<NodeId> {
        let target = self.node_at(canvas, pos)?;
        (target != source && !self.diagram.has_edge(source, target)).then_some(target)
    }

    fn action_buttons(&self, canvas: Rect) -> Option<ActionButtons> {
        let node_id = self.single_selected()?;
        let node_rect = self.node_screen_rect(canvas, self.diagram.node(node_id)?);

        // Don't leave floating buttons behind when the box is panned out of view.
        if !node_rect.expand(8.0).intersects(canvas) {
            return None;
        }

        let total_width = ACTION_SIZE * 2.0 + ACTION_GAP;
        let margin = 12.0;
        let min_left = canvas.left() + margin;
        let max_left = (canvas.right() - margin - total_width).max(min_left);
        let left = (node_rect.right() - total_width).clamp(min_left, max_left);
        let top = (node_rect.top() - ACTION_GAP_ABOVE - ACTION_SIZE).max(canvas.top() + 10.0);

        let doc = Rect::from_min_size(pos2(left, top), vec2(ACTION_SIZE, ACTION_SIZE));
        let delete = Rect::from_min_size(
            pos2(left + ACTION_SIZE + ACTION_GAP, top),
            vec2(ACTION_SIZE, ACTION_SIZE),
        );
        Some(ActionButtons {
            node: node_id,
            doc,
            delete,
        })
    }

    fn document_editor_focused(&self, ctx: &egui::Context) -> bool {
        self.doc_node.is_some()
            && (ctx.text_edit_focused()
                || ctx.memory(|memory| memory.has_focus(self.doc_editor_id)))
    }

    // -----------------------------------------------------------------------
    // Canvas frame
    // -----------------------------------------------------------------------

    fn canvas_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let canvas_rect = ui.max_rect();
        let input = CanvasInput::read(&ctx);

        self.keep_selection_visible_after_resize(canvas_rect);
        self.last_canvas_rect = Some(canvas_rect);
        self.handle_scroll_and_zoom(canvas_rect, &input);
        if input.reset_view {
            self.view = View::default();
        }

        self.measure_nodes(&ctx);
        self.process_pointer_input(&ctx, canvas_rect, &input);
        self.handle_keyboard(&ctx, input.now);
        // Labels, new nodes or a zoom reset may have changed the layout.
        self.measure_nodes(&ctx);
        self.close_stale_document();

        self.paint_canvas(ui, &ctx, canvas_rect, &input);
    }

    /// When the document sidebar opens, the canvas narrows. Nudge the view so
    /// the selected box that owns the clicked button stays visible.
    fn keep_selection_visible_after_resize(&mut self, canvas: Rect) {
        let Some(previous) = self.last_canvas_rect else {
            return;
        };
        let shrank = canvas.right() < previous.right() - 0.5;
        if !shrank || !self.interaction.is_idle() {
            return;
        }
        let Some(id) = self.single_selected() else {
            return;
        };
        let Some(node) = self.diagram.node(id) else {
            return;
        };

        const MARGIN: f32 = 28.0;
        let mut rect = self.node_screen_rect(canvas, node);
        let overflow_right = rect.right() - (canvas.right() - MARGIN);
        if overflow_right > 0.0 {
            self.view.pan.x -= overflow_right;
            rect = rect.translate(vec2(-overflow_right, 0.0));
        }
        let overflow_left = (canvas.left() + MARGIN) - rect.left();
        if overflow_left > 0.0 {
            self.view.pan.x += overflow_left;
        }
    }

    fn handle_scroll_and_zoom(&mut self, canvas: Rect, input: &CanvasInput) {
        if !self.interaction.is_idle() {
            return;
        }
        let Some(pos) = input.pointer_inside(canvas) else {
            return;
        };
        if (input.zoom_delta - 1.0).abs() > 0.001 {
            self.view.zoom_about(canvas, pos, input.zoom_delta);
        }
        if input.scroll_delta != Vec2::ZERO {
            self.view.pan += input.scroll_delta;
        }
    }
}

impl eframe::App for TrackApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}
