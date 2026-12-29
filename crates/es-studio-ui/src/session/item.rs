use es_model::studio::{
    AnnotationId, ClipId, ClipTrack, EditDocument, ImageId, MarkerId, MaskId, SceneId, SoundId,
    TitleId, WordId, ZoomId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    Clip(ClipId),
    TiedSound(ClipId, u32),
    FreeSound(SoundId),
    Image(ImageId),
    Zoom(ZoomId),
    Mask(MaskId),
    Annotation(AnnotationId),
    TitleCard(TitleId),
    Scene(SceneId),
    Marker(MarkerId),
    /// By its first word and how many captions before it start with the same one.
    Caption(WordId, usize),
}

impl Item {
    pub fn is_in(self, doc: &EditDocument) -> bool {
        match self {
            Item::Clip(id) => doc.clips.iter().any(|x| x.id == id),
            Item::TiedSound(id, audio_index) => doc.clips.iter().any(|x| {
                let gone = |s: &ClipTrack| s.audio_index == audio_index && s.removed;
                let has_track = doc.audio.track(x.span.source, audio_index).is_some();
                x.id == id && has_track && !x.sounds.iter().any(gone)
            }),
            Item::FreeSound(id) => doc.audio.pieces.iter().any(|x| x.id == id),
            Item::Image(id) => doc.images.iter().any(|x| x.id == id),
            Item::Zoom(id) => doc.zoom.cues.iter().any(|x| x.id == id),
            Item::Mask(id) => doc.masks.iter().any(|x| x.id == id),
            Item::Annotation(id) => doc.annotations.iter().any(|x| x.id == id),
            Item::TitleCard(id) => doc.title_cards.iter().any(|x| x.id == id),
            Item::Scene(id) => doc.scenes.iter().any(|x| x.id == id),
            Item::Marker(id) => doc.markers.iter().any(|x| x.id == id),
            Item::Caption(..) => doc.captions.enabled,
        }
    }
}
