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
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "Track",
        native_options,
        Box::new(|cc| Ok(Box::new(app::TrackApp::new(cc)))),
    )
}

/// A flat wireframe app icon drawn programmatically: a black tile with a white
/// inner frame and an orthogonal connector running from an orange node to a
/// white node.
fn app_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = vec![[0u8; 4]; (SIZE * SIZE) as usize];

    let ink = (0x0B_u8, 0x0B_u8, 0x0A_u8);
    let white = (0xFF_u8, 0xFF_u8, 0xFF_u8);
    let accent = (0xFF_u8, 0x4D_u8, 0x00_u8);

    let a = (21.0_f32, 22.0_f32);
    let c1 = (37.0_f32, 22.0_f32);
    let c2 = (37.0_f32, 40.0_f32);
    let b = (44.0_f32, 40.0_f32);

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            let tile_sdf = rounded_rect_sdf(px, py, 32.0, 32.0, 30.0, 10.0);
            let tile_alpha = smooth_alpha(-tile_sdf, 0.8);
            if tile_alpha <= 0.0 {
                continue;
            }

            let mut color = ink;

            let wire = segment_alpha((px, py), a, c1, 1.4)
                .max(segment_alpha((px, py), c1, c2, 1.4))
                .max(segment_alpha((px, py), c2, b, 1.4));
            color = blend(color, white, wire);

            let frame_sdf = rounded_rect_sdf(px, py, 32.0, 32.0, 24.0, 4.0);
            let frame = smooth_alpha(1.1 - frame_sdf.abs(), 1.0);
            color = blend(color, white, frame);

            let node_a = square_alpha(px, py, a.0, a.1, 4.8);
            color = blend(color, accent, node_a);
            let node_b = square_alpha(px, py, b.0, b.1, 4.8);
            color = blend(color, white, node_b);

            let idx = (y * SIZE + x) as usize;
            rgba[idx] = [
                color.0,
                color.1,
                color.2,
                (tile_alpha * 255.0).round() as u8,
            ];
        }
    }

    egui::IconData {
        rgba: rgba.into_iter().flatten().collect(),
        width: SIZE,
        height: SIZE,
    }
}

fn rounded_rect_sdf(px: f32, py: f32, cx: f32, cy: f32, half: f32, radius: f32) -> f32 {
    let qx = (px - cx).abs() - (half - radius);
    let qy = (py - cy).abs() - (half - radius);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius
}

fn smooth_alpha(distance_inside: f32, feather: f32) -> f32 {
    (distance_inside / feather + 0.5).clamp(0.0, 1.0)
}

fn square_alpha(px: f32, py: f32, cx: f32, cy: f32, half: f32) -> f32 {
    let distance = (px - cx).abs().max((py - cy).abs());
    smooth_alpha(half - distance, 1.0)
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
