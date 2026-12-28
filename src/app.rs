use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::text::CCursor;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Event, Frame, Id, Key, Layout, Margin,
    Painter, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
    Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::model::{Diagram, NODE_MIN_HEIGHT, NODE_WIDTH, Node, NodeId};
use crate::theme::{
    self, ACCENT, ACCENT_TINT, BORDER, CANVAS_BG, EDGE, EDGE_ACTIVE, FAINT, GRID_MAJOR, GRID_MINOR,
    INK, INK_SOFT, MUTED, PANEL_BG, SURFACE, TOPBAR_BG, TOPBAR_KEY_BG, TOPBAR_LINE, TOPBAR_MUTED,
};

// ---------------------------------------------------------------------------
// Geometry & layout constants
// ---------------------------------------------------------------------------

const TOPBAR_HEIGHT: f32 = 64.0;
const DOC_PANEL_WIDTH: f32 = 360.0;

const NODE_PAD_X: f32 = 20.0;
const NODE_PAD_TOP: f32 = 21.0;
const NODE_PAD_BOTTOM: f32 = 21.0;
const NODE_NOTE_RESERVE: f32 = 17.0;
const CONTENT_FONT_SIZE: f32 = 16.0;
const CONTENT_LINE_HEIGHT: f32 = 24.0;

const GRID_SPACING: f32 = 32.0;
const PORT_HIT_RADIUS: f32 = 12.0;

const ACTION_SIZE: f32 = 34.0;
const ACTION_GAP: f32 = 6.0;
const ACTION_GAP_ABOVE: f32 = 10.0;

const DRAG_THRESHOLD: f32 = 4.0;
const NODE_TOP_CLEARANCE: f32 = 56.0;
const DOUBLE_CLICK_DELAY: f64 = 0.40;
const DOUBLE_CLICK_DISTANCE: f32 = 6.0;
const MIN_ZOOM: f32 = 0.45;
const MAX_ZOOM: f32 = 2.0;

const DOC_INK: Color32 = INK;

// ---------------------------------------------------------------------------
// App state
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActionKind {
    Document,
    Delete,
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
        if self.doc.expand(2.0).contains(pos) {
            Some(ActionKind::Document)
        } else if self.delete.expand(2.0).contains(pos) {
            Some(ActionKind::Delete)
        } else {
            None
        }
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
enum Interaction {
    None,
    PendingCanvas {
        start: Pos2,
        base: BTreeSet<NodeId>,
    },
    Marquee {
        start: Pos2,
        base: BTreeSet<NodeId>,
    },
    DraggingNodes {
        press_origin: Pos2,
        origins: Vec<(NodeId, Pos2)>,
        clicked: NodeId,
        collapse_on_click: bool,
        moved: bool,
    },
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
    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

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
    last_canvas_click: Option<(f64, Pos2)>,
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
            interaction: Interaction::None,
            pressed_action: None,
            caret_epoch: 0.0,
            last_canvas_click: None,
            last_canvas_rect: None,
        }
    }
}

