use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::PieceKind;
use es_model::studio::ClipId;
use es_studio::ops::{ClipMove, Op};
use gpui::{Context, Pixels, Window};

pub fn clip_of(item: Item) -> Option<ClipId> {
    match item {
        Item::Clip(id) => Some(id),
        _ => None,
    }
}

pub fn landing(middles: impl IntoIterator<Item = f64>, x: f64) -> usize {
    middles.into_iter().take_while(|middle| *middle < x).count()
}

pub fn moves(order: &[ClipId], moved: &[ClipId], gap: usize) -> Vec<(ClipId, usize)> {
    let is_moved = |(i, id): (usize, &ClipId)| moved.contains(id).then_some((i, *id));
    let mut places: Vec<(usize, ClipId)> = order.iter().enumerate().filter_map(is_moved).collect();
    let later = places.split_off(places.partition_point(|(i, _)| *i < gap));
    let before = places.into_iter().rev().zip((0..gap).rev());
    let after = later.into_iter().zip(gap..);
    before
        .chain(after)
        .filter(|((from, _), to)| from != to)
        .map(|((_, id), to)| (id, to))
        .collect()
}

pub struct Moving {
    pub clips: Vec<ClipId>,
    grabbed: f64,
    x: Pixels,
    moves: Vec<(ClipId, usize)>,
    gap: Option<usize>,
}

impl Timeline {
    pub(crate) fn start_move(&self, pressed: Pixels, cx: &Context<Self>) -> Moving {
        let selection = self.session.read(cx).selection();
        let clips = self.map.clips().iter().map(|c| c.id);
        Moving {
            clips: clips
                .filter(|id| selection.contains(&Item::Clip(*id)))
                .collect(),
            grabbed: self.scale.frame(self.across(pressed)),
            x: pressed,
            moves: Vec::new(),
            gap: None,
        }
    }

    pub(crate) fn move_to(&mut self, moving: &mut Moving, x: Pixels, cx: &mut Context<Self>) {
        moving.x = x;
        let middle =
            |c: &es_studio::MappedClip| self.scale.x(c.first_frame as f64 + c.frames as f64 / 2.);
        let order: Vec<ClipId> = self.map.clips().iter().map(|c| c.id).collect();
        let gap = landing(self.map.clips().iter().map(middle), self.across(x));
        moving.moves = moves(&order, &moving.clips, gap);
        moving.gap = (!moving.moves.is_empty()).then_some(gap);
        self.redraw(cx);
    }

    pub(crate) fn drop_clips(&mut self, moving: Moving, cx: &mut Context<Self>) {
        self.move_clips(moving.moves, moving.clips.len(), cx);
        self.redraw(cx);
    }

    fn move_clips(&mut self, moves: Vec<(ClipId, usize)>, clips: usize, cx: &mut Context<Self>) {
        let ops = moves.into_iter().map(|(id, index)| {
            let id = id.into();
            Op::from(ClipMove { id, index })
        });
        let label = fl!("studio-step-move", clips = clips);
        self.change_all(label, ops.collect(), cx);
    }

    pub(crate) fn lifted(&self) -> Option<(&[ClipId], f64)> {
        let moving = self.moving()?;
        let by = self.across(moving.x) - self.scale.x(moving.grabbed);
        Some((&moving.clips, by))
    }

    pub fn landing(&self) -> Option<i64> {
        let gap = self.moving()?.gap?;
        let clip = self.map.clips().get(gap);
        Some(clip.map_or(self.map.frames(), |c| c.first_frame))
    }

    pub(crate) fn move_focused(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        match self.focused_kind(window) {
            None | Some(PieceKind::Clips) => self.move_clip(by, cx),
            Some(kind) => self.nudge(kind, by, cx),
        }
    }

    fn move_clip(&mut self, by: isize, cx: &mut Context<Self>) {
        if !self.can_edit(cx) {
            return;
        }
        let Some(id) = self.tab_stop() else {
            return;
        };
        let clips = self.map.clips();
        let from = clips.iter().position(|c| c.id == id);
        let to = from.and_then(|at| at.checked_add_signed(by));
        let Some(to) = to.filter(|to| *to < clips.len()) else {
            return;
        };
        self.set_current(Item::Clip(id));
        self.move_clips(vec![(id, to)], 1, cx);
        let map = self.document_map(cx);
        if let Some(clip) = map.clips().iter().find(|c| c.id == id) {
            self.scale.bring(clip.first_frame);
        }
        self.redraw(cx);
    }

    pub(crate) fn tab_stop(&self) -> Option<ClipId> {
        self.stop(PieceKind::Clips).and_then(clip_of)
    }

    pub(crate) fn selected_clips(&self, cx: &gpui::App) -> Vec<ClipId> {
        let clips = self.selected(PieceKind::Clips, cx).into_iter();
        clips.filter_map(clip_of).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::EditDocument;

    #[test]
    fn a_clip_lands_after_every_clip_whose_middle_is_passed() {
        let middles = [50., 150., 300.];
        let at = |x| landing(middles, x);
        assert_eq!(
            [at(-10.), at(49.), at(51.), at(299.), at(999.)],
            [0, 0, 1, 2, 3]
        );
        assert_eq!(landing([], 10.), 0);
    }

    #[test]
    fn any_clips_land_together_in_their_order_at_any_place() {
        let mut doc = EditDocument::default();
        let order: Vec<ClipId> = (0..6).map(|_| doc.next_id.mint()).collect();
        for chosen in 0..1 << order.len() {
            let (moved, kept): (Vec<_>, Vec<_>) = order
                .iter()
                .enumerate()
                .map(|(i, id)| (i, *id))
                .partition(|(i, _)| chosen >> i & 1 == 1);
            let ids = |clips: &[(usize, ClipId)]| clips.iter().map(|c| c.1).collect::<Vec<_>>();
            for gap in 0..=order.len() {
                let mut expected = ids(&kept);
                let place = kept.iter().filter(|(i, _)| *i < gap).count();
                expected.splice(place..place, ids(&moved));
                let done = moves(&order, &ids(&moved), gap);
                assert!(done.len() <= moved.len());
                assert_eq!(done.is_empty(), expected == order);
                let mut now = order.clone();
                for (id, to) in done {
                    now.retain(|other| *other != id);
                    now.insert(to, id);
                }
                assert_eq!(now, expected, "{chosen:b} at {gap}");
            }
        }
    }
}
