use crate::inspector_looks::{MODES, open, take};
use crate::inspector_saved::{keep, open_menu, talks};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::studio::Look;
use es_model::{BackgroundColor, BackgroundStyle};
use es_store::studio_presets;

const LONG: &str = "Conference talks and long product tours, 2026";

fn recording() -> Recording {
    let video = "gradients=s=1280x720:r=30:d=4:speed=0.02:nb_colors=5:seed=3";
    let recording = Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &["-f", "lavfi", "-i", video],
    )
    .with_input();
    let mut brand = talks();
    let teal = BackgroundColor::custom(0.1, 0.35, 0.4);
    brand.style.background = BackgroundStyle::Solid(teal);
    let id = keep(&recording, "Brand", brand);
    keep(&recording, LONG, talks());
    let mut plain = Look::default();
    plain.style.background = BackgroundStyle::None;
    keep(&recording, "Screen only", plain);
    studio_presets::set_default(&recording.paths(), Some(id)).unwrap();
    recording
}

fn keys(studio: &mut Studio, keys: &[(&'static str, usize)]) {
    for (key, times) in keys {
        for _ in 0..*times {
            studio.key(key);
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn inspector_saved_looks() {
    if gpu("inspector_saved_looks").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1440., 900.);
        take(&mut studio, &format!("looks-1-row-{name}"));
        open_menu(&mut studio);
        keys(&mut studio, &[("down", 3)]);
        take(&mut studio, &format!("looks-2-menu-{name}"));
        keys(&mut studio, &[("enter", 1)]);
        take(&mut studio, &format!("looks-3-long-name-{name}"));
        open_menu(&mut studio);
        keys(&mut studio, &[("up", 1), ("right", 1)]);
        take(&mut studio, &format!("looks-4-for-new-videos-{name}"));
        keys(&mut studio, &[("escape", 1)]);

        open_menu(&mut studio);
        keys(&mut studio, &[("down", 5), ("enter", 1)]);
        take(&mut studio, &format!("looks-5-naming-{name}"));
        studio.inspector(|i, window, cx| {
            let field = i.look_field().unwrap().clone();
            field.update(cx, |field, cx| field.set_value("brand", window, cx));
        });
        keys(&mut studio, &[("enter", 1)]);
        take(&mut studio, &format!("looks-6-name-taken-{name}"));
        keys(&mut studio, &[("escape", 1)]);

        open_menu(&mut studio);
        keys(&mut studio, &[("up", 2), ("right", 1), ("enter", 1)]);
        take(&mut studio, &format!("looks-7-delete-{name}"));
        studio.end();

        let recording = self::recording();
        let id = studio_presets::default_id(&recording.paths()).unwrap();
        studio_presets::delete(&recording.paths(), id.unwrap()).unwrap();
        let mut studio = open(&recording, mode, 1100., 720.);
        take(
            &mut studio,
            &format!("looks-8-smallest-default-gone-{name}"),
        );
        open_menu(&mut studio);
        keys(&mut studio, &[("down", 5), ("right", 1)]);
        take(&mut studio, &format!("looks-9-smallest-menu-{name}"));
        studio.end();

        let agent = recording.agent();
        let mut studio = open(&recording, mode, 1100., 720.);
        open_menu(&mut studio);
        take(&mut studio, &format!("looks-10-smallest-read-only-{name}"));
        studio.end();
        drop(agent);

        for i in 0..12 {
            keep(&recording, &format!("Client {i}"), talks());
        }
        let mut studio = open(&recording, mode, 1100., 720.);
        open_menu(&mut studio);
        keys(&mut studio, &[("down", 1), ("right", 1), ("down", 14)]);
        take(&mut studio, &format!("looks-11-smallest-many-{name}"));
        studio.end();
    }
}
