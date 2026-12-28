//! Pure canvas rendering and geometry helpers.
//!
//! Nothing in this module touches app state: callers pass screen-space
//! rectangles, positions and zoom, and get back geometry or painted shapes.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2,
};

use crate::model::{NODE_MIN_HEIGHT, NODE_WIDTH, Node};
use crate::theme::{
    self, ACCENT, BLACK, GRID_MAJOR, GRID_MINOR, TEXT_FAINT, TEXT_MUTED, TEXT_SECONDARY, WHITE,
};

const GRID_SPACING: f32 = 32.0;

const NODE_PAD_X: f32 = 20.0;
const NODE_PAD_TOP: f32 = 21.0;
const NODE_PAD_BOTTOM: f32 = 21.0;
const NODE_NOTE_RESERVE: f32 = 17.0;
const CONTENT_FONT_SIZE: f32 = 16.0;
const CONTENT_LINE_HEIGHT: f32 = 24.0;

// ---------------------------------------------------------------------------
// Node text layout
// ---------------------------------------------------------------------------

pub(crate) struct NodeTextLayout {
    pub(crate) galley: Arc<egui::Galley>,
    pub(crate) origin: Vec2,
    pub(crate) desired_height: f32,
    pub(crate) placeholder: bool,
    pub(crate) has_note: bool,
}

pub(crate) fn layout_node_text(
    ctx: &egui::Context,
    node: &Node,
    doc_open: bool,
    zoom: f32,
) -> NodeTextLayout {
    let placeholder = node.content.is_empty();
    let has_note = !node.note.is_empty() || doc_open;
    let (text, font, color) = if placeholder {
        (
            "Untitled",
            theme::font_regular(CONTENT_FONT_SIZE * zoom),
            TEXT_FAINT,
        )
    } else {
        (
            node.content.as_str(),
            theme::font_medium(CONTENT_FONT_SIZE * zoom),
            WHITE,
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
    // A single line sits well above the corner document badge, so only
    // multi-line labels need extra bottom room for it.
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

pub(crate) fn caret_visible(now: f64, epoch: f64) -> bool {
    let elapsed = (now - epoch).max(0.0);
    if elapsed < 0.55 {
        return true;
    }
    let phase = (elapsed - 0.55) % 1.05;
    phase < 0.52
}

pub(crate) fn clamp_to_rect(pos: Pos2, rect: Rect) -> Pos2 {
    pos2(
        pos.x.clamp(rect.left(), rect.right()),
        pos.y.clamp(rect.top(), rect.bottom()),
    )
}

// ---------------------------------------------------------------------------
// Orthogonal wireframe edges
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(crate) struct EdgePath {
    points: Vec<Pos2>,
}

impl EdgePath {
    /// Build a clean orthogonal polyline, dropping duplicate and collinear points.
    fn from_points(points: Vec<Pos2>) -> Self {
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

        Self { points: simplified }
    }

    pub(crate) fn bounds(&self) -> Rect {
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
        let Some(&tip) = self.points.last() else {
            return vec2(1.0, 0.0);
        };
        for &previous in self.points[..self.points.len() - 1].iter().rev() {
            let delta = tip - previous;
            let length = delta.length();
            if length > 1e-3 {
                return delta / length;
            }
        }
        vec2(1.0, 0.0)
    }

    /// Shorten the final segment so the stroke does not poke past the arrowhead.
    fn trimmed_end(&self, amount: f32) -> Vec<Pos2> {
        let mut points = self.points.clone();
        let Some(last_index) = points.len().checked_sub(1).filter(|&index| index > 0) else {
            return points;
        };
        let tip = points[last_index];
        let previous = points[last_index - 1];
        let delta = tip - previous;
        let length = delta.length();
        if length > 1e-3 {
            points[last_index] = tip - (delta / length) * amount.min(length * 0.82);
        } else {
            points.pop();
        }
        points
    }
}

/// Route an orthogonal connector between the facing sides of two boxes.
pub(crate) fn edge_path(source: Rect, target: Rect) -> EdgePath {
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
        EdgePath::from_points(vec![start, pos2(mid_x, start.y), pos2(mid_x, end.y), end])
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
        EdgePath::from_points(vec![start, pos2(start.x, mid_y), pos2(end.x, mid_y), end])
    }
}

/// Preview route from a box's right-hand connector handle to a free cursor.
pub(crate) fn preview_path(source: Rect, cursor: Pos2) -> Option<EdgePath> {
    let start = pos2(source.right(), source.center().y);
    let delta = cursor - start;
    if delta.length() < 8.0 {
        return None;
    }

    let points = if delta.x >= 0.0 && delta.x.abs() >= delta.y.abs() * 0.85 {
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
    Some(EdgePath::from_points(points))
}

pub(crate) fn paint_edge_path(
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
    let direction = path.end_dir();
    let normal = vec2(-direction.y, direction.x);
    let tip = path.points[path.points.len() - 1];

    let stroke_points = path.trimmed_end(arrow_len * 0.72);
    if dashed {
        for segment in stroke_points.windows(2) {
            paint_dashed_segment(painter, segment[0], segment[1], color, width);
        }
    } else if stroke_points.len() >= 2 {
        painter.add(egui::Shape::line(stroke_points, Stroke::new(width, color)));
    }

    let base = tip - direction * arrow_len;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, base + normal * arrow_half, base - normal * arrow_half],
        color,
        Stroke::NONE,
    ));
}

