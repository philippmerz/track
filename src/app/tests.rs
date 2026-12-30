use super::*;
use crate::model::{Edge, NODE_MIN_HEIGHT};
use eframe::egui::{Event, Modifiers, RawInput};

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
        theme::install(&ctx);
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
    assert!(h.app.interaction.is_idle());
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
