use super::support::*;
use crate::export::LeftOut;
use es_model::studio::*;

fn chapters(path: &std::path::Path) -> Vec<(f64, f64, String)> {
    let entries = "chapter=start_time,end_time:chapter_tags=title";
    let args = ["-show_chapters", "-show_entries", entries, "-of", "json"];
    let said = probe(path, &args);
    let field = |line: &str, name: &str| {
        let rest = line.trim().strip_prefix(&format!("\"{name}\": \""))?;
        Some(rest.trim_end_matches(',').trim_end_matches('"').to_owned())
    };
    let all = |name| said.lines().filter_map(move |l| field(l, name));
    let time = |name| all(name).map(|t| t.parse().unwrap());
    let times = time("start_time").zip(time("end_time"));
    times
        .zip(all("title"))
        .map(|((a, b), t)| (a, b, t))
        .collect()
}

fn marked(format: ExportFormat) -> Rig {
    let mut rig = Rig::new(FrameRate::FPS_30);
    rig.doc.export.format = format;
    rig.encoders = es_media::working_encoders();
    let a = rig.clip("a.mkv", 30, 180);
    rig.cut(a, 0, 6000, 100);
    rig.range(at(a, 1000), at(a, 5000));
    rig.mark(at(a, 4000), "Étape 3 — ✓ 中文");
    rig.mark(at(a, 2000), "a=b; #2 back\\slash\nsecond line");
    rig.mark(at(a, 500), "Before the range");
    rig.mark(at(a, 1999), "Same frame");
    rig
}

#[test]
fn chapters_are_read_back_with_odd_titles() {
    let Some(()) = gpu("chapters_are_read_back_with_odd_titles") else {
        return;
    };
    for (format, name) in [
        (ExportFormat::Mp4, "video.mp4"),
        (ExportFormat::WebmVp9, "video.webm"),
    ] {
        let rig = marked(format);
        let done = rig.export(name).unwrap();
        let want = [
            (0.0, 1.0, "Start"),
            (1.0, 3.0, "a=b; #2 back\\\\slash second line"),
            (3.0, 4.0, "Étape 3 — ✓ 中文"),
        ];
        let want = want.map(|(a, b, t)| (a, b, t.to_owned()));
        assert_eq!(chapters(&done.path), want, "{name}");
        assert!(
            matches!(&done.left_out[..], [LeftOut::ChapterOnSameFrame(c)] if c.name == "Same frame")
        );
        assert_eq!(numbers(&done.path), (30..150).collect::<Vec<_>>());
    }
}

#[test]
fn no_chapters_when_turned_off_or_without_a_marker_in_the_video() {
    let Some(()) = gpu("no_chapters_when_turned_off_or_without_a_marker_in_the_video") else {
        return;
    };
    let mut rig = marked(ExportFormat::Mp4);
    rig.doc.export.chapters = false;
    let done = rig.export("off.mp4").unwrap();
    assert_eq!(chapters(&done.path), []);
    assert!(done.left_out.is_empty());
    rig.doc.export.chapters = true;
    rig.doc.markers.retain(|m| m.name == "Before the range");
    let done = rig.export("none.mp4").unwrap();
    assert_eq!(chapters(&done.path), []);
}

#[test]
fn the_cover_is_the_drawn_frame_and_not_a_second_video() {
    let Some(()) = gpu("the_cover_is_the_drawn_frame_and_not_a_second_video") else {
        return;
    };
    let mut rig = marked(ExportFormat::Mp4);
    let a = rig.doc.sources[0].id;
    rig.doc.cover_frame = Some(at(a, 3000));
    let done = rig.export("video.mp4").unwrap();
    let entries = "stream=codec_name,codec_type,width:stream_disposition=attached_pic";
    let said = probe(&done.path, &["-show_entries", entries]);
    let videos: Vec<_> = said.lines().filter(|l| l.contains("video")).collect();
    assert_eq!(
        videos,
        [
            "codec_name=h264|codec_type=video|width=1280|disposition:attached_pic=0",
            "codec_name=mjpeg|codec_type=video|width=1280|disposition:attached_pic=1",
        ]
    );
    assert_eq!(numbers(&done.path).len(), 120);
    assert_eq!(chapters(&done.path).len(), 3);
    let cover = rig.dir.path().join("cover.jpg");
    std::fs::write(
        &cover,
        raw(
            &done.path,
            &["-map", "0:v:1", "-c", "copy", "-f", "mjpeg", "-"],
        ),
    )
    .unwrap();
    assert_eq!(numbers(&cover), [90]);

    rig.doc.cover_frame = Some(at(a, 500));
    let done = rig.export("outside.mp4").unwrap();
    assert!(done.left_out.contains(&LeftOut::CoverNotInVideo));
    rig.doc.export.format = ExportFormat::Gif;
    let done = rig.export("video.gif").unwrap();
    assert_eq!(
        done.left_out,
        [LeftOut::ChaptersNotInFormat, LeftOut::CoverNotInFormat]
    );
}