fn paint_dashed_segment(painter: &Painter, from: Pos2, to: Pos2, color: Color32, width: f32) {
    const DASH: f32 = 6.0;
    const GAP: f32 = 4.5;

    let delta = to - from;
    let length = delta.length();
    if length < 1e-3 {
        return;
    }
    let direction = delta / length;
    let mut cursor = 0.0;
    while cursor < length {
        let end = (cursor + DASH).min(length);
        painter.line_segment(
            [from + direction * cursor, from + direction * end],
            Stroke::new(width, color),
        );
        cursor += DASH + GAP;
    }
}

/// L-shaped registration brackets at the four corners of `rect`.
pub(crate) fn paint_corner_brackets(
    painter: &Painter,
    rect: Rect,
    length: f32,
    width: f32,
    color: Color32,
) {
    let stroke = Stroke::new(width, color);
    let (left, right, top, bottom) = (rect.left(), rect.right(), rect.top(), rect.bottom());

    for (corner, horizontal, vertical) in [
        (
            pos2(left, top),
            pos2(left + length, top),
            pos2(left, top + length),
        ),
        (
            pos2(right, top),
            pos2(right - length, top),
            pos2(right, top + length),
        ),
        (
            pos2(left, bottom),
            pos2(left + length, bottom),
            pos2(left, bottom - length),
        ),
        (
            pos2(right, bottom),
            pos2(right - length, bottom),
            pos2(right, bottom - length),
        ),
    ] {
        painter.line_segment([corner, horizontal], stroke);
        painter.line_segment([corner, vertical], stroke);
    }
}

// ---------------------------------------------------------------------------
// Drafting grid and empty state
// ---------------------------------------------------------------------------