impl TrackApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_style(&cc.egui_ctx);
        Self::default()
    }

    // -----------------------------------------------------------------------
    // Top bar
    // -----------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, CornerRadius::ZERO, TOPBAR_BG);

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
            Color32::WHITE,
            1.6,
        );

        let divider_x = brand_rect.right() + 18.0;
        painter.line_segment(
            [
                pos2(divider_x, center_y - 11.0),
                pos2(divider_x, center_y + 11.0),
            ],
            Stroke::new(1.0, TOPBAR_LINE),
        );
        theme::paint_left_center(
            &painter,
            divider_x + 16.0,
            center_y,
            "UNTITLED BOARD",
            theme::font_mono(11.2),
            TOPBAR_MUTED,
            0.9,
        );

        self.paint_top_hints(ui, &painter, rect);
    }

    fn paint_top_hints(&self, ui: &Ui, painter: &Painter, rect: Rect) {
        let ctx = ui.ctx();
        let hints = [
            ("DOUBLE-CLICK", "ADD NODE"),
            ("DRAG", "SELECT"),
            ("SCROLL", "PAN"),
        ];
        let key_font = theme::font_mono_medium(9.8);
        let label_font = theme::font_mono(9.8);
        let key_tracking = 0.5;
        let label_tracking = 0.5;
        let key_h = 22.0;
        let key_pad = 7.0;
        let gap_key_label = 7.0;
        let gap_items = 20.0;

        let mut key_widths = Vec::with_capacity(hints.len());
        let mut label_widths = Vec::with_capacity(hints.len());
        for (key, label) in hints {
            key_widths.push(
                theme::measure_text(ctx, key, key_font.clone(), key_tracking) + key_pad * 2.0,
            );
            label_widths.push(theme::measure_text(
                ctx,
                label,
                label_font.clone(),
                label_tracking,
            ));
        }

        let total: f32 = key_widths
            .iter()
            .zip(label_widths.iter())
            .map(|(k, l)| k + gap_key_label + l)
            .sum::<f32>()
            + gap_items * (hints.len() as f32 - 1.0);

        let mut x = rect.right() - 24.0 - total;
        let center_y = rect.center().y;
        for (i, (key, label)) in hints.iter().enumerate() {
            let key_rect =
                Rect::from_min_size(pos2(x, center_y - key_h * 0.5), vec2(key_widths[i], key_h));
            painter.rect(
                key_rect,
                CornerRadius::ZERO,
                TOPBAR_KEY_BG,
                Stroke::new(1.0, TOPBAR_LINE),
                StrokeKind::Inside,
            );
            theme::paint_centered(
                painter,
                key_rect.center(),
                key,
                key_font.clone(),
                Color32::WHITE,
                key_tracking,
            );
            x += key_widths[i] + gap_key_label;
            theme::paint_left_center(
                painter,
                x,
                center_y,
                label,
                label_font.clone(),
                TOPBAR_MUTED,
                label_tracking,
            );
            x += label_widths[i] + gap_items;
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

        let clean_title = node
            .content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let has_title = !clean_title.is_empty();

        painter.rect_filled(rect, CornerRadius::ZERO, PANEL_BG);
        painter.line_segment(
            [
                pos2(rect.left(), rect.top()),
                pos2(rect.left(), rect.bottom()),
            ],
            Stroke::new(1.0, INK),
        );

        let left = rect.left() + 24.0;
        let content_width = rect.width() - 48.0;

        // Header
        let header_cy = rect.top() + 38.0;
        painter.rect_filled(
            Rect::from_min_size(pos2(left, header_cy - 4.0), vec2(8.0, 8.0)),
            CornerRadius::ZERO,
            ACCENT,
        );
        let doc_label = theme::paint_left_center(
            &painter,
            left + 17.0,
            header_cy,
            "DOCUMENT",
            theme::font_mono_bold(10.5),
            INK,
            1.4,
        );
        painter.line_segment(
            [
                pos2(doc_label.right() + 9.0, header_cy - 6.0),
                pos2(doc_label.right() + 9.0, header_cy + 6.0),
            ],
            Stroke::new(1.0, BORDER),
        );
        theme::paint_left_center(
            &painter,
            doc_label.right() + 17.0,
            header_cy,
            &format!("N{node_id:02}"),
            theme::font_mono_medium(10.5),
            MUTED,
            0.8,
        );

        let close_rect =
            Rect::from_center_size(pos2(rect.right() - 40.0, header_cy), vec2(30.0, 30.0));
        let close_resp = ui
            .interact(
                close_rect,
                Id::unique("track_document_close"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let close_hovered = close_resp.hovered();
        painter.rect(
            close_rect,
            CornerRadius::ZERO,
            if close_hovered { INK } else { SURFACE },
            Stroke::new(1.5, INK),
            StrokeKind::Inside,
        );
        theme::paint_x_icon(
            &painter,
            close_rect.center(),
            12.0,
            if close_hovered { Color32::WHITE } else { INK },
        );
        let close_clicked = close_resp.clicked();

        let line_one = rect.top() + 68.0;
        painter.line_segment(
            [pos2(rect.left(), line_one), pos2(rect.right(), line_one)],
            Stroke::new(1.0, INK),
        );

        // "Notes for" + the box label
        theme::paint_left_center(
            &painter,
            left,
            rect.top() + 92.0,
            "NOTES FOR",
            theme::font_mono_medium(9.8),
            MUTED,
            1.2,
        );

        let title_text = if has_title {
            clean_title.as_str()
        } else {
            "Untitled box"
        };
        let title_color = if has_title { INK } else { FAINT };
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

        let line_two = rect.top() + 170.0;
        painter.line_segment(
            [pos2(left, line_two), pos2(rect.right() - 24.0, line_two)],
            Stroke::new(1.0, BORDER),
        );

        // Plain-text editor
        let editor_rect = Rect::from_min_max(
            pos2(left, rect.top() + 194.0),
            pos2(rect.right() - 24.0, rect.bottom() - 62.0),
        );
        let editor_width = editor_rect.width().max(80.0);
        let editor_min_height = editor_rect.height().max(80.0);
        let focus_pending = self.doc_focus_pending;
        let text_font = theme::font_regular(15.5);
        let hint_font = theme::font_mono(11.8);
        let mut word_count = 0usize;

        if let Some(node) = self.diagram.node_mut(node_id) {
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
                                    .text_color(DOC_INK)
                                    .hint_text(
                                        RichText::new("// write notes, details, or context...")
                                            .font(hint_font.clone())
                                            .color(FAINT),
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
            word_count = node.note.split_whitespace().count();
        }

        self.doc_focus_pending = false;

        // Footer
        let footer_line = rect.bottom() - 50.0;
        painter.line_segment(
            [
                pos2(left, footer_line),
                pos2(rect.right() - 24.0, footer_line),
            ],
            Stroke::new(1.0, BORDER),
        );
        let footer_cy = rect.bottom() - 25.0;
        painter.rect_filled(
            Rect::from_center_size(pos2(left + 2.5, footer_cy), vec2(5.0, 5.0)),
            CornerRadius::ZERO,
            ACCENT,
        );
        theme::paint_left_center(
            &painter,
            left + 13.0,
            footer_cy,
            "PLAINTEXT",
            theme::font_mono_medium(9.8),
            MUTED,
            1.0,
        );
        painter.text(
            pos2(rect.right() - 24.0, footer_cy),
            Align2::RIGHT_CENTER,
            format!("WORDS {word_count:03}"),
            theme::font_mono_medium(9.8),
            INK_SOFT,
        );

        if close_clicked {
            ctx.memory_mut(|memory| memory.surrender_focus(editor_id));
            self.doc_node = None;
            self.doc_focus_pending = false;
            ctx.request_repaint();
        }
    }

    // -----------------------------------------------------------------------
    // Canvas: layout helpers
    // -----------------------------------------------------------------------

    fn world_to_screen(&self, canvas: Rect, pos: Pos2) -> Pos2 {
        canvas.min + self.view.pan + pos.to_vec2() * self.view.zoom
    }

    fn screen_to_world(&self, canvas: Rect, pos: Pos2) -> Pos2 {
        (((pos - canvas.min) - self.view.pan) / self.view.zoom).to_pos2()
    }

    fn node_screen_rect(&self, canvas: Rect, node: &Node) -> Rect {
        Rect::from_min_size(
            self.world_to_screen(canvas, node.pos),
            node.size * self.view.zoom,
        )
    }

    fn measure_nodes(&mut self, ctx: &egui::Context) {
        let zoom = self.view.zoom;
        let doc_node = self.doc_node;
        for node in &mut self.diagram.nodes {
            let layout = layout_node_text(ctx, node, doc_node == Some(node.id), zoom);
            node.size = vec2(NODE_WIDTH, layout.desired_height / zoom);
        }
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
        if self.selection.len() != 1 {
            return None;
        }
        let id = *self.selection.iter().next()?;
        let node = self.diagram.node(id)?;
        let node_rect = self.node_screen_rect(canvas, node);
        if !node_rect.expand(8.0).intersects(canvas) {
            // The selected box was panned out of view; don't leave floating buttons behind.
            return None;
        }

        let total = ACTION_SIZE * 2.0 + ACTION_GAP;
        let margin = 12.0;
        let min_left = canvas.left() + margin;
        let max_left = (canvas.right() - margin - total).max(min_left);
        let left = (node_rect.right() - total).clamp(min_left, max_left);
        let top = (node_rect.top() - ACTION_GAP_ABOVE - ACTION_SIZE).max(canvas.top() + 10.0);

        let doc = Rect::from_min_size(pos2(left, top), vec2(ACTION_SIZE, ACTION_SIZE));
        let delete = Rect::from_min_size(
            pos2(left + ACTION_SIZE + ACTION_GAP, top),
            vec2(ACTION_SIZE, ACTION_SIZE),
        );
        Some(ActionButtons {
            node: id,
            doc,
            delete,
        })
    }

    fn zoom_about(&mut self, canvas: Rect, cursor: Pos2, factor: f32) {
        let new_zoom = (self.view.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - self.view.zoom).abs() < 1e-5 {
            return;
        }
        let world = ((cursor - canvas.min) - self.view.pan) / self.view.zoom;
        self.view.pan = (cursor - canvas.min) - world * new_zoom;
        self.view.zoom = new_zoom;
    }

    // -----------------------------------------------------------------------
    // Canvas: interactions
    // -----------------------------------------------------------------------

    fn clear_doc_focus(&self, ctx: &egui::Context) {
        ctx.memory_mut(|memory| memory.surrender_focus(self.doc_editor_id));
    }

    fn begin_primary_press(&mut self, canvas: Rect, ctx: &egui::Context, pos: Pos2) {
        if ctx.input(|input| input.key_down(Key::Space)) {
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
                self.selection.clear();
                self.selection.insert(hit_id);
                self.diagram.bring_to_front(hit_id);
            }
            let origins: Vec<(NodeId, Pos2)> = self
                .selection
                .iter()
                .filter_map(|id| self.diagram.node(*id).map(|node| (*id, node.pos)))
                .collect();
            self.caret_epoch = ctx.input(|input| input.time);
            self.interaction = Interaction::DraggingNodes {
                press_origin: pos,
                origins,
                clicked: hit_id,
                collapse_on_click: in_multi,
                moved: false,
            };
            return;
        }

        let shift = ctx.input(|input| input.modifiers.shift);
        let base = if shift {
            self.selection.clone()
        } else {
            self.selection.clear();
            BTreeSet::new()
        };
        self.interaction = Interaction::PendingCanvas { start: pos, base };
    }

    fn create_node_at_screen(&mut self, canvas: Rect, at: Pos2, now: f64) {
        let zoom = self.view.zoom;
        let size_world = vec2(NODE_WIDTH, NODE_MIN_HEIGHT);
        let size_screen = size_world * zoom;
        let mut top_left = at - size_screen * 0.5;

        // Keep a little extra headroom above a freshly created box so the two
        // floating action buttons always fit above it when it gets selected.
        let pad_x = 14.0;
        let pad_top = NODE_TOP_CLEARANCE;
        let pad_bottom = 14.0;
        let min_x = canvas.left() + pad_x;
        let max_x = (canvas.right() - pad_x - size_screen.x).max(min_x);
        let min_y = canvas.top() + pad_top;
        let max_y = (canvas.bottom() - pad_bottom - size_screen.y).max(min_y);
        top_left.x = top_left.x.clamp(min_x, max_x);
        top_left.y = top_left.y.clamp(min_y, max_y);

        let world_pos = self.screen_to_world(canvas, top_left);
        let id = self.diagram.add_node(world_pos);
        self.selection.clear();
        self.selection.insert(id);
        self.caret_epoch = now;
        self.interaction = Interaction::None;
    }

    fn update_marquee_selection(
        &mut self,
        canvas: Rect,
        start: Pos2,
        current: Pos2,
        base: &BTreeSet<NodeId>,
    ) {
        let current = clamp_to_rect(current, canvas);
        let selection_rect = Rect::from_two_pos(start, current);
        let mut next = base.clone();
        for node in &self.diagram.nodes {
            if selection_rect.intersects(self.node_screen_rect(canvas, node)) {
                next.insert(node.id);
            }
        }
        self.selection = next;
    }

    #[allow(clippy::too_many_arguments)]
    fn update_interaction(
        &mut self,
        _ctx: &egui::Context,
        canvas: Rect,
        now: f64,
        pointer: Option<Pos2>,
        release_pos: Option<Pos2>,
        primary_down: bool,
        primary_released: bool,
        middle_down: bool,
        middle_released: bool,
    ) {
        let interaction = std::mem::replace(&mut self.interaction, Interaction::None);
        match interaction {
            Interaction::None => {}
            Interaction::PendingCanvas { start, base } => {
                let current = pointer.unwrap_or(start);
                if primary_released {
                    let released = release_pos.unwrap_or(current);
                    if released.distance(start) >= DRAG_THRESHOLD {
                        self.update_marquee_selection(canvas, start, released, &base);
                    } else if !canvas.contains(released) {
                        self.selection = base;
                    } else {
                        let is_double = self.last_canvas_click.is_some_and(|(time, pos)| {
                            now - time <= DOUBLE_CLICK_DELAY
                                && pos.distance(released) <= DOUBLE_CLICK_DISTANCE
                        });
                        if is_double {
                            self.last_canvas_click = None;
                            self.create_node_at_screen(canvas, start, now);
                        } else {
                            self.last_canvas_click = Some((now, released));
                            self.selection = base;
                        }
                    }
                } else if primary_down {
                    if current.distance(start) >= DRAG_THRESHOLD {
                        self.last_canvas_click = None;
                        self.update_marquee_selection(canvas, start, current, &base);
                        self.interaction = Interaction::Marquee { start, base };
                    } else {
                        self.interaction = Interaction::PendingCanvas { start, base };
                    }
                } else {
                    self.selection = base;
                }
            }
            Interaction::Marquee { start, base } => {
                let current = pointer.unwrap_or(start);
                if primary_released {
                    let released = release_pos.unwrap_or(current);
                    self.update_marquee_selection(canvas, start, released, &base);
                } else if primary_down {
                    self.update_marquee_selection(canvas, start, current, &base);
                    self.interaction = Interaction::Marquee { start, base };
                } else {
                    self.selection = base;
                }
            }
            Interaction::DraggingNodes {
                press_origin,
                origins,
                clicked,
                collapse_on_click,
                moved,
            } => {
                let current = pointer.unwrap_or(press_origin);
                let mut moved = moved;
                let delta_screen = current - press_origin;
                if !moved && delta_screen.length() >= DRAG_THRESHOLD {
                    moved = true;
                }
                if moved {
                    let mut delta_world = delta_screen / self.view.zoom;
                    // Do not let a dragged box (or group) slide up under the header,
                    // where the floating action buttons would have no room above it.
                    if let Some(min_origin_y) =
                        origins.iter().map(|(_, origin)| origin.y).reduce(f32::min)
                    {
                        let clearance_world = self
                            .screen_to_world(
                                canvas,
                                pos2(canvas.left(), canvas.top() + NODE_TOP_CLEARANCE),
                            )
                            .y;
                        if min_origin_y >= clearance_world - 0.01 {
                            let max_up = clearance_world - min_origin_y;
                            if delta_world.y < max_up {
                                delta_world.y = max_up;
                            }
                        }
                    }
                    for (id, origin) in &origins {
                        if let Some(node) = self.diagram.node_mut(*id) {
                            node.pos = *origin + delta_world;
                        }
                    }
                }

                if primary_released {
                    if !moved && collapse_on_click {
                        self.selection.clear();
                        self.selection.insert(clicked);
                    }
                } else if primary_down {
                    self.interaction = Interaction::DraggingNodes {
                        press_origin,
                        origins,
                        clicked,
                        collapse_on_click,
                        moved,
                    };
                } else if !moved && collapse_on_click {
                    self.selection.clear();
                    self.selection.insert(clicked);
                }
            }
            Interaction::DraggingEdge {
                source,
                cursor,
                hover_target: _,
            } => {
                let current = if primary_released {
                    release_pos.or(pointer).unwrap_or(cursor)
                } else {
                    pointer.unwrap_or(cursor)
                };

                if primary_released {
                    if let Some(target) = self.valid_edge_target(canvas, current, source) {
                        self.diagram.connect(source, target);
                    }
                } else if primary_down {
                    let hover_target = self.valid_edge_target(canvas, current, source);
                    self.interaction = Interaction::DraggingEdge {
                        source,
                        cursor: current,
                        hover_target,
                    };
                }
            }
            Interaction::Panning { button, mut last } => {
                let (down, released) = match button {
                    PanButton::Primary => (primary_down, primary_released),
                    PanButton::Middle => (middle_down, middle_released),
                };
                if (down || released)
                    && let Some(current) = pointer
                {
                    self.view.pan += current - last;
                    last = current;
                }
                if down && !released {
                    self.interaction = Interaction::Panning { button, last };
                }
            }
        }
    }

    fn trigger_action(&mut self, ctx: &egui::Context, kind: ActionKind, node: NodeId) {
        match kind {
            ActionKind::Document => {
                if self.doc_node == Some(node) {
                    ctx.memory_mut(|memory| memory.surrender_focus(self.doc_editor_id));
                    self.doc_node = None;
                    self.doc_focus_pending = false;
                } else {
                    self.doc_node = Some(node);
                    self.doc_focus_pending = true;
                }
                ctx.request_repaint();
            }
            ActionKind::Delete => {
                let mut ids = BTreeSet::new();
                ids.insert(node);
                self.delete_nodes(ctx, &ids);
            }
        }
    }

    fn delete_nodes(&mut self, ctx: &egui::Context, ids: &BTreeSet<NodeId>) {
        if !self.diagram.delete_nodes(ids) {
            return;
        }
        self.selection.retain(|id| !ids.contains(id));
        if let Some(doc_node) = self.doc_node
            && ids.contains(&doc_node)
        {
            ctx.memory_mut(|memory| memory.surrender_focus(self.doc_editor_id));
            self.doc_node = None;
            self.doc_focus_pending = false;
        }
        if let Interaction::DraggingEdge { source, .. } = self.interaction
            && ids.contains(&source)
        {
            self.interaction = Interaction::None;
        }
        if let Some(pressed) = self.pressed_action
            && ids.contains(&pressed.node)
        {
            self.pressed_action = None;
        }
        ctx.request_repaint();
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context, now: f64) {
        let typing_in_doc = self.doc_node.is_some()
            && (ctx.text_edit_focused()
                || ctx.memory(|memory| memory.has_focus(self.doc_editor_id)));
        if typing_in_doc {
            return;
        }

        let events = ctx.input(|input| input.events.clone());
        if events.is_empty() {
            return;
        }

        let escape_pressed = events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
            )
        });
        if escape_pressed {
            if matches!(self.interaction, Interaction::DraggingEdge { .. }) {
                self.interaction = Interaction::None;
                return;
            }
            if self.interaction.is_none() {
                self.selection.clear();
                self.pressed_action = None;
                return;
            }
        }

        if !self.interaction.is_none() {
            return;
        }

        if self.selection.len() > 1 {
            let delete_pressed = events.iter().any(|event| {
                matches!(
                    event,
                    Event::Key {
                        key: Key::Delete | Key::Backspace,
                        pressed: true,
                        ..
                    }
                )
            });
            if delete_pressed {
                let ids = self.selection.clone();
                self.delete_nodes(ctx, &ids);
            }
            return;
        }

        let Some(&id) = self.selection.iter().next() else {
            return;
        };

        let mut changed = false;
        if let Some(node) = self.diagram.node_mut(id) {
            for event in &events {
                match event {
                    Event::Text(text) => {
                        let clean = normalize_text(text);
                        if !clean.is_empty() {
                            node.content.push_str(&clean);
                            changed = true;
                        }
                    }
                    Event::Paste(text) => {
                        let clean = normalize_text(text);
                        if !clean.is_empty() {
                            node.content.push_str(&clean);
                            changed = true;
                        }
                    }
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => match key {
                        Key::Backspace => {
                            if modifiers.command || modifiers.ctrl {
                                if !node.content.is_empty() {
                                    node.content.clear();
                                    changed = true;
                                }
                            } else if node.content.pop().is_some() {
                                changed = true;
                            }
                        }
                        Key::Enter if !(modifiers.command || modifiers.ctrl) => {
                            node.content.push('\n');
                            changed = true;
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }

        if changed {
            self.caret_epoch = now;
        }
    }

    // -----------------------------------------------------------------------
    // Canvas: main UI pass
    // -----------------------------------------------------------------------

    fn canvas_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let canvas = ui.max_rect();
        let painter = ui.painter_at(canvas);

        // If the document sidebar just opened, the canvas got narrower. Nudge the
        // view so that the selected box (which owns the button that was clicked)
        // remains visible instead of sliding underneath the sidebar.
        if let Some(previous) = self.last_canvas_rect
            && canvas.right() < previous.right() - 0.5
            && self.interaction.is_none()
            && self.selection.len() == 1
            && let Some(id) = self.selection.iter().next().copied()
            && let Some(node) = self.diagram.node(id)
        {
            let rect = self.node_screen_rect(canvas, node);
            let margin = 28.0;
            let overflow = rect.right() - (canvas.right() - margin);
            if overflow > 0.0 {
                self.view.pan.x -= overflow;
            }
            let rect = self.node_screen_rect(canvas, node);
            if rect.left() < canvas.left() + margin {
                self.view.pan.x += (canvas.left() + margin) - rect.left();
            }
        }
        self.last_canvas_rect = Some(canvas);

        let now = ctx.input(|input| input.time);
        let pointer = ctx.input(|input| input.pointer.latest_pos());
        let primary_pressed = ctx.input(|input| input.pointer.primary_pressed());
        let primary_released = ctx.input(|input| input.pointer.primary_released());
        let primary_down = ctx.input(|input| input.pointer.primary_down());
        let press_pos = ctx.input(|input| {
            if input.pointer.primary_pressed() {
                input
                    .pointer
                    .press_origin()
                    .or_else(|| input.pointer.latest_pos())
            } else {
                None
            }
        });
        let release_pos = ctx.input(|input| {
            if input.pointer.primary_released() {
                input.pointer.latest_pos()
            } else {
                None
            }
        });
        let middle_pressed = ctx.input(|input| input.pointer.button_pressed(PointerButton::Middle));
        let middle_down = ctx.input(|input| input.pointer.button_down(PointerButton::Middle));
        let middle_released =
            ctx.input(|input| input.pointer.button_released(PointerButton::Middle));

        // Natural trackpad / wheel pan and pinch / modifier-wheel zoom.
        if self.interaction.is_none()
            && let Some(pos) = pointer.filter(|pos| canvas.contains(*pos))
        {
            let (scroll, zoom_delta) =
                ctx.input(|input| (input.smooth_scroll_delta, input.zoom_delta()));
            if (zoom_delta - 1.0).abs() > 0.001 {
                self.zoom_about(canvas, pos, zoom_delta);
            }
            if scroll != Vec2::ZERO {
                self.view.pan += scroll;
            }
        }

        // Command/Ctrl+0 restores the default view.
        if ctx.input(|input| input.modifiers.command && input.key_pressed(Key::Num0)) {
            self.view = View::default();
        }

        self.measure_nodes(&ctx);

        let action_before = self.action_buttons(canvas);

        // --- Primary button press -----------------------------------------
        if primary_pressed {
            self.pressed_action = None;
            if let Some(pos) = press_pos.filter(|pos| canvas.contains(*pos)) {
                self.clear_doc_focus(&ctx);
                let mut consumed = false;
                if let Some(buttons) = action_before
                    && let Some(kind) = buttons.hit(pos)
                {
                    self.last_canvas_click = None;
                    self.pressed_action = Some(PressedAction {
                        kind,
                        node: buttons.node,
                        rect: buttons.rect_for(kind),
                    });
                    self.interaction = Interaction::None;
                    consumed = true;
                }
                if !consumed {
                    self.begin_primary_press(canvas, &ctx, pos);
                }
            } else {
                self.last_canvas_click = None;
            }
        }

        // --- Middle button panning ----------------------------------------
        if middle_pressed && let Some(pos) = pointer.filter(|pos| canvas.contains(*pos)) {
            let on_buttons = action_before.is_some_and(|buttons| buttons.hit(pos).is_some());
            if !on_buttons
                && self.pressed_action.is_none()
                && (self.interaction.is_none()
                    || matches!(self.interaction, Interaction::Panning { .. }))
            {
                self.last_canvas_click = None;
                self.clear_doc_focus(&ctx);
                self.interaction = Interaction::Panning {
                    button: PanButton::Middle,
                    last: pos,
                };
            }
        }

        // --- Action button release ----------------------------------------
        if primary_released && let Some(pressed) = self.pressed_action.take() {
            let released = release_pos.or(pointer);
            if let Some(pos) = released
                && pressed.rect.contains(pos)
            {
                self.trigger_action(&ctx, pressed.kind, pressed.node);
            }
        }

        // --- Advance active pointer interaction ---------------------------
        self.update_interaction(
            &ctx,
            canvas,
            now,
            pointer,
            release_pos,
            primary_down,
            primary_released,
            middle_down,
            middle_released,
        );

        // --- Keyboard ------------------------------------------------------
        self.handle_keyboard(&ctx, now);

        // Layout may have changed (new node, edited label, zoom reset, ...).
        self.measure_nodes(&ctx);

        if let Some(doc_node) = self.doc_node
            && !self.diagram.has_node(doc_node)
        {
            self.doc_node = None;
            self.doc_focus_pending = false;
        }

        // --- Final hover / UI state for painting ---------------------------
        let doc_focused = self.doc_node.is_some()
            && (ctx.text_edit_focused()
                || ctx.memory(|memory| memory.has_focus(self.doc_editor_id)));

        let buttons_final = self.action_buttons(canvas);
        let suppress_actions = matches!(
            self.interaction,
            Interaction::Marquee { .. } | Interaction::DraggingEdge { .. }
        );
        let buttons_for_paint = if suppress_actions {
            None
        } else {
            buttons_final
        };

        let pointer_in_canvas = pointer.filter(|pos| canvas.contains(*pos));
        let hovered_action = if self.interaction.is_none() {
            pointer_in_canvas.and_then(|pos| buttons_for_paint.and_then(|buttons| buttons.hit(pos)))
        } else {
            None
        };

        let hovered_node = if self.interaction.is_none() && hovered_action.is_none() {
            pointer_in_canvas.and_then(|pos| self.node_at_with_port(canvas, pos))
        } else {
            None
        };
        let hovered_port = if self.interaction.is_none() && hovered_action.is_none() {
            pointer_in_canvas.and_then(|pos| self.port_hit(canvas, pos))
        } else {
            None
        };

        // --- Paint ---------------------------------------------------------
        painter.rect_filled(canvas, CornerRadius::ZERO, CANVAS_BG);
        paint_grid(&painter, canvas, &self.view);

        if self.diagram.nodes.is_empty() {
            paint_empty_state(&painter, canvas);
        }

        // The rubber-band sits under the boxes so selected cards stay crisp.
        if let Interaction::Marquee { start, .. } = &self.interaction {
            let current = clamp_to_rect(pointer.unwrap_or(*start), canvas);
            let rect = Rect::from_two_pos(*start, current);
            if rect.width() > 0.5 || rect.height() > 0.5 {
                painter.rect(
                    rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x00, 14),
                    Stroke::new(1.5, ACCENT),
                    StrokeKind::Inside,
                );
            }
        }

        self.paint_edges(&painter, canvas);
        self.paint_nodes(&painter, &ctx, canvas, now, hovered_node, doc_focused);

        if let Interaction::DraggingEdge {
            source,
            cursor,
            hover_target,
        } = &self.interaction
        {
            self.paint_edge_preview(&painter, canvas, *source, *cursor, *hover_target);
        }

        self.paint_ports(&painter, &ctx, canvas, hovered_node, hovered_port);
        if let Some(buttons) = buttons_for_paint {
            self.paint_action_buttons(&painter, buttons, hovered_action);

            // Lightweight hover hints for the two icon-only buttons.
            for kind in [ActionKind::Document, ActionKind::Delete] {
                let tip = match kind {
                    ActionKind::Document => {
                        if self.doc_node == Some(buttons.node) {
                            "Close document"
                        } else {
                            "Open document"
                        }
                    }
                    ActionKind::Delete => "Delete box",
                };
                let key = match kind {
                    ActionKind::Document => 0_u8,
                    ActionKind::Delete => 1_u8,
                };
                ui.interact(
                    buttons.rect_for(kind),
                    Id::unique(("track_action_tip", buttons.node, key)),
                    Sense::hover(),
                )
                .on_hover_text(tip);
            }
        }

        self.paint_context_hint(&painter, canvas, doc_focused);
        self.paint_zoom_indicator(&painter, canvas);

        // --- Cursor --------------------------------------------------------
        match &self.interaction {
            Interaction::DraggingNodes { .. } | Interaction::Panning { .. } => {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            Interaction::DraggingEdge { .. } | Interaction::Marquee { .. } => {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
            Interaction::PendingCanvas { .. } => {
                ctx.set_cursor_icon(CursorIcon::Default);
            }
            Interaction::None => {
                if pointer_in_canvas.is_some() {
                    let icon = if self.pressed_action.is_some() || hovered_action.is_some() {
                        CursorIcon::PointingHand
                    } else if ctx.input(|input| input.key_down(Key::Space)) {
                        CursorIcon::Grab
                    } else if hovered_port.is_some() {
                        CursorIcon::Crosshair
                    } else if hovered_node.is_some() {
                        CursorIcon::Grab
                    } else {
                        CursorIcon::Default
                    };
                    ctx.set_cursor_icon(icon);
                }
            }
        }

        // Keep the custom caret (and hover animations) alive.
        if self.selection.len() == 1 && !doc_focused && self.interaction.is_none() {
            ctx.request_repaint_after(Duration::from_millis(70));
        }
    }

    // -----------------------------------------------------------------------
    // Canvas: painting
    // -----------------------------------------------------------------------

    fn paint_edges(&self, painter: &Painter, canvas: Rect) {
        let zoom = self.view.zoom;
        let arrow_scale = zoom.clamp(0.72, 1.25);

        for edge in &self.diagram.edges {
            let (Some(from), Some(to)) = (self.diagram.node(edge.from), self.diagram.node(edge.to))
            else {
                continue;
            };
            let from_rect = self.node_screen_rect(canvas, from);
            let to_rect = self.node_screen_rect(canvas, to);
            let path = edge_path(from_rect, to_rect);
            if !path.bounds().expand(24.0).intersects(canvas) {
                continue;
            }

            let active = self.selection.contains(&edge.from) || self.selection.contains(&edge.to);
            let color = if active { EDGE_ACTIVE } else { EDGE };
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
            paint_edge_path(painter, &path, color, width, arrow_len, arrow_half, false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_nodes(
        &self,
        painter: &Painter,
        ctx: &egui::Context,
        canvas: Rect,
        now: f64,
        hovered_node: Option<NodeId>,
        doc_focused: bool,
    ) {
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

            let fill = if is_target { ACCENT_TINT } else { SURFACE };
            let border = if selected || is_target {
                Stroke::new(2.0, ACCENT)
            } else if hovered {
                Stroke::new(2.0, INK)
            } else {
                Stroke::new(1.5, INK)
            };
            painter.rect(rect, CornerRadius::ZERO, fill, border, StrokeKind::Inside);

            // Technical corner brackets mark the primary selection / drop target.
            if is_single || is_target {
                paint_corner_brackets(painter, rect.expand(6.0), 9.0, 1.6, ACCENT);
            }

            // Small monospaced index just above the top-left corner.
            let index_color = if selected || is_target {
                ACCENT
            } else if hovered {
                INK
            } else {
                MUTED
            };
            theme::paint_label(
                painter,
                pos2(rect.left(), rect.top() - 16.0),
                &format!("N{id:02}"),
                theme::font_mono_medium(9.2),
                index_color,
                0.8,
            );

            let layout = layout_node_text(ctx, node, doc_open, zoom);
            let text_color = if layout.placeholder { FAINT } else { INK };
            let text_origin = rect.min + layout.origin;
            painter.galley(text_origin, layout.galley.clone(), text_color);

            if layout.has_note {
                let icon_center = pos2(rect.right() - 20.0 * zoom, rect.bottom() - 20.0 * zoom);
                let icon_size = (14.0 * zoom).clamp(9.5, 16.5);
                theme::paint_doc_icon(
                    painter,
                    icon_center,
                    icon_size,
                    if doc_open { ACCENT } else { MUTED },
                );
            }

            let editing_here = is_single && !doc_focused && self.interaction.is_none();
            if editing_here && caret_visible(now, self.caret_epoch) {
                let cursor_rect = if layout.placeholder {
                    Rect::from_min_size(Pos2::ZERO, layout.galley.size())
                } else {
                    layout
                        .galley
                        .pos_from_cursor(CCursor::end_of_str(&node.content))
                };
                let caret_x = text_origin.x + cursor_rect.min.x;
                let caret_top = text_origin.y + cursor_rect.min.y + 3.0 * zoom;
                let caret_bottom = text_origin.y + cursor_rect.max.y - 3.0 * zoom;
                let caret_width = (1.9 * zoom.sqrt()).clamp(1.3, 2.3);
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(caret_x, caret_top),
                        pos2(caret_x + caret_width, caret_bottom),
                    ),
                    CornerRadius::ZERO,
                    ACCENT,
                );
            }
        }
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
        let zoom = self.view.zoom;

        let (path, dashed) = if let Some(target) = hover_target {
            let Some(target_node) = self.diagram.node(target) else {
                return;
            };
            let target_rect = self.node_screen_rect(canvas, target_node);
            (edge_path(source_rect, target_rect), false)
        } else {
            match preview_path(source_rect, cursor) {
                Some(path) => (path, true),
                None => return,
            }
        };

        let scale = zoom.clamp(0.72, 1.25);
        paint_edge_path(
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
            let visible = active || (self.interaction.is_none() && hovered_node == Some(id));
            let t = ctx.animate_bool_with_time(
                Id::unique(("track_port_visibility", id)),
                visible,
                0.10,
            );
            if t <= 0.015 {
                continue;
            }

            let rect = self.node_screen_rect(canvas, node);
            let center = rect.right_center();
            let hot = active || hovered_port == Some(id);
            let ease = 1.0 - (1.0 - t).powi(3);
            let radius = 7.5 * (0.6 + 0.4 * ease);

            if hot {
                painter.circle_stroke(center, radius + 4.2 * ease, Stroke::new(1.2, ACCENT));
            }

            painter.circle(
                center,
                radius,
                if hot { INK } else { ACCENT },
                Stroke::new((1.6 * ease).max(1.0), INK),
            );
            if ease > 0.35 {
                theme::paint_plus_icon(
                    painter,
                    center,
                    6.6 * ease,
                    if hot { ACCENT } else { Color32::WHITE },
                    1.8,
                );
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

        for kind in [ActionKind::Document, ActionKind::Delete] {
            let rect = buttons.rect_for(kind);
            let center = rect.center();
            let hovered = hovered_action == Some(kind);
            let pressed = pressed_kind == Some(kind);
            let doc_active = kind == ActionKind::Document && self.doc_node == Some(buttons.node);
            let is_delete = kind == ActionKind::Delete;

            let (fill, border, icon_color) = if is_delete {
                if hovered || pressed {
                    (INK, INK, ACCENT)
                } else {
                    (SURFACE, INK, INK)
                }
            } else if doc_active {
                if hovered || pressed {
                    (INK, INK, ACCENT)
                } else {
                    (ACCENT, INK, INK)
                }
            } else if hovered || pressed {
                (INK, INK, Color32::WHITE)
            } else {
                (SURFACE, INK, INK)
            };

            painter.rect(
                rect,
                CornerRadius::ZERO,
                fill,
                Stroke::new(1.5, border),
                StrokeKind::Inside,
            );

            match kind {
                ActionKind::Document => {
                    theme::paint_doc_icon(painter, center, 16.0, icon_color);
                }
                ActionKind::Delete => {
                    theme::paint_x_icon(painter, center, 13.0, icon_color);
                }
            }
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

        let font = theme::font_mono_medium(10.5);
        let galley = painter.layout_job(theme::text_job(
            &text,
            font,
            Color32::WHITE,
            f32::INFINITY,
            None,
            0.4,
            0,
        ));
        let height = 32.0;
        let pad_left = 10.0;
        let icon_size = 8.0;
        let icon_gap = 9.0;
        let pad_right = 12.0;
        let width = pad_left + icon_size + icon_gap + galley.size().x + pad_right;
        let bar = Rect::from_min_size(
            pos2(canvas.left() + 20.0, canvas.bottom() - 20.0 - height),
            vec2(width, height),
        );

        painter.rect(
            bar,
            CornerRadius::ZERO,
            INK,
            Stroke::new(1.0, INK),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_min_size(
                pos2(bar.left() + pad_left, bar.center().y - icon_size * 0.5),
                vec2(icon_size, icon_size),
            ),
            CornerRadius::ZERO,
            ACCENT,
        );
        painter.galley(
            pos2(
                bar.left() + pad_left + icon_size + icon_gap,
                bar.center().y - galley.size().y * 0.5,
            ),
            galley,
            Color32::WHITE,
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
            Color32::WHITE,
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
            INK,
            Stroke::new(1.0, INK),
            StrokeKind::Inside,
        );
        painter.galley(
            pos2(
                bar.center().x - galley.size().x * 0.5,
                bar.center().y - galley.size().y * 0.5,
            ),
            galley,
            Color32::WHITE,
        );
    }
}

impl eframe::App for TrackApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl TrackApp {
    /// Build the whole application UI into the given root `Ui`.
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        if let Some(doc_node) = self.doc_node
            && !self.diagram.has_node(doc_node)
        {
            self.doc_node = None;
            self.doc_focus_pending = false;
        }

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

        egui::CentralPanel::no_frame().show(ui, |ui| {
            self.canvas_ui(ui);
        });
    }
}

// ---------------------------------------------------------------------------
// Node text layout
// ---------------------------------------------------------------------------

struct NodeTextLayout {
    galley: Arc<egui::Galley>,
    origin: Vec2,
    desired_height: f32,
    placeholder: bool,
    has_note: bool,
}

fn layout_node_text(ctx: &egui::Context, node: &Node, doc_open: bool, zoom: f32) -> NodeTextLayout {
    let placeholder = node.content.is_empty();
    let has_note = !node.note.is_empty() || doc_open;
    let (text, font, color) = if placeholder {
        (
            "Untitled",
            theme::font_regular(CONTENT_FONT_SIZE * zoom),
            FAINT,
        )
    } else {
        (
            node.content.as_str(),
            theme::font_medium(CONTENT_FONT_SIZE * zoom),
            INK,
        )
    };

    let wrap_width = (NODE_WIDTH - 2.0 * NODE_PAD_X) * zoom;
    let job = theme::text_job(
        text,
        font,
        color,
        wrap_width,
        Some(CONTENT_LINE_HEIGHT * zoom),
        0.0,
        0,
    );
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let galley_height = galley.size().y;

    let top = NODE_PAD_TOP * zoom;
    // A single line of text sits well above the document badge in the corner, so
    // only multi-line labels need extra bottom room for it. This keeps the label
    // completely still when an empty document is opened on a simple box.
    let note_needs_reserve = has_note && galley_height > CONTENT_LINE_HEIGHT * zoom * 1.4;
    let bottom = (NODE_PAD_BOTTOM
        + if note_needs_reserve {
            NODE_NOTE_RESERVE
        } else {
            0.0
        })
        * zoom;
    let desired_height = (galley_height + top + bottom).max(NODE_MIN_HEIGHT * zoom);
    let available = desired_height - top - bottom;
    let origin = vec2(
        NODE_PAD_X * zoom,
        top + ((available - galley_height).max(0.0)) * 0.5,
    );

    NodeTextLayout {
        galley,
        origin,
        desired_height,
        placeholder,
        has_note,
    }
}

fn caret_visible(now: f64, epoch: f64) -> bool {
    let elapsed = (now - epoch).max(0.0);
    if elapsed < 0.55 {
        return true;
    }
    let phase = (elapsed - 0.55) % 1.05;
    phase < 0.52
}

fn normalize_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "    ")
        .chars()
        .filter(|ch| *ch == '\n' || !ch.is_control())
        .collect()
}

fn clamp_to_rect(pos: Pos2, rect: Rect) -> Pos2 {
    pos2(
        pos.x.clamp(rect.left(), rect.right()),
        pos.y.clamp(rect.top(), rect.bottom()),
    )
}

// ---------------------------------------------------------------------------
// Orthogonal wireframe edges
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct EdgePath {
    points: Vec<Pos2>,
}

impl EdgePath {
    fn bounds(&self) -> Rect {
        let Some(&first) = self.points.first() else {
            return Rect::NOTHING;
        };
        let mut bounds = Rect::from_min_max(first, first);
        for &point in self.points.iter().skip(1) {
            bounds = bounds.union(Rect::from_min_max(point, point));
        }
        bounds
    }

    fn end_dir(&self) -> Vec2 {
        if self.points.len() < 2 {
            return vec2(1.0, 0.0);
        }
        let tip = self.points[self.points.len() - 1];
        for &previous in self.points[..self.points.len() - 1].iter().rev() {
            let delta = tip - previous;
            let length = delta.length();
            if length > 1e-3 {
                return delta / length;
            }
        }
        vec2(1.0, 0.0)
    }

    fn trimmed_end(&self, amount: f32) -> Vec<Pos2> {
        let mut points = self.points.clone();
        if points.len() < 2 {
            return points;
        }
        let last_index = points.len() - 1;
        let tip = points[last_index];
        let previous = points[last_index - 1];
        let delta = tip - previous;
        let length = delta.length();
        if length > 1e-3 {
            let dir = delta / length;
            points[last_index] = tip - dir * amount.min(length * 0.82);
        } else {
            points.pop();
        }
        points
    }
}

/// Collapse duplicate and collinear points so every path is a clean run of
/// horizontal and vertical segments.
fn simplify_edge_path(points: Vec<Pos2>) -> EdgePath {
    let mut deduped: Vec<Pos2> = Vec::with_capacity(points.len());
    for point in points {
        if deduped
            .last()
            .is_none_or(|last: &Pos2| last.distance(point) > 0.4)
        {
            deduped.push(point);
        }
    }

    let mut simplified: Vec<Pos2> = Vec::with_capacity(deduped.len());
    for point in deduped {
        while simplified.len() >= 2 {
            let a = simplified[simplified.len() - 2];
            let b = simplified[simplified.len() - 1];
            let same_x = (a.x - b.x).abs() < 0.01 && (b.x - point.x).abs() < 0.01;
            let same_y = (a.y - b.y).abs() < 0.01 && (b.y - point.y).abs() < 0.01;
            if same_x || same_y {
                simplified.pop();
            } else {
                break;
            }
        }
        simplified.push(point);
    }

    EdgePath { points: simplified }
}

fn edge_path(source: Rect, target: Rect) -> EdgePath {
    let source_center = source.center();
    let target_center = target.center();
    let dx = target_center.x - source_center.x;
    let dy = target_center.y - source_center.y;

    if dx.abs() >= dy.abs() * 0.85 {
        let (start, end) = if dx >= 0.0 {
            (
                pos2(source.right(), source_center.y),
                pos2(target.left(), target_center.y),
            )
        } else {
            (
                pos2(source.left(), source_center.y),
                pos2(target.right(), target_center.y),
            )
        };
        let mid_x = (start.x + end.x) * 0.5;
        simplify_edge_path(vec![start, pos2(mid_x, start.y), pos2(mid_x, end.y), end])
    } else {
        let (start, end) = if dy >= 0.0 {
            (
                pos2(source_center.x, source.bottom()),
                pos2(target_center.x, target.top()),
            )
        } else {
            (
                pos2(source_center.x, source.top()),
                pos2(target_center.x, target.bottom()),
            )
        };
        let mid_y = (start.y + end.y) * 0.5;
        simplify_edge_path(vec![start, pos2(start.x, mid_y), pos2(end.x, mid_y), end])
    }
}

fn preview_path(source: Rect, cursor: Pos2) -> Option<EdgePath> {
    let start = pos2(source.right(), source.center().y);
    let delta = cursor - start;
    if delta.length() < 8.0 {
        return None;
    }

    let path = if delta.x >= 0.0 && delta.x.abs() >= delta.y.abs() * 0.85 {
        let mid_x = start.x + delta.x * 0.5;
        vec![start, pos2(mid_x, start.y), pos2(mid_x, cursor.y), cursor]
    } else {
        let stub = 26.0;
        vec![
            start,
            pos2(start.x + stub, start.y),
            pos2(start.x + stub, cursor.y),
            cursor,
        ]
    };
    Some(simplify_edge_path(path))
}

fn paint_edge_path(
    painter: &Painter,
    path: &EdgePath,
    color: Color32,
    width: f32,
    arrow_len: f32,
    arrow_half: f32,
    dashed: bool,
) {
    if path.points.len() < 2 {
        return;
    }
    let dir = path.end_dir();
    let normal = vec2(-dir.y, dir.x);
    let tip = path.points[path.points.len() - 1];

    let stroke_points = path.trimmed_end(arrow_len * 0.72);
    if dashed {
        for segment in stroke_points.windows(2) {
            paint_dashed_segment(painter, segment[0], segment[1], color, width);
        }
    } else if stroke_points.len() >= 2 {
        painter.add(egui::Shape::line(stroke_points, Stroke::new(width, color)));
    }

    let base = tip - dir * arrow_len;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, base + normal * arrow_half, base - normal * arrow_half],
        color,
        Stroke::NONE,
    ));
}

