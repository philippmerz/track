use std::sync::Arc;

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Galley, Painter,
    Pos2, Rect, Stroke, StrokeKind, TextFormat, TextStyle, Theme, Visuals, vec2,
};

// ---------------------------------------------------------------------------
// Palette — true-black dark mode.
// Orange is the only hue and is reserved for selection / connector accents.
// ---------------------------------------------------------------------------

pub const BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const WHITE: Color32 = Color32::WHITE;
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xC8, 0xC8, 0xC8);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x94, 0x94, 0x94);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x70, 0x70, 0x70);
pub const LINE: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const GRID_MINOR: Color32 = Color32::from_rgb(0x29, 0x29, 0x29);
pub const GRID_MAJOR: Color32 = Color32::from_rgb(0x48, 0x48, 0x48);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x00);

// ---------------------------------------------------------------------------
// Typography — Inter for content, JetBrains Mono for technical chrome.
// ---------------------------------------------------------------------------

const INTER_REGULAR: &str = "track_inter_regular";
const INTER_MEDIUM: &str = "track_inter_medium";
const INTER_SEMIBOLD: &str = "track_inter_semibold";
const MONO_REGULAR: &str = "track_mono_regular";
const MONO_MEDIUM: &str = "track_mono_medium";
const MONO_BOLD: &str = "track_mono_bold";

pub const FAMILY_REGULAR: &str = "Track Regular";
pub const FAMILY_MEDIUM: &str = "Track Medium";
pub const FAMILY_SEMIBOLD: &str = "Track SemiBold";
pub const FAMILY_MONO: &str = "Track Mono";
pub const FAMILY_MONO_MEDIUM: &str = "Track Mono Medium";
pub const FAMILY_MONO_BOLD: &str = "Track Mono Bold";

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_REGULAR)))
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_MEDIUM)))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_SEMIBOLD)))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_MONO)))
}

pub fn font_mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_MONO_MEDIUM)))
}

pub fn font_mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_MONO_BOLD)))
}

/// Install embedded fonts and the app-wide dark visual style.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    install_visual_style(ctx);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let embedded: [(&str, &'static [u8]); 6] = [
        (
            INTER_REGULAR,
            include_bytes!("../assets/fonts/Inter-Regular.ttf"),
        ),
        (
            INTER_MEDIUM,
            include_bytes!("../assets/fonts/Inter-Medium.ttf"),
        ),
        (
            INTER_SEMIBOLD,
            include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
        ),
        (
            MONO_REGULAR,
            include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
        ),
        (
            MONO_MEDIUM,
            include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
        ),
        (
            MONO_BOLD,
            include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
        ),
    ];
    for (key, bytes) in embedded {
        fonts
            .font_data
            .insert(key.to_owned(), Arc::new(FontData::from_static(bytes)));
    }

    let fallbacks: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_else(|| vec!["Ubuntu-Light".to_owned(), "egui-icons".to_owned()]);

    let custom_families = [
        (FAMILY_REGULAR, INTER_REGULAR),
        (FAMILY_MEDIUM, INTER_MEDIUM),
        (FAMILY_SEMIBOLD, INTER_SEMIBOLD),
        (FAMILY_MONO, MONO_REGULAR),
        (FAMILY_MONO_MEDIUM, MONO_MEDIUM),
        (FAMILY_MONO_BOLD, MONO_BOLD),
    ];
    for (family, key) in custom_families {
        let mut chain = vec![key.to_owned()];
        chain.extend(fallbacks.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(Arc::from(family)), chain);
    }

    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .expect("default proportional font family")
        .insert(0, INTER_REGULAR.to_owned());
    fonts
        .families
        .get_mut(&FontFamily::Monospace)
        .expect("default monospace font family")
        .insert(0, MONO_REGULAR.to_owned());

    ctx.set_fonts(fonts);
}

fn install_visual_style(ctx: &egui::Context) {
    // Always use the dark theme, independent of the OS appearance.
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| style.visuals = Visuals::dark());

    let mut style = (*ctx.global_style()).clone();
    style.visuals = Visuals::dark();
    style.visuals.panel_fill = BLACK;
    style.visuals.window_fill = BLACK;
    style.visuals.extreme_bg_color = BLACK;
    style.visuals.faint_bg_color = BLACK;
    style.visuals.override_text_color = None;
    style.visuals.window_stroke = Stroke::new(1.0, LINE);
    style.visuals.window_corner_radius = CornerRadius::ZERO;
    style.visuals.menu_corner_radius = CornerRadius::ZERO;
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x00, 96);
    style.visuals.selection.stroke = Stroke::new(1.0, WHITE);
    style.visuals.text_cursor = egui::style::TextCursorStyle {
        stroke: Stroke::new(2.0, ACCENT),
        preview: false,
        blink: true,
        on_duration: 0.62,
        off_duration: 0.45,
    };
    // Widget fills are only visible in scrollbars and standard egui widgets.
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x55, 0x55, 0x55);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x88, 0x88, 0x88);
    style.visuals.widgets.active.bg_fill = ACCENT;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);

    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.scroll.bar_width = 4.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.dormant_handle_opacity = 0.0;
    style.spacing.scroll.active_handle_opacity = 0.6;
    style.spacing.scroll.interact_background_opacity = 0.22;
    style.spacing.scroll.floating_allocated_width = 0.0;
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(14.0, FontFamily::Name(Arc::from(FAMILY_REGULAR))),
    );

    ctx.set_global_style(style);
}

