use gpui::{Bounds, Corners, Hsla, Pixels, Window, fill, point, px, size};

use crate::tokens::Tokens;

const TICKS: usize = 7;
const MARKER: f32 = 3.;

fn tick(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    x: f32,
    height: f32,
    width: f32,
    colour: Hsla,
) {
    let centre = bounds.center().y;
    let origin = point(bounds.left() + px(x - width / 2.), centre - px(height / 2.));
    window.paint_quad(
        fill(Bounds::new(origin, size(px(width), px(height))), colour).corner_radii(px(width / 2.)),
    );
}

/// Lower as it gets narrower, so that at an end it stays inside the track's round corner.
pub fn mixed(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    [least, most]: [f32; 2],
    radius: Pixels,
    colour: Hsla,
) {
    let w = bounds.size.width;
    let width = (w * (most - least)).max(px(MARKER));
    let left = (w * least).min(w - width);
    let round = radius.min(width / 2.);
    let inset = radius - round;
    let origin = bounds.origin + point(left, inset);
    let size = size(width, bounds.size.height - inset * 2.);
    window.paint_quad(fill(Bounds::new(origin, size), colour).corner_radii(round));
}

pub fn markers(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    current: Option<f32>,
    zero: Option<f64>,
    t: &Tokens,
) {
    let w = f32::from(bounds.size.width);
    let lead = (w * 0.34).max(68.).min(w - 40.);
    let trail = lead.max(w - 12.);
    let (minor, zero_colour, marker) =
        (t.text_tertiary, t.text.opacity(0.42), t.text.opacity(0.74));
    match zero {
        Some(zero) => {
            let spacing = ((trail - lead) / (TICKS - 1) as f32).max(8.);
            let zero_x = (zero as f32 * w).clamp(4., w - 4.);
            for direction in [-1., 1.] {
                for n in 1..=32 {
                    let x = zero_x + direction * n as f32 * spacing;
                    if !(lead..=trail).contains(&x) {
                        break;
                    }
                    tick(window, bounds, x, 10., 1., minor);
                }
            }
            tick(window, bounds, zero_x, 14., 1.5, zero_colour);
        }
        None => {
            for n in 0..TICKS {
                let x = lead + n as f32 / (TICKS - 1) as f32 * (trail - lead);
                tick(window, bounds, x, 10., 1., minor);
            }
        }
    }
    if let Some(current) = current {
        let current = (current * w).clamp(4., w - 4.);
        tick(window, bounds, current, 18., MARKER, marker);
    }
}

pub fn filled(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    progress: f32,
    radius: Pixels,
    colour: Hsla,
) {
    let w = bounds.size.width * progress;
    if w <= px(0.) {
        return;
    }
    let right = (radius - (bounds.size.width - w)).max(px(0.));
    // A fill narrower than the corner would poke out of the track's rounding, so it shrinks to the
    // corner's chord at its own width.
    let cut = (w < radius).then(|| {
        let r = f32::from(radius);
        let dx = r - f32::from(w);
        px(r - (r * r - dx * dx).sqrt())
    });
    let inset = cut.unwrap_or(px(0.));
    let left = if cut.is_some() { w } else { radius };
    let corners = Corners {
        top_left: left,
        bottom_left: left,
        top_right: right,
        bottom_right: right,
    };
    let origin = point(bounds.left(), bounds.top() + inset);
    let height = bounds.size.height - inset * 2.;
    window.paint_quad(fill(Bounds::new(origin, size(w, height)), colour).corner_radii(corners));
}
