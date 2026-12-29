use crate::inspector_looks::{MODES, open, take};
use crate::inspector_words_looks::talk;
use crate::studio::{Studio, gpu};
use crate::timeline::{CTRL, NONE, beside, on_clip, split};
use crate::timeline_captions::{double_click, on_caption, settle, show};
use crate::timeline_masks::open_add;
use crate::timeline_menus::on_track;
use crate::timeline_zooms::zoom_over;
use es_studio_ui::inspector::Tab;

fn closer(studio: &mut Studio, times: usize) {
    let at = on_clip(studio, 60);
    for _ in 0..times {
        studio.wheel(at, 5., CTRL);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn captions_on_the_timeline() {
    if gpu("captions_on_the_timeline").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = talk();
        let mut studio = open(&recording, mode, 1440., 900.);
        open_add(&mut studio);
        take(&mut studio, &format!("lane-0-add-menu-{name}"));
        studio.key("escape");
        assert!(!studio.timeline(|t, _| t.has_menu()));
        show(&mut studio);
        studio.apply([split(300, 10), zoom_over(100..300)]);
        take(&mut studio, &format!("lane-1-whole-{name}"));
        closer(&mut studio, 2);
        let second = on_caption(&mut studio, 3);
        studio.move_to(second, false);
        take(&mut studio, &format!("lane-2-closer-pointer-{name}"));
        studio.inspector(|i, _, cx| {
            i.show(Tab::Captions, cx);
            i.show_words(true, cx);
        });
        studio.click(second, NONE);
        take(&mut studio, &format!("lane-3-selected-words-{name}"));
        studio.right_click(second);
        studio.key("down");
        take(&mut studio, &format!("lane-4-menu-{name}"));
        studio.key("escape");
        double_click(&mut studio, second);
        take(&mut studio, &format!("lane-5-editing-{name}"));
        studio.key("escape");
        studio.key("tab");
        take(&mut studio, &format!("lane-6-keyboard-focus-{name}"));
        studio.press(second);
        studio.hold(beside(second, 40.), NONE);
        take(&mut studio, &format!("lane-7-cannot-be-moved-{name}"));
        studio.release(second);
        let track = on_track(&mut studio, "Captions");
        studio.right_click(track);
        for key in ["down", "down", "down", "right"] {
            studio.key(key);
        }
        take(&mut studio, &format!("lane-8-track-menu-{name}"));
        studio.end();

        let mut studio = open(&recording, mode, 1100., 720.);
        settle(&mut studio);
        let third = on_caption(&mut studio, 2);
        studio.click(third, NONE);
        take(&mut studio, &format!("lane-9-smallest-{name}"));
        studio.end();
    }
}
