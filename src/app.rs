use std::collections::BTreeSet;
use std::time::Duration;

use eframe::egui::text::CCursor;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Event, Frame, Id, Key, Layout, Margin,
    Painter, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
    Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::canvas;
use crate::model::{Diagram, NODE_MIN_HEIGHT, NODE_WIDTH, Node, NodeId};
use crate::theme::{self, ACCENT, BLACK, LINE, TEXT_FAINT, TEXT_MUTED, TEXT_SECONDARY, WHITE};

// ---------------------------------------------------------------------------
// Layout constants
// ---------------------------------------------------------------------------

const TOPBAR_HEIGHT: f32 = 64.0;
const DOC_PANEL_WIDTH: f32 = 360.0;
const DOC_PADDING_X: f32 = 24.0;

const PORT_HIT_RADIUS: f32 = 12.0;

const ACTION_SIZE: f32 = 34.0;
const ACTION_GAP: f32 = 6.0;
const ACTION_HIT_SLOP: f32 = 2.0;
const ACTION_GAP_ABOVE: f32 = 10.0;
const NODE_TOP_CLEARANCE: f32 = 56.0;

const DRAG_THRESHOLD: f32 = 4.0;
const DOUBLE_CLICK_DELAY: f64 = 0.40;
const DOUBLE_CLICK_DISTANCE: f32 = 6.0;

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

#[derive(Clone, Copy, Debug, Default)]
struct HoverState {
    action: Option<ActionKind>,
    node: Option<NodeId>,
    port: Option<NodeId>,
}

#[derive(Clone, Copy)]
struct SceneContext<'a> {
    canvas: Rect,
    input: &'a CanvasInput,
    buttons: Option<ActionButtons>,
    hover: HoverState,
    doc_focused: bool,
}

#[derive(Clone, Copy)]
struct NodePaintState {
    now: f64,
    hovered_node: Option<NodeId>,
    doc_focused: bool,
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
    // Top bar
    // -----------------------------------------------------------------------

    fn top_bar(&self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, CornerRadius::ZERO, BLACK);
        painter.line_segment(
            [
                pos2(rect.left(), rect.bottom() - 0.5),
                pos2(rect.right(), rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, LINE),
        );

        let center_y = rect.center().y;
        let logo_rect =
            Rect::from_min_size(pos2(rect.left() + 24.0, center_y - 17.0), vec2(34.0, 34.0));
        theme::paint_logo(&painter, logo_rect);

        let brand_rect = theme::paint_left_center(
            &painter,
            logo_rect.right() + 12.0,
            center_y,
            "TRACK",
            theme::font_mono_bold(18.0),
            WHITE,
            1.6,
        );

        let divider_x = brand_rect.right() + 18.0;
        painter.line_segment(
            [
                pos2(divider_x, center_y - 11.0),
                pos2(divider_x, center_y + 11.0),
            ],
            Stroke::new(1.0, LINE),
        );
        theme::paint_left_center(
            &painter,
            divider_x + 16.0,
            center_y,
            "UNTITLED BOARD",
            theme::font_mono(11.2),
            TEXT_MUTED,
            0.9,
        );

        Self::paint_top_hints(ui, &painter, rect);
    }

    fn paint_top_hints(ui: &Ui, painter: &Painter, rect: Rect) {
        let hints = [
            ("DOUBLE-CLICK", "ADD NODE"),
            ("DRAG", "SELECT"),
            ("SCROLL", "PAN"),
        ];
        let key_font = theme::font_mono_medium(9.8);
        let label_font = theme::font_mono(9.8);
        let tracking = 0.5;
        let key_height = 22.0;
        let key_padding = 7.0;
        let key_label_gap = 7.0;
        let item_gap = 20.0;

        let key_widths: Vec<f32> = hints
            .iter()
            .map(|(key, _)| {
                theme::measure_text(ui.ctx(), key, key_font.clone(), tracking) + key_padding * 2.0
            })
            .collect();
        let label_widths: Vec<f32> = hints
            .iter()
            .map(|(_, label)| theme::measure_text(ui.ctx(), label, label_font.clone(), tracking))
            .collect();

        let total_width: f32 = key_widths
            .iter()
            .zip(&label_widths)
            .map(|(key, label)| key + key_label_gap + label)
            .sum::<f32>()
            + item_gap * (hints.len() as f32 - 1.0);

        let mut x = rect.right() - 24.0 - total_width;
        let center_y = rect.center().y;
        for (index, (key, label)) in hints.iter().enumerate() {
            let key_rect = Rect::from_min_size(
                pos2(x, center_y - key_height * 0.5),
                vec2(key_widths[index], key_height),
            );
            painter.rect(
                key_rect,
                CornerRadius::ZERO,
                BLACK,
                Stroke::new(1.0, LINE),
                StrokeKind::Inside,
            );
            theme::paint_centered(
                painter,
                key_rect.center(),
                key,
                key_font.clone(),
                WHITE,
                tracking,
            );
            x += key_widths[index] + key_label_gap;
            theme::paint_left_center(
                painter,
                x,
                center_y,
                label,
                label_font.clone(),
                TEXT_MUTED,
                tracking,
            );
            x += label_widths[index] + item_gap;
        }
    }

    // -----------------------------------------------------------------------
    // Document sidebar
    // -----------------------------------------------------------------------

