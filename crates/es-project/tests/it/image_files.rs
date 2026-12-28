use crate::import::{Sandbox, ffmpeg};
use es_model::studio::{ImageId, ImagePiece, ImagePlace, ItemId, Ticks};
use es_project::{Error, ImageFound, Keep, check_image, open, relink};
use es_render::picture::PictureProblem;
use es_store::edit::HeldBy;
use std::fs;
use std::path::PathBuf;

fn picture(sandbox: &Sandbox, name: &str, size: &str, more: &[&str]) -> PathBuf {
    let source = format!("testsrc=s={size}:r=10");
    let out = sandbox.path(name);
    let frames = if more.is_empty() { "1" } else { "3" };
    let args = ["-f", "lavfi", "-i", &source, "-frames:v", frames];
    ffmpeg(&[&args, more].concat(), &out);
    out
}

#[test]
fn a_picture_is_measured_and_linked_as_a_sound_is() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("talk.mp4", "160x90", 1, 0);
    let project = sandbox.project(&video, Keep::Link);
    let dir = project.file.dir();
    for name in ["logo.png", "photo.jpg", "card.webp"] {
        let path = picture(&sandbox, name, "120x80", &[]);
        let (width, height) = (120, 80);
        let found = check_image(dir, &path).unwrap();
        let expected = ImageFound {
            path: path.clone(),
            width,
            height,
        };
        assert_eq!(found, expected);
        fs::copy(&path, dir.join(name)).unwrap();
        let inside = check_image(dir, &dir.join(name)).unwrap();
        assert_eq!(inside.path, PathBuf::from(name), "relative in the project");
    }
    let other = sandbox.project(&video, Keep::Copy);
    let theirs = other.file.dir().join("logo.png");
    fs::copy(sandbox.path("logo.png"), &theirs).unwrap();
    let refused = check_image(dir, &theirs).unwrap_err();
    assert!(matches!(refused, Error::InProject(_)));
}

#[test]
fn a_file_that_is_not_a_still_picture_says_why() {
    let sandbox = Sandbox::new();
    let dir = sandbox.recordings();
    fs::create_dir_all(&dir).unwrap();
    let refuse = |file: PathBuf| check_image(&dir, &file).unwrap_err();
    let why = |file: PathBuf| match refuse(file) {
        Error::Image { why, .. } => why,
        other => panic!("{other}"),
    };
    let moving = ["-f", "apng"];
    let apng = picture(&sandbox, "moving.png", "120x80", &moving);
    assert_eq!(why(apng), PictureProblem::Moving);
    let webp = picture(&sandbox, "moving.webp", "120x80", &["-c:v", "libwebp_anim"]);
    assert_eq!(why(webp), PictureProblem::Moving);
    let gif = picture(&sandbox, "moving.gif", "120x80", &["-f", "gif"]);
    assert_eq!(why(gif), PictureProblem::Gif);
    let whole = fs::read(picture(&sandbox, "whole.png", "120x80", &[])).unwrap();
    let cut = sandbox.path("cut.png");
    fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
    assert_eq!(why(cut), PictureProblem::Damaged);
    assert!(matches!(refuse(dir.clone()), Error::Folder(_)));
    assert!(matches!(refuse(sandbox.path("gone")), Error::File { .. }));
}

#[test]
fn a_lost_picture_is_found_again_for_every_image_from_it() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("talk.mp4", "160x90", 2, 0);
    let mut project = sandbox.project(&video, Keep::Link);
    let mut doc = project.editor.document().clone();
    let place = ImagePlace::Free {
        x: 0.2,
        y: 0.3,
        width: 0.25,
    };
    for path in ["/gone/logo.png", "/other.png", "/gone/logo.png"] {
        let id = doc.next_id.mint();
        let new = ImagePiece::new(id, path.into(), (300, 100), Ticks::ZERO, 1.0);
        doc.images.push(ImagePiece { place, ..new });
    }
    doc.rev += 1;
    project.file.save(&doc).unwrap();
    let dir = project.file.dir().to_path_buf();
    drop(project);
    let id = doc.images[2].id;

    let saved = fs::read(dir.join("edit.json")).unwrap();
    let words = sandbox.path("words.png");
    fs::write(&words, "not a picture").unwrap();
    let refused = relink(&dir, HeldBy::Window, id, &words).unwrap_err();
    assert!(matches!(refused, Error::Image { .. }), "{refused}");
    let found = picture(&sandbox, "found.png", "80x120", &[]);
    let unknown = ImageId::from_number(999);
    let refused = relink(&dir, HeldBy::Window, unknown, &found).unwrap_err();
    assert!(matches!(refused, Error::NoSuchImage(id) if id == unknown));
    assert_eq!(fs::read(dir.join("edit.json")).unwrap(), saved);

    relink(&dir, HeldBy::Window, id, &found).unwrap();
    for i in [0, 2] {
        let image = &mut doc.images[i];
        image.path.clone_from(&found);
        (image.width, image.height) = (80, 120);
    }
    let project = open(&dir).unwrap();
    assert_eq!(project.editor.document().images, doc.images);
}
