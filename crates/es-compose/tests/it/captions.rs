use crate::sprites::swatch;
use crate::support::{Film, compositor, draw, layer, plan, rgb, whole};
use es_anno::BundledText;
use es_compose::{FrameFormat, OutputFrame};
use es_geom::{PVec, Point, Rgba};
use es_model::background::Alignment;
use es_model::shape::{AnnoShape, ArrowProps, NumberedProps, ShapeKind, TextProps};
use es_model::studio::{
    Anchor, AnnotationId, AnnotationLayer, CaptionLayer, CaptionStyle, CaptionWord, FramePlan,
    ItemId,
};

const SIZE: (u32, u32) = (640, 200);
const WHITE: Rgba = Rgba::new(1.0, 1.0, 1.0, 1.0);
const RED: Rgba = Rgba::new(1.0, 0.0, 0.0, 1.0);

pub fn caption(lines: &[&[&str]], spoken: Option<usize>, style: &CaptionStyle) -> CaptionLayer {
    let mut words = 0..;
    CaptionLayer {
        lines: lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|word| CaptionWord {
                        text: (*word).into(),
                        spoken: words.next() == spoken,
                    })
                    .collect()
            })
            .collect(),
        anchor: Anchor {
            point: Point::new(320.0, 190.0),
            at: Alignment::Bottom,
        },
        font_family: style.font_family.clone(),
        font_size: 36.0,
        color: WHITE,
        spoken_color: RED,
        background: style.background,
        opacity: 1.0,
    }
}

fn pixels(frame: &OutputFrame) -> impl Iterator<Item = (u32, u32, [u8; 3])> {
    (0..frame.height)
        .flat_map(|y| (0..frame.width).map(move |x| (x, y)))
        .map(|(x, y)| (x, y, rgb(frame, x, y)))
}

fn middle_of_red(frame: &OutputFrame) -> f64 {
    let red: Vec<u32> = pixels(frame)
        .filter(|(_, _, [r, g, _])| *r > 200 && *g < 40)
        .map(|(x, _, _)| x)
        .collect();
    assert!(red.len() > 20, "a word is red");
    red.iter().map(|&x| f64::from(x)).sum::<f64>() / red.len() as f64
}

#[test]
fn the_line_stays_still_while_the_spoken_word_moves_along_it() {
    let Some(mut c) = compositor("the_line_stays_still") else {
        return;
    };
    let text = BundledText::installed();
    for (language, line, rightwards) in [
        ("English", ["AVATAR", "Wolf", "fly", "Total"], true),
        ("Bengali", ["নতুন", "চালান", "তৈরি", "করুন"], true),
        ("Arabic", ["افتح", "صفحة", "الفواتير", "الآن"], false),
        ("Japanese", ["請求書", "の", "ページ", "を"], true),
    ] {
        let layout = text.layout(&TextProps {
            text: line.concat(),
            ..TextProps::default()
        });
        if layout.has_missing_glyphs() {
            eprintln!("skipped {language}: no installed font has it");
            continue;
        }
        for style in [CaptionStyle::subtitle(), CaptionStyle::highlight()] {
            let mut show = |spoken| {
                let mut plan = plan(SIZE, Vec::new());
                plan.captions = Some(caption(&[&line], spoken, &style));
                draw(&mut c, &plan, &[], FrameFormat::Bgra)
            };
            let shape = |frame: &OutputFrame| -> Vec<u8> {
                pixels(frame).map(|(_, _, [red, _, _])| red).collect()
            };
            let still = shape(&show(None));
            let mut last = None;
            for word in 0..line.len() {
                let frame = show(Some(word));
                assert!(shape(&frame) == still, "{language}: word {word} moved");
                let at = middle_of_red(&frame);
                if let Some(last) = last {
                    assert_eq!(at > last, rightwards, "{language}: word {word}");
                }
                last = Some(at);
            }
        }
    }
}

