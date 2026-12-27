use std::collections::BTreeSet;

use eframe::egui::{Pos2, Vec2, vec2};

pub type NodeId = u64;

/// Fixed logical width of every box on the board.
pub const NODE_WIDTH: f32 = 220.0;
/// Minimum logical height of a box. Boxes grow downwards when their label wraps.
pub const NODE_MIN_HEIGHT: f32 = 86.0;

#[derive(Clone, Debug)]
pub struct Node {
    pub id: NodeId,
    /// Top-left corner in world space.
    pub pos: Pos2,
    /// Computed size in world space. Updated by the view whenever the label or zoom changes.
    pub size: Vec2,
    /// The editable label shown inside the box.
    pub content: String,
    /// The plain-text document attached to this box.
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: NodeId,
    pub to: NodeId,
}

/// The document model: boxes, directed edges and the document attached to each box.
#[derive(Debug, Default)]
pub struct Diagram {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    next_id: NodeId,
}

impl Diagram {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, pos: Pos2) -> NodeId {
        self.next_id += 1;
        let id = self.next_id;
        self.nodes.push(Node {
            id,
            pos,
            size: vec2(NODE_WIDTH, NODE_MIN_HEIGHT),
            content: String::new(),
            note: String::new(),
        });
        id
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|node| node.id == id)
    }

    pub fn has_node(&self, id: NodeId) -> bool {
        self.node(id).is_some()
    }

    pub fn has_edge(&self, from: NodeId, to: NodeId) -> bool {
        self.edges
            .iter()
            .any(|edge| edge.from == from && edge.to == to)
    }

    /// Add a directed edge. Self-loops, missing boxes and duplicate edges are rejected.
    pub fn connect(&mut self, from: NodeId, to: NodeId) -> bool {
        if from == to || !self.has_node(from) || !self.has_node(to) || self.has_edge(from, to) {
            return false;
        }
        self.edges.push(Edge { from, to });
        true
    }

    /// Remove boxes together with every edge touching them.
    pub fn delete_nodes(&mut self, ids: &BTreeSet<NodeId>) -> bool {
        if ids.is_empty() {
            return false;
        }
        let before = self.nodes.len();
        self.nodes.retain(|node| !ids.contains(&node.id));
        let removed_any = self.nodes.len() != before;
        self.edges
            .retain(|edge| !ids.contains(&edge.from) && !ids.contains(&edge.to));
        removed_any
    }

    /// Move a box to the end of the draw order so that it sits on top of overlapping boxes.
    pub fn bring_to_front(&mut self, id: NodeId) -> bool {
        let Some(index) = self.nodes.iter().position(|node| node.id == id) else {
            return false;
        };
        if index + 1 == self.nodes.len() {
            return false;
        }
        let node = self.nodes.remove(index);
        self.nodes.push(node);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn ids(values: &[NodeId]) -> BTreeSet<NodeId> {
        values.iter().copied().collect()
    }

    #[test]
    fn new_nodes_are_empty_and_have_distinct_ids() {
        let mut diagram = Diagram::new();
        let a = diagram.add_node(pos2(10.0, 20.0));
        let b = diagram.add_node(pos2(30.0, 40.0));

        assert_ne!(a, b);
        assert_eq!(diagram.nodes.len(), 2);
        assert!(diagram.node(a).unwrap().content.is_empty());
        assert!(diagram.node(a).unwrap().note.is_empty());
        assert_eq!(
            diagram.node(a).unwrap().size,
            vec2(NODE_WIDTH, NODE_MIN_HEIGHT)
        );
    }

    #[test]
    fn connect_rejects_self_missing_and_duplicate_edges() {
        let mut diagram = Diagram::new();
        let a = diagram.add_node(pos2(0.0, 0.0));
        let b = diagram.add_node(pos2(300.0, 0.0));

        assert!(!diagram.connect(a, a));
        assert!(!diagram.connect(a, 999));
        assert!(diagram.connect(a, b));
        assert!(!diagram.connect(a, b));
        assert!(diagram.connect(b, a));
        assert_eq!(diagram.edges.len(), 2);
    }

    #[test]
    fn deleting_nodes_removes_adjacent_edges_only() {
        let mut diagram = Diagram::new();
        let a = diagram.add_node(pos2(0.0, 0.0));
        let b = diagram.add_node(pos2(100.0, 0.0));
        let c = diagram.add_node(pos2(200.0, 0.0));
        assert!(diagram.connect(a, b));
        assert!(diagram.connect(b, c));
        assert!(diagram.connect(a, c));

        assert!(diagram.delete_nodes(&ids(&[b])));
        assert_eq!(diagram.nodes.len(), 2);
        assert_eq!(diagram.edges, vec![Edge { from: a, to: c }]);
        assert!(!diagram.delete_nodes(&ids(&[b])));
    }

    #[test]
    fn deleting_multiple_nodes_and_all_edges() {
        let mut diagram = Diagram::new();
        let a = diagram.add_node(pos2(0.0, 0.0));
        let b = diagram.add_node(pos2(100.0, 0.0));
        assert!(diagram.connect(a, b));
        assert!(diagram.delete_nodes(&ids(&[a, b])));
        assert!(diagram.nodes.is_empty());
        assert!(diagram.edges.is_empty());
    }

    #[test]
    fn bring_to_front_moves_last_drawn_node() {
        let mut diagram = Diagram::new();
        let a = diagram.add_node(pos2(0.0, 0.0));
        let b = diagram.add_node(pos2(100.0, 0.0));
        assert!(!diagram.bring_to_front(b));
        assert!(diagram.bring_to_front(a));
        let order: Vec<NodeId> = diagram.nodes.iter().map(|node| node.id).collect();
        assert_eq!(order, vec![b, a]);
    }
}
