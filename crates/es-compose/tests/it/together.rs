use crate::captions::caption;
use crate::cursor::cursor;
use crate::support::{Film, compositor, draw, layer, plan, rgb, whole};
use es_compose::{FrameFormat, OutputFrame};
use es_geom::{Point, Rect, Rgba};
use es_model::background::{Alignment, BackgroundColor, BackgroundStyle};
use es_model::shape::{AnnoShape, FillStyle, GeoProps, ShapeKind};
use es_model::studio::{
    Anchor, AnnotationId, AnnotationLayer, CaptionStyle, FramePlan, HighlightLayer, ItemId,
    KeysLayer, MaskLayer, MaskPaint, MotionBlur, RippleLayer, ShadowLayer,
};

const SIZE: (u32, u32) = (1280, 720);

pub fn everything(k: f64) -> FramePlan {
    let rect = |x: f64, y: f64, w: f64, h: f64| Rect::new(x, y, x + w, y + h).scale_from_origin(k);
    let point = |x: f64, y: f64| Point::new(x * k, y * k);
    let mut screen = layer(1, rect(80.0, 45.0, 1120.0, 630.0));
    screen.corner_radius = 10.0 * k;
    screen.shadow = Some(ShadowLayer {
        y_offset: 10.0 * k,
        radius: 30.0 * k,
        opacity: 0.4,
    });
    screen.blur = MotionBlur {
        x: 6.0 * k,
        y: 2.0 * k,
        radial: 0.01,
        center: point(640.0, 360.0),
    };
    let mut camera = layer(2, rect(980.0, 455.0, 200.0, 200.0));
    camera.corner_radius = 100.0 * k;
    let mut plan = plan(
        ((1280.0 * k) as u32, (720.0 * k) as u32),
        vec![screen.clone()],
    );
    plan.background = BackgroundStyle::Solid(BackgroundColor::custom(0.3, 0.1, 0.8));
    plan.masks = vec![
        MaskLayer {
            rect: rect(150.0, 100.0, 300.0, 60.0),
            paint: MaskPaint::Blur { radius: 12.0 * k },
        },
        MaskLayer {
            rect: rect(150.0, 190.0, 300.0, 60.0),
            paint: MaskPaint::Pixelate { block: 20.0 * k },
        },
    ];
    plan.highlight = Some(HighlightLayer {
        rects: vec![
            rect(130.0, 80.0, 700.0, 200.0),
            rect(500.0, 250.0, 420.0, 250.0),
        ],
        dim: 0.6,
    });
    let props = GeoProps {
        w: 160.0,
        h: 70.0,
        fill: FillStyle::Solid,
        ..GeoProps::default()
    };
    plan.annotations = vec![AnnotationLayer {
        id: AnnotationId::from_number(1),
        shape: AnnoShape::new(540.0, 120.0, ShapeKind::Geo(props)),
        page_origin: Point::ZERO,
        page_scale: k,
        opacity: 0.9,
    }];
    let mut arrow = cursor("default", 660.0 * k, 160.0 * k, 60.0 * k);
    arrow.blur = MotionBlur {
        x: 14.0 * k,
        y: 9.0 * k,
        ..MotionBlur::default()
    };
    arrow.ripples = vec![RippleLayer {
        center: point(660.0, 160.0),
        radius: 45.0 * k,
        color: Rgba::new(0.28, 0.52, 1.0, 1.0),
        opacity: 0.6,
    }];
    plan.cursor = Some(arrow);
    plan.camera = vec![camera];
    plan.keys = Some(KeysLayer {
        keys: ["Ctrl", "Shift", "T"].map(String::from).to_vec(),
        anchor: Anchor {
            point: point(640.0, 600.0),
            at: Alignment::Bottom,
        },
        height: 54.0 * k,
        opacity: 1.0,
    });
    let mut words = caption(
        &[&["all", "at", "once"]],
        Some(1),
        &CaptionStyle::subtitle(),
    );
    words.font_size = 32.0 * k;
    words.anchor.point = point(640.0, 690.0);
    plan.captions = Some(words);
    plan
}

pub fn films() -> [Film; 2] {
    let screen = Film::grey(SIZE, |x, y| {
        let ink = (x / 5 * 7 + y / 6 * 11 + (x / 5) * (y / 6)) % 5 < 2 && y % 30 < 18;
        if ink { 30 } else { 235 }
    });
    [
        screen,
        Film::grey((320, 320), |x, y| (60 + (x + y) / 5) as u8),
    ]
}

fn show(plan: &FramePlan) -> Option<OutputFrame> {
    let mut c = compositor("everything together")?;
    let [screen, face] = films();
    Some(draw(&mut c, plan, &[&screen, &face], FrameFormat::Bgra))
}

