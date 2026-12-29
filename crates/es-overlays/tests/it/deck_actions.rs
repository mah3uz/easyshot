#![allow(clippy::unwrap_used)]
use crate::deck::{Rig, rig_with};
use es_app::deck::{DeckAction, DeckItem};
use es_model::config::CardActions;
use es_overlays::deck::layout::{LayoutPreset, ToolLayout};
use es_overlays::deck::view::DeckSettings;

fn every_action() -> CardActions {
    CardActions {
        preview: true,
        delete: true,
        ..CardActions::default()
    }
}

#[test]
fn a_card_draws_only_the_actions_chosen_in_settings() {
    let settings = DeckSettings {
        actions: every_action(),
        ..DeckSettings::default()
    };
    let mut r = rig_with(1, false, settings, Some("shot1.png"));
    let c = r.card(0);
    r.click(c.center().x as f32, (c.y0 + 19.) as f32);
    assert_eq!(r.requested(), [("shot1".into(), DeckAction::Preview)]);
    assert_eq!(r.names(), ["shot1"], "a preview keeps the card");
    r.click(c.center().x as f32, (c.y1 - 19.) as f32);
    assert_eq!(
        r.requested().last(),
        Some(&("shot1".into(), DeckAction::Delete)),
        "an auto-saved card offers Delete too"
    );
    assert!(r.names().is_empty(), "Delete takes the card away");

    let mut r = rig_with(1, false, DeckSettings::default(), None);
    let c = r.card(0);
    r.click(c.center().x as f32, (c.y0 + 19.) as f32);
    assert_eq!(
        r.requested(),
        [("shot1".into(), DeckAction::Edit)],
        "with the default set the top middle is picture, so a click there edits"
    );

    let settings = DeckSettings {
        actions: CardActions {
            copy: false,
            ..CardActions::default()
        },
        ..DeckSettings::default()
    };
    let mut r = rig_with(1, false, settings, None);
    let c = r.card(0);
    r.click((c.center().x - 40.) as f32, c.center().y as f32);
    assert_eq!(
        r.requested(),
        [("shot1".into(), DeckAction::Edit)],
        "a card without Copy has no Copy button"
    );
}

#[test]
fn pictures_of_a_card_with_the_default_and_with_every_action() {
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        for (name, actions) in [("default", CardActions::default()), ("all", every_action())] {
            let settings = DeckSettings {
                actions,
                share: true,
                always_show_actions: true,
                ..DeckSettings::default()
            };
            let mut r = rig_with(1, dark, settings, None);
            r.next_frame();
            std::thread::sleep(std::time::Duration::from_millis(150));
            r.next_frame();
            r.s.app.screenshot(&format!("deck-card-{name}-{theme}"));
        }
    }
}

fn make_recording(r: &mut Rig) {
    let deck = r.deck.clone();
    r.s.app.cx.update(|cx| {
        deck.update(cx, |d, cx| {
            let item = d.items().next().unwrap().clone();
            d.show(
                DeckItem {
                    video: true,
                    ..item
                },
                cx,
            );
        })
    });
    r.next_frame();
}

#[test]
fn a_recordings_pin_slot_opens_it_in_the_studio() {
    let studio = |actions, layout| DeckSettings {
        studio: true,
        actions,
        layout,
        ..DeckSettings::default()
    };
    let standard = studio(every_action(), ToolLayout::standard());
    let unpinned = CardActions {
        pin: false,
        ..CardActions::default()
    };
    let minimal = LayoutPreset::Minimal.layout().unwrap();
    for (name, settings, video, expected) in [
        ("a recording", standard, true, DeckAction::OpenStudio),
        ("a screenshot", standard, false, DeckAction::Pin),
        ("no Studio", DeckSettings::default(), true, DeckAction::Pin),
        (
            "a layout without Pin",
            studio(every_action(), minimal),
            true,
            DeckAction::Edit,
        ),
        (
            "Pin unticked",
            studio(unpinned, ToolLayout::standard()),
            true,
            DeckAction::Edit,
        ),
    ] {
        let mut r = rig_with(1, false, settings, None);
        if video {
            make_recording(&mut r);
        }
        let c = r.card(0);
        r.click((c.x0 + 19.) as f32, (c.y0 + 19.) as f32);
        assert_eq!(r.requested(), [("shot1".into(), expected)], "{name}");
        if expected == DeckAction::OpenStudio {
            assert_eq!(r.names(), ["shot1"], "the card stays");
        }
    }

    let mut r = rig_with(1, false, standard, None);
    make_recording(&mut r);
    let c = r.card(0);
    r.click(c.center().x as f32, (c.y1 - 19.) as f32);
    assert_eq!(
        r.requested(),
        [("shot1".into(), DeckAction::Edit)],
        "a recording's card has no Delete"
    );
}

#[test]
fn pictures_of_a_recordings_card_with_the_studio() {
    for dark in [false, true] {
        let settings = DeckSettings {
            studio: true,
            share: true,
            always_show_actions: true,
            ..DeckSettings::default()
        };
        let mut r = rig_with(1, dark, settings, None);
        make_recording(&mut r);
        std::thread::sleep(std::time::Duration::from_millis(150));
        r.next_frame();
        let theme = if dark { "dark" } else { "light" };
        r.s.app.screenshot(&format!("deck-card-recording-{theme}"));
    }
}
