use super::*;
use es_overlays::record::placement::remembered;

const BARSIZE: Size = Size::new(CONTROL.width, CONTROL.height + TIP_ROOM);

fn on(placement: &Placement) -> (String, Rect) {
    match placement {
        Placement::On { output, origin } => (
            output.0.clone(),
            Rect::new(
                origin.x,
                origin.y,
                origin.x + BARSIZE.width,
                origin.y + BARSIZE.height,
            ),
        ),
        Placement::Tray => panic!("expected a bar on screen"),
    }
}

fn clear_of(bar: Rect, area: Rect) -> bool {
    let i = bar.intersect(area);
    i.width() <= 0. || i.height() <= 0.
}

#[test]
fn the_control_bar_stays_out_of_an_area_near_each_edge() {
    let one = vec![output("A", 0., 1280., 720.)];
    let cases = [
        ("top", Rect::new(100., 0., 1000., 200.)),
        ("bottom", Rect::new(100., 400., 1000., 720.)),
        ("left", Rect::new(0., 100., 500., 600.)),
        ("right", Rect::new(900., 100., 1280., 700.)),
        ("middle", Rect::new(300., 100., 900., 600.)),
    ];
    for (name, area) in cases {
        let placed = control_bar(&Recorded::Area(area), &one, BARSIZE, true);
        let (out, bar) = on(&placed);
        assert_eq!(out, "A", "{name}");
        assert!(clear_of(bar, area), "{name}: {bar:?} covers {area:?}");
        assert!(
            bar.y0 >= 4. && bar.y1 <= 716.,
            "{name}: {bar:?} leaves the output"
        );
    }
    let low = Rect::new(100., 400., 1000., 720.);
    let (_, bar) = on(&control_bar(&Recorded::Area(low), &one, BARSIZE, true));
    assert_eq!(bar.y1, 392., "no room below, so just above");
    let mid = Rect::new(300., 100., 900., 620.);
    let (_, bar) = on(&control_bar(&Recorded::Area(mid), &one, BARSIZE, true));
    assert_eq!(bar.y0, 628., "home would cover it, so just below");
    let small = Rect::new(100., 0., 1000., 200.);
    let (_, bar) = on(&control_bar(&Recorded::Area(small), &one, BARSIZE, true));
    assert_eq!(
        bar.origin(),
        Point::new(499., 604.),
        "home, as the capture bar"
    );
}

#[test]
fn an_area_with_no_room_around_it_sends_the_bar_elsewhere() {
    let tall = Rect::new(0., 30., 700., 700.);
    let one = vec![output("A", 0., 1280., 720.)];
    assert_eq!(
        control_bar(&Recorded::Area(tall), &one, BARSIZE, true),
        Placement::On {
            output: OutputId("A".into()),
            origin: Point::new(1280. - 16. - BARSIZE.width, 720. - 48. - BARSIZE.height),
        },
        "nowhere clear, so inside the video in the bottom-right corner"
    );
    let two = vec![
        output("A", 0., 1280., 720.),
        output("B", 1280., 1920., 1080.),
    ];
    let (out, bar) = on(&control_bar(&Recorded::Area(tall), &two, BARSIZE, true));
    assert_eq!(out, "B");
    assert!(bar.x0 >= 1280.);
}

#[test]
fn a_whole_screen_bar_goes_to_the_other_monitor() {
    let two = vec![
        output("A", 0., 1280., 720.),
        output("B", 1280., 1920., 1080.),
    ];
    let whole = Recorded::Display(OutputId("A".into()));
    let (out, bar) = on(&control_bar(&whole, &two, BARSIZE, true));
    assert_eq!(out, "B", "nothing of the bar is in the video");
    assert_eq!(
        bar.origin(),
        Point::new(1280. + 960. - 141., 1080. - 48. - 68.)
    );
    let (out, _) = on(&control_bar(
        &Recorded::Display(OutputId("B".into())),
        &two,
        BARSIZE,
        true,
    ));
    assert_eq!(out, "A");
}

#[test]
fn a_whole_screen_bar_on_the_only_monitor_sits_in_a_corner_of_it() {
    let one = vec![output("A", 0., 1280., 720.)];
    let whole = Recorded::Display(OutputId("A".into()));
    let (out, bar) = on(&control_bar(&whole, &one, BARSIZE, true));
    assert_eq!(out, "A");
    assert!(
        bar.x0 >= 0. && bar.x1 <= 1280. && bar.y0 >= 0. && bar.y1 <= 720.,
        "{bar:?} leaves the output"
    );
    assert!(bar.x0 > 640. && bar.y0 > 360., "bottom-right: {bar:?}");
}

#[test]
fn a_whole_screen_bar_that_is_switched_off_leaves_the_tray() {
    let one = vec![output("A", 0., 1280., 720.)];
    let two = vec![
        output("A", 0., 1280., 720.),
        output("B", 1280., 1920., 1080.),
    ];
    let whole = Recorded::Display(OutputId("A".into()));
    assert_eq!(control_bar(&whole, &one, BARSIZE, false), Placement::Tray);
    assert_eq!(control_bar(&whole, &two, BARSIZE, false), Placement::Tray);
}

