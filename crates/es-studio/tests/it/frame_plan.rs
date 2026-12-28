use crate::frame_plan_images::image;
use crate::motion::{close, cue};
use crate::motion_zoom::*;
use es_geom::Point;
use es_model::background::Alignment;
use es_model::shape::{AnnoShape, ShapeKind, TextProps};
use es_model::studio::*;
use es_studio::motion::{Motion, SourceRecords};
use es_studio::{Planner, TimeMap, frame_size};
use std::path::Path;
use std::time::Instant;

const HD: (u32, u32) = (1920, 1080);

fn planner(doc: &EditDocument, size: (u32, u32)) -> Planner {
    Planner::new(doc, &[], size, Path::new("/project"))
}

fn boxed(x: f64, y: f64, w: f64, h: f64) -> UnitRect {
    UnitRect { x, y, w, h }
}

fn mask(doc: &mut EditDocument, start: i64, end: i64, rect: UnitRect, effect: MaskEffect) {
    let id = doc.next_id.mint();
    let span = span(start, end);
    doc.masks.push(Mask {
        id,
        span,
        rect,
        effect,
    });
}

fn note(doc: &mut EditDocument, start: i64, end: i64) -> &mut Annotation {
    let id = doc.next_id.mint();
    let shape = AnnoShape::new(100.0, 100.0, ShapeKind::default());
    doc.annotations
        .push(Annotation::new(id, span(start, end), shape));
    doc.annotations.last_mut().expect("just added")
}

fn card(doc: &mut EditDocument, start: i64, end: i64, text: &str) {
    let id = doc.next_id.mint();
    let text = TextProps {
        text: text.into(),
        ..TextProps::default()
    };
    doc.title_cards
        .push(TitleCard::new(id, span(start, end), text));
}

fn zoomed(doc: &mut EditDocument, start: i64, end: i64, x: f64, y: f64) {
    let zoom = cue(doc, start, end, ZoomFocus::Pinned { x, y });
    zoom.scale = 2.0;
    zoom.ease = ZoomEase::Instant;
}

fn opacity(planner: &Planner, frame: i64) -> Option<f64> {
    let plan = planner.plan(frame);
    plan.annotations.first().map(|a| a.opacity)
}

fn shown(planner: &Planner, frames: i64) -> Vec<i64> {
    (0..frames)
        .filter(|&f| opacity(planner, f).is_some())
        .collect()
}

/// A source point, as a fraction of the whole picture, on the frame.
fn on_frame(layer: &VideoLayer, x: f64, y: f64) -> Point {
    Point::new(
        layer.place.x0 + (x - layer.crop.x) / layer.crop.w * layer.place.width(),
        layer.place.y0 + (y - layer.crop.y) / layer.crop.h * layer.place.height(),
    )
}

fn back(layer: &VideoLayer, p: Point) -> (f64, f64) {
    (
        layer.crop.x + (p.x - layer.place.x0) / layer.place.width() * layer.crop.w,
        layer.crop.y + (p.y - layer.place.y0) / layer.place.height() * layer.crop.h,
    )
}

#[test]
fn each_item_is_there_from_its_first_frame_to_its_last_and_fades_at_both() {
    let mut doc = document(5000);
    note(&mut doc, 1000, 2000);
    card(&mut doc, 1000, 2000, "Hello");
    mask(
        &mut doc,
        1000,
        2000,
        boxed(0.1, 0.1, 0.2, 0.2),
        MaskEffect::BLUR,
    );
    let p = planner(&doc, HD);
    for (frame, expected) in [(59, None), (60, Some(0.0)), (90, Some(1.0)), (120, None)] {
        let plan = p.plan(frame);
        assert_eq!(opacity(&p, frame), expected, "annotation at {frame}");
        assert_eq!(plan.title.map(|t| t.opacity), expected, "title at {frame}");
        assert_eq!(plan.masks.len(), usize::from(expected.is_some()), "{frame}");
    }
    let last = opacity(&p, 119).expect("the last frame");
    assert!(last > 0.0 && last < 0.05, "{last}");
    close(opacity(&p, 66).expect("fading in"), 0.5, 1e-9);
    close(opacity(&p, 114).expect("fading out"), 0.5, 1e-9);
}

