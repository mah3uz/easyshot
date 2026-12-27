use crate::support::{Film, compositor, layer, plan};
use crate::together::{everything, films};
use es_compose::{ColorRange, Compositor, FrameFormat, RING};
use es_geom::Rect;
use es_model::studio::{FramePlan, ShadowLayer, Ticks, VideoStyle};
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

fn measure(c: &mut Compositor, name: &str, films: &[&Film], plan_at: impl Fn(usize) -> FramePlan) {
    let pictures: Vec<_> = (1..)
        .zip(films)
        .map(|(source, film)| film.picture(source, Ticks::ZERO))
        .collect();
    let plans: Vec<_> = (0..FRAMES).map(plan_at).collect();
    for format in [FrameFormat::Bgra, FrameFormat::Nv12] {
        let (mut single, mut ring, mut submits) = (Vec::new(), Vec::new(), Vec::new());
        c.submit(&plans[0], &pictures, &[], format)
            .expect("submitted");
        c.finish().expect("finished");
        for plan in &plans {
            let start = Instant::now();
            c.submit(plan, &pictures, &[], format).expect("submitted");
            c.finish().expect("finished");
            single.push(start.elapsed());
        }
        report(&format!("{name} {format:?}, one at a time"), &mut single);
        for plan in &plans {
            let start = Instant::now();
            if c.in_flight() == RING {
                c.finish().expect("finished");
            }
            let submit = Instant::now();
            c.submit(plan, &pictures, &[], format).expect("submitted");
            submits.push(submit.elapsed());
            ring.push(start.elapsed());
        }
        while c.finish().expect("finished").is_some() {}
        report(&format!("{name} {format:?}, ring"), &mut ring);
        report(&format!("{name} {format:?}, submit alone"), &mut submits);
    }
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
        measure(&mut c, &format!("{h}p plain"), &[&film], |_| plan.clone());

        let face = &films()[1];
        measure(&mut c, &format!("{h}p everything"), &[&film, face], |i| {
            let mut plan = everything(hf / 720.0);
            if let Some(cursor) = &mut plan.cursor {
                cursor.hotspot.x += i as f64;
            }
            for mask in &mut plan.masks {
                mask.rect.x1 += i as f64 * 0.7;
            }
            plan
        });
    }
}
