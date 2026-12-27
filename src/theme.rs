use std::sync::Arc;

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Stroke, StrokeKind, TextFormat, TextStyle, Theme, Visuals, pos2, vec2,
};

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

pub const CANVAS_BG: Color32 = Color32::from_rgb(0xF3, 0xF1, 0xEC);
pub const TOPBAR_BG: Color32 = Color32::from_rgb(0xFC, 0xFB, 0xF8);
pub const PANEL_BG: Color32 = Color32::from_rgb(0xFC, 0xFB, 0xF8);
pub const SURFACE: Color32 = Color32::WHITE;
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0xFF, 0xFE, 0xFC);
pub const INK: Color32 = Color32::from_rgb(0x1E, 0x1D, 0x1A);
pub const INK_SOFT: Color32 = Color32::from_rgb(0x50, 0x4D, 0x47);
pub const MUTED: Color32 = Color32::from_rgb(0x80, 0x7C, 0x74);
pub const FAINT: Color32 = Color32::from_rgb(0xAC, 0xA7, 0x9D);
pub const DOT: Color32 = Color32::from_rgb(0xD3, 0xCF, 0xC5);
pub const HAIRLINE: Color32 = Color32::from_rgb(0xE8, 0xE4, 0xDC);
pub const BORDER: Color32 = Color32::from_rgb(0xDF, 0xDA, 0xD0);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0xC0, 0xBA, 0xAE);

pub const ACCENT: Color32 = Color32::from_rgb(0xED, 0x5A, 0x34);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0xD7, 0x48, 0x24);
pub const ACCENT_TINT: Color32 = Color32::from_rgb(0xFF, 0xF5, 0xF1);
pub const DANGER: Color32 = Color32::from_rgb(0xD9, 0x47, 0x3F);
pub const DANGER_DARK: Color32 = Color32::from_rgb(0xBF, 0x39, 0x32);
pub const EDGE: Color32 = Color32::from_rgb(0x7A, 0x76, 0x6E);
pub const EDGE_ACTIVE: Color32 = Color32::from_rgb(0x35, 0x32, 0x2D);
pub const CHIP_BG: Color32 = Color32::from_rgb(0xF1, 0xEE, 0xE8);

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

const INTER_REGULAR: &str = "track_inter_regular";
const INTER_MEDIUM: &str = "track_inter_medium";
const INTER_SEMIBOLD: &str = "track_inter_semibold";

pub const FAMILY_REGULAR: &str = "Track Regular";
pub const FAMILY_MEDIUM: &str = "Track Medium";
pub const FAMILY_SEMIBOLD: &str = "Track SemiBold";

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_REGULAR)))
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_MEDIUM)))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_SEMIBOLD)))
}

pub fn install_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        INTER_REGULAR.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        INTER_MEDIUM.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        INTER_SEMIBOLD.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    let fallbacks: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_else(|| vec!["Ubuntu-Light".to_owned(), "egui-icons".to_owned()]);

    let custom_families = [
        (FAMILY_REGULAR, INTER_REGULAR),
        (FAMILY_MEDIUM, INTER_MEDIUM),
        (FAMILY_SEMIBOLD, INTER_SEMIBOLD),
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
    style.visuals.faint_bg_color = CHIP_BG;
    style.visuals.override_text_color = None;
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xED, 0x5A, 0x34, 56);
    style.visuals.selection.stroke = Stroke::new(1.0, INK);
    style.visuals.text_cursor = egui::style::TextCursorStyle {
        stroke: Stroke::new(2.0, ACCENT),
        preview: false,
        blink: true,
        on_duration: 0.62,
        off_duration: 0.45,
    };
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.dormant_handle_opacity = 0.0;
    style.spacing.scroll.active_handle_opacity = 0.55;
    style.spacing.scroll.interact_background_opacity = 0.25;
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

// ---------------------------------------------------------------------------
// Small line icons
// ---------------------------------------------------------------------------

pub fn paint_logo(painter: &Painter, rect: Rect) {
    let radius = 10.0;
    let shadow = egui::epaint::Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0x1E, 0x1D, 0x1A, 34),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(radius as u8)));
    painter.rect_filled(rect, CornerRadius::same(radius as u8), INK);

    let origin = rect.min;
    let a = origin + vec2(10.0, 11.5);
    let b = origin + vec2(23.5, 22.5);

    let curve = egui::epaint::CubicBezierShape::from_points_stroke(
        [a, a + vec2(8.5, 0.0), b - vec2(8.5, 0.0), b],
        false,
        Color32::TRANSPARENT,
        Stroke::new(1.8, Color32::from_rgb(0xE9, 0xE5, 0xDD)),
    );
    painter.add(curve);

    painter.circle_filled(a, 2.7, Color32::from_rgb(0xFC, 0xFB, 0xF8));
    painter.circle(
        b,
        3.1,
        ACCENT,
        Stroke::new(1.4, Color32::from_rgb(0xFC, 0xFB, 0xF8)),
    );
}

pub fn paint_doc_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let w = size * 0.72;
    let h = size;
    let rect = Rect::from_center_size(center + vec2(-0.3, 0.0), vec2(w, h));
    let stroke_w = (size * 0.125).clamp(1.25, 1.85);
    let radius = CornerRadius::same((size * 0.16).round().clamp(1.0, 4.0) as u8);
    painter.rect(
        rect,
        radius,
        Color32::TRANSPARENT,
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
        painter.line_segment([pos2(left, y), pos2(right, y)], Stroke::new(line_w, color));
    }
}

pub fn paint_x_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let half = size * 0.5;
    let stroke_w = (size * 0.175).clamp(1.5, 2.1);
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