#[test]
fn the_switch_does_not_move_a_region_bar() {
    let one = vec![output("A", 0., 1280., 720.)];
    let area = Recorded::Area(Rect::new(100., 0., 1000., 200.));
    assert_eq!(
        control_bar(&area, &one, BARSIZE, false),
        control_bar(&area, &one, BARSIZE, true)
    );
}

#[test]
fn the_highlight_dims_everything_but_the_area() {
    let out = Rect::new(0., 0., 1280., 720.);
    let area = Rect::new(100., 50., 600., 400.);
    let strips = highlight_strips(area, out);
    assert_eq!(strips.len(), 4);
    let covered: f64 = strips.iter().map(|r| r.width() * r.height()).sum();
    assert_eq!(
        covered,
        out.width() * out.height() - area.width() * area.height()
    );
    assert!(strips.iter().all(|r| clear_of(*r, area)));
    assert_eq!(
        highlight_strips(Rect::new(0., 0., 600., 720.), out).len(),
        1
    );
}

// A layer surface is sized in whole pixels; a strip that rounds to 0 is a protocol error
// that takes down the daemon's Wayland connection.
#[test]
fn a_highlight_strip_thinner_than_a_pixel_is_not_opened() {
    let out = Rect::new(0., 0., 1280., 720.);
    let area = Rect::new(0.4, 50., 1279.7, 719.5);
    let strips = highlight_strips(area, out);
    assert_eq!(strips.len(), 1, "{strips:?}");
    assert!(strips.iter().all(|r| r.width() >= 1. && r.height() >= 1.));
}

// Timer menu: 248 high, 8 above the 64-high bar; 4 padding and a 24-high header above the rows.

#[test]
fn a_window_is_recorded_like_an_area_and_its_bar_stays_out_of_the_video() {
    let one = vec![output("A", 0., 1280., 720.)];
    let window = Rect::new(200., 80., 1000., 640.);
    let placed = control_bar(&Recorded::Area(window), &one, BARSIZE, true);
    let (out, bar) = on(&placed);
    assert_eq!(out, "A");
    assert!(clear_of(bar, window), "{bar:?} covers {window:?}");
}

#[test]
fn the_spot_the_user_left_is_used_on_that_output_and_kept_on_it() {
    let two = vec![
        output("A", 0., 1280., 720.),
        output("B", 1280., 1920., 1080.),
    ];
    let home = Placement::On {
        output: OutputId("B".into()),
        origin: Point::new(2000., 900.),
    };
    let spots = |id: &OutputId| (id.0 == "B").then_some(Point::new(100., 50.));
    assert_eq!(
        remembered(home.clone(), &two, BARSIZE, None, spots),
        Placement::On {
            output: OutputId("B".into()),
            origin: Point::new(1380., 50.),
        },
        "offset from the output's corner"
    );
    let elsewhere = Placement::On {
        output: OutputId("A".into()),
        origin: Point::new(499., 604.),
    };
    assert_eq!(
        remembered(elsewhere.clone(), &two, BARSIZE, None, spots),
        elsewhere,
        "no spot on this output"
    );
    let off = |_: &OutputId| Some(Point::new(5000., 5000.));
    assert_eq!(
        remembered(home, &two, BARSIZE, None, off),
        Placement::On {
            output: OutputId("B".into()),
            origin: Point::new(1280. + 1920. - BARSIZE.width, 1080. - BARSIZE.height),
        },
        "a spot from a larger screen is pulled back on"
    );
    assert_eq!(
        remembered(Placement::Tray, &two, BARSIZE, None, spots),
        Placement::Tray
    );
}

#[test]
fn a_remembered_spot_over_the_recorded_area_is_not_used() {
    let one = vec![output("A", 0., 1280., 720.)];
    let area = Rect::new(200., 80., 1000., 640.);
    let placed = control_bar(&Recorded::Area(area), &one, BARSIZE, true);
    let over = |_: &OutputId| Some(Point::new(500., 300.));
    let shown = remembered(placed.clone(), &one, BARSIZE, Some(area), over);
    assert_eq!(
        shown, placed,
        "the spot covers the video, the clear placement wins"
    );
    let beside = |_: &OutputId| Some(Point::new(0., 0.));
    let Placement::On { origin, .. } = remembered(placed, &one, BARSIZE, Some(area), beside) else {
        panic!("no placement");
    };
    assert_eq!(
        origin,
        Point::new(0., 0.),
        "a spot clear of the video is kept"
    );
}

#[test]
fn a_whole_screen_recording_keeps_the_remembered_spot_inside_the_video() {
    let one = vec![output("A", 0., 1280., 720.)];
    let placed = control_bar(
        &Recorded::Display(OutputId("A".into())),
        &one,
        BARSIZE,
        true,
    );
    let over = |_: &OutputId| Some(Point::new(500., 300.));
    let Placement::On { origin, .. } = remembered(placed, &one, BARSIZE, None, over) else {
        panic!("no placement");
    };
    assert_eq!(origin, Point::new(500., 300.));
}
