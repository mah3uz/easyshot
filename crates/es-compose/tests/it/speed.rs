use crate::support::{Film, compositor, layer, plan};
use es_compose::{ColorRange, FrameFormat, RING};
use es_geom::Rect;
use es_model::studio::{ShadowLayer, Ticks, VideoStyle};
use std::time::{Duration, Instant};

const FRAMES: usize = 240;

fn report(name: &str, times: &mut [Duration]) {
    times.sort_unstable();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    eprintln!(
        "{name}: p50 {:.2} ms, p99 {:.2} ms",
        ms(times[times.len() / 2]),
        ms(times[times.len() * 99 / 100])
    );
}

#[test]
#[ignore = "prints timings"]
fn speed() {
    let Some(mut c) = compositor("speed") else {
        return;
    };
    for (w, h) in [(1920, 1080), (3840, 2160)] {
        let film = Film::new(
            (w, h),
            0,
            ColorRange::Limited,
            |x, y| (x + y) as u8,
            |x, y| [x as u8, y as u8],
        );
        let (wf, hf) = (f64::from(w), f64::from(h));
        let mut card = layer(1, Rect::new(wf * 0.07, hf * 0.07, wf * 0.93, hf * 0.93));
        card.corner_radius = hf / 90.0;
        card.shadow = Some(ShadowLayer {
            y_offset: hf * 0.015,
            radius: hf * 0.05,
            opacity: 0.35,
        });
        let mut plan = plan((w, h), vec![card]);
        plan.background = VideoStyle::default().background;
        for format in [FrameFormat::Bgra, FrameFormat::Nv12] {
            let picture = [film.picture(1, Ticks::ZERO)];
            c.submit(&plan, &picture, format).expect("submitted");
            c.finish().expect("finished");
            let mut single = Vec::new();
            for _ in 0..FRAMES {
                let start = Instant::now();
                c.submit(&plan, &picture, format).expect("submitted");
                c.finish().expect("finished");
                single.push(start.elapsed());
            }
            report(&format!("{h}p {format:?}, one at a time"), &mut single);
            let (mut ring, mut submits) = (Vec::new(), Vec::new());
            for _ in 0..FRAMES {
                let start = Instant::now();
                if c.in_flight() == RING {
                    c.finish().expect("finished");
                }
                let submit = Instant::now();
                c.submit(&plan, &picture, format).expect("submitted");
                submits.push(submit.elapsed());
                ring.push(start.elapsed());
            }
            while c.finish().expect("finished").is_some() {}
            report(&format!("{h}p {format:?}, ring"), &mut ring);
            report(&format!("{h}p {format:?}, submit alone"), &mut submits);
        }
    }
}