#[test]
fn a_stretch_fades_once_over_a_split_a_cut_and_a_change_of_speed() {
    let mut doc = document(6000);
    note(&mut doc, 1000, 5000);
    let mut clip = |start, end, speed| {
        let id = doc.next_id.mint();
        let mut clip = Clip::new(id, span(start, end));
        clip.speed_percent = Speed::from_percent(speed).expect("a speed");
        clip
    };
    let clips = vec![
        clip(0, 2000, 100),
        clip(2000, 2500, 100),
        clip(3000, 4000, 200),
        clip(4000, 6000, 100),
    ];
    doc.clips = clips;
    let p = planner(&doc, HD);
    assert_eq!(shown(&p, 420), (60..240).collect::<Vec<_>>());
    for frame in 72..228 {
        assert_eq!(opacity(&p, frame), Some(1.0), "{frame}");
    }
    assert_eq!(opacity(&p, 60), Some(0.0));
}

#[test]
fn an_item_shorter_than_its_fades_shares_its_length_between_them() {
    let mut doc = document(2000);
    let a = note(&mut doc, 500, 700);
    a.fade_in = ms(300);
    a.fade_out = ms(100);
    let p = planner(&doc, HD);
    assert_eq!(opacity(&p, 30), Some(0.0));
    assert_eq!(opacity(&p, 39), Some(1.0));
    close(opacity(&p, 40).expect("fading out"), 0.74, 0.01);
}

#[test]
fn clips_out_of_order_and_two_sources_show_each_item_with_its_own_picture() {
    let mut doc = document(4000);
    let other: SourceId = {
        use es_model::studio::ItemId;
        SourceId::from_number(9)
    };
    let mut second = doc.sources[0].clone();
    second.id = other;
    (second.width, second.height) = (1280, 720);
    doc.sources.push(second);
    let (a, b) = (doc.next_id.mint(), doc.next_id.mint());
    let mut theirs = span(0, 1000);
    theirs.source = other;
    doc.clips = vec![
        Clip::new(a, span(2000, 4000)),
        Clip::new(b, theirs),
        Clip::new(doc.next_id.mint(), span(0, 2000)),
    ];
    note(&mut doc, 1000, 3000);
    let p = planner(&doc, HD);
    let expected: Vec<i64> = (0..60).chain(240..300).collect();
    assert_eq!(shown(&p, 300), expected);
    assert_eq!(opacity(&p, 0), Some(0.0));
    assert_eq!(opacity(&p, 240), Some(0.0));
    doc.annotations[0].span.source = other;
    let p = planner(&doc, HD);
    assert_eq!(shown(&p, 300), Vec::<i64>::new());
}

#[test]
fn a_mask_covers_the_same_source_pixels_in_a_zoom_as_out_of_it() {
    let rect = boxed(0.3, 0.3, 0.2, 0.1);
    let mut doc = document(3000);
    mask(&mut doc, 0, 3000, rect, MaskEffect::BLUR);
    mask(&mut doc, 0, 3000, rect, MaskEffect::PIXELATE);
    mask(
        &mut doc,
        0,
        3000,
        boxed(0.9, 0.9, 0.1, 0.1),
        MaskEffect::BLUR,
    );
    zoomed(&mut doc, 1000, 3000, 0.4, 0.4);
    let p = planner(&doc, HD);
    let sizes = |frame| {
        let plan = p.plan(frame);
        let layer = &plan.screen[0];
        let m = &plan.masks[0];
        let (x0, y0) = back(layer, Point::new(m.rect.x0, m.rect.y0));
        let (x1, y1) = back(layer, Point::new(m.rect.x1, m.rect.y1));
        for (got, want) in [(x0, 0.3), (y0, 0.3), (x1, 0.5), (y1, 0.4)] {
            close(got, want, 1e-9);
        }
        let per_pixel = layer.place.width() / (layer.crop.w * 1920.0);
        let size = |i: usize| match plan.masks[i].paint {
            MaskPaint::Blur { radius } => radius / per_pixel,
            MaskPaint::Pixelate { block } => block / per_pixel,
        };
        (size(0), size(1), per_pixel, plan.masks.len())
    };
    let (wide, near) = (sizes(30), sizes(150));
    close(near.2 / wide.2, 2.0, 1e-6);
    close(near.0, wide.0, 1e-6);
    close(near.1, wide.1, 1e-6);
    assert_eq!(
        (wide.3, near.3),
        (3, 2),
        "the corner mask is out of the zoom"
    );
}

#[test]
fn a_mask_that_runs_off_the_card_in_a_zoom_keeps_its_whole_box() {
    let mut doc = document(2000);
    let rect = boxed(0.1, 0.1, 0.4, 0.4);
    mask(&mut doc, 0, 2000, rect, MaskEffect::PIXELATE);
    zoomed(&mut doc, 0, 2000, 0.5, 0.5);
    let plan = planner(&doc, HD).plan(60);
    let (screen, whole) = (&plan.screen[0], plan.masks[0].rect);
    assert!(whole.x0 < screen.place.x0, "the zoom must cut the mask");
    let (x0, y0) = back(screen, Point::new(whole.x0, whole.y0));
    close(x0, 0.1, 1e-9);
    close(y0, 0.1, 1e-9);
}