fn paint_dashed_segment(painter: &Painter, from: Pos2, to: Pos2, color: Color32, width: f32) {
    let delta = to - from;
    let length = delta.length();
    if length < 1e-3 {
        return;
    }
    let dir = delta / length;
    let dash = 6.0;
    let gap = 4.5;
    let mut cursor = 0.0;
    while cursor < length {
        let end = (cursor + dash).min(length);
        painter.line_segment(
            [from + dir * cursor, from + dir * end],
            Stroke::new(width, color),
        );
        cursor += dash + gap;
    }
}

/// L-shaped registration brackets at the four corners of `rect`.
fn paint_corner_brackets(painter: &Painter, rect: Rect, length: f32, width: f32, color: Color32) {
    let stroke = Stroke::new(width, color);
    let l = rect.left();
    let r = rect.right();
    let t = rect.top();
    let b = rect.bottom();

    for (corner, horizontal, vertical) in [
        (pos2(l, t), pos2(l + length, t), pos2(l, t + length)),
        (pos2(r, t), pos2(r - length, t), pos2(r, t + length)),
        (pos2(l, b), pos2(l + length, b), pos2(l, b - length)),
        (pos2(r, b), pos2(r - length, b), pos2(r, b - length)),
    ] {
        painter.line_segment([corner, horizontal], stroke);
        painter.line_segment([corner, vertical], stroke);
    }
}

