use super::{Edit, Result};
use es_model::studio::{EditDocument, Ticks};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

const APART: Ticks = Ticks::from_millis(10_000);
const FEWEST: usize = 3;
/// An MP4 file keeps the length of a title in one byte.
const LONGEST: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub name: String,
    pub at: Ticks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapters {
    pub text: String,
    /// YouTube accepts no chapter under ten seconds.
    pub too_close: Vec<Chapter>,
    /// YouTube ignores a list of fewer than three.
    pub enough: bool,
}

pub fn chapters(doc: &EditDocument, start: &str) -> Result<Chapters> {
    let edit = Edit::new(doc, Path::new("/"))?;
    let (mut all, mut too_close) = seen(&edit, start);
    if all.is_empty() {
        all.push(first(start));
    }
    let mut kept: Vec<Chapter> = Vec::new();
    for chapter in all {
        match kept.last() {
            Some(last) if chapter.at - last.at < APART => too_close.push(chapter),
            _ => kept.push(chapter),
        }
    }
    let short = |last: &mut Chapter| edit.length() - last.at < APART;
    if kept.len() > 1 {
        too_close.extend(kept.pop_if(short));
    }
    too_close.sort_by_key(|c| c.at);
    let lines: Vec<String> = kept
        .iter()
        .map(|c| format!("{} {}", clock(c.at), c.name))
        .collect();
    Ok(Chapters {
        text: lines.join("\n"),
        too_close,
        enough: kept.len() >= FEWEST,
    })
}

fn first(start: &str) -> Chapter {
    Chapter {
        name: title(start),
        at: Ticks::ZERO,
    }
}

pub(super) fn seen(edit: &Edit, start: &str) -> (Vec<Chapter>, Vec<Chapter>) {
    let mut at_frame: BTreeMap<i64, Chapter> = BTreeMap::new();
    let mut same = Vec::new();
    for marker in &edit.doc.markers {
        let Some(frame) = edit.shown(marker.time) else {
            continue;
        };
        let frame = frame - edit.frames.start;
        let at = edit.doc.fps.frame_start(frame);
        let name = match title(&marker.name) {
            name if !name.is_empty() => name,
            _ if frame == 0 => title(start),
            _ => clock(at),
        };
        let chapter = Chapter { name, at };
        match at_frame.contains_key(&frame) {
            true => same.push(chapter),
            false => {
                at_frame.insert(frame, chapter);
            }
        }
    }
    if !at_frame.is_empty() {
        at_frame.entry(0).or_insert_with(|| first(start));
    }
    (at_frame.into_values().collect(), same)
}

fn title(name: &str) -> String {
    let breaks =
        |c: char| c.is_control() || c.is_whitespace() || matches!(c, '\u{2028}'..='\u{2029}');
    let words: Vec<&str> = name.split(breaks).filter(|w| !w.is_empty()).collect();
    let mut title = words.join(" ");
    title.truncate(title.floor_char_boundary(LONGEST));
    title
}

fn clock(at: Ticks) -> String {
    let seconds = at.0 / Ticks::PER_SECOND;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match h {
        0 => format!("{m}:{s:02}"),
        _ => format!("{h}:{m:02}:{s:02}"),
    }
}

pub(super) fn metadata(chapters: &[Chapter], length: Ticks) -> String {
    let mut text = ";FFMETADATA1\n".to_owned();
    let ends = chapters.iter().skip(1).map(|c| c.at).chain([length]);
    for (chapter, end) in chapters.iter().zip(ends) {
        let _ = write!(
            text,
            "[CHAPTER]\nTIMEBASE=1/{}\nSTART={}\nEND={}\ntitle=",
            Ticks::PER_SECOND,
            chapter.at.0,
            end.0
        );
        for c in chapter.name.chars() {
            if matches!(c, '=' | ';' | '#' | '\\') {
                text.push('\\');
            }
            text.push(c);
        }
        text.push('\n');
    }
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::player::tests::support::{cut, document, source};
    use es_model::studio::{EditRange, FrameRate, Marker, SourceTime};

    fn marked(marks: &[(i64, &str)]) -> EditDocument {
        let mut doc = document(FrameRate::FPS_60);
        let a = source(&mut doc, "a.mkv", 60, 60 * 7300);
        cut(&mut doc, a, 0, 20_000, 100);
        cut(&mut doc, a, 60_000, 7_260_000, 100);
        for &(ms, name) in marks {
            let time = SourceTime {
                source: a,
                at: Ticks::from_millis(ms),
            };
            let id = doc.next_id.mint();
            let name = name.to_owned();
            doc.markers.push(Marker { id, time, name });
        }
        doc
    }

    #[test]
    fn the_text_is_in_video_time_and_names_what_youtube_would_not_take() {
        let doc = marked(&[
            (65_000, "Late"),
            (3_700_000, "Hour"),
            (12_000, "Two\n\tlines\u{7}"),
            (30_000, "Cut away"),
            (7_255_000, "End"),
            (15_000, "Close"),
        ]);
        let made = chapters(&doc, "Start").unwrap();
        assert_eq!(
            made.text,
            "0:00 Start\n0:12 Two lines\n0:25 Late\n1:01:00 Hour"
        );
        let close: Vec<_> = made.too_close.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(close, ["Close", "End"]);
        assert!(made.enough);
    }

    #[test]
    fn a_marker_at_the_start_takes_its_place_and_too_few_are_told() {
        let mut doc = marked(&[(5_000, "Here"), (70_000, ""), (5_001, "Same frame")]);
        let source = doc.sources[0].id;
        let at = |ms| SourceTime {
            source,
            at: Ticks::from_millis(ms),
        };
        doc.range = Some(EditRange {
            start: at(5_000),
            end: at(100_000),
        });
        let made = chapters(&doc, "Start").unwrap();
        assert_eq!(made.text, "0:00 Here\n0:25 0:25");
        assert_eq!(made.too_close[0].name, "Same frame");
        assert!(!made.enough);
        doc.markers.clear();
        assert_eq!(chapters(&doc, "Start").unwrap().text, "0:00 Start");
    }

    #[test]
    fn a_long_title_ends_at_a_whole_letter() {
        let long = title(&"é".repeat(200));
        assert_eq!(long, "é".repeat(127));
    }
}
