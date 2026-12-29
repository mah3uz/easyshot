use crate::transcript;
use es_engine::player::{Recorded, Records};
use es_model::StreamRecord;
use es_model::studio::{EditDocument, SourceKind};
use es_store::streams::StreamReader;
use std::path::Path;

pub fn records(folder: &Path, document: &EditDocument) -> Records {
    let recorded = document
        .sources
        .iter()
        .find(|s| s.kind == SourceKind::Recorded);
    let sources = recorded.map(|source| Recorded {
        source: source.id,
        pointer: stream(folder),
        clicks: stream(folder),
        keys: stream(folder),
    });
    Records {
        sources: sources.into_iter().collect(),
        transcript: transcript(folder).unwrap_or_else(|error| {
            tracing::warn!(%error, "the transcript is not used for captions");
            None
        }),
    }
}

fn stream<R: StreamRecord>(folder: &Path) -> Vec<R> {
    let records = StreamReader::<R>::open(folder)
        .and_then(|reader| reader.into_iter().flatten().collect::<Result<_, _>>());
    records.unwrap_or_else(|error| {
        tracing::warn!(%error, file = R::FILE, "recorded data is not used");
        Vec::new()
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use es_model::recording::PressPhase;
    use es_model::streams::ClickRecord;
    use es_model::studio::{FrameRate, Source, Ticks, Transcript};
    use es_store::edit::{EditLock, HeldBy, LockAttempt};
    use es_store::streams::StreamWriter;

    #[test]
    fn records_belong_to_the_recorded_source_and_a_folder_without_them_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut document = EditDocument::default();
        assert!(records(dir.path(), &document).sources.is_empty());
        let id = document.next_id.mint();
        document.sources.push(Source {
            id,
            kind: SourceKind::Recorded,
            path: "screen.mkv".into(),
            camera_path: None,
            offsets: Default::default(),
            fps: FrameRate::FPS_30,
            width: 320,
            height: 180,
            rotation: 0,
            duration: Ticks::from_millis(2000),
        });
        assert!(records(dir.path(), &document).sources[0].clicks.is_empty());
        let click = ClickRecord {
            t: Ticks::from_millis(5),
            x: Some(0.5),
            y: Some(0.5),
            button: 0,
            phase: PressPhase::Down,
        };
        let mut writer = StreamWriter::<ClickRecord>::open(dir.path()).unwrap();
        writer.append(&click).unwrap();
        writer.finish().unwrap();
        let read = records(dir.path(), &document);
        assert_eq!(read.sources[0].source, id);
        assert_eq!(read.sources[0].clicks, [click]);
    }

    #[test]
    fn the_transcript_is_with_them_and_a_damaged_one_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let read = || records(dir.path(), &EditDocument::default()).transcript;
        assert_eq!(read(), None);
        let said = Transcript::default();
        let LockAttempt::Taken(lock) = EditLock::take(dir.path(), HeldBy::Window).unwrap() else {
            panic!("the project is held");
        };
        lock.write_transcript(&said).unwrap();
        assert_eq!(read(), Some(said));
        std::fs::write(dir.path().join("transcript.json"), "{").unwrap();
        assert_eq!(read(), None);
    }
}
