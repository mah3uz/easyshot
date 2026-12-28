use super::support::*;
use crate::player::{PlayerError, Seek};
use es_compose::PictureProblem;
use es_model::studio::*;

#[test]
fn a_missing_and_a_broken_source_are_named_and_the_rest_still_plays() {
    if gpu("a missing source").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 60);
    std::fs::write(dir.path().join("broken.mkv"), b"not a video").unwrap();
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 60);
    let gone = source(&mut doc, "gone.mkv", 60, 60);
    let broken = source(&mut doc, "broken.mkv", 60, 60);
    for id in [a, gone, broken, a] {
        cut(&mut doc, id, 0, 500, 100);
    }
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.settled(0);

    let blamed = |frame| {
        rig.player.seek(frame, Seek::Exact);
        rig.settled(frame);
        match rig.player.state().error {
            Some(PlayerError::Source { source_id, error }) => (source_id, error),
            other => panic!("{other:?}"),
        }
    };
    let missing = es_media::Error::NotFound(dir.path().join("gone.mkv"));
    assert_eq!(blamed(40), (gone, missing));
    assert_eq!(blamed(70).0, broken);

    rig.player.seek(0, Seek::Exact);
    rig.settled(0);
    rig.player.play();
    rig.until("playing", |state, _| state.playing);
    rig.until("at the end", |state, _| !state.playing);
    assert_eq!(number(&rig.settled(119)), 29);

    clip(dir.path(), "gone.mkv", 60, 60);
    clip(dir.path(), "broken.mkv", 60, 60);
    rig.player.seek(40, Seek::Exact);
    rig.player.play();
    rig.until("shown once it is back", |state, shown| {
        let back = |s: &crate::player::Shown| s.frame > 40 && number(s) as i64 == s.frame - 30;
        state.error.is_none() && shown.is_some_and(back)
    });
}

#[test]
fn a_broken_sound_is_reported_and_the_video_plays_without_it() {
    if gpu("a broken sound").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 60);
    let wav = dir.path().join("sound.wav");
    std::fs::write(&wav, b"not a sound").unwrap();
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 60);
    cut(&mut doc, a, 0, 1000, 100);
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.player.set_sound(Some(wav));
    rig.player.play();
    rig.until("playing", |state, _| state.playing && state.frame > 10);
    let state = rig.until("at the end", |state, _| !state.playing);
    assert!(
        matches!(state.error, Some(PlayerError::Sound(_))),
        "{state:?}"
    );
    rig.player.set_sound(None);
    rig.until("without an error", |state, _| state.error.is_none());
}

#[test]
fn a_picture_that_cannot_be_used_is_told_and_the_rest_still_plays() {
    if gpu("a picture that cannot be used").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 60);
    let logo = dir.path().join("logo.png");
    std::fs::write(&logo, b"not a picture").unwrap();
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 60);
    cut(&mut doc, a, 0, 1000, 100);
    let (id, half) = (doc.next_id.mint(), Ticks::from_millis(500));
    let image = ImagePiece::new(id, "logo.png".into(), (400, 300), half, 1.0);
    doc.images.push(image);
    doc.style.watermark = Some(Watermark::new("gone.png".into()));
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    let error = |frame| {
        rig.player.seek(frame, Seek::Exact);
        rig.settled(frame);
        rig.player.state().error
    };
    let blamed = |path: &str, why| {
        let path = dir.path().join(path);
        Some(PlayerError::Picture { path, why })
    };
    let gone = PictureProblem::File(std::io::ErrorKind::NotFound);
    assert_eq!(error(10), blamed("gone.png", gone));
    assert_eq!(error(40), blamed("logo.png", PictureProblem::OtherKind));
}
