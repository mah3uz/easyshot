#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::shell;

use es_editor::session::journal::{self, DELAY};
use es_editor::window::FLASH;
use es_editor::{EditorSession, EditorSource, Job, Progress};
use es_model::platform::ClipItem;
use shell::launch;
use std::time::Duration;

#[test]
fn save_writes_the_library_copy_sidecar_and_export_and_shows_saved() {
    let mut f = launch();
    f.edit();
    assert!(f.dirty());
    f.request(Job::Save);

    let (state, error) = f.editor.read_with(&f.app.cx, |w, _| {
        (w.progress(Job::Save), w.error().cloned())
    });
    assert_eq!((state, error), (Progress::Done, None));

    let library = f.paths.library_dir().join("capture.png");
    assert!(library.exists(), "flattened image in the library");
    let reopened = es_store::reopen(&library);
    assert_eq!(reopened.document.as_ref().map(|d| d.shapes.len()), Some(2));
    assert!(reopened.source.exists(), "the untouched base is kept");
    let exports: Vec<_> = std::fs::read_dir(&f.shots).unwrap().collect();
    assert_eq!(exports.len(), 1, "one file in the save folder");
    assert!(!f.dirty(), "saved edits are no longer unsaved");

    f.wait(FLASH);
    assert_eq!(
        f.editor.read_with(&f.app.cx, |w, _| w.progress(Job::Save)),
        Progress::Idle
    );
}

#[test]
fn saving_again_replaces_the_export_instead_of_adding_one() {
    let mut f = launch();
    f.request(Job::Save);
    f.wait(FLASH);
    f.edit();
    f.request(Job::Save);
    assert_eq!(std::fs::read_dir(&f.shots).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(f.paths.library_dir()).unwrap().count(), 3);
}

#[test]
fn export_writes_to_the_path_the_chooser_returns() {
    let mut f = launch();
    let target = f.dir.path().join("picked.png");
    *f.chooser.answer.borrow_mut() = Some(target.clone());
    f.request(Job::Export);

    let bytes = std::fs::read(&target).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let asked = f.chooser.asked.borrow();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, "Export Screenshot");
    assert_eq!(asked[0].1, f.shots);
    assert_eq!(asked[0].2, "capture.png");
    assert_eq!(
        f.editor
            .read_with(&f.app.cx, |w, _| w.progress(Job::Export)),
        Progress::Idle
    );
}

#[test]
fn export_takes_its_format_from_the_chosen_extension() {
    let mut f = launch();
    let target = f.dir.path().join("picked.jpg");
    *f.chooser.answer.borrow_mut() = Some(target.clone());
    f.request(Job::Export);
    assert_eq!(&std::fs::read(&target).unwrap()[..2], &[0xFF, 0xD8]);
}

#[test]
fn dismissing_the_chooser_exports_nothing_and_is_not_an_error() {
    let mut f = launch();
    f.request(Job::Export);
    let error = f.editor.read_with(&f.app.cx, |w, _| w.error().cloned());
    assert_eq!(error, None);
    assert!(!f.dir.path().join("picked.png").exists());
}

#[test]
fn copy_hands_png_bytes_to_the_clipboard_sink() {
    let mut f = launch();
    f.request(Job::Copy);
    let items = f.sink.items.borrow();
    assert_eq!(items.len(), 1);
    let [ClipItem::Png(png)] = items[0].as_slice() else {
        panic!("copy must offer exactly the PNG; the sink adds the file entries");
    };
    let decoded = image::load_from_memory(png).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (1200, 640));
}

#[test]
fn a_failed_copy_shows_the_error_state() {
    let mut f = launch();
    *f.sink.fail.borrow_mut() = true;
    f.request(Job::Copy);
    let (state, error) = f.editor.read_with(&f.app.cx, |w, _| {
        (w.progress(Job::Copy), w.error().cloned())
    });
    assert_eq!(state, Progress::Idle);
    let error = error.expect("the failure is shown");
    assert!(error.starts_with("Failed to copy annotation:"), "{error}");
}