#[test]
fn the_same_plan_at_720p_and_at_4k_is_the_same_picture() {
    let Some(small) = show(&everything(1.0)) else {
        return;
    };
    let large = show(&everything(3.0)).expect("a larger one");
    let shrunk = |x: u32, y: u32| -> [f64; 3] {
        let sum = (0..9).fold([0u32; 3], |sum, i| {
            let p = rgb(&large, x * 3 + i % 3, y * 3 + i / 3);
            [0, 1, 2].map(|c| sum[c] + u32::from(p[c]))
        });
        sum.map(|v| f64::from(v) / 9.0)
    };
    let mut parts = Vec::new();
    for part in [
        ("all of it", Rect::new(0.0, 0.0, 1280.0, 720.0)),
        ("the blur", Rect::new(150.0, 100.0, 450.0, 160.0)),
        ("the pixels", Rect::new(150.0, 190.0, 450.0, 250.0)),
        ("the cursor", Rect::new(600.0, 100.0, 720.0, 230.0)),
        ("the camera", Rect::new(980.0, 455.0, 1180.0, 655.0)),
        ("the keys", Rect::new(500.0, 546.0, 780.0, 600.0)),
    ] {
        let (name, at) = part;
        let (mut apart, mut beside, mut count) = (0.0, 0.0, 0.0);
        for y in at.y0 as u32..at.y1 as u32 {
            for x in at.x0 as u32..(at.x1 as u32).min(1278) {
                let p = rgb(&small, x, y);
                let (here, next) = (shrunk(x, y), shrunk(x + 2, y));
                for c in 0..3 {
                    apart += (f64::from(p[c]) - here[c]).abs();
                    beside += (f64::from(p[c]) - next[c]).abs();
                    count += 1.0;
                }
            }
        }
        parts.push((name, apart / count, beside / count));
    }
    for (name, apart, beside) in &parts {
        assert!(*apart < 3.5, "{name}: {apart:.2} ({parts:?})");
        assert!(
            *apart < 1.0 || apart < beside,
            "{name}: moved, {beside:.2} ({parts:?})"
        );
    }
}

#[test]
fn every_layer_lies_where_the_plan_puts_it_in_its_order() {
    let Some(all) = show(&everything(1.0)) else {
        return;
    };
    type Change = fn(&mut FramePlan);
    let parts: [(&str, Rect, Change); 8] = [
        ("masks", Rect::new(144.0, 97.0, 456.0, 253.0), |p| {
            p.masks.clear();
        }),
        ("the highlight", Rect::new(80.0, 45.0, 1200.0, 675.0), |p| {
            p.highlight = None;
        }),
        (
            "the annotation",
            Rect::new(530.0, 110.0, 710.0, 200.0),
            |p| {
                p.annotations.clear();
            },
        ),
        ("the cursor", Rect::new(614.0, 114.0, 706.0, 230.0), |p| {
            p.cursor = None;
        }),
        ("the camera", Rect::new(980.0, 455.0, 1180.0, 655.0), |p| {
            p.camera.clear();
        }),
        ("the keys", Rect::new(500.0, 546.0, 780.0, 600.0), |p| {
            p.keys = None;
        }),
        ("the captions", Rect::new(500.0, 610.0, 780.0, 690.0), |p| {
            p.captions = None;
        }),
        ("motion blur", Rect::new(80.0, 45.0, 1200.0, 675.0), |p| {
            p.screen[0].blur = MotionBlur::default();
        }),
    ];
    for (name, at, leave_out) in parts {
        let mut plan = everything(1.0);
        leave_out(&mut plan);
        let without = show(&plan).expect("a frame");
        let mut changed = 0;
        for (x, y) in (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y))) {
            if rgb(&all, x, y) != rgb(&without, x, y) {
                changed += 1;
                let inside = at.contains((f64::from(x) + 0.5, f64::from(y) + 0.5));
                assert!(inside, "{name} reached {x},{y}");
            }
        }
        assert!(changed > 300, "{name}: {changed} pixels");
    }

    let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
    let at = Rect::new(400.0, 200.0, 700.0, 500.0);
    plan.masks = vec![MaskLayer {
        rect: at,
        paint: MaskPaint::Pixelate { block: 40.0 },
    }];
    let masked = show(&plan).expect("a frame");
    plan.highlight = Some(HighlightLayer {
        rects: vec![Rect::new(0.0, 0.0, 510.0, 720.0)],
        dim: 0.5,
    });
    let dimmed = show(&plan).expect("a frame");
    let at = |frame: &OutputFrame, x| rgb(frame, x, 300)[0];
    assert_eq!(at(&dimmed, 509), at(&masked, 509));
    let half = at(&masked, 510) / 2;
    assert!(
        at(&dimmed, 510).abs_diff(half) <= 1,
        "a highlight ends sharply on a mask"
    );
}
