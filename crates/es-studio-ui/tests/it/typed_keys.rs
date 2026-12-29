use crate::canvas_drawings::{drawings, frame_middle, is_typing, words};
use crate::studio::{Studio, gpu};
use crate::timeline::NONE;
use es_protocol::{CATALOGUE, Trigger};
use es_studio_ui::keys::{bind, command_for};
use es_studio_ui::window::Place;
use es_ui::keys::keystroke;
use std::collections::BTreeMap;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

/// Every command of the catalogue on a key that types, which is what a user may choose.
fn typed_keys() -> Vec<(String, &'static str)> {
    let letters = ('a'..='z').map(String::from);
    let digits = ('0'..='9').map(String::from);
    let shifted = ('a'..='z').map(|c| format!("shift-{c}"));
    let mut keys = letters.chain(digits).chain(shifted);
    CATALOGUE
        .iter()
        .filter(|e| command_for(e.id).is_some())
        .map(|e| {
            let key: &'static str = keys.next().unwrap().leak();
            (e.id.to_owned(), key)
        })
        .collect()
}

fn untouched(studio: &mut Studio) -> String {
    let document = studio.session(|s, _| {
        let doc = s.document().unwrap();
        format!(
            "{:?} {:?} {:?} {:?}",
            doc.clips, doc.markers, doc.range, doc.masks
        )
    });
    let playback = studio.playback(|p, _| (p.frame(), p.is_playing(), p.speed()));
    studio.update(|this, _, cx| {
        let timeline = this.timeline().read(cx);
        format!(
            "{document} {playback:?} {:?} {} {} {} {} {}",
            timeline.tool(cx),
            timeline.has_menu(),
            timeline.snaps(),
            timeline.zoom_level(),
            this.is_open(Place::Inspector),
            this.export().read(cx).is_open(),
        )
    })
}

fn type_the_whole_catalogue(studio: &mut Studio, field: &str) {
    let before = untouched(studio);
    let defaults = CATALOGUE.iter().filter(|e| {
        // These are for the project and the window, and are heard from a field too.
        let anywhere = [
            "video-save",
            "video-export",
            "video-inspector",
            "video-timeline",
            "video-find-words",
            "video-next-part",
            "video-previous-part",
            "video-close",
        ];
        e.id.starts_with("video-") && !anywhere.contains(&e.id)
    });
    for entry in defaults {
        let Some(trigger) = entry.default_trigger else {
            continue;
        };
        let key = keystroke(&Trigger::parse(trigger).unwrap()).unwrap();
        studio.type_key(key.leak());
        assert_eq!(untouched(studio), before, "{field}: {}", entry.id);
    }
    let chosen = typed_keys();
    let overrides = chosen.iter().map(|(id, key)| {
        let trigger = match key.strip_prefix("shift-") {
            Some(letter) => format!("Shift+{}", letter.to_uppercase()),
            None => key.to_uppercase(),
        };
        (id.clone(), trigger)
    });
    let overrides: BTreeMap<String, String> = overrides.collect();
    studio.update(|_, _, cx| bind(cx, &overrides));
    for (id, key) in chosen {
        studio.type_key(key);
        assert_eq!(untouched(studio), before, "{field}: {id} on {key}");
    }
    studio.update(|_, _, cx| bind(cx, &BTreeMap::new()));
}

#[test]
fn no_catalogue_key_typed_into_a_text_or_a_name_acts_on_the_timeline() {
    needs_gpu!("no_catalogue_key_typed_into_a_text_or_a_name_acts_on_the_timeline");
    let (_recording, mut studio) = drawings(&[words(180., 100., "Some words", 32.)]);
    let middle = frame_middle(&mut studio);
    studio.click(middle, NONE);
    studio.type_key("enter");
    assert!(is_typing(&mut studio));
    type_the_whole_catalogue(&mut studio, "text on the picture");
    assert!(is_typing(&mut studio));
    studio.key("escape");
    studio.key("escape");

    studio.key("m");
    studio.key("m");
    assert!(studio.timeline(|t, _| t.naming().is_some()));
    type_the_whole_catalogue(&mut studio, "a name");
    assert!(studio.timeline(|t, _| t.naming().is_some()));
    studio.type_key("enter");
    studio.end();
}