    fn document_panel(&mut self, ui: &mut Ui) {
        let Some(node_id) = self.doc_node else {
            return;
        };
        let Some(node) = self.diagram.node(node_id) else {
            self.doc_node = None;
            return;
        };

        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let painter = ui.painter_at(rect);

        // Keep editor state (cursor, selection, scroll) separate for every box.
        let editor_id = Id::unique(("track_document_editor", node_id));
        self.doc_editor_id = editor_id;

        let title = node
            .content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");

        painter.rect_filled(rect, CornerRadius::ZERO, BLACK);
        painter.line_segment(
            [
                pos2(rect.left(), rect.top()),
                pos2(rect.left(), rect.bottom()),
            ],
            Stroke::new(1.0, WHITE),
        );

        let close_clicked = self.paint_document_header(ui, &painter, rect, node_id);
        self.paint_document_title(&painter, rect, &title);
        let word_count = self.edit_document(ui, rect, node_id, editor_id);
        self.paint_document_footer(&painter, rect, word_count);

        if close_clicked {
            self.close_document(&ctx);
            ctx.request_repaint();
        }
    }

    fn paint_document_header(
        &self,
        ui: &mut Ui,
        painter: &Painter,
        rect: Rect,
        node_id: NodeId,
    ) -> bool {
        let left = rect.left() + DOC_PADDING_X;
        let center_y = rect.top() + 38.0;

        painter.rect_filled(
            Rect::from_min_size(pos2(left, center_y - 4.0), vec2(8.0, 8.0)),
            CornerRadius::ZERO,
            ACCENT,
        );
        let title_rect = theme::paint_left_center(
            painter,
            left + 17.0,
            center_y,
            "DOCUMENT",
            theme::font_mono_bold(10.5),
            WHITE,
            1.4,
        );
        painter.line_segment(
            [
                pos2(title_rect.right() + 9.0, center_y - 6.0),
                pos2(title_rect.right() + 9.0, center_y + 6.0),
            ],
            Stroke::new(1.0, LINE),
        );
        theme::paint_left_center(
            painter,
            title_rect.right() + 17.0,
            center_y,
            &format!("N{node_id:02}"),
            theme::font_mono_medium(10.5),
            TEXT_MUTED,
            0.8,
        );

        let close_rect =
            Rect::from_center_size(pos2(rect.right() - 40.0, center_y), vec2(30.0, 30.0));
        let close_response = ui
            .interact(
                close_rect,
                Id::unique("track_document_close"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let close_hovered = close_response.hovered();
        painter.rect(
            close_rect,
            CornerRadius::ZERO,
            if close_hovered { WHITE } else { BLACK },
            Stroke::new(1.5, WHITE),
            StrokeKind::Inside,
        );
        theme::paint_x_icon(
            painter,
            close_rect.center(),
            12.0,
            if close_hovered { BLACK } else { WHITE },
        );

        let divider_y = rect.top() + 68.0;
        painter.line_segment(
            [pos2(rect.left(), divider_y), pos2(rect.right(), divider_y)],
            Stroke::new(1.0, LINE),
        );

        close_response.clicked()
    }

    fn paint_document_title(&self, painter: &Painter, rect: Rect, title: &str) {
        let left = rect.left() + DOC_PADDING_X;
        let content_width = rect.width() - DOC_PADDING_X * 2.0;
        let has_title = !title.is_empty();

        theme::paint_left_center(
            painter,
            left,
            rect.top() + 92.0,
            "NOTES FOR",
            theme::font_mono_medium(9.8),
            TEXT_MUTED,
            1.2,
        );

        let (title_text, title_color) = if has_title {
            (title, WHITE)
        } else {
            ("Untitled box", TEXT_FAINT)
        };
        let title_galley = painter.layout_job(theme::text_job(
            title_text,
            theme::font_semibold(20.5),
            title_color,
            content_width,
            Some(27.0),
            -0.1,
            2,
        ));
        painter.galley(pos2(left, rect.top() + 106.0), title_galley, title_color);

        let divider_y = rect.top() + 170.0;
        painter.line_segment(
            [
                pos2(left, divider_y),
                pos2(rect.right() - DOC_PADDING_X, divider_y),
            ],
            Stroke::new(1.0, LINE),
        );
    }

    fn edit_document(
        &mut self,
        ui: &mut Ui,
        panel_rect: Rect,
        node_id: NodeId,
        editor_id: Id,
    ) -> usize {
        let editor_rect = Rect::from_min_max(
            pos2(panel_rect.left() + DOC_PADDING_X, panel_rect.top() + 194.0),
            pos2(
                panel_rect.right() - DOC_PADDING_X,
                panel_rect.bottom() - 62.0,
            ),
        );
        let editor_width = editor_rect.width().max(80.0);
        let editor_min_height = editor_rect.height().max(80.0);
        let focus_pending = self.doc_focus_pending;
        self.doc_focus_pending = false;

        let text_font = theme::font_regular(15.5);
        let hint_font = theme::font_mono(11.8);
        let Some(node) = self.diagram.node_mut(node_id) else {
            return 0;
        };

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(editor_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(editor_rect);
                ScrollArea::vertical()
                    .id_salt(("track_doc_scroll", node_id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let response = ui.add(
                            TextEdit::multiline(&mut node.note)
                                .id(editor_id)
                                .frame(Frame::NONE)
                                .desired_width(editor_width)
                                .desired_rows(1)
                                .min_size(vec2(editor_width, editor_min_height))
                                .font(text_font.clone())
                                .text_color(WHITE)
                                .hint_text(
                                    RichText::new("// write notes, details, or context...")
                                        .font(hint_font.clone())
                                        .color(TEXT_FAINT),
                                )
                                .margin(Margin::ZERO)
                                .lock_focus(true)
                                .cursor_at_end(true),
                        );
                        if focus_pending {
                            response.request_focus();
                        }
                    });
            },
        );

        node.note.split_whitespace().count()
    }

    fn paint_document_footer(&self, painter: &Painter, rect: Rect, word_count: usize) {
        let left = rect.left() + DOC_PADDING_X;
        let right = rect.right() - DOC_PADDING_X;

        let divider_y = rect.bottom() - 50.0;
        painter.line_segment(
            [pos2(left, divider_y), pos2(right, divider_y)],
            Stroke::new(1.0, LINE),
        );

        let center_y = rect.bottom() - 25.0;
        painter.rect_filled(
            Rect::from_center_size(pos2(left + 2.5, center_y), vec2(5.0, 5.0)),
            CornerRadius::ZERO,
            WHITE,
        );
        theme::paint_left_center(
            painter,
            left + 13.0,
            center_y,
            "PLAINTEXT",
            theme::font_mono_medium(9.8),
            TEXT_MUTED,
            1.0,
        );
        painter.text(
            pos2(right, center_y),
            Align2::RIGHT_CENTER,
            format!("WORDS {word_count:03}"),
            theme::font_mono_medium(9.8),
            TEXT_SECONDARY,
        );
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

    // -----------------------------------------------------------------------
    // Pointer input
    // -----------------------------------------------------------------------

    fn process_pointer_input(&mut self, ctx: &egui::Context, canvas: Rect, input: &CanvasInput) {
        let actions_before = if input.primary_pressed || input.middle_pressed {
            self.action_buttons(canvas)
        } else {
            None
        };

        if input.primary_pressed {
            self.handle_primary_press(ctx, canvas, input, actions_before);
        }
        if input.middle_pressed {
            self.handle_middle_press(ctx, canvas, input, actions_before);
        }
        if input.primary_released {
            self.handle_action_release(ctx, input);
        }

        self.update_interaction(canvas, input);
    }

    fn handle_primary_press(
        &mut self,
        ctx: &egui::Context,
        canvas: Rect,
        input: &CanvasInput,
        actions: Option<ActionButtons>,
    ) {
        self.pressed_action = None;
        let Some(pos) = input.press_inside(canvas) else {
            self.last_canvas_click = None;
            return;
        };

        self.clear_doc_focus(ctx);

        if let Some(buttons) = actions
            && let Some(kind) = buttons.hit(pos)
        {
            self.last_canvas_click = None;
            self.pressed_action = Some(PressedAction {
                kind,
                node: buttons.node,
                rect: buttons.rect_for(kind),
            });
            self.interaction = Interaction::Idle;
            return;
        }

        self.begin_primary_press(canvas, input, pos);
    }

    fn handle_middle_press(
        &mut self,
        ctx: &egui::Context,
        canvas: Rect,
        input: &CanvasInput,
        actions: Option<ActionButtons>,
    ) {
        let Some(pos) = input.pointer_inside(canvas) else {
            return;
        };
        let on_buttons = actions.is_some_and(|buttons| buttons.hit(pos).is_some());
        let can_start_pan =
            self.interaction.is_idle() || matches!(self.interaction, Interaction::Panning { .. });
        if on_buttons || self.pressed_action.is_some() || !can_start_pan {
            return;
        }

        self.last_canvas_click = None;
        self.clear_doc_focus(ctx);
        self.interaction = Interaction::Panning {
            button: PanButton::Middle,
            last: pos,
        };
    }

    fn handle_action_release(&mut self, ctx: &egui::Context, input: &CanvasInput) {
        let Some(pressed) = self.pressed_action.take() else {
            return;
        };
        if let Some(pos) = input.release_pos.or(input.pointer)
            && pressed.rect.contains(pos)
        {
            self.trigger_action(ctx, pressed.kind, pressed.node);
        }
    }

    fn begin_primary_press(&mut self, canvas: Rect, input: &CanvasInput, pos: Pos2) {
        if input.space_down {
            self.last_canvas_click = None;
            self.interaction = Interaction::Panning {
                button: PanButton::Primary,
                last: pos,
            };
            return;
        }

        if let Some(source) = self.port_hit(canvas, pos) {
            self.last_canvas_click = None;
            self.interaction = Interaction::DraggingEdge {
                source,
                cursor: pos,
                hover_target: None,
            };
            return;
        }

        if let Some(hit_id) = self.node_at(canvas, pos) {
            self.last_canvas_click = None;
            let in_multi = self.selection.len() > 1 && self.selection.contains(&hit_id);
            if !in_multi {
                self.select_only(hit_id);
                self.diagram.bring_to_front(hit_id);
            }
            self.caret_epoch = input.now;
            self.interaction = Interaction::DraggingNodes(NodeDrag {
                press_origin: pos,
                origins: self.selected_node_origins(),
                clicked: hit_id,
                collapse_on_click: in_multi,
                moved: false,
            });
            return;
        }

        let base = if input.shift_down {
            self.selection.clone()
        } else {
            self.selection.clear();
            BTreeSet::new()
        };
        self.interaction = Interaction::PendingCanvas(MarqueeDrag { start: pos, base });
    }

    fn clear_doc_focus(&self, ctx: &egui::Context) {
        ctx.memory_mut(|memory| memory.surrender_focus(self.doc_editor_id));
    }

    fn update_interaction(&mut self, canvas: Rect, input: &CanvasInput) {
        match std::mem::replace(&mut self.interaction, Interaction::Idle) {
            Interaction::Idle => {}
            Interaction::PendingCanvas(drag) => {
                self.advance_pending_canvas(canvas, input, drag);
            }
            Interaction::Marquee(drag) => self.advance_marquee(canvas, input, drag),
            Interaction::DraggingNodes(drag) => self.advance_node_drag(canvas, input, drag),
            Interaction::DraggingEdge { source, cursor, .. } => {
                self.advance_edge_drag(canvas, input, source, cursor)
            }
            Interaction::Panning { button, last } => self.advance_pan(input, button, last),
        }
    }

    fn advance_pending_canvas(&mut self, canvas: Rect, input: &CanvasInput, drag: MarqueeDrag) {
        let current = input.pointer.unwrap_or(drag.start);

        if input.primary_released {
            let released = input.release_pos.unwrap_or(current);
            if released.distance(drag.start) >= DRAG_THRESHOLD {
                self.update_marquee_selection(canvas, drag.start, released, &drag.base);
            } else if !canvas.contains(released) {
                self.selection = drag.base;
            } else {
                let is_double_click = self.last_canvas_click.is_some_and(|click| {
                    input.now - click.at <= DOUBLE_CLICK_DELAY
                        && click.pos.distance(released) <= DOUBLE_CLICK_DISTANCE
                });
                if is_double_click {
                    self.last_canvas_click = None;
                    self.create_node_at_screen(canvas, drag.start, input.now);
                } else {
                    self.last_canvas_click = Some(CanvasClick {
                        at: input.now,
                        pos: released,
                    });
                    self.selection = drag.base;
                }
            }
        } else if input.primary_down {
            if current.distance(drag.start) >= DRAG_THRESHOLD {
                self.last_canvas_click = None;
                self.update_marquee_selection(canvas, drag.start, current, &drag.base);
                self.interaction = Interaction::Marquee(drag);
            } else {
                self.interaction = Interaction::PendingCanvas(drag);
            }
        } else {
            self.selection = drag.base;
        }
    }

    fn advance_marquee(&mut self, canvas: Rect, input: &CanvasInput, drag: MarqueeDrag) {
        let current = input.pointer.unwrap_or(drag.start);
        if input.primary_released {
            let released = input.release_pos.unwrap_or(current);
            self.update_marquee_selection(canvas, drag.start, released, &drag.base);
        } else if input.primary_down {
            self.update_marquee_selection(canvas, drag.start, current, &drag.base);
            self.interaction = Interaction::Marquee(drag);
        } else {
            self.selection = drag.base;
        }
    }

    fn advance_node_drag(&mut self, canvas: Rect, input: &CanvasInput, mut drag: NodeDrag) {
        let current = input.pointer.unwrap_or(drag.press_origin);
        let delta_screen = current - drag.press_origin;
        if !drag.moved && delta_screen.length() >= DRAG_THRESHOLD {
            drag.moved = true;
        }

        if drag.moved {
            let delta_world =
                self.clamp_node_drag_delta(canvas, &drag.origins, delta_screen / self.view.zoom);
            for (id, origin) in &drag.origins {
                if let Some(node) = self.diagram.node_mut(*id) {
                    node.pos = *origin + delta_world;
                }
            }
        }

        let collapse = !drag.moved && drag.collapse_on_click;
        if input.primary_released {
            if collapse {
                self.select_only(drag.clicked);
            }
        } else if input.primary_down {
            self.interaction = Interaction::DraggingNodes(drag);
        } else if collapse {
            self.select_only(drag.clicked);
        }
    }

    /// Keep dragged boxes below the header so their action buttons always fit above.
    fn clamp_node_drag_delta(
        &self,
        canvas: Rect,
        origins: &[(NodeId, Pos2)],
        mut delta: Vec2,
    ) -> Vec2 {
        let Some(min_origin_y) = origins.iter().map(|(_, origin)| origin.y).reduce(f32::min) else {
            return delta;
        };
        let clearance_top = self
            .view
            .screen_to_world(
                canvas,
                pos2(canvas.left(), canvas.top() + NODE_TOP_CLEARANCE),
            )
            .y;
        if min_origin_y < clearance_top - 0.01 {
            return delta;
        }
        let max_upward_delta = clearance_top - min_origin_y;
        if delta.y < max_upward_delta {
            delta.y = max_upward_delta;
        }
        delta
    }

    fn advance_edge_drag(
        &mut self,
        canvas: Rect,
        input: &CanvasInput,
        source: NodeId,
        cursor: Pos2,
    ) {
        let current = if input.primary_released {
            input.release_pos.or(input.pointer).unwrap_or(cursor)
        } else {
            input.pointer.unwrap_or(cursor)
        };

        if input.primary_released {
            if let Some(target) = self.valid_edge_target(canvas, current, source) {
                self.diagram.connect(source, target);
            }
        } else if input.primary_down {
            let hover_target = self.valid_edge_target(canvas, current, source);
            self.interaction = Interaction::DraggingEdge {
                source,
                cursor: current,
                hover_target,
            };
        }
    }

    fn advance_pan(&mut self, input: &CanvasInput, button: PanButton, mut last: Pos2) {
        let (down, released) = match button {
            PanButton::Primary => (input.primary_down, input.primary_released),
            PanButton::Middle => (input.middle_down, input.middle_released),
        };
        if (down || released)
            && let Some(current) = input.pointer
        {
            self.view.pan += current - last;
            last = current;
        }
        if down && !released {
            self.interaction = Interaction::Panning { button, last };
        }
    }

    fn update_marquee_selection(
        &mut self,
        canvas: Rect,
        start: Pos2,
        current: Pos2,
        base: &BTreeSet<NodeId>,
    ) {
        let current = canvas::clamp_to_rect(current, canvas);
        let selection_rect = Rect::from_two_pos(start, current);
        let mut next = base.clone();
        for node in &self.diagram.nodes {
            if selection_rect.intersects(self.node_screen_rect(canvas, node)) {
                next.insert(node.id);
            }
        }
        self.selection = next;
    }

    fn create_node_at_screen(&mut self, canvas: Rect, at: Pos2, now: f64) {
        let size_screen = vec2(NODE_WIDTH, NODE_MIN_HEIGHT) * self.view.zoom;
        let mut top_left = at - size_screen * 0.5;

        // Reserve headroom above a new box for its floating action buttons.
        let pad_x = 14.0;
        let pad_top = NODE_TOP_CLEARANCE;
        let pad_bottom = 14.0;
        let min_x = canvas.left() + pad_x;
        let max_x = (canvas.right() - pad_x - size_screen.x).max(min_x);
        let min_y = canvas.top() + pad_top;
        let max_y = (canvas.bottom() - pad_bottom - size_screen.y).max(min_y);
        top_left.x = top_left.x.clamp(min_x, max_x);
        top_left.y = top_left.y.clamp(min_y, max_y);

        let world_pos = self.view.screen_to_world(canvas, top_left);
        let id = self.diagram.add_node(world_pos);
        self.select_only(id);
        self.caret_epoch = now;
        self.interaction = Interaction::Idle;
    }

    // -----------------------------------------------------------------------
    // Actions, deletion & keyboard
    // -----------------------------------------------------------------------

    fn trigger_action(&mut self, ctx: &egui::Context, kind: ActionKind, node: NodeId) {
        match kind {
            ActionKind::Document => {
                if self.doc_node == Some(node) {
                    self.close_document(ctx);
                } else {
                    self.doc_node = Some(node);
                    self.doc_focus_pending = true;
                }
                ctx.request_repaint();
            }
            ActionKind::Delete => {
                let ids = BTreeSet::from([node]);
                self.delete_nodes(ctx, &ids);
            }
        }
    }

    fn delete_nodes(&mut self, ctx: &egui::Context, ids: &BTreeSet<NodeId>) {
        if !self.diagram.delete_nodes(ids) {
            return;
        }
        self.selection.retain(|id| !ids.contains(id));

        if self.doc_node.is_some_and(|id| ids.contains(&id)) {
            self.close_document(ctx);
        }
        if let Interaction::DraggingEdge { source, .. } = self.interaction
            && ids.contains(&source)
        {
            self.interaction = Interaction::Idle;
        }
        if self
            .pressed_action
            .is_some_and(|pressed| ids.contains(&pressed.node))
        {
            self.pressed_action = None;
        }
        ctx.request_repaint();
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context, now: f64) {
        if self.document_editor_focused(ctx) {
            return;
        }
        let events = ctx.input(|input| input.events.clone());
        if events.is_empty() {
            return;
        }

        if any_key_pressed(&events, &[Key::Escape]) {
            if matches!(self.interaction, Interaction::DraggingEdge { .. }) {
                self.interaction = Interaction::Idle;
                return;
            }
            if self.interaction.is_idle() {
                self.selection.clear();
                self.pressed_action = None;
                return;
            }
        }

        if !self.interaction.is_idle() {
            return;
        }

        if self.selection.len() > 1 {
            if any_key_pressed(&events, &[Key::Delete, Key::Backspace]) {
                let ids = self.selection.clone();
                self.delete_nodes(ctx, &ids);
            }
            return;
        }

        let Some(id) = self.single_selected() else {
            return;
        };
        let mut changed = false;
        if let Some(node) = self.diagram.node_mut(id) {
            changed = apply_label_input(&mut node.content, &events);
        }
        if changed {
            self.caret_epoch = now;
        }
    }

    // -----------------------------------------------------------------------
    // Canvas painting
    // -----------------------------------------------------------------------

    fn paint_canvas(&self, ui: &mut Ui, ctx: &egui::Context, canvas: Rect, input: &CanvasInput) {
        let painter = ui.painter_at(canvas);
        let doc_focused = self.document_editor_focused(ctx);
        let pointer_in_canvas = input.pointer_inside(canvas);

        let actions_suppressed = matches!(
            self.interaction,
            Interaction::Marquee(_) | Interaction::DraggingEdge { .. }
        );
        let buttons = if actions_suppressed {
            None
        } else {
            self.action_buttons(canvas)
        };
        let hover = self.resolve_hover(canvas, input, buttons);

        self.paint_scene(
            &painter,
            ctx,
            SceneContext {
                canvas,
                input,
                buttons,
                hover,
                doc_focused,
            },
        );
        if let Some(buttons) = buttons {
            self.attach_action_tooltips(ui, buttons);
        }
        self.paint_context_hint(&painter, canvas, doc_focused);
        self.paint_zoom_indicator(&painter, canvas);

        if let Some(icon) = self.cursor_icon(input, pointer_in_canvas, hover) {
            ctx.set_cursor_icon(icon);
        }

        // Keep the custom caret blinking while a single box is selected.
        if self.single_selected().is_some() && !doc_focused && self.interaction.is_idle() {
            ctx.request_repaint_after(Duration::from_millis(70));
        }
    }

    fn resolve_hover(
        &self,
        canvas: Rect,
        input: &CanvasInput,
        buttons: Option<ActionButtons>,
    ) -> HoverState {
        if !self.interaction.is_idle() {
            return HoverState::default();
        }
        let Some(pointer) = input.pointer_inside(canvas) else {
            return HoverState::default();
        };
        if let Some(action) = buttons.and_then(|buttons| buttons.hit(pointer)) {
            return HoverState {
                action: Some(action),
                ..HoverState::default()
            };
        }
        HoverState {
            action: None,
            node: self.node_at_with_port(canvas, pointer),
            port: self.port_hit(canvas, pointer),
        }
    }

    fn paint_scene(&self, painter: &Painter, ctx: &egui::Context, scene: SceneContext<'_>) {
        let SceneContext {
            canvas,
            input,
            buttons,
            hover,
            doc_focused,
        } = scene;

        painter.rect_filled(canvas, CornerRadius::ZERO, BLACK);
        canvas::paint_grid(painter, canvas, self.view.pan, self.view.zoom);

        if self.diagram.nodes.is_empty() {
            canvas::paint_empty_state(painter, canvas);
        }

        self.paint_marquee(painter, canvas, input.pointer);
        self.paint_edges(painter, canvas);
        self.paint_nodes(
            painter,
            ctx,
            canvas,
            NodePaintState {
                now: input.now,
                hovered_node: hover.node,
                doc_focused,
            },
        );

        if let Interaction::DraggingEdge {
            source,
            cursor,
            hover_target,
        } = &self.interaction
        {
            self.paint_edge_preview(painter, canvas, *source, *cursor, *hover_target);
        }

        self.paint_ports(painter, ctx, canvas, hover.node, hover.port);
        if let Some(buttons) = buttons {
            self.paint_action_buttons(painter, buttons, hover.action);
        }
    }

    fn paint_marquee(&self, painter: &Painter, canvas: Rect, pointer: Option<Pos2>) {
        let Interaction::Marquee(drag) = &self.interaction else {
            return;
        };
        let current = canvas::clamp_to_rect(pointer.unwrap_or(drag.start), canvas);
        let rect = Rect::from_two_pos(drag.start, current);
        if rect.width() <= 0.5 && rect.height() <= 0.5 {
            return;
        }
        painter.rect(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x00, 24),
            Stroke::new(1.5, ACCENT),
            StrokeKind::Inside,
        );
    }

    fn paint_edges(&self, painter: &Painter, canvas: Rect) {
        let zoom = self.view.zoom;
        let arrow_scale = zoom.clamp(0.72, 1.25);

        for edge in &self.diagram.edges {
            let (Some(from), Some(to)) = (self.diagram.node(edge.from), self.diagram.node(edge.to))
            else {
                continue;
            };
            let path = canvas::edge_path(
                self.node_screen_rect(canvas, from),
                self.node_screen_rect(canvas, to),
            );
            if !path.bounds().expand(24.0).intersects(canvas) {
                continue;
            }

            let active = self.selection.contains(&edge.from) || self.selection.contains(&edge.to);
            let color = if active { ACCENT } else { WHITE };
            let width = if active {
                (2.05 * zoom.sqrt()).clamp(1.6, 2.35)
            } else {
                (1.55 * zoom.sqrt()).clamp(1.25, 1.85)
            };
            let (arrow_len, arrow_half) = if active {
                (10.5 * arrow_scale, 4.8 * arrow_scale)
            } else {
                (9.4 * arrow_scale, 4.2 * arrow_scale)
            };
            canvas::paint_edge_path(painter, &path, color, width, arrow_len, arrow_half, false);
        }
    }

    fn paint_nodes(
        &self,
        painter: &Painter,
        ctx: &egui::Context,
        canvas: Rect,
        state: NodePaintState,
    ) {
        let NodePaintState {
            now,
            hovered_node,
            doc_focused,
        } = state;
        let zoom = self.view.zoom;
        let single_selection = self.selection.len() == 1;
        let target_id = match &self.interaction {
            Interaction::DraggingEdge { hover_target, .. } => *hover_target,
            _ => None,
        };

        for node in &self.diagram.nodes {
            let id = node.id;
            let rect = self.node_screen_rect(canvas, node);
            if !rect.expand(48.0).intersects(canvas) {
                continue;
            }

            let selected = self.selection.contains(&id);
            let is_single = selected && single_selection;
            let hovered = hovered_node == Some(id);
            let is_target = target_id == Some(id);
            let doc_open = self.doc_node == Some(id);

            let border = if selected || is_target {
                Stroke::new(2.0, ACCENT)
            } else if hovered {
                Stroke::new(2.0, WHITE)
            } else {
                Stroke::new(1.5, WHITE)
            };
            painter.rect(rect, CornerRadius::ZERO, BLACK, border, StrokeKind::Inside);

            if is_single || is_target {
                canvas::paint_corner_brackets(painter, rect.expand(6.0), 9.0, 1.6, ACCENT);
            }

            let index_color = if selected || is_target {
                ACCENT
            } else if hovered {
                WHITE
            } else {
                TEXT_MUTED
            };
            theme::paint_label(
                painter,
                pos2(rect.left(), rect.top() - 16.0),
                &format!("N{id:02}"),
                theme::font_mono_medium(9.2),
                index_color,
                0.8,
            );

            let layout = canvas::layout_node_text(ctx, node, doc_open, zoom);
            let text_color = if layout.placeholder {
                TEXT_FAINT
            } else {
                WHITE
            };
            let text_origin = rect.min + layout.origin;
            painter.galley(text_origin, layout.galley.clone(), text_color);

            if layout.has_note {
                let icon_center = pos2(rect.right() - 20.0 * zoom, rect.bottom() - 20.0 * zoom);
                let icon_size = (14.0 * zoom).clamp(9.5, 16.5);
                theme::paint_doc_icon(
                    painter,
                    icon_center,
                    icon_size,
                    if doc_open { ACCENT } else { TEXT_MUTED },
                );
            }

            let editing_here = is_single && !doc_focused && self.interaction.is_idle();
            if editing_here && canvas::caret_visible(now, self.caret_epoch) {
                self.paint_caret(painter, node, &layout, text_origin, zoom);
            }
        }
    }

    fn paint_caret(
        &self,
        painter: &Painter,
        node: &Node,
        layout: &canvas::NodeTextLayout,
        text_origin: Pos2,
        zoom: f32,
    ) {
        let cursor_rect = if layout.placeholder {
            Rect::from_min_size(Pos2::ZERO, layout.galley.size())
        } else {
            layout
                .galley
                .pos_from_cursor(CCursor::end_of_str(&node.content))
        };
        let x = text_origin.x + cursor_rect.min.x;
        let top = text_origin.y + cursor_rect.min.y + 3.0 * zoom;
        let bottom = text_origin.y + cursor_rect.max.y - 3.0 * zoom;
        let width = (1.9 * zoom.sqrt()).clamp(1.3, 2.3);

        painter.rect_filled(
            Rect::from_min_max(pos2(x, top), pos2(x + width, bottom)),
            CornerRadius::ZERO,
            ACCENT,
        );
    }

    fn paint_edge_preview(
        &self,
        painter: &Painter,
        canvas: Rect,
        source: NodeId,
        cursor: Pos2,
        hover_target: Option<NodeId>,
    ) {
        let Some(source_node) = self.diagram.node(source) else {
            return;
        };
        let source_rect = self.node_screen_rect(canvas, source_node);

        let (path, dashed) = if let Some(target) = hover_target {
            let Some(target_node) = self.diagram.node(target) else {
                return;
            };
            let target_rect = self.node_screen_rect(canvas, target_node);
            (canvas::edge_path(source_rect, target_rect), false)
        } else {
            match canvas::preview_path(source_rect, cursor) {
                Some(path) => (path, true),
                None => return,
            }
        };

        let scale = self.view.zoom.clamp(0.72, 1.25);
        canvas::paint_edge_path(
            painter,
            &path,
            ACCENT,
            2.0,
            10.6 * scale,
            4.8 * scale,
            dashed,
        );
    }

    fn paint_ports(
        &self,
        painter: &Painter,
        ctx: &egui::Context,
        canvas: Rect,
        hovered_node: Option<NodeId>,
        hovered_port: Option<NodeId>,
    ) {
        for node in &self.diagram.nodes {
            let id = node.id;
            let active = matches!(
                &self.interaction,
                Interaction::DraggingEdge { source, .. } if *source == id
            );
            let visible = active || (self.interaction.is_idle() && hovered_node == Some(id));
            let alpha = ctx.animate_bool_with_time(
                Id::unique(("track_port_visibility", id)),
                visible,
                0.10,
            );
            if alpha <= 0.015 {
                continue;
            }

            let center = self.node_screen_rect(canvas, node).right_center();
            let hot = active || hovered_port == Some(id);
            let ease = 1.0 - (1.0 - alpha).powi(3);
            let radius = 7.5 * (0.6 + 0.4 * ease);

            if hot {
                painter.circle_stroke(center, radius + 4.2 * ease, Stroke::new(1.2, ACCENT));
            }
            painter.circle(
                center,
                radius,
                if hot { WHITE } else { ACCENT },
                Stroke::new((1.6 * ease).max(1.0), WHITE),
            );
            if ease > 0.35 {
                theme::paint_plus_icon(painter, center, 6.6 * ease, BLACK, 1.8);
            }
        }
    }

    fn paint_action_buttons(
        &self,
        painter: &Painter,
        buttons: ActionButtons,
        hovered_action: Option<ActionKind>,
    ) {
        let pressed_kind = self
            .pressed_action
            .filter(|pressed| pressed.node == buttons.node)
            .map(|pressed| pressed.kind);

        for kind in ActionKind::ALL {
            let rect = buttons.rect_for(kind);
            let inverted = hovered_action == Some(kind) || pressed_kind == Some(kind);
            let doc_active = kind == ActionKind::Document && self.doc_node == Some(buttons.node);

            let (fill, icon_color) = if inverted {
                (WHITE, BLACK)
            } else if doc_active {
                (ACCENT, BLACK)
            } else {
                (BLACK, WHITE)
            };

            painter.rect(
                rect,
                CornerRadius::ZERO,
                fill,
                Stroke::new(1.5, WHITE),
                StrokeKind::Inside,
            );
            match kind {
                ActionKind::Document => {
                    theme::paint_doc_icon(painter, rect.center(), 16.0, icon_color);
                }
                ActionKind::Delete => {
                    theme::paint_x_icon(painter, rect.center(), 13.0, icon_color);
                }
            }
        }
    }

    fn attach_action_tooltips(&self, ui: &mut Ui, buttons: ActionButtons) {
        let doc_open = self.doc_node == Some(buttons.node);
        for kind in ActionKind::ALL {
            ui.interact(
                buttons.rect_for(kind),
                Id::unique(("track_action_tip", buttons.node, kind)),
                Sense::hover(),
            )
            .on_hover_text(kind.tooltip(doc_open));
        }
    }

    fn paint_context_hint(&self, painter: &Painter, canvas: Rect, doc_focused: bool) {
        let hint = if doc_focused {
            Some("DOCUMENT FOCUS // CLICK THE CANVAS TO RETURN TO NODES".to_owned())
        } else if self.selection.len() > 1 {
            Some(format!(
                "MULTI-SELECT // {} NODES - DRAG TO MOVE, DEL TO REMOVE",
                self.selection.len()
            ))
        } else if self.selection.len() == 1 {
            Some("EDIT // TYPE TO EDIT - DRAG TO MOVE - DRAG HANDLE TO CONNECT".to_owned())
        } else {
            None
        };
        let Some(text) = hint else {
            return;
        };

        let galley = painter.layout_job(theme::text_job(
            &text,
            theme::font_mono_medium(10.5),
            BLACK,
            f32::INFINITY,
            None,
            0.4,
            0,
        ));
        let height = 32.0;
        let pad_left = 10.0;
        let marker_size = 8.0;
        let marker_gap = 9.0;
        let pad_right = 12.0;
        let width = pad_left + marker_size + marker_gap + galley.size().x + pad_right;
        let bar = Rect::from_min_size(
            pos2(canvas.left() + 20.0, canvas.bottom() - 20.0 - height),
            vec2(width, height),
        );

        painter.rect(
            bar,
            CornerRadius::ZERO,
            WHITE,
            Stroke::new(1.0, WHITE),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_min_size(
                pos2(bar.left() + pad_left, bar.center().y - marker_size * 0.5),
                vec2(marker_size, marker_size),
            ),
            CornerRadius::ZERO,
            ACCENT,
        );
        painter.galley(
            pos2(
                bar.left() + pad_left + marker_size + marker_gap,
                bar.center().y - galley.size().y * 0.5,
            ),
            galley,
            BLACK,
        );
    }

    fn paint_zoom_indicator(&self, painter: &Painter, canvas: Rect) {
        if (self.view.zoom - 1.0).abs() < 0.005 {
            return;
        }
        let label = format!("ZOOM {}%", (self.view.zoom * 100.0).round() as i32);
        let galley = painter.layout_job(theme::text_job(
            &label,
            theme::font_mono_medium(10.0),
            BLACK,
            f32::INFINITY,
            None,
            0.4,
            0,
        ));
        let width = galley.size().x + 20.0;
        let height = 28.0;
        let bar = Rect::from_min_size(
            pos2(
                canvas.right() - 20.0 - width,
                canvas.bottom() - 20.0 - height,
            ),
            vec2(width, height),
        );

        painter.rect(
            bar,
            CornerRadius::ZERO,
            WHITE,
            Stroke::new(1.0, WHITE),
            StrokeKind::Inside,
        );
        painter.galley(
            pos2(
                bar.center().x - galley.size().x * 0.5,
                bar.center().y - galley.size().y * 0.5,
            ),
            galley,
            BLACK,
        );
    }

    fn cursor_icon(
        &self,
        input: &CanvasInput,
        pointer_in_canvas: Option<Pos2>,
        hover: HoverState,
    ) -> Option<CursorIcon> {
        match &self.interaction {
            Interaction::DraggingNodes(_) | Interaction::Panning { .. } => {
                Some(CursorIcon::Grabbing)
            }
            Interaction::DraggingEdge { .. } | Interaction::Marquee(_) => {
                Some(CursorIcon::Crosshair)
            }
            Interaction::PendingCanvas(_) => Some(CursorIcon::Default),
            Interaction::Idle => {
                pointer_in_canvas?;
                Some(if self.pressed_action.is_some() || hover.action.is_some() {
                    CursorIcon::PointingHand
                } else if input.space_down {
                    CursorIcon::Grab
                } else if hover.port.is_some() {
                    CursorIcon::Crosshair
                } else if hover.node.is_some() {
                    CursorIcon::Grab
                } else {
                    CursorIcon::Default
                })
            }
        }
    }
}

impl eframe::App for TrackApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

fn any_key_pressed(events: &[Event], keys: &[Key]) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            Event::Key { key, pressed: true, .. } if keys.contains(key)
        )
    })
}

/// Apply text-editing events to a single selected box label.
/// Returns `true` when the label changed.
fn apply_label_input(content: &mut String, events: &[Event]) -> bool {
    let mut changed = false;
    for event in events {
        match event {
            Event::Text(text) | Event::Paste(text) => {
                let clean = normalize_text(text);
                if !clean.is_empty() {
                    content.push_str(&clean);
                    changed = true;
                }
            }
            Event::Key {
                key: Key::Backspace,
                pressed: true,
                modifiers,
                ..
            } => {
                let whole_label = modifiers.command || modifiers.ctrl;
                if whole_label {
                    if !content.is_empty() {
                        content.clear();
                        changed = true;
                    }
                } else if content.pop().is_some() {
                    changed = true;
                }
            }
            Event::Key {
                key: Key::Enter,
                pressed: true,
                modifiers,
                ..
            } if !(modifiers.command || modifiers.ctrl) => {
                content.push('\n');
                changed = true;
            }
            _ => {}
        }
    }
    changed
}

fn normalize_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "    ")
        .chars()
        .filter(|ch| *ch == '\n' || !ch.is_control())
        .collect()
}

#[cfg(test)]
mod tests;