#[test]
fn a_failed_save_shows_the_error_and_stays_unsaved() {
    let mut f = launch();
    let blocker = f.dir.path().join("blocker");
    std::fs::write(&blocker, b"a file, not a folder").unwrap();
    f.io().update(&mut f.app.cx, |io, _| {
        io.configure(es_editor::session::io::IoConfig {
            paths: Some(f.paths.clone()),
            settings: Some(es_editor::session::io::IoSettings {
                save_dir: blocker.join("inside"),
                template: "x".into(),
                format: es_store::ExportFormat::Png,
                quality: 0.9,
            }),
            ..Default::default()
        })
    });
    f.edit();
    f.request(Job::Save);
    let error = f.editor.read_with(&f.app.cx, |w, _| w.error().cloned());
    assert!(error.unwrap().starts_with("Failed to save annotation:"));
    assert!(f.dirty(), "a failed save must not clear the unsaved state");
}

#[test]
fn the_journal_is_written_once_after_a_burst_of_edits() {
    let mut f = launch();
    for _ in 0..4 {
        f.edit();
        f.wait(Duration::from_millis(900));
        assert!(
            f.journal_files().is_empty(),
            "written before the burst ended"
        );
    }
    f.wait(DELAY - Duration::from_millis(900));
    let files = f.journal_files();
    assert_eq!(files.len(), 1);

    std::fs::remove_file(&files[0]).unwrap();
    f.wait(DELAY * 3);
    assert!(
        f.journal_files().is_empty(),
        "no second write for one burst"
    );
}

#[test]
fn the_journal_survives_a_crash_and_reopens_the_same_document() {
    let mut f = launch();
    f.edit();
    f.edit();
    f.wait(DELAY);
    let expected = f
        .session_doc()
        .read_with(&f.app.cx, |d, _| d.editor().doc().model().clone());

    let found = journal::recover(&f.paths);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].entry.document, expected);
    assert_eq!(found[0].entry.display, f.dir.path().join("capture.png"));
    let leftovers: Vec<_> = std::fs::read_dir(f.paths.recovery_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        leftovers.len(),
        1,
        "an atomic write leaves no temp file: {leftovers:?}"
    );

    let task = f
        .app
        .cx
        .update(|cx| EditorSession::open(EditorSource::Recovery(found[0].path.clone()), cx));
    let reopened = f.app.cx.foreground_executor().block_test(task).unwrap();
    f.app.settle();
    let (doc, dirty) = f.app.cx.update(|cx| {
        (
            reopened.doc.read(cx).editor().doc().model().clone(),
            reopened.io.read(cx).is_dirty(cx),
        )
    });
    assert_eq!(doc, expected);
    assert!(dirty, "recovered edits count as unsaved");
}

fn write_journal(f: &shell::Fixture, session: &str, version: u32, document: &serde_json::Value) {
    let text = serde_json::json!({
        "format": "easyshot.recovery",
        "version": version,
        "display": "/tmp/shot.png",
        "base_image": "/tmp/shot.png",
        "document": document,
    });
    std::fs::write(
        journal::journal_path(&f.paths, session),
        serde_json::to_vec(&text).unwrap(),
    )
    .unwrap();
}

#[test]
fn an_unparseable_journal_is_dropped_with_its_staged_bases() {
    let f = launch();
    let bad = journal::journal_path(&f.paths, "broken");
    std::fs::write(&bad, b"{ not json").unwrap();
    let staged = f.paths.recovery_dir().join(format!(
        "broken.base-{}.png",
        "0b8f0e3c-9a52-4d43-a8e2-1e7f1f0b9c11"
    ));
    std::fs::write(&staged, b"png").unwrap();
    assert!(journal::recover(&f.paths).is_empty());
    assert!(!bad.exists());
    assert!(!staged.exists());
}

#[test]
fn a_journal_with_a_document_this_build_cannot_read_is_dropped() {
    let f = launch();
    write_journal(&f, "odd", 1, &serde_json::json!({ "shapes": 7 }));
    assert!(journal::recover(&f.paths).is_empty());
    assert!(!journal::journal_path(&f.paths, "odd").exists());
}