pub(crate) fn paint_grid(painter: &Painter, canvas: Rect, pan: Vec2, zoom: f32) {
    let mut spacing = GRID_SPACING * zoom;
    while spacing < 20.0 {
        spacing *= 2.0;
    }
    let origin = canvas.min + pan;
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

pub(crate) fn paint_empty_state(painter: &Painter, canvas: Rect) {
    let center_x = canvas.center().x;
    let top = canvas.center().y - 110.0;
    let origin = pos2(center_x, top + 62.0);

    let first_box = Rect::from_min_size(origin + vec2(-170.0, -2.0), vec2(124.0, 68.0));
    let second_box = Rect::from_min_size(origin + vec2(46.0, -56.0), vec2(124.0, 68.0));
    let frame = Rect::from_min_max(origin + vec2(-194.0, -80.0), origin + vec2(194.0, 86.0));

    paint_corner_brackets(painter, frame, 10.0, 1.25, GRID_MAJOR);
    for point in [origin + vec2(0.0, -80.0), origin + vec2(0.0, 86.0)] {
        let stroke = Stroke::new(1.0, GRID_MAJOR);
        painter.line_segment([point - vec2(4.0, 0.0), point + vec2(4.0, 0.0)], stroke);
        painter.line_segment([point - vec2(0.0, 4.0), point + vec2(0.0, 4.0)], stroke);
    }

    for (rect, label, text) in [
        (first_box, "N01", "Start here"),
        (second_box, "N02", "Next step"),
    ] {
        painter.rect(
            rect,
            CornerRadius::ZERO,
            BLACK,
            Stroke::new(1.5, WHITE),
            StrokeKind::Inside,
        );
        theme::paint_label(
            painter,
            pos2(rect.left(), rect.top() - 15.0),
            label,
            theme::font_mono_medium(9.2),
            TEXT_MUTED,
            0.8,
        );
        painter.text(
            pos2(rect.left() + 18.0, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            theme::font_medium(15.5),
            WHITE,
        );
    }

    let start = pos2(first_box.right(), first_box.center().y);
    let end = pos2(second_box.left(), second_box.center().y);
    let mid_x = (start.x + end.x) * 0.5;
    let path = EdgePath::from_points(vec![start, pos2(mid_x, start.y), pos2(mid_x, end.y), end]);
    paint_edge_path(painter, &path, ACCENT, 2.0, 9.8, 4.5, false);

    painter.circle(start, 7.5, ACCENT, Stroke::new(1.5, WHITE));
    theme::paint_plus_icon(painter, start, 6.6, BLACK, 1.8);

    theme::paint_centered(
        painter,
        pos2(center_x, top + 178.0),
        "START WITH A BOX.",
        theme::font_semibold(28.0),
        WHITE,
        0.8,
    );
    theme::paint_centered(
        painter,
        pos2(center_x, top + 212.0),
        "DOUBLE-CLICK ANYWHERE TO PLACE YOUR FIRST NODE",
        theme::font_mono_medium(10.8),
        TEXT_SECONDARY,
        0.5,
    );
    theme::paint_centered(
        painter,
        pos2(center_x, top + 235.0),
        "THEN HOVER A BOX AND DRAG THE ORANGE HANDLE TO CONNECT",
        theme::font_mono(10.0),
        TEXT_MUTED,
        0.3,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_orthogonal(path: &EdgePath) {
        assert!(path.points.len() >= 2);
        for segment in path.points.windows(2) {
            assert!(
                (segment[0].x - segment[1].x).abs() < 0.01
                    || (segment[0].y - segment[1].y).abs() < 0.01,
                "segment {segment:?} is not orthogonal"
            );
        }
    }

    #[test]
    fn edge_path_uses_facing_sides_and_orthogonal_segments() {
        let source = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 50.0));
        let right_target = Rect::from_min_size(pos2(200.0, 80.0), vec2(100.0, 50.0));
        let path = edge_path(source, right_target);
        assert_orthogonal(&path);
        assert_eq!(path.points.first(), Some(&pos2(100.0, 25.0)));
        assert_eq!(path.points.last(), Some(&pos2(200.0, 105.0)));

        let left_target = Rect::from_min_size(pos2(-200.0, 80.0), vec2(100.0, 50.0));
        let path = edge_path(source, left_target);
        assert_orthogonal(&path);
        assert_eq!(path.points.first(), Some(&pos2(0.0, 25.0)));
        assert_eq!(path.points.last(), Some(&pos2(-100.0, 105.0)));
    }

    #[test]
    fn edge_path_prefers_vertical_anchors_when_stacked() {
        let source = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 50.0));
        let below = Rect::from_min_size(pos2(20.0, 200.0), vec2(100.0, 50.0));
        let path = edge_path(source, below);
        assert_orthogonal(&path);
        assert_eq!(path.points.first(), Some(&pos2(50.0, 50.0)));
        assert_eq!(path.points.last(), Some(&pos2(70.0, 200.0)));
    }

    #[test]
    fn preview_is_suppressed_for_tiny_drags_and_trimming_stops_at_arrow_base() {
        let source = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 50.0));
        assert!(preview_path(source, pos2(102.0, 25.0)).is_none());

        let path = preview_path(source, pos2(300.0, 25.0)).expect("long drag has a preview");
        assert_orthogonal(&path);
        let trimmed = path.trimmed_end(10.0);
        assert_eq!(trimmed.last().copied(), Some(pos2(290.0, 25.0)));
    }
}
