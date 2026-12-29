use crate::inspector_looks::{MODES, open, take};
use crate::inspector_words::{chosen_places, say};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_studio_ui::inspector::Tab;
use gpui::Modifiers;

const TALK: &str = "So, um, welcome back everybody. Today I want to show you how the new settings \
    window works, and why we moved a few things around. First, open the settings from the tray, \
    or press the shortcut you chose. You will see that the sidebar is shorter than before. \
    Recording, sharing and storage now have pages of their own. | \
    Let's start with recording. Here you choose the folder, the frame rate and the microphone. \
    If you have more than one microphone, um, easyshot remembers the last one you used. \
    The level meter shows you whether it can hear you, so say something and look at it. | \
    Next is sharing. A link can end after a day, a week or a month, and it can have a password. \
    Https://easyshot.example/a/very/long/address/that/does/not/fit/on/one/line is how a link looks. \
    When you delete a recording from the gallery, its link ends as well. | \
    Last, storage. This page shows how much space your recordings take, and what can go. \
    That is all for today. Thank you for watching, and see you next time.";

pub fn talk() -> Recording {
    let video = "gradients=s=1280x720:r=10:d=75:speed=0.02:nb_colors=5:seed=3";
    let inputs = ["-f", "lavfi", "-i", video, "-f", "lavfi", "-i", "sine=d=75"];
    let recording = Recording::made_of("Settings window.easyshotrec", &inputs);
    let mut at = 400;
    let mut said = Vec::new();
    for word in TALK.split_whitespace() {
        if word == "|" {
            at += 2500;
            continue;
        }
        let long = 60 + 45 * word.chars().count().min(12) as i64;
        said.push((word, at, at + long));
        at += long + 60;
    }
    say(&recording, &said);
    recording
}

fn words(studio: &mut Studio) {
    studio.inspector(|i, _, cx| {
        i.show(Tab::Captions, cx);
        i.show_words(true, cx);
    });
}

#[test]
#[ignore = "makes pictures to look at"]
fn the_words_of_the_video() {
    if gpu("the_words_of_the_video").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = talk();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.inspector(|i, _, cx| i.show(Tab::Captions, cx));
        take(&mut studio, &format!("words-1-look-{name}"));
        words(&mut studio);
        take(&mut studio, &format!("words-2-at-rest-{name}"));
        let at = chosen_places(&mut studio, &[4, 30, 33]);
        studio.click(at[0], Modifiers::default());
        studio.move_to(at[1], false);
        take(&mut studio, &format!("words-3-spoken-and-pointer-{name}"));
        studio.click(at[1], Modifiers::default());
        studio.click(at[2], Modifiers::shift());
        take(&mut studio, &format!("words-4-chosen-{name}"));
        studio.right_click(at[1]);
        take(&mut studio, &format!("words-5-menu-{name}"));
        studio.key("escape");
        studio.key("enter");
        take(&mut studio, &format!("words-6-correcting-{name}"));
        studio.key("escape");
        studio.key("delete");
        studio.key("right");
        take(&mut studio, &format!("words-7-cut-keyboard-{name}"));
        studio.inspector(|i, window, cx| {
            i.script().clone().update(cx, |script, cx| {
                let field = script.find_field().clone();
                field.update(cx, |field, cx| field.focus(window, cx));
            });
        });
        for key in ["y", "o", "u"] {
            studio.type_key(key);
        }
        take(&mut studio, &format!("words-8-find-{name}"));
        studio.end();

        let mut studio = open(&recording, mode, 1100., 720.);
        words(&mut studio);
        take(&mut studio, &format!("words-9-smallest-{name}"));
        studio.remove_every_clip();
        std::thread::sleep(std::time::Duration::from_millis(300));
        studio.pass(std::time::Duration::from_secs(1));
        studio
            .app
            .screenshot(&format!("words-10-nothing-left-{name}"));
        studio.end();
    }
}