#[test]
fn highlights_are_cut_to_the_card_and_make_one_layer() {
    let mut doc = document(2000);
    let dim = |dim| MaskEffect::Highlight { dim };
    mask(&mut doc, 0, 2000, boxed(0.0, 0.0, 0.5, 0.5), dim(0.4));
    mask(&mut doc, 0, 2000, boxed(0.5, 0.5, 0.2, 0.2), dim(0.7));
    zoomed(&mut doc, 0, 2000, 0.5, 0.5);
    let plan = planner(&doc, HD).plan(60);
    let light = plan.highlight.expect("a highlight");
    assert_eq!((light.rects.len(), light.dim), (2, 0.7));
    let place = plan.screen[0].place;
    assert_eq!((light.rects[0].x0, light.rects[0].y0), (place.x0, place.y0));
    assert!(plan.masks.is_empty());
}

#[test]
fn a_page_point_lands_where_the_screen_shows_that_pixel() {
    for (crop, zoom, fit) in [
        (None, false, VideoFit::Fit),
        (Some(boxed(0.2, 0.1, 0.5, 0.6)), false, VideoFit::Fit),
        (None, true, VideoFit::Fit),
        (Some(boxed(0.2, 0.1, 0.5, 0.6)), true, VideoFit::Fill),
    ] {
        let mut doc = document(2000);
        doc.crop = crop;
        doc.style.fit = fit;
        doc.style.aspect = VideoAspect::Square;
        note(&mut doc, 0, 2000);
        if zoom {
            zoomed(&mut doc, 0, 2000, 0.3, 0.3);
        }
        let plan = planner(&doc, (1080, 1080)).plan(60);
        let (layer, a) = (&plan.screen[0], &plan.annotations[0]);
        for (px, py) in [(0.0, 0.0), (600.0, 300.0), (1920.0, 1080.0)] {
            let want = on_frame(layer, px / 1920.0, py / 1080.0);
            close(a.page_origin.x + px * a.page_scale, want.x, 1e-6);
            close(a.page_origin.y + py * a.page_scale, want.y, 1e-6);
        }
    }
}

#[test]
fn items_keep_the_documents_order_and_the_last_title_wins() {
    let mut doc = document(2000);
    note(&mut doc, 500, 1500);
    note(&mut doc, 0, 2000);
    card(&mut doc, 0, 2000, "under");
    card(&mut doc, 0, 2000, "over");
    let plan = planner(&doc, HD).plan(60);
    let ids: Vec<_> = plan.annotations.iter().map(|a| a.id).collect();
    assert_eq!(ids, [doc.annotations[0].id, doc.annotations[1].id]);
    let title = plan.title.expect("a title");
    assert_eq!(title.text.text, "over");
    assert_eq!(title.anchor.point, Point::new(960.0, 540.0));
    assert_eq!(title.anchor.at, Alignment::Center);
}

#[test]
fn a_720p_plan_is_the_4k_plan_scaled() {
    let mut doc = document(2000);
    mask(
        &mut doc,
        0,
        2000,
        boxed(0.3, 0.3, 0.2, 0.1),
        MaskEffect::BLUR,
    );
    mask(
        &mut doc,
        0,
        2000,
        boxed(0.5, 0.5, 0.2, 0.1),
        MaskEffect::PIXELATE,
    );
    note(&mut doc, 0, 2000);
    card(&mut doc, 0, 2000, "Hello");
    image(&mut doc, 0, ImagePlace::Fit).corners = 0.1;
    doc.style.watermark = Some(Watermark::new("assets/logo.png".into()));
    zoomed(&mut doc, 0, 2000, 0.4, 0.4);
    let small = planner(&doc, (1280, 720)).plan(60);
    let large = planner(&doc, (3840, 2160)).plan(60);
    assert_eq!(small.background, doc.style.background);
    for (s, l) in small.masks.iter().zip(&large.masks) {
        close(l.rect.x0, s.rect.x0 * 3.0, 1e-6);
        close(l.rect.y1, s.rect.y1 * 3.0, 1e-6);
        let size = |paint| match paint {
            MaskPaint::Blur { radius } => radius,
            MaskPaint::Pixelate { block } => block,
        };
        close(size(l.paint), size(s.paint) * 3.0, 1e-6);
    }
    let (s, l) = (&small.annotations[0], &large.annotations[0]);
    close(l.page_scale, s.page_scale * 3.0, 1e-9);
    close(l.page_origin.x, s.page_origin.x * 3.0, 1e-6);
    let (s, l) = (small.title.expect("title"), large.title.expect("title"));
    close(l.text_scale, s.text_scale * 3.0, 1e-9);
    let (s, l) = (&small.images[0], &large.images[0]);
    close(l.place.x1, s.place.x1 * 3.0, 1e-6);
    close(l.corner_radius, s.corner_radius * 3.0, 1e-9);
    let mark = small.watermark.expect("watermark");
    assert_eq!(mark.image, Path::new("/project/assets/logo.png"));
    close(mark.width, 0.15 * 720.0, 1e-9);
    close(mark.anchor.point.x, 1280.0 - 40.0 * 720.0 / 1080.0, 1e-9);
    assert_eq!(mark.anchor.at, Alignment::BottomTrailing);
    let big = large.watermark.expect("watermark");
    close(big.anchor.point.y, mark.anchor.point.y * 3.0, 1e-6);
}

