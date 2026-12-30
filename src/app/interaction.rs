//! Pointer and keyboard interaction for the canvas.

use std::collections::BTreeSet;

use eframe::egui::{self, Event, Key, Pos2, Rect, Vec2, pos2, vec2};

use super::{
    ActionButtons, ActionKind, CanvasClick, CanvasInput, Interaction, MarqueeDrag,
    NODE_TOP_CLEARANCE, NodeDrag, PanButton, PressedAction, TrackApp,
};
use crate::canvas;
use crate::model::{NODE_MIN_HEIGHT, NODE_WIDTH, NodeId};

const DRAG_THRESHOLD: f32 = 4.0;
const DOUBLE_CLICK_DELAY: f64 = 0.40;
const DOUBLE_CLICK_DISTANCE: f32 = 6.0;

impl TrackApp {
    // -----------------------------------------------------------------------
    // Pointer input
    // -----------------------------------------------------------------------

    pub(super) fn process_pointer_input(
        &mut self,
        ctx: &egui::Context,
        canvas: Rect,
        input: &CanvasInput,
    ) {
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

    pub(super) fn handle_keyboard(&mut self, ctx: &egui::Context, now: f64) {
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