#[test]
fn every_line_is_centred_and_a_wide_one_is_made_to_fit() {
    let Some(mut c) = compositor("every_line_is_centred") else {
        return;
    };
    let wide = ["supercalifragilistic"; 5];
    for lines in [&[&["Hi"][..], &["a", "wider", "line"]][..], &[&wide]] {
        let mut plan = plan(SIZE, Vec::new());
        plan.captions = Some(caption(lines, None, &CaptionStyle::subtitle()));
        let frame = draw(&mut c, &plan, &[], FrameFormat::Bgra);
        let ink = |rows: std::ops::Range<u32>| {
            pixels(&frame)
                .filter(|(_, y, [r, ..])| rows.contains(y) && *r > 60)
                .fold((SIZE.0, 0), |(l, r), (x, ..)| (l.min(x), r.max(x)))
        };
        let middle = if lines.len() == 2 { 133 } else { 0 };
        for rows in [0..middle, middle..200] {
            if rows.is_empty() {
                continue;
            }
            let (left, right) = ink(rows);
            assert!((left + right).abs_diff(640) <= 6, "{left}..{right}");
            assert!(left >= 19 && right < 621, "{left}..{right}");
        }
    }
}

#[test]
fn a_caption_with_no_words_draws_nothing() {
    let Some(mut c) = compositor("a_caption_with_no_words") else {
        return;
    };
    for lines in [&[][..], &[&[][..]], &[&[""]]] {
        let mut plan = plan(SIZE, Vec::new());
        plan.captions = Some(caption(lines, None, &CaptionStyle::subtitle()));
        let film = Film::grey(SIZE, |_, _| 90);
        plan.screen = vec![layer(1, whole(SIZE))];
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        assert!(pixels(&frame).all(|(_, _, p)| p == [90; 3]), "{lines:?}");
    }
}

fn scaled(times: u32) -> FramePlan {
    let k = f64::from(times);
    let mut plan = plan((SIZE.0 * times, SIZE.1 * times), Vec::new());
    let mut words = caption(
        &[&["the", "same", "words"]],
        Some(1),
        &CaptionStyle::highlight(),
    );
    words.font_size *= k;
    words.anchor.point = Point::new(320.0 * k, 190.0 * k);
    words.color = Rgba::new(0.2, 0.9, 1.0, 1.0);
    plan.captions = Some(words);
    let arrow = ArrowProps {
        end: PVec::new(300.0, 60.0),
        swatch: swatch(1.0, 0.8, 0.0),
        ..ArrowProps::default()
    };
    let number = NumberedProps::default();
    let shapes = [
        AnnoShape::new(30.0, 30.0, ShapeKind::Arrow(arrow)),
        AnnoShape::new(480.0, 20.0, ShapeKind::Numbered(number)),
    ];
    plan.annotations = (1..)
        .zip(shapes)
        .map(|(id, shape)| AnnotationLayer {
            id: AnnotationId::from_number(id),
            shape,
            page_origin: Point::ZERO,
            page_scale: k,
            opacity: 1.0,
        })
        .collect();
    plan
}

#[test]
fn a_larger_frame_is_the_same_picture_enlarged() {
    let Some(mut c) = compositor("a_larger_frame") else {
        return;
    };
    let small = draw(&mut c, &scaled(1), &[], FrameFormat::Bgra);
    let large = draw(&mut c, &scaled(3), &[], FrameFormat::Bgra);
    let apart = |shift: u32| {
        let mut difference = 0.0;
        for (x, y, small) in pixels(&small).filter(|(x, ..)| x + shift < SIZE.0) {
            for (channel, value) in small.into_iter().enumerate() {
                let at = |i: u32| rgb(&large, (x + shift) * 3 + i % 3, y * 3 + i / 3);
                let sum: u32 = (0..9).map(|i| u32::from(at(i)[channel])).sum();
                difference += (f64::from(value) - f64::from(sum) / 9.0).abs();
            }
        }
        difference
    };
    let (there, beside) = (apart(0), apart(1));
    assert!(there < beside / 2.0, "{there}, {beside} a pixel beside");
}