#[test]
fn a_frame_is_the_same_alone_in_order_and_after_a_seek() {
    let mut doc = document(4000);
    note(&mut doc, 0, 4000);
    zoomed(&mut doc, 1000, 3000, 0.4, 0.4);
    doc.zoom.cues[0].ease = ZoomEase::Spring;
    let p = planner(&doc, HD);
    let in_order: Vec<_> = (0..200).map(|f| p.plan(f)).collect();
    p.plan(10);
    assert_eq!(p.plan(150), in_order[150]);
    assert_eq!(planner(&doc, HD).plan(150), in_order[150]);
    let motion = Motion::new(&doc, &TimeMap::new(&doc), &[], HD);
    let mut screen = FramePlan::default();
    motion.fill(150, &mut screen);
    assert_eq!(screen.screen, in_order[150].screen);
}

#[test]
fn the_frame_size_is_even_and_at_most_4096_long() {
    let mut doc = document(1000);
    let mut size = |aspect, short| {
        doc.style.aspect = aspect;
        frame_size(&doc, short)
    };
    assert_eq!(size(VideoAspect::Auto, 1080), (1920, 1080));
    assert_eq!(size(VideoAspect::SixteenNine, 720), (1280, 720));
    assert_eq!(size(VideoAspect::NineSixteen, 1080), (1080, 1920));
    assert_eq!(size(VideoAspect::Square, 1080), (1080, 1080));
    assert_eq!(size(VideoAspect::FourFive, 1080), (1080, 1350));
    assert_eq!(size(VideoAspect::FourThree, 1080), (1440, 1080));
    assert_eq!(size(VideoAspect::SixteenNine, 4320), (4096, 2304));
    assert_eq!(size(VideoAspect::NineSixteen, 4320), (2304, 4096));
    assert_eq!(size(VideoAspect::SixteenNine, 481), (856, 482));
    doc.style.aspect = VideoAspect::Auto;
    doc.crop = Some(boxed(0.0, 0.0, 0.5, 1.0));
    assert_eq!(frame_size(&doc, 1080), (1080, 1216));
    doc.sources[0].width = 20000;
    doc.crop = None;
    assert_eq!(frame_size(&doc, 1080), (4096, 222));
}

#[test]
#[ignore = "a measurement"]
#[allow(clippy::print_stdout)]
fn time_per_frame_with_200_items_over_an_hour() {
    let mut doc = document(3_600_000);
    let effects = [
        MaskEffect::BLUR,
        MaskEffect::PIXELATE,
        MaskEffect::HIGHLIGHT,
    ];
    for i in 0..200 {
        let start = i * 17_000;
        match i % 3 {
            0 => mask(
                &mut doc,
                start,
                start + 120_000,
                boxed(0.2, 0.2, 0.3, 0.3),
                effects[(i / 3 % 3) as usize],
            ),
            1 => {
                note(&mut doc, start, start + 120_000);
            }
            _ => card(&mut doc, start, start + 5000, "Chapter"),
        }
    }
    let records = SourceRecords {
        source: source(),
        pointer: &[],
        clicks: &[],
        keys: &[],
    };
    let built = Instant::now();
    let p = Planner::new(&doc, &[records], HD, Path::new("/project"));
    let built = built.elapsed();
    let frames = 20_000;
    let timed = Instant::now();
    let items: usize = (0..frames)
        .map(|i| {
            let plan = p.plan(i * 7919 % 216_000);
            plan.annotations.len() + plan.masks.len()
        })
        .sum();
    let each = timed.elapsed() / frames as u32;
    println!(
        "built in {built:?}; {each:?} a frame, {} items on average",
        items as f64 / frames as f64
    );
}
