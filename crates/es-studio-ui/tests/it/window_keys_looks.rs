use crate::inspector_looks::{MODES, open};
use crate::recording::Recording;
use crate::studio::{Studio, gpu, marker_at};
use crate::timeline::{on_clip, split};
use crate::timeline_zooms::zoom_over;
use es_studio_ui::window::Part;

fn recording() -> Recording {
    let video = "gradients=s=1280x720:r=30:d=8:speed=0.02:nb_colors=5:seed=3";
    let inputs = ["-f", "lavfi", "-i", video, "-f", "lavfi", "-i", "sine=d=8"];
    Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &inputs,
    )
}

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    crate::inspector_looks::take(studio, name);
}

#[test]
#[ignore = "makes pictures to look at"]
fn parts_with_the_keyboard() {
    if gpu("parts_with_the_keyboard").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.apply([split(120, 30), zoom_over(60..120), marker_at(3., "Intro")]);
        let mut parts = Part::ALL.into_iter().cycle().skip(3);
        for _ in Part::ALL {
            studio.key("f6");
            let part = parts.next().unwrap();
            take(
                &mut studio,
                &format!("{}-f6-{part:?}-{name}", part as usize + 1),
            );
        }
        let clip = on_clip(&mut studio, 60);
        studio.right_click(clip);
        take(&mut studio, &format!("6-menu-of-a-clip-{name}"));
        studio.key("escape");
        studio.key("a");
        take(&mut studio, &format!("7-add-menu-{name}"));
        studio.end();
    }
}
