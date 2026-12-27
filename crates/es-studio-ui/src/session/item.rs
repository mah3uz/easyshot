use es_model::studio::{
    AnnotationId, ClipId, EditDocument, MarkerId, MaskId, SceneId, TitleId, ZoomId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    Clip(ClipId),
    Zoom(ZoomId),
    Mask(MaskId),
    Annotation(AnnotationId),
    TitleCard(TitleId),
    Scene(SceneId),
    Marker(MarkerId),
}

impl Item {
    pub fn is_in(self, doc: &EditDocument) -> bool {
        match self {
            Item::Clip(id) => doc.clips.iter().any(|x| x.id == id),
            Item::Zoom(id) => doc.zoom.cues.iter().any(|x| x.id == id),
            Item::Mask(id) => doc.masks.iter().any(|x| x.id == id),
            Item::Annotation(id) => doc.annotations.iter().any(|x| x.id == id),
            Item::TitleCard(id) => doc.title_cards.iter().any(|x| x.id == id),
            Item::Scene(id) => doc.scenes.iter().any(|x| x.id == id),
            Item::Marker(id) => doc.markers.iter().any(|x| x.id == id),
        }
    }
}
