use crate::support::{Film, compositor, draw, layer, off, plan, rgb, whole};
use es_anno::draw::RedactionKind;
use es_compose::{ComposeError, Compositor, FrameFormat, OutputFrame};
use es_geom::Rect;
use es_model::background::{BackgroundColor, BackgroundStyle};
use es_model::studio::{FramePlan, HighlightLayer, MaskLayer, MaskPaint, Ticks, UnitRect};
use es_render::effects::redaction_patch;
use tiny_skia::{Pixmap, PremultipliedColorU8};

const SIZE: (u32, u32) = (320, 200);
const BLUR: MaskPaint = MaskPaint::Blur { radius: 6.0 };
const PIXELS: MaskPaint = MaskPaint::Pixelate { block: 8.0 };

fn mask(rect: Rect, paint: MaskPaint) -> MaskLayer {
    MaskLayer { rect, paint }
}

fn within(rect: Rect, x: u32, y: u32) -> bool {
    rect.contains((f64::from(x) + 0.5, f64::from(y) + 0.5))
}

fn pixels() -> impl Iterator<Item = (u32, u32)> {
    (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
}

fn letters(size: (u32, u32), text: u64) -> Film {
    Film::grey(size, move |x, y| {
        let (column, row) = ((x / 2) % 6, (y % 20) / 2);
        let letter = u64::from(x / 12 + y / 20 * 31);
        let bits = (letter.wrapping_mul(text) ^ text).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20;
        let ink = column < 5 && row < 6 && bits >> (row * 5 + column) & 1 == 1;
        if ink { 0 } else { 255 }
    })
}

fn masked(c: &mut Compositor, film: &Film, masks: Vec<MaskLayer>) -> OutputFrame {
    let size = (film.width, film.height);
    let mut plan = plan(size, vec![layer(1, whole(size))]);
    plan.masks = masks;
    draw(c, &plan, &[film], FrameFormat::Bgra)
}

#[test]
fn two_texts_under_the_same_mask_look_the_same_up_to_its_edge() {
    let Some(mut c) = compositor("two_texts_under") else {
        return;
    };
    let size = (960, 540);
    let (one, two) = (letters(size, 0x1234_5677), letters(size, 0xA5A5_1235));
    let bare = [&one, &two].map(|film| masked(&mut c, film, Vec::new()));
    let apart = |frames: &[OutputFrame; 2], at: Rect| -> f64 {
        let differences: Vec<f64> = pixels()
            .filter(|&(x, y)| within(at, x, y))
            .map(|(x, y)| rgb(&frames[0], x, y)[0].abs_diff(rgb(&frames[1], x, y)[0]))
            .map(f64::from)
            .collect();
        differences.iter().sum::<f64>() / differences.len() as f64
    };
    let at = Rect::new(40.3, 30.6, 281.4, 90.2);
    for paint in [BLUR, PIXELS] {
        let frames = [&one, &two].map(|film| masked(&mut c, film, vec![mask(at, paint)]));
        let edge = [
            Rect::new(at.x0 - 0.5, at.y0, at.x0 + 1.0, at.y1),
            Rect::new(at.x1 - 1.0, at.y0, at.x1 + 0.5, at.y1),
            Rect::new(at.x0, at.y0 - 0.5, at.x1, at.y0 + 1.0),
            Rect::new(at.x0, at.y1 - 1.0, at.x1, at.y1 + 0.5),
        ];
        for part in edge.into_iter().chain([at]) {
            let (before, after) = (apart(&bare, part), apart(&frames, part));
            eprintln!("{paint:?} {part:?}: {before:.1} -> {after:.1}");
            assert!(before > 60.0, "the texts differ: {before}");
            assert!(after < 12.0, "{paint:?} {part:?}: {after}");
        }
    }
}

#[test]
fn a_mask_is_the_screenshot_editors_redaction() {
    let Some(mut c) = compositor("a_mask_is_the_screenshot") else {
        return;
    };
    let film = letters(SIZE, 0x1234_5677);
    let mut page = Pixmap::new(SIZE.0, SIZE.1).expect("a page");
    for (p, luma) in page.pixels_mut().iter_mut().zip(&film.luma) {
        *p = PremultipliedColorU8::from_rgba(*luma, *luma, *luma, 255).expect("opaque");
    }
    let at = Rect::new(40.0, 30.0, 280.0, 78.0);
    for (paint, kind, density) in [
        (
            MaskPaint::Blur { radius: 20.0 },
            RedactionKind::Blur,
            18.0 / 28.0,
        ),
        (
            MaskPaint::Pixelate { block: 24.0 },
            RedactionKind::Pixelate,
            20.0 / 36.0,
        ),
    ] {
        let frame = masked(&mut c, &film, vec![mask(at, paint)]);
        let patch = redaction_patch(&page, at, 0.0, false, kind, density, 1.0).expect("a patch");
        let worst = pixels()
            .filter(|&(x, y)| within(at, x, y))
            .map(|(x, y)| {
                let p = patch.pixmap.pixel(x - 40, y - 30).expect("inside");
                off(rgb(&frame, x, y), [p.red(), p.green(), p.blue()])
            })
            .max();
        assert!(worst <= Some(3), "{kind:?}: {worst:?}");
    }
}

#[test]
fn only_what_the_masks_cover_changes_and_the_last_lies_on_top() {
    let Some(mut c) = compositor("only_what_the_masks") else {
        return;
    };
    let film = letters(SIZE, 0x1234_5677);
    let bare = masked(&mut c, &film, Vec::new());
    let masks = vec![
        mask(Rect::new(20.0, 20.0, 120.0, 90.0), PIXELS),
        mask(Rect::new(80.0, 60.0, 300.0, 120.0), BLUR),
        mask(Rect::new(250.5, 150.5, 400.0, 400.0), PIXELS),
        mask(Rect::new(-50.0, 150.0, -1.5, 180.0), BLUR),
        mask(Rect::new(50.0, 150.0, 50.0, 180.0), BLUR),
    ];
    let frame = masked(&mut c, &film, masks.clone());
    for (x, y) in pixels() {
        let near = |m: &MaskLayer| m.rect.width() > 0.0 && within(m.rect.inflate(1.0, 1.0), x, y);
        if !masks.iter().any(near) {
            assert_eq!(rgb(&frame, x, y), rgb(&bare, x, y), "{x},{y}");
        }
    }
    let blocks = masked(&mut c, &film, masks[..1].to_vec());
    let across: Vec<_> = (81..119).map(|x| rgb(&frame, x, 75)).collect();
    let steps = across.windows(2).map(|p| off(p[0], p[1])).max();
    assert!(steps < Some(12), "the blur smooths the blocks: {steps:?}");
    assert_eq!(rgb(&frame, 40, 40), rgb(&blocks, 40, 40));
}

#[test]
fn blocks_stay_put_while_the_mask_is_still_and_grow_with_a_zoom() {
    let Some(mut c) = compositor("blocks_stay_put") else {
        return;
    };
    let edges = |frame: &OutputFrame, from: u32, to: u32, y: u32| -> Vec<u32> {
        (from..to)
            .filter(|&x| rgb(frame, x, y) != rgb(frame, x + 1, y))
            .map(|x| x + 1)
            .collect()
    };
    let at = Rect::new(40.0, 30.0, 280.0, 110.0);
    let paint = MaskPaint::Pixelate { block: 20.0 };
    let mut last = None;
    for moment in 0..4u32 {
        let film = Film::grey(SIZE, |x, _| ((x + moment * 7) % 200) as u8);
        let frame = masked(&mut c, &film, vec![mask(at, paint)]);
        let found = edges(&frame, 41, 278, 50);
        assert_eq!(found, (3..14).map(|i| i * 20).collect::<Vec<_>>());
        assert_ne!(last.replace(frame.data.clone()), Some(frame.data));
    }

    for zoom in [1.0, 1.013, 1.21, 1.37] {
        let film = Film::grey(SIZE, |x, _| (x * 7 % 250) as u8);
        let mut card = layer(1, whole(SIZE));
        card.crop = UnitRect {
            w: 1.0 / zoom,
            h: 1.0 / zoom,
            ..UnitRect::FULL
        };
        let mut plan = plan(SIZE, vec![card]);
        let rect = Rect::new(20.0 * zoom, 20.0 * zoom, 200.0 * zoom, 100.0 * zoom);
        plan.masks = vec![mask(rect, MaskPaint::Pixelate { block: 15.0 * zoom })];
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        let end = (200.0 * zoom) as u32 - 2;
        let found = edges(&frame, (20.0 * zoom) as u32 + 1, end, 50);
        assert_eq!(found.len(), 11, "at {zoom}: {found:?}");
    }
}

fn framed() -> FramePlan {
    let mut card = layer(1, Rect::new(40.0, 40.0, 280.0, 160.0));
    card.corner_radius = 20.0;
    let mut plan = plan(SIZE, vec![card]);
    plan.background = BackgroundStyle::Solid(BackgroundColor::custom(0.0, 0.0, 1.0));
    plan
}

#[test]
fn a_mask_and_a_highlight_keep_to_the_card_and_its_colours() {
    let Some(mut c) = compositor("a_mask_and_a_highlight") else {
        return;
    };
    let film = Film::grey(SIZE, |_, _| 200);
    let bare = draw(&mut c, &framed(), &[&film], FrameFormat::Bgra);
    for paint in [BLUR, PIXELS] {
        let mut plan = framed();
        plan.masks = vec![mask(Rect::new(0.0, 0.0, 320.0, 200.0), paint)];
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        for (x, y) in pixels() {
            let (got, was) = (rgb(&frame, x, y), rgb(&bare, x, y));
            assert!(
                was[0] != 0 && was[0] != 200 || off(got, was) <= 1,
                "{paint:?} at {x},{y}: {got:?}, not {was:?}"
            );
        }
    }

    let mut plan = framed();
    plan.highlight = Some(HighlightLayer {
        rects: vec![
            Rect::new(60.0, 60.0, 100.5, 100.0),
            Rect::new(90.0, 80.0, 140.0, 120.0),
        ],
        dim: 0.6,
    });
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    let at = |x, y| rgb(&frame, x, y);
    assert_eq!([at(10, 10), at(42, 42)], [[0, 0, 255]; 2], "the background");
    assert_eq!([at(70, 70), at(95, 90), at(130, 110)], [[200; 3]; 3]);
    assert!(off(at(200, 60), [80; 3]) <= 1, "{:?}", at(200, 60));
    assert!(
        off(at(100, 70), [140; 3]) <= 1,
        "half a pixel is a soft edge"
    );
}

#[test]
fn cards_in_two_places_are_both_masked() {
    let Some(mut c) = compositor("cards_in_two_places") else {
        return;
    };
    let film = letters(SIZE, 0x1234_5677);
    let left = layer(1, Rect::new(0.0, 0.0, 160.0, 200.0));
    let right = layer(1, Rect::new(160.0, 0.0, 320.0, 200.0));
    let mut plan = plan(SIZE, vec![left, right]);
    plan.masks = vec![mask(whole(SIZE), PIXELS)];
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    let contrast = |from: u32| {
        let row: Vec<_> = (from..from + 150).map(|x| rgb(&frame, x, 65)).collect();
        row.windows(2).filter(|p| p[0] != p[1]).count()
    };
    let changes = [contrast(5), contrast(165)];
    assert!(changes.iter().all(|n| *n <= 150 / 8), "{changes:?}");
}

#[test]
fn numbers_a_mask_or_highlight_cannot_have_are_refused() {
    let Some(mut c) = compositor("numbers_a_mask") else {
        return;
    };
    let film = Film::grey(SIZE, |_, _| 90);
    let bad = [
        mask(Rect::new(0.0, f64::NAN, 9.0, 9.0), BLUR),
        mask(whole(SIZE), MaskPaint::Blur { radius: f64::NAN }),
        mask(
            whole(SIZE),
            MaskPaint::Pixelate {
                block: f64::INFINITY,
            },
        ),
    ];
    let mut submit = |change: &dyn Fn(&mut FramePlan)| {
        let mut plan = framed();
        change(&mut plan);
        c.submit(
            &plan,
            &[film.picture(1, Ticks::ZERO)],
            &[],
            FrameFormat::Bgra,
        )
    };
    for mask in bad {
        let got = submit(&|plan| plan.masks = vec![mask.clone()]);
        assert!(matches!(got, Err(ComposeError::NotFinite)), "{got:?}");
    }
    let boxes = |rects, dim| Some(HighlightLayer { rects, dim });
    let got = submit(&|plan| plan.highlight = boxes(Vec::new(), f64::NAN));
    assert!(matches!(got, Err(ComposeError::NotFinite)), "{got:?}");
    let got = submit(&|plan| plan.highlight = boxes(vec![whole(SIZE); 65], 0.5));
    assert!(matches!(got, Err(ComposeError::Unsupported(_))), "{got:?}");
}