#[test]
fn a_journal_from_before_font_names_still_reopens() {
    let f = launch();
    let old: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/formats/document/v3.json"
    ))
    .unwrap();
    write_journal(&f, "old", 1, &old);
    let found = journal::recover(&f.paths);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].entry.document.shapes.len(), 1);
}

#[test]
fn saving_deletes_the_journal() {
    let mut f = launch();
    f.edit();
    f.wait(DELAY);
    assert_eq!(f.journal_files().len(), 1);
    f.request(Job::Save);
    assert!(f.journal_files().is_empty());
    f.wait(DELAY * 2);
    assert!(
        f.journal_files().is_empty(),
        "a late timer must not bring it back"
    );
}

#[test]
fn undoing_back_to_the_saved_state_deletes_the_journal() {
    let mut f = launch();
    f.edit();
    f.wait(DELAY);
    assert_eq!(f.journal_files().len(), 1);
    f.editor.update(&mut f.app.cx, |w, cx| w.undo(cx));
    f.wait(DELAY);
    assert!(!f.dirty());
    assert!(f.journal_files().is_empty());
}

fn export_with_wallpaper(
    f: &mut shell::Fixture,
    wallpaper: &std::path::Path,
    name: &str,
) -> ([u8; 4], es_model::BackgroundSettings) {
    let look = es_model::BackgroundSettings {
        style: es_model::BackgroundStyle::Wallpaper {
            path: wallpaper.to_path_buf(),
        },
        ..es_model::BackgroundSettings::default()
    };
    let model = f
        .editor
        .read_with(&f.app.cx, |w, _| w.session().unwrap().look.clone());
    f.app
        .cx
        .update(|cx| model.update(cx, |l, cx| l.set(look.clone(), cx)));
    let target = f.dir.path().join(name);
    *f.chooser.answer.borrow_mut() = Some(target.clone());
    f.request(Job::Export);
    let exported = image::open(&target).unwrap().into_rgba8();
    (exported.get_pixel(2, 2).0, look)
}

#[test]
fn an_export_draws_its_wallpaper_like_the_canvas_does() {
    use es_editor::canvas::underlay::{UnderlayKey, render};

    let mut f = launch();
    let red = f.dir.path().join("red.png");
    image::RgbaImage::from_pixel(64, 64, image::Rgba([230, 20, 20, 255]))
        .save(&red)
        .unwrap();

    let (with, look) = export_with_wallpaper(&mut f, &red, "with.png");
    assert_eq!(with, [230, 20, 20, 255], "the wallpaper fills the margin");
    let key = UnderlayKey::new(&look, (1200, 640), 1300.0, 1.0).unwrap();
    let c = render(&key, &Default::default())
        .unwrap()
        .pixel(2, 2)
        .unwrap();
    assert_eq!(
        [c.red(), c.green(), c.blue(), c.alpha()],
        with,
        "export and canvas draw the same wallpaper"
    );

    let gone = f.dir.path().join("gone.png");
    let (without, _) = export_with_wallpaper(&mut f, &gone, "without.png");
    assert_ne!(without, with, "a missing wallpaper is not drawn");
}

fn set_gradient(f: &mut shell::Fixture) {
    let look = es_model::BackgroundSettings {
        style: es_model::BackgroundStyle::Gradient(es_model::BackgroundGradient {
            id: "g".into(),
            title: "G".into(),
            colors: es_model::BackgroundColor::plain_presets()
                .into_iter()
                .take(3)
                .collect(),
            start: es_model::UnitPoint { x: 0.0, y: 0.0 },
            end: es_model::UnitPoint { x: 1.0, y: 0.5 },
        }),
        ..es_model::BackgroundSettings::default()
    };
    let model = f
        .editor
        .read_with(&f.app.cx, |w, _| w.session().unwrap().look.clone());
    f.app
        .cx
        .update(|cx| model.update(cx, |l, cx| l.set(look, cx)));
    f.app.settle();
}

#[test]
fn a_saved_background_change_closes_without_asking() {
    let mut f = launch();
    set_gradient(&mut f);
    assert!(f.dirty(), "a new background is an unsaved change");
    f.request(Job::Save);
    assert!(!f.dirty(), "the saved background is no longer unsaved");
    assert!(
        f.should_close(),
        "closing after Save must not ask to save again"
    );
}

