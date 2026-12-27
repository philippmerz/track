mod app;
mod model;
mod theme;

use std::sync::Arc;

use eframe::egui;

fn main() -> eframe::Result {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Track")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 620.0])
            .with_icon(Arc::new(app_icon())),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Track",
        native_options,
        Box::new(|cc| Ok(Box::new(app::TrackApp::new(cc)))),
    )
}

/// A small macOS-style rounded app icon drawn programmatically: a dark "track"
/// tile with two connected nodes, the second one in the coral accent colour.
fn app_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];

    let ink = (0x1E_u8, 0x1D_u8, 0x1A_u8);
    let paper = (0xFC_u8, 0xFB_u8, 0xF8_u8);
    let accent = (0xED_u8, 0x5A_u8, 0x34_u8);

    let a = (22.0_f32, 23.0_f32);
    let b = (42.0_f32, 41.0_f32);

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            // Rounded-square tile: half size 29, corner radius 14.
            let qx = (px - 32.0).abs() - (29.0 - 14.0);
            let qy = (py - 32.0).abs() - (29.0 - 14.0);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let sdf = outside + qx.max(qy).min(0.0) - 14.0;
            let tile_alpha = smooth_alpha(-sdf, 0.7);
            if tile_alpha <= 0.0 {
                continue;
            }

            let mut color = ink;

            // Thick rounded line between the two nodes.
            let line_alpha = segment_alpha((px, py), a, b, 2.3);
            color = blend(color, paper, line_alpha);

            // First node (cream) and second node (coral), with a paper ring behind it.
            let ring_b = circle_alpha((px, py), b, 8.2);
            color = blend(color, paper, ring_b);
            let node_a = circle_alpha((px, py), a, 5.3);
            color = blend(color, paper, node_a);
            let node_b = circle_alpha((px, py), b, 6.0);
            color = blend(color, accent, node_b);

            let idx = ((y * SIZE + x) * 4) as usize;
            rgba[idx] = color.0;
            rgba[idx + 1] = color.1;
            rgba[idx + 2] = color.2;
            rgba[idx + 3] = (tile_alpha * 255.0).round() as u8;
        }
    }

    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

fn smooth_alpha(distance_inside: f32, feather: f32) -> f32 {
    (distance_inside / feather + 0.5).clamp(0.0, 1.0)
}

fn circle_alpha(point: (f32, f32), center: (f32, f32), radius: f32) -> f32 {
    let dx = point.0 - center.0;
    let dy = point.1 - center.1;
    let dist = (dx * dx + dy * dy).sqrt();
    smooth_alpha(radius - dist, 1.0)
}

fn segment_alpha(point: (f32, f32), a: (f32, f32), b: (f32, f32), half_width: f32) -> f32 {
    let abx = b.0 - a.0;
    let aby = b.1 - a.1;
    let apx = point.0 - a.0;
    let apy = point.1 - a.1;
    let len_sq = abx * abx + aby * aby;
    let t = ((apx * abx + apy * aby) / len_sq).clamp(0.0, 1.0);
    let cx = a.0 + abx * t;
    let cy = a.1 + aby * t;
    let dist = ((point.0 - cx).powi(2) + (point.1 - cy).powi(2)).sqrt();
    smooth_alpha(half_width - dist, 1.0)
}

fn blend(base: (u8, u8, u8), top: (u8, u8, u8), alpha: f32) -> (u8, u8, u8) {
    if alpha <= 0.0 {
        return base;
    }
    let mix = |b: u8, t: u8| -> u8 {
        (b as f32 + (t as f32 - b as f32) * alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (mix(base.0, top.0), mix(base.1, top.1), mix(base.2, top.2))
}
