//! Canvas painting, hover resolution and cursor presentation.

use std::time::Duration;

use eframe::egui::text::CCursor;
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Id, Painter, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};

use super::{ActionButtons, ActionKind, CanvasInput, Interaction, TrackApp};
use crate::canvas;
use crate::model::{Node, NodeId};
use crate::theme::{self, ACCENT, BLACK, TEXT_FAINT, TEXT_MUTED, WHITE};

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

impl TrackApp {
    // -----------------------------------------------------------------------
    // Canvas painting
    // -----------------------------------------------------------------------

    pub(super) fn paint_canvas(
        &self,
        ui: &mut Ui,
        ctx: &egui::Context,
        canvas: Rect,
        input: &CanvasInput,
    ) {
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
