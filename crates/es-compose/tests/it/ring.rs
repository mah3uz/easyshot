use crate::support::{Film, compositor, draw, layer, plan};
use es_compose::{Compositor, FrameFormat, OutputFrame, RING};
use es_geom::Rect;
use es_model::background::{BackgroundColor, BackgroundStyle};
use es_model::studio::{FramePlan, Ticks};

fn frames() -> Vec<(FramePlan, Film, FrameFormat)> {
    (0..24u32)
        .map(|i| {
            let size = if i % 5 == 4 { (101, 57) } else { (160, 90) };
            let source = if i % 7 == 6 { (33, 21) } else { (64, 36) };
            let film = Film::grey(source, |x, y| (x * 3 + y * 5 + i * 11) as u8);
            let left = f64::from(i);
            let mut plan = plan(
                size,
                vec![layer(1, Rect::new(left, 5.0, left + 70.0, 50.0))],
            );
            let shade = f64::from(i) / 24.0;
            plan.background =
                BackgroundStyle::Solid(BackgroundColor::custom(shade, 1.0 - shade, 0.5));
            let format = if i % 2 == 0 {
                FrameFormat::Bgra
            } else {
                FrameFormat::Nv12
            };
            (plan, film, format)
        })
        .collect()
}

fn through_the_ring(
    c: &mut Compositor,
    frames: &[(FramePlan, Film, FrameFormat)],
) -> Vec<OutputFrame> {
    let mut out = Vec::new();
    for (plan, film, format) in frames {
        if c.in_flight() == RING {
            out.extend(c.finish().expect("finished"));
        }
        c.submit(plan, &[film.picture(1, Ticks::ZERO)], &[], *format)
            .expect("submitted");
    }
    while let Some(frame) = c.finish().expect("finished") {
        out.push(frame);
    }
    out
}

#[test]
fn the_ring_gives_the_same_frames_in_the_same_order_as_one_at_a_time() {
    let Some(mut c) = compositor("the_ring") else {
        return;
    };
    let frames = frames();
    let single: Vec<_> = frames
        .iter()
        .map(|(plan, film, format)| draw(&mut c, plan, &[film], *format))
        .collect();
    for pair in single.windows(2) {
        assert_ne!(
            pair[0].data, pair[1].data,
            "frames must differ to show their order"
        );
    }
    let moved = std::thread::spawn(move || through_the_ring(&mut c, &frames))
        .join()
        .expect("the compositor works on another thread");
    assert!(moved == single);
}
