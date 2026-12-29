use es_model::studio::{EditDocument, Offsets, Source, Ticks};

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Changes: u32 {
        const SOURCES = 1 << 0;
        const CLIPS = 1 << 1;
        const ZOOM = 1 << 2;
        const MASKS = 1 << 3;
        const ANNOTATIONS = 1 << 4;
        const TITLE_CARDS = 1 << 5;
        const CROP = 1 << 6;
        const STYLE = 1 << 7;
        const SCENES = 1 << 8;
        const CAMERA = 1 << 9;
        const AUDIO = 1 << 10;
        const CAPTIONS = 1 << 11;
        const MARKERS = 1 << 12;
        const COVER_FRAME = 1 << 13;
        const EXPORT = 1 << 14;
        const RANGE = 1 << 15;
        const FPS = 1 << 16;
        const IMAGES = 1 << 17;
        /// The transcript, which is not in the document.
        const WORDS = 1 << 18;
    }
}

/// What can change which words are heard, and when.
pub(crate) const MOVES_WORDS: Changes = Changes::SOURCES
    .union(Changes::CLIPS)
    .union(Changes::FPS)
    .union(Changes::AUDIO)
    .union(Changes::WORDS);

fn pictures(sources: &[Source]) -> impl Iterator<Item = Source> {
    sources.iter().cloned().map(|mut source| {
        source.offsets = Offsets {
            camera: source.offsets.camera,
            ..Offsets::default()
        };
        source
    })
}

fn sound_offsets(sources: &[Source]) -> impl Iterator<Item = (Ticks, Ticks)> {
    sources.iter().map(|s| (s.offsets.mic, s.offsets.system))
}

impl Changes {
    pub(super) fn between(before: &EditDocument, after: &EditDocument) -> Changes {
        // Without `..`, a field added to the document does not compile until it is compared here.
        let EditDocument {
            rev: _,
            next_id: _,
            timebase: _,
            fps,
            sources,
            clips,
            zoom,
            masks,
            annotations,
            title_cards,
            crop,
            style,
            scenes,
            camera,
            audio,
            captions,
            images,
            markers,
            cover_frame,
            export,
            range,
        } = before;
        let is_moved = sound_offsets(sources).ne(sound_offsets(&after.sources));
        [
            (Changes::FPS, *fps != after.fps),
            (
                Changes::SOURCES,
                pictures(sources).ne(pictures(&after.sources)),
            ),
            (Changes::CLIPS, *clips != after.clips),
            (Changes::ZOOM, *zoom != after.zoom),
            (Changes::MASKS, *masks != after.masks),
            (Changes::ANNOTATIONS, *annotations != after.annotations),
            (Changes::TITLE_CARDS, *title_cards != after.title_cards),
            (Changes::CROP, *crop != after.crop),
            (Changes::STYLE, *style != after.style),
            (Changes::SCENES, *scenes != after.scenes),
            (Changes::CAMERA, *camera != after.camera),
            (Changes::AUDIO, is_moved || *audio != after.audio),
            (Changes::CAPTIONS, *captions != after.captions),
            (Changes::IMAGES, *images != after.images),
            (Changes::MARKERS, *markers != after.markers),
            (Changes::COVER_FRAME, *cover_frame != after.cover_frame),
            (Changes::EXPORT, *export != after.export),
            (Changes::RANGE, *range != after.range),
        ]
        .into_iter()
        .filter_map(|(change, differs)| differs.then_some(change))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::{FrameRate, SourceKind};

    #[test]
    fn a_moved_sound_is_a_change_of_the_sound_and_a_moved_camera_of_the_picture() {
        let mut before = EditDocument::default();
        before.sources.push(Source {
            id: before.next_id.mint(),
            kind: SourceKind::Recorded,
            path: "screen.mkv".into(),
            camera_path: None,
            duration: Ticks(Ticks::PER_SECOND),
            width: 16,
            height: 9,
            rotation: 0,
            fps: FrameRate::FPS_30,
            offsets: Offsets::default(),
        });
        let later = Ticks::from_millis(10);
        let mut after = before.clone();
        after.sources[0].offsets.mic = later;
        assert_eq!(Changes::between(&before, &after), Changes::AUDIO);
        after.sources[0].offsets.camera = later;
        let both = Changes::AUDIO | Changes::SOURCES;
        assert_eq!(Changes::between(&before, &after), both);
    }
}
