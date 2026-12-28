use super::{Sound, freed, when_free};
use crate::Item;
use crate::timeline::Timeline;
use es_model::studio::Repeat;
use es_studio::ops::{DuckingChange, Op, SoundSet};
use gpui::Context;

pub(crate) fn changed(item: Item, change: impl Fn(&mut SoundSet)) -> Vec<Op> {
    when_free(item, |id| {
        let mut set = SoundSet::new(id);
        change(&mut set);
        set.into()
    })
}

pub(crate) fn repeat_ops(sound: &Sound, repeat: Repeat) -> Vec<Op> {
    if sound.repeat == repeat {
        return Vec::new();
    }
    changed(sound.item, |set| set.repeat = Some(repeat))
}

pub(crate) fn quieter_ops(sound: &Sound, is_quieter: bool) -> Vec<Op> {
    if sound.is_quieter() == is_quieter {
        return Vec::new();
    }
    let ducking = DuckingChange {
        enabled: Some(is_quieter),
        ..DuckingChange::default()
    };
    changed(sound.item, |set| set.ducking = Some(Some(ducking.clone())))
}

impl Timeline {
    pub(super) fn are_selected_sounds(&self, are: fn(&Sound) -> bool, cx: &gpui::App) -> bool {
        let sounds = self.selected_sounds(cx);
        let mut sounds = sounds.iter().filter_map(|item| self.sound(*item));
        sounds.all(are)
    }

    pub(super) fn change_sounds(
        &mut self,
        label: String,
        change: impl Fn(&Sound) -> Vec<Op>,
        cx: &mut Context<Self>,
    ) {
        let chosen = self.selected_sounds(cx);
        let sounds = chosen.iter().filter_map(|item| self.sound(*item));
        let sounds: Vec<Sound> = sounds.cloned().collect();
        if !sounds.iter().all(|sound| self.can_be_free(sound, cx)) {
            return;
        }
        let ops = sounds.iter().flat_map(change).collect();
        let others = self.session.read(cx).selection().clone();
        if !self.change_all(label, ops, cx) {
            return;
        }
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        let now = freed(&chosen, &document);
        if now != chosen {
            self.now_chosen(now.into_iter().chain(others).collect(), cx);
        }
    }
}
