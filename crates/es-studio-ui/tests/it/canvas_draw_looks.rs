use crate::canvas_draw::{choose, open_tools};
use crate::canvas_drawings::{boxed, drawn};
use crate::canvas_pin::{go, on_picture, style};
use crate::inspector_looks::{MODES, open, take};
use crate::inspector_picked_sounds::select;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::NONE;
use crate::timeline_drawings::{drawings, on, type_words};
use crate::timeline_zooms::zoom_over;
use es_model::Tool as Kind;
use es_model::shape::{FillStyle, GeoKind};
use es_model::studio::{VideoAspect, VideoFit};
use es_studio_ui::inspector::Tab;

fn paper() -> Recording {
    let video = "color=0xe9edf2:s=1280x720:r=30,drawgrid=w=160:h=90:t=1:c=gray@0.4";
    let name = "Recording 2026-02-03 of the settings window.easyshotrec";
    Recording::made_of(name, &["-f", "lavfi", "-i", video, "-t", "8"])
}

fn drag(studio: &mut Studio, way: &[(f32, f32)], is_let_go: bool) {
    let way: Vec<_> = way
        .iter()
        .map(|(x, y)| on_picture(studio, *x, *y))
        .collect();
    studio.press(way[0]);
    for at in &way[1..] {
        studio.hold(*at, NONE);
    }
    if is_let_go {
        studio.release(way[way.len() - 1]);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn drawing_on_the_video() {
    if gpu("drawing_on_the_video").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = paper();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.apply([style(0.05, VideoAspect::Auto, VideoFit::Fit)]);
        go(&mut studio, 20);
        take(&mut studio, &format!("draw-1-at-rest-{name}"));
        open_tools(&mut studio);
        studio.key("down");
        studio.key("down");
        take(&mut studio, &format!("draw-2-menu-{name}"));
        studio.key("escape");
        choose(&mut studio, Kind::Arrow);
        drag(&mut studio, &[(0.2, 0.7), (0.4, 0.4)], true);
        choose(&mut studio, Kind::Rectangle);
        drag(&mut studio, &[(0.5, 0.25), (0.6, 0.4), (0.8, 0.6)], false);
        take(&mut studio, &format!("draw-3-while-drawn-{name}"));
        let end = on_picture(&mut studio, 0.8, 0.6);
        studio.release(end);
        take(&mut studio, &format!("draw-4-drawn-{name}"));
        studio.key("escape");
        take(&mut studio, &format!("draw-5-select-again-{name}"));
        choose(&mut studio, Kind::Text);
        let at = on_picture(&mut studio, 0.15, 0.2);
        studio.click(at, NONE);
        type_words(&mut studio, "Press here first");
        take(&mut studio, &format!("draw-6-typed-{name}"));
        studio.key("escape");
        studio.key("escape");
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn drawing_in_a_zoom_and_in_a_tall_frame() {
    if gpu("drawing_in_a_zoom_and_in_a_tall_frame").is_none() {
        return;
    }
    let recording = paper();
    let (name, mode) = MODES[0];
    let mut studio = open(&recording, mode, 1100., 720.);
    studio.apply([style(0.05, VideoAspect::Auto, VideoFit::Fit)]);
    studio.apply([zoom_over(10..200)]);
    go(&mut studio, 90);
    choose(&mut studio, Kind::Freehand);
    let wave = [(0.2, 0.5), (0.3, 0.3), (0.4, 0.6), (0.5, 0.3), (0.6, 0.6)];
    drag(&mut studio, &wave, true);
    choose(&mut studio, Kind::NumberedCircle);
    let at = on_picture(&mut studio, 0.7, 0.3);
    studio.click(at, NONE);
    take(&mut studio, &format!("draw-7-in-a-zoom-smallest-{name}"));
    studio.apply([style(0.05, VideoAspect::NineSixteen, VideoFit::Fit)]);
    choose(&mut studio, Kind::Highlighter);
    drag(&mut studio, &[(0.02, 0.5), (0.3, 0.5), (0.8, 0.52)], false);
    take(&mut studio, &format!("draw-8-tall-frame-{name}"));
    studio.end();
}

#[test]
#[ignore = "makes pictures to look at"]
fn drawings_in_their_order() {
    if gpu("drawings_in_their_order").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = paper();
        let mut studio = open(&recording, mode, 1440., 900.);
        let filled = |geo, x| boxed(geo, FillStyle::Solid, [x, 200., 320., 240.]);
        studio.apply([
            drawn(&filled(GeoKind::Rectangle, 320.)),
            drawn(&filled(GeoKind::Ellipse, 520.)),
        ]);
        go(&mut studio, 20);
        let first = drawings(&mut studio)[0];
        select(&mut studio, &[first]);
        studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
        take(&mut studio, &format!("draw-9-order-in-the-tab-{name}"));
        let at = on(&mut studio, first, 60);
        studio.right_click(at);
        take(&mut studio, &format!("draw-10-order-in-the-menu-{name}"));
        studio.key("escape");
        studio.end();
    }
}
