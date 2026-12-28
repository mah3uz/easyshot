use crate::sound_files::duration;
use es_model::studio::{EditDocument, EditHistory, IdCounter, MIN_CLIP, SoundMedia, Ticks};
use es_studio::{TimeMap, music_as_piece};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

enum Length {
    Known(Ticks),
    Gone,
    Unusable,
}

struct Lengths<'a> {
    dir: &'a Path,
    known: HashMap<PathBuf, Length>,
}

impl Lengths<'_> {
    fn of(&mut self, path: &Path, video: Ticks) -> Option<Ticks> {
        let length = self.known.entry(path.to_path_buf()).or_insert_with(|| {
            let file = self.dir.join(path);
            if !file.is_file() {
                return Length::Gone;
            }
            duration(&file).map_or_else(
                |error| {
                    tracing::warn!(%error, "the music stays as it is");
                    Length::Unusable
                },
                Length::Known,
            )
        });
        match length {
            Length::Known(length) => Some(*length),
            Length::Gone => Some(video.clamp(MIN_CLIP, Ticks::MAX)),
            Length::Unusable => None,
        }
    }

    /// The same document always becomes the same one: readers compare what they made of it.
    fn convert(&mut self, doc: &EditDocument, ids: IdCounter) -> Option<EditDocument> {
        let music = doc.audio.music.as_ref()?;
        doc.check().ok()?;
        let known = doc.audio.files.iter().find(|f| f.path == music.path);
        let length = match known {
            Some(file) => file.duration,
            None => self.of(&music.path, TimeMap::new(doc).length())?,
        };
        let mut new = doc.clone();
        new.next_id = ids;
        let (file, mut piece) = music_as_piece(music, length, &mut new.next_id)?;
        new.audio.music = None;
        match known {
            Some(known) => piece.media = SoundMedia::File { file: known.id },
            None => new.audio.files.push(file),
        }
        new.audio.pieces.push(piece);
        // Raised, so that what differs from the file can be saved over it.
        new.rev += 1;
        let is_sound = new.rev <= IdCounter::MAX && new.check().is_ok();
        is_sound.then_some(new)
    }
}

fn lengths(dir: &Path) -> Lengths<'_> {
    Lengths {
        dir,
        known: HashMap::new(),
    }
}

/// Music that cannot be a piece stays, and is still heard.
pub(crate) fn as_piece(dir: &Path, doc: EditDocument) -> EditDocument {
    let new = lengths(dir).convert(&doc, doc.next_id);
    new.unwrap_or(doc)
}

/// In every step the music is the same piece, with ids that no document has used.
pub(crate) fn as_pieces(dir: &Path, history: &mut EditHistory) {
    let mut lengths = lengths(dir);
    let ids = history.current.next_id;
    let steps = history.undo.iter_mut().chain(&mut history.redo);
    let steps = steps.map(|step| &mut step.document);
    for doc in std::iter::once(&mut history.current).chain(steps) {
        if let Some(new) = lengths.convert(doc, ids) {
            *doc = new;
        }
    }
}
