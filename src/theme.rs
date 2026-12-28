use std::sync::Arc;

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Stroke, StrokeKind, TextFormat, TextStyle, Theme, Visuals, vec2,
};

// ---------------------------------------------------------------------------
// Palette: flat, high-contrast, black / paper / signal orange
// ---------------------------------------------------------------------------

pub const CANVAS_BG: Color32 = Color32::from_rgb(0xEF, 0xEF, 0xEA);
pub const TOPBAR_BG: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0A);
pub const TOPBAR_LINE: Color32 = Color32::from_rgb(0x35, 0x35, 0x31);
pub const TOPBAR_MUTED: Color32 = Color32::from_rgb(0xA3, 0xA3, 0x9B);
pub const TOPBAR_KEY_BG: Color32 = Color32::from_rgb(0x18, 0x18, 0x16);

pub const PANEL_BG: Color32 = Color32::WHITE;
pub const SURFACE: Color32 = Color32::WHITE;
pub const INK: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0A);
pub const INK_SOFT: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x29);
pub const MUTED: Color32 = Color32::from_rgb(0x61, 0x61, 0x5A);
pub const FAINT: Color32 = Color32::from_rgb(0x97, 0x97, 0x8F);
pub const GRID_MINOR: Color32 = Color32::from_rgb(0xD0, 0xD0, 0xC8);
pub const GRID_MAJOR: Color32 = Color32::from_rgb(0xAD, 0xAD, 0xA3);
pub const BORDER: Color32 = Color32::from_rgb(0xC4, 0xC4, 0xBC);

pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x00);
pub const ACCENT_TINT: Color32 = Color32::from_rgb(0xFF, 0xEE, 0xE5);
pub const EDGE: Color32 = INK;
pub const EDGE_ACTIVE: Color32 = ACCENT;

// ---------------------------------------------------------------------------
// Fonts: Inter for labels, JetBrains Mono for technical UI chrome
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

pub fn install_style(ctx: &egui::Context) {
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

    let proportional = fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .expect("default proportional font family");
    proportional.insert(0, INTER_REGULAR.to_owned());

    let monospace = fonts
        .families
        .get_mut(&FontFamily::Monospace)
        .expect("default monospace font family");
    monospace.insert(0, MONO_REGULAR.to_owned());

    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Light);
    ctx.all_styles_mut(|style| {
        style.visuals = Visuals::light();
    });

    let mut style = (*ctx.global_style()).clone();
    style.visuals = Visuals::light();
    style.visuals.panel_fill = CANVAS_BG;
    style.visuals.window_fill = PANEL_BG;
    style.visuals.extreme_bg_color = SURFACE;
    style.visuals.faint_bg_color = CANVAS_BG;
    style.visuals.override_text_color = None;
    style.visuals.window_stroke = Stroke::new(1.0, INK);
    style.visuals.window_corner_radius = CornerRadius::ZERO;
    style.visuals.menu_corner_radius = CornerRadius::ZERO;
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x00, 76);
    style.visuals.selection.stroke = Stroke::new(1.0, INK);
    style.visuals.text_cursor = egui::style::TextCursorStyle {
        stroke: Stroke::new(2.0, ACCENT),
        preview: false,
        blink: true,
        on_duration: 0.62,
        off_duration: 0.45,
    };
    style.visuals.widgets.inactive.bg_fill = INK_SOFT;
    style.visuals.widgets.hovered.bg_fill = INK;
    style.visuals.widgets.active.bg_fill = ACCENT;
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
// Text helpers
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
    let job = text_job(
        text,
        font_id,
        Color32::WHITE,
        f32::INFINITY,
        None,
        letter_spacing,
        0,
    );
    ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().x
}

pub fn paint_label(
    painter: &Painter,
    pos: Pos2,
    text: &str,
    font_id: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Rect {
    let galley = painter.layout_job(text_job(
        text,
        font_id,
        color,
        f32::INFINITY,
        None,
        letter_spacing,
        0,
    ));
    let rect = Rect::from_min_size(pos, galley.size());
    painter.galley(pos, galley, color);
    rect
}

pub fn paint_left_center(
    painter: &Painter,
    left_x: f32,
    center_y: f32,
    text: &str,
    font_id: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Rect {
    let galley = painter.layout_job(text_job(
        text,
        font_id,
        color,
        f32::INFINITY,
        None,
        letter_spacing,
        0,
    ));
    let pos = Pos2::new(left_x, center_y - galley.size().y * 0.5);
    let rect = Rect::from_min_size(pos, galley.size());
    painter.galley(pos, galley, color);
    rect
}

pub fn paint_centered(
    painter: &Painter,
    center: Pos2,
    text: &str,
    font_id: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Rect {
    let galley = painter.layout_job(text_job(
        text,
        font_id,
        color,
        f32::INFINITY,
        None,
        letter_spacing,
        0,
    ));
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
        Stroke::new(1.5, Color32::WHITE),
        StrokeKind::Inside,
    );

    let o = rect.min;
    let a = o + vec2(10.0, 10.5);
    let corner_one = o + vec2(22.0, 10.5);
    let corner_two = o + vec2(22.0, 23.0);
    let b = o + vec2(26.0, 23.0);

    painter.add(egui::Shape::line(
        vec![a, corner_one, corner_two, b],
        Stroke::new(1.5, Color32::WHITE),
    ));
    painter.rect_filled(
        Rect::from_center_size(a, vec2(7.0, 7.0)),
        CornerRadius::ZERO,
        ACCENT,
    );
    painter.rect_filled(
        Rect::from_center_size(b, vec2(7.0, 7.0)),
        CornerRadius::ZERO,
        Color32::WHITE,
    );
}

pub fn paint_doc_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let w = size * 0.72;
    let h = size;
    let rect = Rect::from_center_size(center + vec2(-0.2, 0.0), vec2(w, h));
    let stroke_w = (size * 0.135).clamp(1.3, 1.9);
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(stroke_w, color),
        StrokeKind::Middle,
    );

    let left = rect.left() + w * 0.27;
    let full_right = rect.right() - w * 0.27;
    let line_w = (stroke_w * 0.86).max(1.0);
    for (i, frac) in [0.36_f32, 0.54, 0.72].into_iter().enumerate() {
        let y = rect.top() + h * frac;
        let right = if i == 2 {
            left + (full_right - left) * 0.58
        } else {
            full_right
        };
        painter.line_segment(
            [Pos2::new(left, y), Pos2::new(right, y)],
            Stroke::new(line_w, color),
        );
    }
}

pub fn paint_x_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let half = size * 0.5;
    let stroke_w = (size * 0.18).clamp(1.55, 2.15);
    let stroke = Stroke::new(stroke_w, color);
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
