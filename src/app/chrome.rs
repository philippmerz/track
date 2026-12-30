//! Top bar and document sidebar chrome.

use eframe::egui::{
    Align, Align2, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Painter, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, pos2, vec2,
};

use super::TrackApp;
use crate::model::NodeId;
use crate::theme::{self, ACCENT, BLACK, LINE, TEXT_FAINT, TEXT_MUTED, TEXT_SECONDARY, WHITE};

const DOC_PADDING_X: f32 = 24.0;

impl TrackApp {
    // -----------------------------------------------------------------------
    // Top bar
    // -----------------------------------------------------------------------

    pub(super) fn top_bar(&self, ui: &mut Ui) {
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

    pub(super) fn document_panel(&mut self, ui: &mut Ui) {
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
}
