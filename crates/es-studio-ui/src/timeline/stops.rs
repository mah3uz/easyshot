use super::Timeline;
use super::kinds::PieceKind;
use super::piece::Piece;
use crate::Item;
use gpui::{Context, FocusHandle, Window};

impl Timeline {
    pub(crate) fn clips_focus(&self) -> &FocusHandle {
        self.focus_of(PieceKind::Clips)
    }

    pub(super) fn take_focus(
        &mut self,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.arrows_go_along &= focus.is_focused(window) && window.last_input_was_keyboard();
        window.focus(focus, cx);
    }

    fn tracks_of(&self, kind: PieceKind) -> Vec<&[Piece]> {
        let is_same_track = |a: &Piece, b: &Piece| {
            let rows = self.row_of(a.item).zip(self.row_of(b.item));
            rows.is_some_and(|(a, b)| a.is_on_track(b))
        };
        self.pieces(kind).chunk_by(is_same_track).collect()
    }

    pub(super) fn track_with(&self, kind: PieceKind, item: Item) -> Option<&[Piece]> {
        let mut tracks = self.tracks_of(kind).into_iter();
        tracks.find(|track| track.iter().any(|p| p.item == item))
    }

    fn last_used(&self, kind: PieceKind, track: &[Piece]) -> Option<Item> {
        let (stop, view) = (&self.stops[kind as usize], self.scale.visible());
        let mut used = stop.current.iter().chain(stop.before.iter().rev());
        let used = used.find(|item| track.iter().any(|p| p.item == **item));
        let first = || track.iter().find(|p| p.is_in(&view)).or(track.first());
        used.copied().or_else(|| first().map(|p| p.item))
    }

    fn stop_at(&mut self, item: Item, cx: &mut Context<Self>) {
        self.set_current(item);
        let view = self.scale.visible();
        let hidden = self.piece(item).filter(|p| !p.is_in(&view));
        if let Some(first) = hidden.map(Piece::first_frame) {
            self.scale.bring(first);
        }
        self.bring_row_of(item, cx);
    }

    fn next_track(&self, by: isize, window: &Window) -> Option<Item> {
        let kind = self.focused_kind(window)?;
        let (stop, tracks) = (self.stop(kind)?, self.tracks_of(kind));
        let at = tracks
            .iter()
            .position(|track| track.iter().any(|p| p.item == stop))?;
        self.last_used(kind, tracks.get(at.checked_add_signed(by)?)?)
    }

    pub(crate) fn go_to_track(
        &mut self,
        by: isize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let next = self.next_track(by, window);
        if let Some(item) = next {
            self.stop_at(item, cx);
            self.arrows_go_along = true;
            self.redraw(cx);
        }
        next.is_some()
    }

    pub(crate) fn arrive(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let item = self.focused_kind(window).and_then(|kind| {
            let tracks = self.tracks_of(kind);
            let first = if by > 0 {
                tracks.first()
            } else {
                tracks.last()
            };
            self.last_used(kind, first?)
        });
        if let Some(item) = item {
            self.stop_at(item, cx);
        }
        self.arrows_go_along = true;
        self.redraw(cx);
    }

    pub(crate) fn come_back(&mut self, window: &Window, cx: &mut Context<Self>) {
        let kind = self.focused_kind(window);
        let last = kind.and_then(|kind| {
            let current = self.stops[kind as usize].current;
            current.filter(|item| self.piece(*item).is_some())
        });
        if let Some(item) = last {
            self.stop_at(item, cx);
        }
        self.arrows_go_along = true;
        self.redraw(cx);
    }

    pub(crate) fn duplicate_chosen(&mut self, window: &Window, cx: &mut Context<Self>) {
        let here = self.focused_kind(window);
        let here = here.map(|kind| self.selected(kind, cx));
        let chosen = here.filter(|here| !here.is_empty()).unwrap_or_else(|| {
            let kinds = PieceKind::ALL.into_iter();
            kinds.flat_map(|kind| self.selected(kind, cx)).collect()
        });
        let item = match chosen[..] {
            [one] => Some(one),
            _ => {
                let focused = self.focused_piece(window);
                focused.filter(|item| chosen.is_empty() || chosen.contains(item))
            }
        };
        if let Some(item) = item.filter(|_| self.can_edit(cx)) {
            self.duplicate((item, 0), cx);
        }
    }
}
