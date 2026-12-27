use super::support::*;
use crate::export::{Edit, Error, encode};
use es_media::Encoder;
use es_model::studio::*;

fn short(test: &str, format: ExportFormat, encoder: Option<Encoder>) -> Option<(Rig, String)> {
    gpu(test)?;
    let mut rig = Rig::new(FrameRate::FPS_30);
    let found = es_media::working_encoders();
    if encoder.as_ref().is_some_and(|e| !found.contains(e)) {
        eprintln!("skipped {test}: no {encoder:?} here");
        return None;
    }
    rig.doc.export.format = format;
    rig.encoders = encoder.into_iter().collect();
    clip(rig.dir.path(), "silent.mkv", 30, 60);
    let silent = rig.dir.path().join("silent.mkv");
    let tone = "sine=f=440:r=48000:d=2";
    let args = ["-i", silent.to_str().unwrap(), "-f", "lavfi", "-i", tone];
    let codecs = ["-c:v", "copy", "-c:a", "pcm_s16le"];
    ffmpeg(
        &[&args[..], &codecs].concat(),
        &rig.dir.path().join("a.mkv"),
    );
    let a = source(&mut rig.doc, "a.mkv", 30, 60);
    rig.doc.audio.tracks.push(SoundTrack::new(a, 0, None));
    rig.cut(a, 0, 2000, 100);
    let done = rig.export("video").unwrap();
    assert_eq!(done.encoder.as_slice(), rig.encoders);
    let entries = "stream=codec_name,width,height,color_range,color_space,color_transfer,\
                   color_primaries:format=format_name,duration";
    let said = probe(&done.path, &["-show_entries", entries]);
    Some((rig, said))
}

fn webm(test: &str, format: ExportFormat, encoder: Encoder, codec: &str) {
    let Some((rig, said)) = short(test, format, Some(encoder)) else {
        return;
    };
    assert_eq!(numbers(&rig.target("video")), (0..60).collect::<Vec<_>>());
    for part in [
        codec,
        "codec_name=opus",
        "width=1280",
        "color_range=tv",
        "color_space=bt709",
        "color_transfer=bt709",
        "color_primaries=bt709",
        "webm",
    ] {
        assert!(said.contains(part), "{part} is not in {said}");
    }
    let sound = heard(&rig.target("video")).len() as f64 / 48_000.0;
    assert!((sound - 2.0).abs() < 0.03, "{sound}");
}

#[test]
fn webm_with_av1() {
    let (format, encoder) = (ExportFormat::WebmAv1, Encoder::SvtAv1);
    webm("webm_with_av1", format, encoder, "codec_name=av1");
}

#[test]
fn webm_with_vp9() {
    let (format, encoder) = (ExportFormat::WebmVp9, Encoder::Vp9);
    webm("webm_with_vp9", format, encoder, "codec_name=vp9");
}

#[test]
fn a_gif_is_small_slow_and_silent() {
    let test = "a_gif_is_small_slow_and_silent";
    let Some((rig, said)) = short(test, ExportFormat::Gif, None) else {
        return;
    };
    assert!(said.contains("codec_name=gif|width=1280|height=720"));
    assert!(said.contains("duration=2.0"), "{said}");
    assert!(!said.contains("opus") && !said.contains("aac"));
    let want: Vec<i64> = (0..30).map(|k| 2 * k).collect();
    assert_eq!(numbers(&rig.target("video")), want);
}

#[test]
fn a_large_or_fast_gif_is_brought_down() {
    let mut rig = Rig::new(FrameRate::FPS_60);
    let a = source(&mut rig.doc, "a.mkv", 60, 60);
    rig.cut(a, 0, 1000, 100);
    rig.doc.export.format = ExportFormat::Gif;
    rig.doc.export.size = ExportSize::P2160;
    let edit = Edit::new(&rig.doc, rig.dir.path()).unwrap();
    assert_eq!((edit.size, edit.planned()), ((1280, 720), 15));
    rig.doc.export.fps = FrameRate::new(10, 1).unwrap();
    let edit = Edit::new(&rig.doc, rig.dir.path()).unwrap();
    assert_eq!(edit.planned(), 10);
}

#[test]
fn an_encoder_that_is_not_there_is_named() {
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = source(&mut rig.doc, "a.mkv", 30, 30);
    rig.cut(a, 0, 1000, 100);
    let every = [
        Encoder::X264,
        Encoder::NvencH264,
        Encoder::VaapiH264("/dev/dri/renderD128".into()),
        Encoder::SvtAv1,
        Encoder::Vp9,
    ];
    for (format, needs, name) in [
        (ExportFormat::Mp4, Encoder::X264, "libx264"),
        (ExportFormat::WebmAv1, Encoder::SvtAv1, "libsvtav1"),
        (ExportFormat::WebmVp9, Encoder::Vp9, "libvpx-vp9"),
    ] {
        rig.doc.export.format = format;
        rig.encoders = every.to_vec();
        rig.encoders
            .retain(|e| *e != needs && *e != Encoder::NvencH264);
        let ended = rig.export("video");
        assert!(matches!(ended, Err(Error::NoEncoder(n)) if n == name));
        assert_eq!(rig.left(&[]), [""; 0]);
    }
    rig.doc.export.format = ExportFormat::Mp4;
    let edit = Edit::new(&rig.doc, rig.dir.path()).unwrap();
    let codecs = encode::codecs(&edit, &every).unwrap();
    let order: Vec<_> = codecs.into_iter().map(|c| c.encoder).collect();
    assert_eq!(order, [Encoder::NvencH264, Encoder::X264]);
}
