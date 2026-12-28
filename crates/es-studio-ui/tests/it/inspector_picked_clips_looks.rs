use crate::inspector_picked_clips::{after_the_speed, with_two_tracks};
use crate::inspector_picked_sounds::select;
use crate::sources_looks::{MODES, open, talk};
use crate::studio::{Studio, gpu};
use crate::timeline::{ids, on_clip, seek, split};
use crate::timeline_marks::at_speed;
use es_studio::ops::ClipSet;
use es_studio_ui::Item;
use es_studio_ui::inspector::{PickedKnob, Tab};
use es_studio_ui::timeline::Spot;
use gpui::point;
use std::time::Duration;

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("picked-clips-{name}"));
}

fn show(studio: &mut Studio, clips: &[usize]) {
    let ids = ids(studio);
    let items: Vec<Item> = clips.iter().map(|i| Item::Clip(ids[*i])).collect();
    select(studio, &items);
    studio.inspector(|i, _, cx| i.show(Tab::Clip, cx));
}

#[test]
#[ignore = "makes pictures to look at"]
fn picked_clips() {
    if gpu("picked_clips").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let video = "gradients=s=1280x720:speed=0.02:nb_colors=5:seed=3";
        let recording = with_two_tracks("Settings window.easyshotrec", video, 20);
        recording.keep_cursor_apart();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.apply([split(150, 30), split(330, 30)]);
        let title = "Talk at the spring conference in the large hall, second day.mp4";
        let file = talk(&recording, title, 7, 6);
        studio.sources(|s, cx| s.add(vec![file], Spot::End, cx));
        studio.until_added();
        seek(&mut studio, 60);
        let first = on_clip(&mut studio, 100);
        studio.click(first, Default::default());
        take(&mut studio, &format!("1-tab-beside-the-one-in-use-{name}"));
        show(&mut studio, &[0]);
        take(&mut studio, &format!("2-one-{name}"));
        show(&mut studio, &[3]);
        take(&mut studio, &format!("3-one-with-a-long-name-{name}"));

        let track =
            studio.inspector(|i, _, cx| i.picked_slider(PickedKnob::ClipSpeed).read(cx).track());
        let at = |along: f32| point(track.left() + track.size.width * along, track.center().y);
        show(&mut studio, &[0]);
        studio.press(at(0.1));
        studio.move_to(at(0.25), true);
        take(&mut studio, &format!("4-sliding-{name}"));
        studio.move_to(at(1.), true);
        studio.release(at(1.));
        let faster = at_speed(&mut studio, 1, 400);
        let looks = ClipSet {
            hide_cursor: Some(true),
            ..ClipSet::new(ids(&mut studio)[1])
        };
        studio.apply([faster, looks.into()]);
        show(&mut studio, &[1]);
        after_the_speed(&mut studio, 2);
        studio.key("enter");
        take(&mut studio, &format!("5-muted-with-the-keyboard-{name}"));
        show(&mut studio, &[0, 1, 2]);
        take(&mut studio, &format!("6-several-mixed-{name}"));
        studio.right_click(first);
        studio.key("down");
        take(&mut studio, &format!("7-menu-{name}"));
        studio.key("escape");

        let normal = at_speed(&mut studio, 0, 100);
        studio.apply([normal, split(20, 30)]);
        show(&mut studio, &[0]);
        studio.press(at(0.1));
        studio.move_to(at(1.), true);
        studio.release(at(1.));
        take(&mut studio, &format!("8-too-fast-refused-{name}"));
        studio.key("ctrl-s");
        studio.end();

        let agent = recording.agent();
        recording.set("cursor_in_video", true.into());
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        show(&mut studio, &[1]);
        take(&mut studio, &format!("9-read-only-small-{name}"));
        drop(agent);
        studio.end();
    }
}
