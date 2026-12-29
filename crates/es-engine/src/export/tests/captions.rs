use super::support::*;
use crate::export::{captions, outcome};
use crate::still::Still;
use es_model::studio::*;
use es_studio::{Cue, srt, vtt};
use std::fs;
use std::sync::atomic::AtomicBool;

pub fn said(source: SourceId, words: &[(&str, i64, i64)]) -> Transcript {
    let mut transcript = Transcript::default();
    let words = words.iter().map(|&(text, start, end)| TranscriptWord {
        id: transcript.next_word.mint(),
        text: text.into(),
        heard: None,
        start: Ticks::from_millis(start),
        end: Ticks::from_millis(end),
        confidence: 1.0,
    });
    let words = words.collect();
    transcript.sources.push(SourceTranscript {
        source,
        duration: Ticks::from_millis(60_000),
        language: "en".into(),
        model: "test".into(),
        segments: vec![TranscriptSegment { words }],
    });
    transcript
}

const WORDS: [(&str, i64, i64); 7] = [
    ("Before", 0, 900),
    ("1984.", 2100, 3150),
    ("Tom", 3500, 3700),
    ("&", 3700, 3800),
    ("Jerry", 3800, 4555),
    ("日本語。", 5500, 5800),
    ("After", 9000, 9900),
];

fn talk() -> (EditDocument, Transcript) {
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = source(&mut rig.doc, "a.mkv", 30, 300);
    rig.cut(a, 0, 10_000, 100);
    rig.range(at(a, 2000), at(a, 8000));
    (rig.doc, said(a, &WORDS))
}

#[test]
fn captions_are_in_the_time_of_the_exported_range() {
    let (mut doc, transcript) = talk();
    let told = |doc: &EditDocument| {
        let cues = captions(doc, &transcript).unwrap();
        let told = cues.iter().map(|c| (c.start, c.end, c.text()));
        told.collect::<Vec<_>>()
    };
    let cue = |start, end, text: &str| {
        let ms = Ticks::from_millis;
        (ms(start), ms(end), text.to_owned())
    };
    let whole = [
        cue(100, 1150, "1984."),
        cue(1500, 2555, "Tom & Jerry"),
        cue(3500, 4500, "日本語。"),
    ];
    assert_eq!(told(&doc), whole);
    let source = doc.sources[0].id;
    doc.range = Some(EditRange {
        start: at(source, 2600),
        end: at(source, 4000),
    });
    assert_eq!(
        told(&doc),
        [cue(0, 550, "1984."), cue(900, 1400, "Tom & Jerry")]
    );
}

#[test]
fn caption_files_are_read_back_by_ffmpeg_with_the_same_times() {
    let (doc, transcript) = talk();
    let cues = captions(&doc, &transcript).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let ms = |t: Ticks| (t.to_seconds() * 1000.0).round() as i64;
    for (name, text) in [("a.srt", srt(&cues)), ("a.vtt", vtt(&cues))] {
        let path = dir.path().join(name);
        fs::write(&path, text).unwrap();
        let entries = "packet=pts_time,duration_time";
        let read = probe(&path, &["-show_packets", "-show_entries", entries]);
        let times: Vec<Vec<i64>> = read
            .lines()
            .map(|line| {
                let values = line.split('|').filter_map(|v| v.split_once('='));
                let ms = values.map(|(_, v)| (v.parse::<f64>().unwrap() * 1000.0).round() as i64);
                ms.collect()
            })
            .collect();
        let expected: Vec<Vec<i64>> = cues
            .iter()
            .map(|c| vec![ms(c.start), ms(c.end) - ms(c.start)])
            .collect();
        assert_eq!(times, expected, "{name}");
        let again = String::from_utf8(raw(&path, &["-f", "srt", "-"])).unwrap();
        assert_eq!(again.trim(), srt(&cues).trim(), "{name}");
    }
}

#[test]
fn a_still_and_an_export_show_the_same_caption() {
    let Some(()) = gpu("a_still_and_an_export_show_the_same_caption") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = rig.clip("a.mkv", 30, 60);
    rig.cut(a, 0, 2000, 100);
    rig.doc.captions.enabled = true;
    rig.doc.captions.style = CaptionStyle::highlight();
    let size = outcome(&rig.doc).unwrap().size;
    let frame = 20;
    let draw = |rig: &Rig| {
        let mut still = Still::new(&rig.doc, &rig.records, rig.dir.path(), size);
        still.draw(frame, &AtomicBool::new(false)).unwrap().rgba
    };
    let without = draw(&rig);
    rig.records.transcript = Some(said(a, &[("Hello", 500, 1000), ("there", 1000, 1900)]));
    let with = draw(&rig);
    let row = size.0 as usize * 4;
    let changed: Vec<usize> = with
        .chunks(row)
        .zip(without.chunks(row))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(y, _)| y)
        .collect();
    let (top, bottom) = (changed[0], changed[changed.len() - 1]);
    assert!(top > 600 && bottom < 720 - 20, "rows {top} to {bottom}");
    let is_lit = |p: &&[u8; 4]| p[0] > 240 && (190..225).contains(&p[1]) && p[2] < 80;
    let lit = |rgba: &[u8]| rgba.as_chunks::<4>().0.iter().filter(is_lit).count();
    assert!(lit(&with) > lit(&without) + 300, "no word is lit");

    let done = rig.export("video.mp4").unwrap();
    let select =
        format!("select=eq(n\\,{frame}),scale=in_color_matrix=bt709:in_range=tv,format=rgba");
    let args = ["-map", "0:V:0", "-vf", &select, "-frames:v", "1"];
    let kind = ["-f", "rawvideo", "-pix_fmt", "rgba", "-"];
    let exported = raw(&done.path, &[&args[..], &kind].concat());
    let off = |shown: &[u8]| {
        let rows = top * row..(bottom + 1) * row;
        let pairs = exported[rows.clone()].iter().zip(&shown[rows]);
        pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>()
    };
    assert!(
        off(&with) * 3 < off(&without),
        "{} {}",
        off(&with),
        off(&without)
    );
}

#[test]
fn a_caption_cut_by_the_range_keeps_its_words_inside() {
    let (mut doc, transcript) = talk();
    let source = doc.sources[0].id;
    doc.range = Some(EditRange {
        start: at(source, 3600),
        end: at(source, 5000),
    });
    let cues: Vec<Cue> = captions(&doc, &transcript).unwrap();
    let words = cues.iter().flat_map(|c| c.lines.iter().flatten());
    let times: Vec<_> = words.map(|w| (w.start, w.end)).collect();
    let ms = Ticks::from_millis;
    assert_eq!(
        times,
        [(ms(0), ms(100)), (ms(100), ms(200)), (ms(200), ms(955))]
    );
}
