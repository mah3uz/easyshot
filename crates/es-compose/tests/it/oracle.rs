use crate::support::{Film, compositor, draw, layer, off, plan, rgb, whole};
use es_anno::draw::DrawList;
use es_compose::{FrameFormat, OutputFrame};
use es_model::background::{BackgroundColor, BackgroundGradient, BackgroundStyle, UnitPoint};
use es_model::studio::{ShadowLayer, VideoLayer, VideoStyle};
use es_model::{BackgroundSettings, ShadowStyle};
use es_render::beautify::gradients::{PRESETS, draw_background_with};
use es_render::beautify::shadow::shadow_layer;
use es_render::beautify::wallpaper::decode_wallpaper;
use es_render::beautify::{compose_with_wallpaper, layout};
use es_render::encode::{PngProfile, encode_png};
use tiny_skia::{Pixmap, PremultipliedColorU8};

const SIZES: [(u32, u32); 5] = [(320, 180), (180, 320), (240, 240), (333, 187), (75, 131)];

fn expected(page: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = page.pixel(x, y).expect("inside");
    [p.red(), p.green(), p.blue()]
}

fn worst(frame: &OutputFrame, page: &Pixmap, at: impl Fn(u32, u32) -> bool) -> u8 {
    assert_eq!((frame.width, frame.height), (page.width(), page.height()));
    (0..frame.height)
        .flat_map(|y| (0..frame.width).map(move |x| (x, y)))
        .filter(|&(x, y)| at(x, y))
        .map(|(x, y)| off(rgb(frame, x, y), expected(page, x, y)))
        .max()
        .expect("some pixels")
}

fn color(red: f64, green: f64, blue: f64, alpha: f64) -> BackgroundColor {
    BackgroundColor {
        alpha,
        ..BackgroundColor::custom(red, green, blue)
    }
}

fn wallpaper() -> Pixmap {
    let mut image = Pixmap::new(97, 61).expect("a picture");
    for (i, p) in (0u32..).zip(image.pixels_mut()) {
        let (x, y) = (i % 97, i / 97);
        *p = PremultipliedColorU8::from_rgba((x * 2) as u8, (y * 4) as u8, (x + y) as u8, 255)
            .expect("opaque");
    }
    image
}

#[test]
fn every_background_equals_the_screenshot_renderer() {
    let Some(mut c) = compositor("every_background") else {
        return;
    };
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("wall.png");
    let image = wallpaper();
    std::fs::write(&path, encode_png(&image, PngProfile::Fast).expect("a PNG")).expect("written");
    let many = BackgroundGradient {
        colors: (0..7)
            .map(|i| {
                color(
                    f64::from(i) / 6.0,
                    f64::from(i % 2),
                    0.4,
                    1.0 - f64::from(i) * 0.1,
                )
            })
            .collect(),
        start: UnitPoint { x: 0.2, y: 0.9 },
        end: UnitPoint { x: 0.7, y: 0.1 },
        ..BackgroundGradient::default()
    };
    let styles = [
        BackgroundStyle::None,
        BackgroundStyle::Solid(color(0.2, 0.5, 0.9, 1.0)),
        BackgroundStyle::Solid(color(0.9, 0.5, 0.2, 0.5)),
        BackgroundStyle::Gradient(PRESETS[4].style()),
        BackgroundStyle::Gradient(many),
        BackgroundStyle::Wallpaper { path },
        BackgroundStyle::Wallpaper {
            path: folder.path().join("missing.png"),
        },
    ];
    for style in styles {
        for size in SIZES {
            let wallpaper = match &style {
                BackgroundStyle::Wallpaper { path } => std::fs::read(path)
                    .ok()
                    .and_then(|bytes| decode_wallpaper(&bytes)),
                _ => None,
            };
            let mut page = Pixmap::new(size.0, size.1).expect("a page");
            draw_background_with(&mut page, &style, wallpaper.as_ref());
            let mut plan = plan(size, Vec::new());
            plan.background = style.clone();
            let frame = draw(&mut c, &plan, &[], FrameFormat::Bgra);
            assert_eq!(
                worst(&frame, &page, |_, _| true),
                0,
                "{style:?} at {size:?}"
            );
        }
    }
}

struct Look {
    corner_radius: f64,
    shadow: f64,
    shadow_style: ShadowStyle,
}