#[test]
fn a_saved_background_and_annotation_close_without_asking() {
    let mut f = launch();
    f.edit();
    set_gradient(&mut f);
    f.request(Job::Save);
    assert!(!f.dirty());
    assert!(f.should_close());
}

#[test]
fn share_asks_only_once_wired_and_sends_the_image_as_export_renders_it() {
    let mut f = launch();
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    let editor = f.editor.clone();
    f.app.cx.update(|cx| {
        cx.subscribe(&editor, move |_, _: &es_editor::ShareRequested, _| {
            count.set(count.get() + 1)
        })
        .detach();
        editor.update(cx, |w, cx| w.share(cx));
    });
    assert_eq!(asked.get(), 0, "a window nobody shares from has no Share");

    f.app.cx.update(|cx| {
        editor.update(cx, |w, cx| {
            w.set_share(es_app::share::WindowPopover::default(), cx);
            w.share(cx);
        })
    });
    assert_eq!(asked.get(), 1);

    let made = f
        .app
        .cx
        .update(|cx| editor.update(cx, |w, cx| w.share_file(cx)));
    let file = f.app.cx.foreground_executor().block_on(made).unwrap();
    let shared = image::open(&file).unwrap();
    assert_eq!((shared.width(), shared.height()), (1200, 640));
    assert!(
        file.starts_with(f.dir.path()),
        "kept in the app's own folders"
    );
}