// ---------------------------------------------------------------------------
// Text layout and painting
// ---------------------------------------------------------------------------

/// Build a text layout job. `max_rows == 0` means unlimited rows.
pub fn text_job(
    text: &str,
    font_id: FontId,
    color: Color32,
    wrap_width: f32,
    line_height: Option<f32>,
    letter_spacing: f32,
    max_rows: usize,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    job.wrap.max_rows = if max_rows == 0 { usize::MAX } else { max_rows };
    job.wrap.overflow_character = if max_rows > 0 { Some('…') } else { None };
    job.append(
        text,
        0.0,
        TextFormat {
            font_id,
            color,
            line_height,
            extra_letter_spacing: letter_spacing,
            ..Default::default()
        },
    );
    job
}

pub fn measure_text(ctx: &egui::Context, text: &str, font_id: FontId, letter_spacing: f32) -> f32 {
    let job = text_job(text, font_id, WHITE, f32::INFINITY, None, letter_spacing, 0);
    ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().x
}

fn single_line_galley(
    painter: &Painter,
    text: &str,
    font_id: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Arc<Galley> {
    let job = text_job(text, font_id, color, f32::INFINITY, None, letter_spacing, 0);
    painter.layout_job(job)
}

/// Paint single-line text with its top-left corner at `pos`.
pub fn paint_label(
    painter: &Painter,
    pos: Pos2,
    text: &str,
    font_id: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Rect {
    let galley = single_line_galley(painter, text, font_id, color, letter_spacing);
    let rect = Rect::from_min_size(pos, galley.size());
    painter.galley(pos, galley, color);
    rect
}

/// Paint single-line text left-aligned and vertically centred on `center_y`.
pub fn paint_left_center(
    painter: &Painter,
    left_x: f32,
    center_y: f32,
    text: &str,
    font_id: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Rect {
    let galley = single_line_galley(painter, text, font_id, color, letter_spacing);
    let pos = Pos2::new(left_x, center_y - galley.size().y * 0.5);
    let rect = Rect::from_min_size(pos, galley.size());
    painter.galley(pos, galley, color);
    rect
}

/// Paint single-line text centred on `center`.
pub fn paint_centered(
    painter: &Painter,
    center: Pos2,
    text: &str,
    font_id: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Rect {
    let galley = single_line_galley(painter, text, font_id, color, letter_spacing);
    let pos = center - galley.size() * 0.5;
    let rect = Rect::from_min_size(pos, galley.size());
    painter.galley(pos, galley, color);
    rect
}

// ---------------------------------------------------------------------------
// Small wireframe icons
// ---------------------------------------------------------------------------

pub fn paint_logo(painter: &Painter, rect: Rect) {
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.5, WHITE),
        StrokeKind::Inside,
    );

    let origin = rect.min;
    let input = origin + vec2(10.0, 10.5);
    let bend_one = origin + vec2(22.0, 10.5);
    let bend_two = origin + vec2(22.0, 23.0);
    let output = origin + vec2(26.0, 23.0);

    painter.add(egui::Shape::line(
        vec![input, bend_one, bend_two, output],
        Stroke::new(1.5, WHITE),
    ));
    painter.rect_filled(
        Rect::from_center_size(input, vec2(7.0, 7.0)),
        CornerRadius::ZERO,
        ACCENT,
    );
    painter.rect_filled(
        Rect::from_center_size(output, vec2(7.0, 7.0)),
        CornerRadius::ZERO,
        WHITE,
    );
}

pub fn paint_doc_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let width = size * 0.72;
    let height = size;
    let rect = Rect::from_center_size(center + vec2(-0.2, 0.0), vec2(width, height));
    let stroke_width = (size * 0.135).clamp(1.3, 1.9);
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(stroke_width, color),
        StrokeKind::Middle,
    );

    let left = rect.left() + width * 0.27;
    let full_right = rect.right() - width * 0.27;
    let line_width = (stroke_width * 0.86).max(1.0);
    for (index, fraction) in [0.36_f32, 0.54, 0.72].into_iter().enumerate() {
        let y = rect.top() + height * fraction;
        let right = if index == 2 {
            left + (full_right - left) * 0.58
        } else {
            full_right
        };
        painter.line_segment(
            [Pos2::new(left, y), Pos2::new(right, y)],
            Stroke::new(line_width, color),
        );
    }
}

pub fn paint_x_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let half = size * 0.5;
    let stroke = Stroke::new((size * 0.18).clamp(1.55, 2.15), color);
    painter.line_segment(
        [center + vec2(-half, -half), center + vec2(half, half)],
        stroke,
    );
    painter.line_segment(
        [center + vec2(half, -half), center + vec2(-half, half)],
        stroke,
    );
}

pub fn paint_plus_icon(painter: &Painter, center: Pos2, size: f32, color: Color32, width: f32) {
    let half = size * 0.5;
    let stroke = Stroke::new(width, color);
    painter.line_segment(
        [center + vec2(-half, 0.0), center + vec2(half, 0.0)],
        stroke,
    );
    painter.line_segment(
        [center + vec2(0.0, -half), center + vec2(0.0, half)],
        stroke,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_is_true_black_with_white_foreground() {
        assert_eq!(BLACK, Color32::from_rgb(0, 0, 0));
        assert_eq!(WHITE, Color32::WHITE);
        assert_eq!(ACCENT, Color32::from_rgb(0xFF, 0x4D, 0x00));
    }
}