// ---------------------------------------------------------------------------
// Background, empty state, factory helpers
// ---------------------------------------------------------------------------

fn paint_grid(painter: &Painter, canvas: Rect, view: &View) {
    let mut spacing = GRID_SPACING * view.zoom;
    while spacing < 20.0 {
        spacing *= 2.0;
    }
    let origin = canvas.min + view.pan;
    let first_kx = ((canvas.left() - origin.x) / spacing).ceil() as i64;
    let last_kx = ((canvas.right() - origin.x) / spacing).floor() as i64;
    let first_ky = ((canvas.top() - origin.y) / spacing).ceil() as i64;
    let last_ky = ((canvas.bottom() - origin.y) / spacing).floor() as i64;

    for ky in first_ky..=last_ky {
        for kx in first_kx..=last_kx {
            let point = origin + vec2(kx as f32 * spacing, ky as f32 * spacing);
            let major = kx.rem_euclid(4) == 0 && ky.rem_euclid(4) == 0;
            let arm = if major { 4.2 } else { 2.4 };
            let color = if major { GRID_MAJOR } else { GRID_MINOR };
            let stroke = Stroke::new(if major { 1.25 } else { 1.0 }, color);
            painter.line_segment([point - vec2(arm, 0.0), point + vec2(arm, 0.0)], stroke);
            painter.line_segment([point - vec2(0.0, arm), point + vec2(0.0, arm)], stroke);
        }
    }
}

