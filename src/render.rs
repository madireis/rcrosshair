use crate::config::{CANVAS_SIZE, CrosshairConfig, Shape};
use std::fs::File;

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-6 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

fn sd_ring(px: f32, py: f32, radius: f32, half_thick: f32) -> f32 {
    let r = (px * px + py * py).sqrt();
    (r - radius).abs() - half_thick
}

fn rotate(x: f32, y: f32, cos_a: f32, sin_a: f32) -> (f32, f32) {
    (x * cos_a + y * sin_a, -x * sin_a + y * cos_a)
}

fn shape_sdf(px: f32, py: f32, cfg: &CrosshairConfig) -> f32 {
    let mut d = f32::MAX;
    let half_t = (cfg.thickness * 0.5).max(0.25);
    let rad = cfg.rotation_deg.to_radians();
    let (cos_r, sin_r) = (rad.cos(), rad.sin());
    let (rx, ry) = rotate(px, py, cos_r, sin_r);

    match cfg.shape {
        Shape::Cross => {
            let n = cfg.arm_count.clamp(2, 12);
            let step = std::f32::consts::TAU / n as f32;
            let r0 = cfg.gap.max(0.0);
            let r1 = r0 + cfg.length.max(0.5);
            for i in 0..n {
                let a = i as f32 * step;
                let (ca, sa) = (a.cos(), a.sin());
                let seg = sd_segment(rx, ry, ca * r0, sa * r0, ca * r1, sa * r1) - half_t;
                d = d.min(seg);
            }
        }
        Shape::TShape => {
            let r0 = cfg.gap.max(0.0);
            let r1 = r0 + cfg.length.max(0.5);
            // Left, Right, Bottom (no top arm)
            for &(ca, sa) in &[(-1.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
                let seg = sd_segment(rx, ry, ca * r0, sa * r0, ca * r1, sa * r1) - half_t;
                d = d.min(seg);
            }
        }
        Shape::Chevron => {
            let tip_y = -cfg.gap * 0.5;
            let spread = cfg.length.max(1.0);
            let left = sd_segment(rx, ry, 0.0, tip_y, -spread * 0.85, tip_y + spread * 0.85) - half_t;
            let right = sd_segment(rx, ry, 0.0, tip_y, spread * 0.85, tip_y + spread * 0.85) - half_t;
            d = d.min(left).min(right);
        }
        Shape::Box => {
            let half_box = (cfg.gap + cfg.length * 0.5).max(2.0);
            let bracket = cfg.length.min(half_box * 0.8).max(1.5);
            // 4 corner brackets
            let corners = [
                (-half_box, -half_box, 1.0, 1.0),
                (half_box, -half_box, -1.0, 1.0),
                (-half_box, half_box, 1.0, -1.0),
                (half_box, half_box, -1.0, -1.0),
            ];
            for &(cx, cy, sx, sy) in &corners {
                let h = sd_segment(rx, ry, cx, cy, cx + sx * bracket, cy) - half_t;
                let v = sd_segment(rx, ry, cx, cy, cx, cy + sy * bracket) - half_t;
                d = d.min(h).min(v);
            }
        }
        Shape::DotOnly => {
            let r = (px * px + py * py).sqrt() - cfg.dot_radius.max(0.5);
            d = d.min(r);
        }
        Shape::CircleOnly => {
            d = d.min(sd_ring(px, py, cfg.ring_radius.max(1.0), (cfg.ring_thickness * 0.5).max(0.25)));
        }
        Shape::CustomPng => {}
    }

    if cfg.center_dot && cfg.shape != Shape::DotOnly {
        let dot = (px * px + py * py).sqrt() - cfg.dot_radius.max(0.5);
        d = d.min(dot);
    }

    if cfg.outer_ring && cfg.shape != Shape::CircleOnly {
        let ring = sd_ring(
            px,
            py,
            cfg.ring_radius.max(1.0),
            (cfg.ring_thickness * 0.5).max(0.25),
        );
        d = d.min(ring);
    }

    d
}

fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

fn load_png_rgba(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let expanded = if let Some(rest) = path.strip_prefix("~/") {
        let home = std::env::var_os("HOME")?;
        std::path::PathBuf::from(home).join(rest)
    } else {
        std::path::PathBuf::from(path)
    };
    let file = File::open(expanded).ok()?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buf.truncate(info.buffer_size());
    Some((info.width, info.height, buf))
}

/// Renders the crosshair into a `size x size` buffer.
/// If `argb_premul` is true, writes Wayland ARGB8888 little-endian `[B, G, R, A]` premultiplied.
/// If false, writes straight `[R, G, B, A]` (for GTK4 preview).
pub fn render_crosshair(cfg: &CrosshairConfig, size: u32, argb_premul: bool) -> Vec<u8> {
    let len = (size * size * 4) as usize;
    let mut out = vec![0u8; len];

    if !cfg.visible {
        return out;
    }

    let cx = size as f32 * 0.5 + cfg.offset_x as f32;
    let cy = size as f32 * 0.5 + cfg.offset_y as f32;
    let opacity = cfg.opacity.clamp(0.0, 1.0);

    if cfg.shape == Shape::CustomPng {
        if let Some((pw, ph, rgba)) = load_png_rgba(&cfg.custom_png_path) {
            let target = cfg.custom_png_size.max(4) as f32;
            let scale_x = pw as f32 / target;
            let scale_y = ph as f32 / target;
            let x0 = (cx - target * 0.5).floor() as i32;
            let y0 = (cy - target * 0.5).floor() as i32;

            for y in 0..size as i32 {
                let sy = (y - y0) as f32 * scale_y;
                if sy < 0.0 || sy >= ph as f32 {
                    continue;
                }
                let iy = (sy as u32).min(ph - 1);
                for x in 0..size as i32 {
                    let sx = (x - x0) as f32 * scale_x;
                    if sx < 0.0 || sx >= pw as f32 {
                        continue;
                    }
                    let ix = (sx as u32).min(pw - 1);
                    let si = ((iy * pw + ix) * 4) as usize;
                    let r = rgba[si] as f32 / 255.0;
                    let g = rgba[si + 1] as f32 / 255.0;
                    let b = rgba[si + 2] as f32 / 255.0;
                    let a = (rgba[si + 3] as f32 / 255.0) * opacity;

                    let di = ((y as u32 * size + x as u32) * 4) as usize;
                    write_pixel(&mut out[di..di + 4], r, g, b, a, argb_premul);
                }
            }
            return out;
        }
    }

    let fr = cfg.color[0] as f32 / 255.0;
    let fg = cfg.color[1] as f32 / 255.0;
    let fb = cfg.color[2] as f32 / 255.0;
    let outline_thick = if cfg.outline {
        cfg.outline_thickness.max(0.0)
    } else {
        0.0
    };
    let out_a_mul = cfg.outline_opacity.clamp(0.0, 1.0);

    for y in 0..size {
        let py = y as f32 + 0.5 - cy;
        for x in 0..size {
            let px = x as f32 + 0.5 - cx;
            let d = shape_sdf(px, py, cfg);
            if d > outline_thick + 1.0 {
                continue;
            }

            let fill_cov = coverage(d) * opacity;
            let out_cov = if cfg.outline && outline_thick > 0.0 {
                coverage(d - outline_thick) * out_a_mul * opacity
            } else {
                0.0
            };

            // Composite fill over black outline
            let a = fill_cov + out_cov * (1.0 - fill_cov);
            if a <= 0.001 {
                continue;
            }
            let r = (fr * fill_cov) / a;
            let g = (fg * fill_cov) / a;
            let b = (fb * fill_cov) / a;

            let di = ((y * size + x) * 4) as usize;
            write_pixel(&mut out[di..di + 4], r, g, b, a, argb_premul);
        }
    }

    out
}

#[inline]
fn write_pixel(dst: &mut [u8], r: f32, g: f32, b: f32, a: f32, argb_premul: bool) {
    let a_u8 = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    if argb_premul {
        dst[0] = (b * a * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[1] = (g * a * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[2] = (r * a * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[3] = a_u8;
    } else {
        dst[0] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[3] = a_u8;
    }
}

pub fn render_overlay_argb(cfg: &CrosshairConfig) -> Vec<u8> {
    render_crosshair(cfg, CANVAS_SIZE, true)
}
