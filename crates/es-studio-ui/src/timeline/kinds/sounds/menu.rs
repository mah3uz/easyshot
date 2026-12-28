use super::{Sound, mute_label, mute_ops, quieter_ops, repeat_ops};
use crate::Item;
use crate::strings::fl;
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::rows::Kind;
use crate::timeline::{Incoming, Timeline};
use es_model::studio::Repeat;
use es_studio::ops::{AudioSet, Op};
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::Context;

pub fn mute_row(is_muted: bool, sounds: usize) -> MenuEntry {
    let icon = if is_muted {
        IconName::Volume2
    } else {
        IconName::VolumeOff
    };
    MenuEntry::new(mute_label(!is_muted, sounds)).icon(icon)
}

pub fn choices(timeline: &Timeline, asked: &Asked, cx: &mut Context<Timeline>) -> Choices {
    let (item, can_edit) = (asked.at.0, timeline.can_edit(cx));
    let count = timeline.selected_sounds(cx).len();
    let is_muted = timeline.are_selected_sounds(|s| s.is_muted, cx);
    let mute = mute_row(is_muted, count)
        .disabled(!can_edit)
        .on_click(cx.listener(move |t, _, _, cx| t.mute_sounds(!is_muted, cx)));
    let replace = (count == 1).then(|| {
        MenuEntry::new(fl!("studio-sound-replace"))
            .icon(IconName::RefreshCw)
            .disabled(timeline.why_no_more.is_some())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Incoming::Replacement(item))))
    });
    let repeats = timeline.are_selected_sounds(Sound::repeats, cx);
    let repeat = MenuEntry::new(fl!("studio-menu-repeat"))
        .icon(IconName::Repeat)
        .checked(repeats)
        .disabled(!can_edit)
        .on_click(cx.listener(move |t, _, _, cx| {
            let change = |sound: &Sound| match repeats {
                true => repeat_ops(sound, Repeat::No),
                false if sound.repeats() => Vec::new(),
                false => repeat_ops(sound, Repeat::ToEnd),
            };
            t.change_sounds(fl!("studio-step-sound-repeat"), change, cx);
        }));
    let is_quieter = timeline.are_selected_sounds(Sound::is_quieter, cx);
    let quieter = MenuEntry::new(fl!("studio-menu-quieter"))
        .icon(IconName::Volume1)
        .checked(is_quieter)
        .disabled(!can_edit)
        .on_click(cx.listener(move |t, _, _, cx| {
            let change = |sound: &Sound| quieter_ops(sound, !is_quieter);
            t.change_sounds(fl!("studio-step-sound-quieter"), change, cx);
        }));
    Choices {
        mute: Some(mute),
        replace,
        own: vec![vec![repeat, quieter]],
        ..Choices::default()
    }
}

/// A recorded track has a switch of its own; for sound files it is that of every piece in the row.
pub fn track_mute(
    timeline: &Timeline,
    track: Kind,
    cx: &mut Context<Timeline>,
) -> Option<MenuEntry> {
    let (is_muted, step, ops) = match track {
        Kind::Sound(index) | Kind::More(index, _) => {
            let document = timeline.session.read(cx).document()?;
            let track = document.audio.tracks.get(index)?;
            let step = if track.mute {
                fl!("studio-step-sound-on")
            } else {
                fl!("studio-step-sound-off")
            };
            let op = AudioSet {
                source: track.source.into(),
                audio_index: track.audio_index,
                volume: None,
                mute: Some(!track.mute),
            };
            (track.mute, step, vec![Op::from(op)])
        }
        Kind::Files(_) => {
            let items: Vec<Item> = timeline.on_track(track);
            let mut sounds = timeline.sounds().iter().filter(|s| s.row == track);
            let is_muted = sounds.all(|s| s.is_muted);
            let ops = mute_ops(timeline.sounds(), &items, !is_muted);
            (is_muted, mute_label(!is_muted, items.len()), ops)
        }
        Kind::Clips | Kind::Zooms => return None,
    };
    let mute = mute_row(is_muted, 1)
        .disabled(!timeline.can_edit(cx))
        .on_click(cx.listener(move |t, _, _, cx| {
            t.change_all(step.clone(), ops.clone(), cx);
        }));
    Some(mute)
}