fn paint_empty_state(painter: &Painter, canvas: Rect) {
    let center_x = canvas.center().x;
    let top = canvas.center().y - 110.0;
    let origin = pos2(center_x, top + 62.0);

    let a = Rect::from_min_size(origin + vec2(-170.0, -2.0), vec2(124.0, 68.0));
    let b = Rect::from_min_size(origin + vec2(46.0, -56.0), vec2(124.0, 68.0));
    let frame = Rect::from_min_max(origin + vec2(-194.0, -80.0), origin + vec2(194.0, 86.0));

    // Registration frame with corner brackets and center ticks.
    paint_corner_brackets(painter, frame, 10.0, 1.25, GRID_MAJOR);
    for point in [origin + vec2(0.0, -80.0), origin + vec2(0.0, 86.0)] {
        let stroke = Stroke::new(1.0, GRID_MAJOR);
        painter.line_segment([point - vec2(4.0, 0.0), point + vec2(4.0, 0.0)], stroke);
        painter.line_segment([point - vec2(0.0, 4.0), point + vec2(0.0, 4.0)], stroke);
    }

    // Two wireframe boxes
    painter.rect(
        a,
        CornerRadius::ZERO,
        SURFACE,
        Stroke::new(1.5, INK),
        StrokeKind::Inside,
    );
    painter.rect(
        b,
        CornerRadius::ZERO,
        SURFACE,
        Stroke::new(1.5, INK),
        StrokeKind::Inside,
    );
    theme::paint_label(
        painter,
        pos2(a.left(), a.top() - 15.0),
        "N01",
        theme::font_mono_medium(9.2),
        MUTED,
        0.8,
    );
    theme::paint_label(
        painter,
        pos2(b.left(), b.top() - 15.0),
        "N02",
        theme::font_mono_medium(9.2),
        MUTED,
        0.8,
    );
    painter.text(
        pos2(a.left() + 18.0, a.center().y),
        Align2::LEFT_CENTER,
        "Start here",
        theme::font_medium(15.5),
        INK,
    );
    painter.text(
        pos2(b.left() + 18.0, b.center().y),
        Align2::LEFT_CENTER,
        "Next step",
        theme::font_medium(15.5),
        INK,
    );

    // Orthogonal orange arrow from the first box's handle to the second box.
    let start = pos2(a.right(), a.center().y);
    let end = pos2(b.left(), b.center().y);
    let mid_x = (start.x + end.x) * 0.5;
    let path = simplify_edge_path(vec![start, pos2(mid_x, start.y), pos2(mid_x, end.y), end]);
    paint_edge_path(painter, &path, ACCENT, 2.0, 9.8, 4.5, false);

    painter.circle(start, 7.5, ACCENT, Stroke::new(1.5, INK));
    theme::paint_plus_icon(painter, start, 6.6, Color32::WHITE, 1.8);

    // Copy
    theme::paint_centered(
        painter,
        pos2(center_x, top + 178.0),
        "START WITH A BOX.",
        theme::font_semibold(28.0),
        INK,
        0.8,
    );
    theme::paint_centered(
        painter,
        pos2(center_x, top + 212.0),
        "DOUBLE-CLICK ANYWHERE TO PLACE YOUR FIRST NODE",
        theme::font_mono_medium(10.8),
        INK_SOFT,
        0.5,
    );
    theme::paint_centered(
        painter,
        pos2(center_x, top + 235.0),
        "THEN HOVER A BOX AND DRAG THE ORANGE HANDLE TO CONNECT",
        theme::font_mono(10.0),
        MUTED,
        0.3,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Edge;
    use eframe::egui::{Modifiers, RawInput};

    const SCREEN: Vec2 = Vec2::new(1360.0, 860.0);

    struct Harness {
        ctx: egui::Context,
        app: TrackApp,
        pointer: Pos2,
        time: f64,
        modifiers: Modifiers,
        key_modifiers: Modifiers,
    }

    impl Harness {
        fn new() -> Self {
            let ctx = egui::Context::default();
            theme::install_style(&ctx);
            let mut harness = Self {
                ctx,
                app: TrackApp::default(),
                pointer: Pos2::ZERO,
                time: 1.0,
                modifiers: Modifiers::default(),
                key_modifiers: Modifiers::default(),
            };
            harness.idle();
            harness.idle();
            harness
        }

        fn canvas(&self) -> Rect {
            self.app.last_canvas_rect.expect("canvas has been laid out")
        }

        fn idle(&mut self) {
            self.frame(Vec::new());
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.02;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                time: Some(self.time),
                predicted_dt: 0.02,
                focused: true,
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(raw, |ui| app.show(ui));
            output.textures_delta.clear();
        }

        fn pointer_moved(&mut self, pos: Pos2) {
            self.pointer = pos;
            self.frame(vec![Event::PointerMoved(pos)]);
        }

        fn pointer_event(&mut self, pos: Pos2, pressed: bool) -> Event {
            self.pointer = pos;
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: self.modifiers,
            }
        }

        fn press_at(&mut self, pos: Pos2) {
            self.pointer_moved(pos);
            let event = self.pointer_event(pos, true);
            self.frame(vec![event]);
        }

        fn release_at(&mut self, pos: Pos2) {
            let event = self.pointer_event(pos, false);
            self.frame(vec![event]);
        }

        fn click_at(&mut self, pos: Pos2) {
            self.press_at(pos);
            self.release_at(pos);
        }

        fn double_click_at(&mut self, pos: Pos2) {
            self.pointer_moved(pos);
            let press = self.pointer_event(pos, true);
            self.frame(vec![press]);
            let release = self.pointer_event(pos, false);
            self.frame(vec![release]);
            let press = self.pointer_event(pos, true);
            self.frame(vec![press]);
            let release = self.pointer_event(pos, false);
            self.frame(vec![release]);
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.pointer_moved(from);
            let event = self.pointer_event(from, true);
            self.frame(vec![event]);
            let steps = 6;
            for step in 1..=steps {
                let t = step as f32 / steps as f32;
                let pos = from + (to - from) * t;
                self.pointer = pos;
                self.frame(vec![Event::PointerMoved(pos)]);
            }
            self.release_at(to);
        }

        fn node_center(&self, id: NodeId) -> Pos2 {
            let canvas = self.canvas();
            let node = self.app.diagram.node(id).expect("node exists");
            self.app.node_screen_rect(canvas, node).center()
        }

        fn node_rect(&self, id: NodeId) -> Rect {
            let canvas = self.canvas();
            let node = self.app.diagram.node(id).expect("node exists");
            self.app.node_screen_rect(canvas, node)
        }

        fn drag_edge(&mut self, from: NodeId, onto: Pos2) {
            let port = self.node_rect(from).right_center();
            self.pointer_moved(port);
            let press = self.pointer_event(port, true);
            self.frame(vec![press]);
            let steps = 6;
            for step in 1..=steps {
                let t = step as f32 / steps as f32;
                let pos = port + (onto - port) * t;
                self.pointer = pos;
                self.frame(vec![Event::PointerMoved(pos)]);
            }
            self.release_at(onto);
        }

        fn type_text(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.to_owned())]);
        }

        fn key(&mut self, key: Key) {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: self.key_modifiers,
            }]);
        }

        fn set_modifiers(&mut self, modifiers: Modifiers) {
            self.modifiers = modifiers;
            self.key_modifiers = modifiers;
            self.frame(vec![Event::ModifiersChanged(modifiers)]);
        }
    }

    fn only_node(app: &TrackApp) -> NodeId {
        assert_eq!(app.diagram.nodes.len(), 1);
        app.diagram.nodes[0].id
    }

    fn selected_id(app: &TrackApp) -> NodeId {
        assert_eq!(app.selection.len(), 1);
        *app.selection.iter().next().unwrap()
    }

    #[test]
    fn double_click_creates_a_box_and_typing_edits_it() {
        let mut h = Harness::new();
        assert!(h.app.diagram.nodes.is_empty());

        h.double_click_at(pos2(500.0, 320.0));
        let id = only_node(&h.app);
        assert_eq!(
            h.app.selection.iter().copied().collect::<Vec<_>>(),
            vec![id]
        );
        assert!(h.app.diagram.node(id).unwrap().content.is_empty());
        assert_eq!(h.node_rect(id).center().distance(pos2(500.0, 320.0)), 0.0);

        h.type_text("Ship it");
        h.idle();
        assert_eq!(h.app.diagram.node(id).unwrap().content, "Ship it");

        h.key(Key::Backspace);
        assert_eq!(h.app.diagram.node(id).unwrap().content, "Ship i");

        h.key(Key::Enter);
        h.type_text("v2");
        h.idle();
        let node = h.app.diagram.node(id).unwrap();
        assert_eq!(node.content, "Ship i\nv2");
        assert!(node.size.y > NODE_MIN_HEIGHT);

        // Delete is reserved for multi-selection; it never eats a box while typing.
        h.key(Key::Delete);
        assert!(h.app.diagram.has_node(id));
        assert_eq!(h.app.diagram.node(id).unwrap().content, "Ship i\nv2");

        // A second double click creates another box and selects it.
        h.double_click_at(pos2(820.0, 480.0));
        assert_eq!(h.app.diagram.nodes.len(), 2);
        let second = selected_id(&h.app);
        assert_ne!(second, id);
        assert_eq!(
            h.app.selection.iter().copied().collect::<Vec<_>>(),
            vec![second]
        );
    }

    #[test]
    fn single_click_selects_and_actions_open_document_and_delete() {
        let mut h = Harness::new();
        h.double_click_at(pos2(420.0, 300.0));
        let a = only_node(&h.app);
        h.double_click_at(pos2(840.0, 420.0));
        let b = selected_id(&h.app);
        assert_ne!(a, b);

        // Clicking A selects only A and reveals its two action buttons.
        h.click_at(pos2(420.0, 300.0));
        assert_eq!(h.app.selection.iter().copied().collect::<Vec<_>>(), vec![a]);
        let buttons = h
            .app
            .action_buttons(h.canvas())
            .expect("single selection has actions");
        assert_eq!(buttons.node, a);
        assert!(buttons.doc.center().y < h.node_rect(a).top());
        assert!(buttons.delete.center().y < h.node_rect(a).top());
        assert!(buttons.delete.center().x > buttons.doc.center().x);

        // Pressing "open document" opens the sidebar for A.
        let canvas_before = h.canvas();
        h.click_at(buttons.doc.center());
        assert_eq!(h.app.doc_node, Some(a));
        h.idle();
        h.idle();
        assert!(h.canvas().right() < canvas_before.right() - 300.0);
        assert!(!h.app.doc_focus_pending);

        // The document editor receives typing; the box label stays unchanged.
        h.type_text("Plain text notes for A");
        h.idle();
        assert_eq!(
            h.app.diagram.node(a).unwrap().note,
            "Plain text notes for A"
        );
        assert!(h.app.diagram.node(a).unwrap().content.is_empty());

        // Close the sidebar with its X button.
        let canvas_with_sidebar = h.canvas();
        let panel_right = canvas_with_sidebar.right() + DOC_PANEL_WIDTH;
        let close_center = pos2(panel_right - 40.0, TOPBAR_HEIGHT + 38.0);
        h.click_at(close_center);
        h.idle();
        h.idle();
        assert_eq!(h.app.doc_node, None);
        assert!((h.canvas().right() - canvas_before.right()).abs() < 0.5);

        // The X button above the selected box removes it and its document.
        h.click_at(pos2(420.0, 300.0));
        let buttons = h.app.action_buttons(h.canvas()).unwrap();
        h.click_at(buttons.doc.center());
        h.idle();
        h.idle();
        assert_eq!(h.app.doc_node, Some(a));
        let buttons = h.app.action_buttons(h.canvas()).unwrap();
        h.click_at(buttons.delete.center());
        h.idle();
        assert!(!h.app.diagram.has_node(a));
        assert!(h.app.diagram.has_node(b));
        assert_eq!(h.app.doc_node, None);
        assert!(h.app.selection.is_empty());
        assert!(h.app.action_buttons(h.canvas()).is_none());
    }

    #[test]
    fn dragging_from_port_creates_directed_edges_only_on_valid_targets() {
        let mut h = Harness::new();
        h.double_click_at(pos2(330.0, 320.0));
        let a = selected_id(&h.app);
        h.double_click_at(pos2(760.0, 320.0));
        let b = selected_id(&h.app);
        assert_ne!(a, b);

        // Drag from A's hover handle onto B.
        h.drag_edge(a, h.node_center(b));
        assert_eq!(h.app.diagram.edges, vec![Edge { from: a, to: b }]);

        // Duplicate edges are rejected.
        h.drag_edge(a, h.node_center(b));
        assert_eq!(h.app.diagram.edges.len(), 1);

        // Dropping on empty canvas creates nothing.
        h.drag_edge(a, pos2(1000.0, 700.0));
        assert_eq!(h.app.diagram.edges.len(), 1);

        // Self connections are rejected.
        h.drag_edge(a, h.node_center(a));
        assert_eq!(h.app.diagram.edges.len(), 1);

        // The reverse direction is allowed.
        h.drag_edge(b, h.node_center(a));
        assert_eq!(
            h.app.diagram.edges,
            vec![Edge { from: a, to: b }, Edge { from: b, to: a }]
        );
    }

    #[test]
    fn deleting_a_box_removes_adjacent_edges() {
        let mut h = Harness::new();
        h.double_click_at(pos2(320.0, 260.0));
        let a = selected_id(&h.app);
        h.double_click_at(pos2(720.0, 260.0));
        let b = selected_id(&h.app);
        h.double_click_at(pos2(720.0, 560.0));
        let c = selected_id(&h.app);
        assert_eq!([a, b, c].into_iter().collect::<BTreeSet<_>>().len(), 3);

        h.drag_edge(a, h.node_center(b));
        h.drag_edge(a, h.node_center(c));
        h.drag_edge(b, h.node_center(c));
        assert_eq!(h.app.diagram.edges.len(), 3);

        h.click_at(pos2(320.0, 260.0));
        let buttons = h.app.action_buttons(h.canvas()).unwrap();
        h.click_at(buttons.delete.center());
        assert_eq!(h.app.diagram.nodes.len(), 2);
        assert_eq!(h.app.diagram.edges, vec![Edge { from: b, to: c }]);
        assert!(!h.app.diagram.has_node(a));
    }

    #[test]
    fn marquee_selects_multiple_drag_moves_group_and_delete_removes_them() {
        let mut h = Harness::new();
        h.double_click_at(pos2(320.0, 280.0));
        let a = selected_id(&h.app);
        h.double_click_at(pos2(620.0, 320.0));
        let b = selected_id(&h.app);
        h.double_click_at(pos2(960.0, 650.0));
        let c = selected_id(&h.app);
        assert_eq!([a, b, c].into_iter().collect::<BTreeSet<_>>().len(), 3);
        let c_pos = h.app.diagram.node(c).unwrap().pos;

        // Clear selection, then rubber-band across A and B only.
        h.click_at(pos2(100.0, 700.0));
        assert!(h.app.selection.is_empty());
        h.drag(pos2(160.0, 150.0), pos2(800.0, 450.0));
        assert_eq!(
            h.app.selection.iter().copied().collect::<Vec<_>>(),
            vec![a, b]
        );
        // Multiple selection never shows the single-box action buttons.
        assert!(h.app.action_buttons(h.canvas()).is_none());

        // Dragging one highlighted box moves every highlighted box.
        let a_start = h.app.diagram.node(a).unwrap().pos;
        let b_start = h.app.diagram.node(b).unwrap().pos;
        let from = h.node_center(a);
        let to = from + vec2(110.0, 85.0);
        h.drag(from, to);
        let a_now = h.app.diagram.node(a).unwrap().pos;
        let b_now = h.app.diagram.node(b).unwrap().pos;
        assert!((a_now - a_start - vec2(110.0, 85.0)).length() < 0.01);
        assert!((b_now - b_start - vec2(110.0, 85.0)).length() < 0.01);
        assert_eq!(h.app.diagram.node(c).unwrap().pos, c_pos);
        assert_eq!(
            h.app.selection.iter().copied().collect::<Vec<_>>(),
            vec![a, b]
        );

        // A click without movement on one member collapses to a single selection.
        let a_center = h.node_center(a);
        h.click_at(a_center);
        assert_eq!(h.app.selection.iter().copied().collect::<Vec<_>>(), vec![a]);
        assert!(h.app.action_buttons(h.canvas()).is_some());

        // Select the pair again and press Delete.
        let c_center = h.node_center(c);
        h.click_at(pos2(100.0, 700.0));
        h.drag(pos2(170.0, 160.0), pos2(870.0, 520.0));
        assert_eq!(
            h.app.selection.iter().copied().collect::<Vec<_>>(),
            vec![a, b]
        );
        h.key(Key::Delete);
        h.idle();
        assert_eq!(h.app.diagram.nodes.len(), 1);
        assert!(h.app.diagram.has_node(c));
        assert!(h.app.selection.is_empty());
        assert!(h.app.diagram.edges.is_empty());
        let _ = c_center;
    }

    #[test]
    fn shift_rubber_band_adds_to_the_current_selection() {
        let mut h = Harness::new();
        h.double_click_at(pos2(320.0, 280.0));
        let a = selected_id(&h.app);
        h.double_click_at(pos2(620.0, 320.0));
        let b = selected_id(&h.app);
        h.double_click_at(pos2(960.0, 650.0));
        let c = selected_id(&h.app);

        h.click_at(h.node_center(a));
        assert_eq!(h.app.selection.iter().copied().collect::<Vec<_>>(), vec![a]);

        h.set_modifiers(Modifiers::SHIFT);
        h.drag(pos2(500.0, 150.0), pos2(820.0, 450.0));
        h.set_modifiers(Modifiers::NONE);
        assert_eq!(
            h.app.selection.iter().copied().collect::<Vec<_>>(),
            vec![a, b]
        );
        assert!(!h.app.selection.contains(&c));
    }

    #[test]
    fn clicking_empty_canvas_clears_selection_and_escape_cancels_edge_drag() {
        let mut h = Harness::new();
        h.double_click_at(pos2(420.0, 320.0));
        let a = only_node(&h.app);
        assert_eq!(h.app.selection.len(), 1);

        h.click_at(pos2(900.0, 650.0));
        assert!(h.app.selection.is_empty());

        h.click_at(pos2(420.0, 320.0));
        let port = h.node_rect(a).right_center();
        h.pointer_moved(port);
        let press = h.pointer_event(port, true);
        h.frame(vec![press]);
        let mid = port + vec2(160.0, 40.0);
        h.pointer = mid;
        h.frame(vec![Event::PointerMoved(mid)]);
        assert!(matches!(
            h.app.interaction,
            Interaction::DraggingEdge { .. }
        ));
        h.key(Key::Escape);
        assert!(h.app.interaction.is_none());
        h.release_at(mid);
        assert!(h.app.diagram.edges.is_empty());

        // Escape also clears a normal selection.
        h.click_at(pos2(420.0, 320.0));
        assert_eq!(h.app.selection.len(), 1);
        h.key(Key::Escape);
        assert!(h.app.selection.is_empty());
    }

    #[test]
    fn new_box_near_top_leaves_room_for_action_buttons() {
        let mut h = Harness::new();
        let canvas = h.canvas();
        h.double_click_at(pos2(500.0, canvas.top() + 8.0));
        let id = only_node(&h.app);
        let rect = h.node_rect(id);
        assert!(rect.top() >= canvas.top() + 56.0 - 0.01);
        let buttons = h.app.action_buttons(canvas).unwrap();
        assert!(buttons.doc.bottom() < rect.top());
        assert!(buttons.delete.bottom() < rect.top());
        assert!(canvas.contains(buttons.doc.center()));
        assert!(canvas.contains(buttons.delete.center()));
    }

    #[test]
    fn dragging_a_box_to_the_top_keeps_room_for_its_buttons() {
        let mut h = Harness::new();
        h.double_click_at(pos2(500.0, 420.0));
        let id = only_node(&h.app);
        let canvas = h.canvas();
        let from = h.node_center(id);
        h.drag(from, pos2(from.x, canvas.top() + 2.0));
        let rect = h.node_rect(id);
        assert!(rect.top() >= canvas.top() + NODE_TOP_CLEARANCE - 0.01);
        let buttons = h.app.action_buttons(canvas).unwrap();
        assert!(buttons.doc.bottom() < rect.top());
        assert!(buttons.delete.bottom() < rect.top());
    }

    #[test]
    fn clicking_the_canvas_returns_typing_from_document_to_the_box() {
        let mut h = Harness::new();
        h.double_click_at(pos2(420.0, 320.0));
        let id = only_node(&h.app);
        h.type_text("Box");
        h.idle();
        assert_eq!(h.app.diagram.node(id).unwrap().content, "Box");

        let buttons = h.app.action_buttons(h.canvas()).unwrap();
        h.click_at(buttons.doc.center());
        h.idle();
        h.idle();
        h.type_text("Doc");
        h.idle();
        assert_eq!(h.app.diagram.node(id).unwrap().note, "Doc");

        // Clicking the highlighted box takes keyboard focus back to its label.
        let center = h.node_center(id);
        h.click_at(center);
        h.type_text("!");
        h.idle();
        assert_eq!(h.app.diagram.node(id).unwrap().content, "Box!");
        assert_eq!(h.app.diagram.node(id).unwrap().note, "Doc");
    }

    #[test]
    fn clicking_empty_space_inside_a_box_starts_selection_not_marquee() {
        let mut h = Harness::new();
        h.double_click_at(pos2(500.0, 320.0));
        let id = only_node(&h.app);
        h.type_text("Hello");
        h.idle();
        let pos = h.app.diagram.node(id).unwrap().pos;

        // Pressing and wiggling less than the drag threshold keeps the box put.
        let center = h.node_center(id);
        h.click_at(center);
        assert_eq!(h.app.diagram.node(id).unwrap().pos, pos);
        assert_eq!(
            h.app.selection.iter().copied().collect::<Vec<_>>(),
            vec![id]
        );
    }
}