fn both(
    c: &mut es_compose::Compositor,
    size: (u32, u32),
    look: &Look,
) -> (OutputFrame, Pixmap, VideoLayer) {
    let grey = |x: u32, y: u32| (40 + (x + y) % 160) as u8;
    let mut image = Pixmap::new(size.0, size.1).expect("a card");
    for (i, p) in (0u32..).zip(image.pixels_mut()) {
        let v = grey(i % size.0, i / size.0);
        *p = PremultipliedColorU8::from_rgba(v, v, v, 255).expect("opaque");
    }
    let settings = BackgroundSettings {
        style: BackgroundStyle::Solid(color(1.0, 0.9, 0.8, 1.0)),
        padding: 0.12,
        corner_radius: look.corner_radius,
        shadow: look.shadow,
        shadow_style: look.shadow_style,
        ..BackgroundSettings::default()
    };
    let page =
        compose_with_wallpaper(&image, &DrawList::default(), &settings, None).expect("composed");

    let lay = layout(f64::from(size.0), f64::from(size.1), &settings).pixel_aligned();
    let edge = lay.card.width().min(lay.card.height());
    let mut card = layer(1, lay.card);
    card.corner_radius = lay.card_radii[0];
    card.shadow = shadow_layer(look.shadow_style, look.shadow, edge).map(|s| ShadowLayer {
        y_offset: s.y_offset,
        radius: s.radius,
        opacity: s.alpha,
    });
    let mut plan = plan((page.width(), page.height()), vec![card.clone()]);
    plan.background = settings.style;
    let film = Film::grey(size, grey);
    let frame = draw(c, &plan, &[&film], FrameFormat::Bgra);
    (frame, page, card)
}

// The screenshot renderer's edge pixels are up to 13% from the true area of a curve, ours up to 6%: 15% of the contrast.
const CORNER_TOLERANCE: u8 = 32;
// The screenshot renderer places a shadow to a quarter of a pixel, which moves a small one by this much.
const TOLERANCE: u8 = 3;

#[test]
fn card_corners_and_shadow_match_the_screenshot_renderer() {
    let Some(mut c) = compositor("card_corners_and_shadow") else {
        return;
    };
    for size in SIZES {
        for (corner_radius, shadow, shadow_style) in [
            (0.0, 0.0, ShadowStyle::Soft),
            (0.05, 0.0, ShadowStyle::Soft),
            (0.0, 0.36, ShadowStyle::Soft),
            (0.05, 0.36, ShadowStyle::Soft),
            (0.2, 0.1, ShadowStyle::Crisp),
            (0.1, 0.8, ShadowStyle::Long),
            (0.5, 1.0, ShadowStyle::Glow),
        ] {
            let look = Look {
                corner_radius,
                shadow,
                shadow_style,
            };
            let (frame, page, card) = both(&mut c, size, &look);
            let (place, radius) = (card.place, card.corner_radius);
            let near_corner = |x: u32, y: u32| {
                let depth = |v: u32, from: f64, to: f64| {
                    let v = f64::from(v) + 0.5;
                    (v - from).min(to - v)
                };
                let (dx, dy) = (depth(x, place.x0, place.x1), depth(y, place.y0, place.y1));
                let distance = (radius - dx).max(0.0).hypot((radius - dy).max(0.0));
                dx < radius && dy < radius && (distance - radius).abs() < 2.5
            };
            let elsewhere = worst(&frame, &page, |x, y| !near_corner(x, y));
            let corners = if radius > 0.0 {
                worst(&frame, &page, near_corner)
            } else {
                0
            };
            let case = format!("{size:?} radius {corner_radius} shadow {shadow} {shadow_style:?}");
            assert!(elsewhere <= TOLERANCE, "{case}: {elsewhere} off");
            assert!(
                corners <= CORNER_TOLERANCE,
                "{case}: {corners} off at a corner"
            );
        }
    }
}

#[test]
fn a_new_video_starts_with_the_screenshot_renderers_violet() {
    let BackgroundStyle::Gradient(ours) = VideoStyle::default().background else {
        panic!("the default is a gradient");
    };
    let theirs = PRESETS[0].style();
    assert_eq!((&ours.id, &ours.title), (&theirs.id, &theirs.title));
    assert_eq!((ours.start, ours.end), (theirs.start, theirs.end));
    let painted = |g: &BackgroundGradient| {
        es_render::beautify::render_gradient(g, 64, 64)
            .expect("painted")
            .take()
    };
    assert!(painted(&ours) == painted(&theirs));
    assert_eq!(ours.colors.len(), theirs.colors.len());
}

#[test]
fn a_round_corner_covers_its_true_area() {
    let Some(mut c) = compositor("a_round_corner") else {
        return;
    };
    const SIDE: u32 = 80;
    const STEPS: u32 = 16;
    let film = Film::grey((SIDE, SIDE), |_, _| 255);
    for radius in [3.5, 9.0, 24.0, 40.0] {
        let mut card = layer(1, whole((SIDE, SIDE)));
        card.corner_radius = radius;
        let frame = draw(
            &mut c,
            &plan((SIDE, SIDE), vec![card]),
            &[&film],
            FrameFormat::Bgra,
        );
        let inside = |x: f64, y: f64| {
            let depth = |v: f64| (radius - v.min(f64::from(SIDE) - v)).max(0.0);
            depth(x).hypot(depth(y)) <= radius
        };
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let part = |v: u32, i: u32| f64::from(v) + (f64::from(i) + 0.5) / f64::from(STEPS);
            let hits = (0..STEPS * STEPS)
                .filter(|i| inside(part(x, i % STEPS), part(y, i / STEPS)))
                .count();
            let area = hits as f64 / f64::from(STEPS * STEPS);
            let got = f64::from(rgb(&frame, x, y)[0]) / 255.0;
            assert!(
                (got - area).abs() <= 0.06,
                "{radius} at {x},{y}: {got} for {area}"
            );
        }
    }
}