#[test]
fn pasted_and_dropped_images_copy_and_export_with_the_original() {
    use gpui::{
        ClipboardItem, ExternalPaths, FileDropEvent, Image, ImageFormat, PlatformInput, point, px,
    };
    use image::{Rgba, RgbaImage};
    use std::io::Cursor;

    let mut f = launch();
    let doc = f.session_doc();
    let palette = [[255, 25, 35, 255], [30, 245, 55, 255], [35, 70, 250, 255]];
    let raster = |color| RgbaImage::from_pixel(200, 200, Rgba(color));
    let mut bytes = Cursor::new(Vec::new());
    raster(palette[0])
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let clipboard =
        ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, bytes.into_inner()));
    f.app.cx.update(|cx| cx.write_to_clipboard(clipboard));
    f.key("ctrl-v");
    f.app.until("the clipboard image", |cx| {
        doc.read(cx).editor().doc().shapes().len() == 3
    });
    assert!(doc.read_with(&f.app.cx, |d, _| d.base().height()) > 640);
    assert!(doc.read_with(&f.app.cx, |d, _| d.base().width()) > 2400);
    let options = f
        .editor
        .read_with(&f.app.cx, |w, _| w.tool_options().unwrap());
    assert!(!options.read_with(&f.app.cx, |o, cx| o.shows_page(cx)));
    f.key("ctrl-z");
    assert_eq!(doc.read_with(&f.app.cx, |d, _| d.base().height()), 640);
    f.key("ctrl-shift-z");
    assert_eq!(
        doc.read_with(&f.app.cx, |d, _| d.editor().doc().shapes().len()),
        3
    );

    f.wait(Duration::from_millis(500));
    let (canvas, viewport) = f.editor.read_with(&f.app.cx, |w, _| {
        (
            w.canvas().unwrap().clone(),
            w.session().unwrap().viewport.clone(),
        )
    });
    let origin = canvas.read_with(&f.app.cx, |c, _| c.bounds().origin);
    let view = viewport.read_with(&f.app.cx, |v, _| v.viewport());
    let to_screen = |p| {
        let p = view.page_to_screen(p);
        origin + point(px(p.x as f32), px(p.y as f32))
    };
    let image_center = |f: &crate::shell::Fixture| {
        doc.read_with(&f.app.cx, |d, _| {
            let shape = &d.editor().doc().shapes()[2];
            let es_model::ShapeKind::Image(p) = &shape.kind else {
                panic!("expected imported image")
            };
            es_geom::Point::new(shape.x + p.w / 2.0, shape.y + p.h / 2.0)
        })
    };
    let handle = f.app.window.into();
    for x in [450.0, 2700.0] {
        let start = to_screen(image_center(&f));
        let end = to_screen(es_geom::Point::new(x, 800.0));
        for event in [
            PlatformInput::MouseDown(gpui::MouseDownEvent {
                button: gpui::MouseButton::Left,
                position: start,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseMove(gpui::MouseMoveEvent {
                pressed_button: Some(gpui::MouseButton::Left),
                position: end,
                modifiers: Default::default(),
            }),
            PlatformInput::MouseUp(gpui::MouseUpEvent {
                button: gpui::MouseButton::Left,
                position: end,
                modifiers: Default::default(),
                click_count: 1,
            }),
        ] {
            f.app
                .cx
                .update_window(handle, |_, window, cx| window.dispatch_event(event, cx))
                .unwrap();
            f.app.settle();
        }
        assert!((image_center(&f).x - x).abs() < 3.0);
    }

    let start = to_screen(es_geom::Point::new(1430.0, 850.0));
    let end = to_screen(es_geom::Point::new(1530.0, 800.0));
    for event in [
        PlatformInput::MouseDown(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: start,
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        }),
        PlatformInput::MouseMove(gpui::MouseMoveEvent {
            pressed_button: Some(gpui::MouseButton::Left),
            position: end,
            modifiers: Default::default(),
        }),
        PlatformInput::MouseUp(gpui::MouseUpEvent {
            button: gpui::MouseButton::Left,
            position: end,
            modifiers: Default::default(),
            click_count: 1,
        }),
    ] {
        f.app
            .cx
            .update_window(handle, |_, window, cx| window.dispatch_event(event, cx))
            .unwrap();
        f.app.settle();
    }
    assert_eq!(
        doc.read_with(&f.app.cx, |d, _| d.base().get_pixel(1060, 430).0),
        crate::canvas_support::base(1200, 640).get_pixel(0, 0).0,
    );
    assert_eq!(
        viewport.read_with(&f.app.cx, |v, _| v.viewport()).scale,
        view.scale
    );
    f.key("ctrl-z");
    assert_eq!(
        doc.read_with(&f.app.cx, |d, _| d.base().get_pixel(1060, 430).0[3]),
        0
    );
    f.key("ctrl-shift-z");

    let at = point(px(400.), px(300.));
    let mut paths = ExternalPaths::default();
    for (index, color) in palette[1..].iter().enumerate() {
        let path = f.dir.path().join(format!("drop-{index}.png"));
        raster(*color).save(&path).unwrap();
        paths.0.push(path);
    }
    let handle = f.app.window.into();
    for event in [
        FileDropEvent::Entered {
            position: at,
            paths,
        },
        FileDropEvent::Pending { position: at },
        FileDropEvent::Submit { position: at },
    ] {
        f.app
            .cx
            .update_window(handle, |_, window, cx| {
                window.dispatch_event(PlatformInput::FileDrop(event), cx);
            })
            .unwrap();
        f.app.settle();
    }
    f.app.until("both dropped images", |cx| {
        doc.read(cx).editor().doc().shapes().len() == 5
    });

    doc.update(&mut f.app.cx, |d, cx| {
        let id = d.editor().doc().shapes()[0].id;
        d.apply(cx, |e| e.select([id]));
        d.apply(cx, |e| {
            e.apply_style(
                es_anno::StylePatch::StrokeWidth(2.0),
                es_anno::GestureId(901),
            )
        });
        let width = d.editor().doc().shape(id).unwrap().stroke_width();
        assert!((width - 2.0 * 1200.0 / 900.0).abs() < 1e-9);
    });

    let preview = f.app.cx.capture_screenshot(f.app.window.into()).unwrap();
    for color in palette {
        assert!(preview.pixels().any(|pixel| pixel.0 == color));
    }

    // Connect the two dropped images across their gap with an ordinary editor line.
    let centers = doc.read_with(&f.app.cx, |d, _| {
        d.editor()
            .doc()
            .shapes()
            .iter()
            .filter_map(|shape| {
                let es_model::ShapeKind::Image(props) = &shape.kind else {
                    return None;
                };
                Some((
                    (shape.x + props.w / 2.0) as u32,
                    (shape.y + props.h / 2.0) as u32,
                ))
            })
            .collect::<Vec<_>>()
    });
    let (start, end) = (centers[1], centers[2]);
    let line = es_model::AnnoShape::new(
        f64::from(start.0),
        f64::from(start.1),
        es_model::ShapeKind::Arrow(es_model::ArrowProps {
            end: es_geom::PVec::new(
                f64::from(end.0) - f64::from(start.0),
                f64::from(end.1) - f64::from(start.1),
            ),
            swatch: crate::canvas_support::swatch(1.0, 1.0, 1.0),
            arrowhead_end: es_model::Arrowhead::None,
            ..Default::default()
        }),
    );
    doc.update(&mut f.app.cx, |d, cx| {
        d.apply(cx, |e| e.add_shapes(vec![line]))
    });

    f.request(Job::Copy);
    let target = f.dir.path().join("combined.png");
    *f.chooser.answer.borrow_mut() = Some(target.clone());
    f.request(Job::Export);
    let exported = image::open(target).unwrap().to_rgba8();
    let clipboard = f.sink.items.borrow();
    let [ClipItem::Png(png)] = clipboard[0].as_slice() else {
        panic!("Copy should contain one flattened PNG");
    };
    assert_eq!(image::load_from_memory(png).unwrap().to_rgba8(), exported);
    assert_eq!(
        exported.get_pixel(1060, 430),
        crate::canvas_support::base(1200, 640).get_pixel(0, 0)
    );
    let midpoint = ((start.0 + end.0) / 2, (start.1 + end.1) / 2);
    assert_eq!(exported.get_pixel(midpoint.0, midpoint.1).0, [255; 4]);
    for ((x, y), expected) in centers.into_iter().zip(palette) {
        assert_eq!(exported.get_pixel(x, y + 20).0, expected);
    }
    drop(clipboard);

    f.request(Job::Save);
    let reopened = es_store::reopen(&f.paths.library_dir().join("capture.png"));
    let saved = reopened.document.unwrap();
    assert_eq!(saved.shapes.len(), 6);
    assert_eq!(
        saved
            .shapes
            .iter()
            .filter(|s| matches!(s.kind, es_model::ShapeKind::Image(_)))
            .count(),
        3
    );
    let source = image::open(reopened.source).unwrap();
    assert_eq!((source.width(), source.height()), exported.dimensions());

    let id = doc.read_with(&f.app.cx, |d, _| d.editor().doc().shapes()[2].id);
    doc.update(&mut f.app.cx, |d, cx| d.apply(cx, |e| e.select([id])));
    f.app.settle();
    let viewport = viewport.read_with(&f.app.cx, |v, _| v.viewport());
    let origin = canvas.read_with(&f.app.cx, |c, _| c.bounds().origin);
    let to_screen = |p| {
        let p = viewport.page_to_screen(p);
        origin + point(px(p.x as f32), px(p.y as f32))
    };
    let area = doc.read_with(&f.app.cx, |d, _| d.editor().doc().page_bounds(id).unwrap());
    f.click_at(to_screen(es_geom::Point::new(area.max_x(), area.min_y())) + point(px(13.), px(9.)));
    assert!(doc.read_with(&f.app.cx, |d, _| d.editor().doc().shape(id).is_none()));
    f.key("ctrl-z");
    assert!(doc.read_with(&f.app.cx, |d, _| d.editor().doc().shape(id).is_some()));
    f.click_at(to_screen(es_geom::Point::new(1430., 850.)));
    f.click_at(to_screen(es_geom::Point::new(2260., 430.)) + point(px(13.), px(9.)));
    assert_eq!(
        doc.read_with(&f.app.cx, |d, _| d.base().get_pixel(1060, 430).0[3]),
        0
    );
    f.key("ctrl-z");
    assert_eq!(
        doc.read_with(&f.app.cx, |d, _| d.base().get_pixel(1060, 430).0[3]),
        255
    );
}
