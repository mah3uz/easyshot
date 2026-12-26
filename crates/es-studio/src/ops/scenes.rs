use super::edit::{Edit, Result};
use super::wire::{Given, OrNull, Span};
use es_model::studio::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The camera layout of a part of a source, in place of what was there; null is the default one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneSet {
    pub range: Span,
    #[serde(with = "OrNull::<Layout>")]
    pub layout: Option<Layout>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Transition>"
    )]
    pub transition: Option<Transition>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<String>"
    )]
    pub r#as: Option<String>,
}

impl SceneSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let span = edit.span(&self.range)?;
        let same = edit.doc.scenes.iter_mut().find(|s| s.span == span);
        if let (Some(scene), Some(layout)) = (same, self.layout) {
            scene.layout = layout;
            scene.transition = self.transition.unwrap_or(scene.transition);
            let id = scene.id;
            return edit.name(&self.r#as, id);
        }
        make_room(edit, span)?;
        let Some(layout) = self.layout else {
            return match self.r#as {
                Some(_) => super::edit::fail("as", "no scene is made when the layout is null"),
                None => Ok(()),
            };
        };
        let scene = Scene {
            id: edit.mint()?,
            span,
            layout,
            transition: self.transition.unwrap_or_default(),
        };
        edit.add(&self.r#as, scene)
    }
}

fn make_room(edit: &mut Edit, span: SourceSpan) -> Result<()> {
    let mut scenes = Vec::with_capacity(edit.doc.scenes.len() + 1);
    for scene in std::mem::take(&mut edit.doc.scenes) {
        let old = scene.span;
        if old.source != span.source || old.end <= span.start || span.end <= old.start {
            scenes.push(scene);
            continue;
        }
        let mut kept = Some(scene.id);
        for (start, end) in [(old.start, span.start), (span.end, old.end)] {
            if start < end {
                let id = match kept.take() {
                    Some(id) => id,
                    None => edit.mint()?,
                };
                let span = SourceSpan { start, end, ..old };
                scenes.push(Scene { id, span, ..scene });
            }
        }
    }
    edit.doc.scenes = scenes;
    Ok(())
}
