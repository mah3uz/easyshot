use crate::motion::*;
use crate::motion_zoom::*;
use es_model::streams::PointerRecord;
use es_model::studio::*;
use es_studio::motion::Motion;

const SHAPES: [(u32, u32); 3] = [(1080, 1920), (1080, 1080), (1080, 1350)];

fn following(duration: i64) -> EditDocument {
    let mut doc = bare(duration);
    doc.style.fit = VideoFit::FollowPointer;
    doc
}

fn views(motion: &Motion, frames: std::ops::Range<i64>) -> Vec<UnitRect> {
    frames.map(|f| plan(motion, f).screen[0].crop).collect()
}

fn still(x: f64) -> Recorded {
    moving(vec![point(0, x, 0.5)])
}

fn width(size: (u32, u32)) -> f64 {
    f64::from(size.0) / f64::from(size.1) / (16.0 / 9.0)
}

fn shows(v: &UnitRect, x: f64) -> bool {
    v.x - 1e-9 <= x && x <= v.x + v.w + 1e-9
}

fn largest_step(views: &[UnitRect]) -> f64 {
    let centre = |v: &UnitRect| v.x + v.w / 2.0;
    let steps = views
        .windows(2)
        .map(|w| (centre(&w[1]) - centre(&w[0])).abs());
    steps.fold(0.0, f64::max)
}

#[test]
fn a_still_pointer_is_held_in_the_middle_of_a_view_that_fills_the_shape() {
    let doc = following(10_000);
    for size in SHAPES {
        for x in [0.0, 0.1, 0.3, 0.5, 0.77, 1.0] {
            let motion = motion(&doc, &still(x), size);
            let all = views(&motion, 0..600);
            let v = all[0];
            close(v.w, width(size), 1e-9);
            close(v.h, 1.0, 1e-9);
            assert!(shows(&v, x), "{size:?} {x} {v:?}");
            if v.w < 0.5 {
                close(v.x, (x - v.w / 2.0).clamp(0.0, 1.0 - v.w), 1e-9);
            }
            assert!(all.iter().all(|other| *other == v), "{size:?} {x}");
        }
    }
}

#[test]
fn a_pointer_that_shakes_in_place_does_not_move_the_view() {
    let doc = following(10_000);
    let shaking = (0..500).map(|i| point(i * 20, 0.4 + 0.02 * (i % 3) as f64, 0.5));
    let motion = motion(&doc, &moving(shaking.collect()), SHAPES[0]);
    assert_eq!(largest_step(&views(&motion, 0..600)), 0.0);
}

#[test]
fn a_slow_pointer_is_followed_smoothly_and_stays_in_view() {
    let doc = following(20_000);
    let path: Vec<PointerRecord> = (0..1000)
        .map(|i| point(i * 20, i as f64 / 999.0, 0.5))
        .collect();
    for size in SHAPES {
        let motion = motion(&doc, &moving(path.clone()), size);
        let all = views(&motion, 0..1200);
        assert!(largest_step(&all) < 0.02, "{}", largest_step(&all));
        for (f, v) in all.iter().enumerate() {
            let x = f as f64 * 1000.0 / 60.0 / 20.0 / 999.0;
            assert!(shows(v, x.min(1.0)), "{size:?} {x} {v:?}");
        }
        close(all[1199].x + all[1199].w, 1.0, 1e-3);
    }
}

#[test]
fn after_a_jump_the_view_springs_to_the_pointer() {
    let doc = following(20_000);
    let recorded = moving(vec![point(0, 0.2, 0.5), point(5000, 0.8, 0.5)]);
    for size in SHAPES {
        let motion = motion(&doc, &recorded, size);
        let all = views(&motion, 0..600);
        assert!(largest_step(&all) < 0.05, "{}", largest_step(&all));
        assert!(shows(&all[299], 0.2) && shows(&all[360], 0.8), "{size:?}");
        close(
            all[599].x,
            (0.8 - width(size) / 2.0).min(1.0 - width(size)),
            1e-3,
        );
    }
}

#[test]
fn a_cut_does_not_make_the_view_jump() {
    let mut doc = following(30_000);
    let second = doc.next_id.mint();
    doc.clips[0].span = span(0, 5000);
    doc.clips.push(Clip::new(second, span(15_000, 30_000)));
    let recorded = moving(vec![point(0, 0.2, 0.5), point(12_000, 0.8, 0.5)]);
    let motion = motion(&doc, &recorded, SHAPES[0]);
    let all = views(&motion, 0..600);
    close(all[299].x, 0.2 - width(SHAPES[0]) / 2.0, 1e-9);
    assert!(largest_step(&all) < 0.05, "{}", largest_step(&all));
    assert!(shows(&all[360], 0.8), "{:?}", all[360]);
}

#[test]
fn a_zoom_goes_on_from_the_view_and_keeps_the_pointer_in_it() {
    for focus in [ZoomFocus::Pointer, ZoomFocus::Smart] {
        for size in SHAPES {
            for x in [0.05, 0.3, 0.5, 0.7, 0.95] {
                let mut doc = following(20_000);
                cue(&mut doc, 2000, 8000, focus).scale = 2.0;
                let motion = motion(&doc, &still(x), size);
                let all = views(&motion, 0..900);
                assert!(largest_step(&all) < 0.03, "{}", largest_step(&all));
                for v in &all {
                    assert!(shows(v, x), "{focus:?} {size:?} {x} {v:?}");
                }
                close(all[400].w, width(size) / 2.0, 1e-3);
            }
        }
    }
}
