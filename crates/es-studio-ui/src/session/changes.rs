use es_model::studio::EditDocument;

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
    }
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
            markers,
            cover_frame,
            export,
            range,
        } = before;
        [
            (Changes::FPS, *fps != after.fps),
            (Changes::SOURCES, *sources != after.sources),
            (Changes::CLIPS, *clips != after.clips),
            (Changes::ZOOM, *zoom != after.zoom),
            (Changes::MASKS, *masks != after.masks),
            (Changes::ANNOTATIONS, *annotations != after.annotations),
            (Changes::TITLE_CARDS, *title_cards != after.title_cards),
            (Changes::CROP, *crop != after.crop),
            (Changes::STYLE, *style != after.style),
            (Changes::SCENES, *scenes != after.scenes),
            (Changes::CAMERA, *camera != after.camera),
            (Changes::AUDIO, *audio != after.audio),
            (Changes::CAPTIONS, *captions != after.captions),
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
