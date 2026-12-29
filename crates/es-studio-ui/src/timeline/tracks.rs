use super::kinds::PieceKind;
use super::menu::Choices;
use super::rows::{Kind, RULER, Row};
use super::{NAMES, SettingsWanted, Timeline};
use crate::Item;
use crate::keys::{TRACKS, TRACKS_DOWN};
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{MenuEntry, Tip, focus_ring};
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px,
};
use gpui_component::Icon;

const BESIDE: f32 = 4.;

impl Timeline {
    pub fn track_places(&self, cx: &gpui::App) -> Vec<(String, Point<Pixels>)> {
        let rows = self.rows(cx).into_iter();
        let places = rows.filter_map(|row| Some((row.name, self.track_place(row.kind, cx)?)));
        places.collect()
    }

    fn track_place(&self, track: Kind, cx: &gpui::App) -> Option<Point<Pixels>> {
        let left = self.room.left() - NAMES + px(24.);
        Some(point(left, self.middle_of(track, cx)?))
    }

    pub(super) fn middle_of(&self, track: Kind, cx: &gpui::App) -> Option<Pixels> {
        let rows = self.rows(cx);
        let down = self.down(&rows);
        let row = rows.iter().find(|row| row.kind == track)?;
        let middle = RULER + row.top + row.height / 2. - down;
        Some(self.room.top() + px(middle as f32))
    }

    pub(super) fn row_at(&self, y: Pixels, cx: &gpui::App) -> Option<Row> {
        let mut rows = self.rows(cx);
        let y = f64::from(y - self.room.top()) - RULER + self.down(&rows);
        rows.retain(|row| (row.top..row.top + row.height).contains(&y));
        rows.pop()
    }

    pub(crate) fn on_track(&self, track: Kind) -> Vec<Item> {
        let pieces = PieceKind::ALL.into_iter();
        let items = pieces.flat_map(|kind| self.pieces(kind)).map(|p| p.item);
        items
            .filter(|item| self.row_of(*item).is_some_and(|row| row.is_on_track(track)))
            .collect()
    }

    fn track_stop(&self, cx: &gpui::App) -> Option<Kind> {
        let rows = self.rows(cx);
        let mut kinds = rows.iter().map(|row| row.kind);
        let current = kinds.clone().find(|k| Some(*k) == self.current_track);
        current.or_else(|| kinds.next())
    }

    pub(super) fn focused_track(&self, window: &Window, cx: &gpui::App) -> Option<Kind> {
        let is_focused = self.track_focus.is_focused(window);
        self.track_stop(cx).filter(|_| is_focused)
    }

    fn focus_track(&mut self, track: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.current_track = Some(track);
        self.take_focus(&self.track_focus.clone(), window, cx);
        cx.notify();
    }

    pub(super) fn focus_next_track(&mut self, by: isize, cx: &mut Context<Self>) {
        let (rows, stop) = (self.rows(cx), self.track_stop(cx));
        let at = rows.iter().position(|row| Some(row.kind) == stop);
        let next = at.and_then(|at| rows.get(at.checked_add_signed(by)?));
        if let Some(row) = next {
            self.current_track = Some(row.kind);
            self.bring_row(row.kind, cx);
            self.redraw(cx);
        }
    }

    pub(super) fn settings_row(
        &self,
        kind: PieceKind,
        track: Option<Kind>,
        cx: &mut Context<Self>,
    ) -> MenuEntry {
        MenuEntry::new(fl!("studio-menu-settings"))
            .icon(IconName::Settings)
            .on_click(cx.listener(move |t, _, _, cx| {
                match track {
                    Some(
                        track @ (Kind::Files(_)
                        | Kind::Images(_)
                        | Kind::Titles(_)
                        | Kind::Drawings(_)
                        | Kind::Masks(_)),
                    ) => t.select_track(track, cx),
                    Some(_) => t.click_nothing(cx),
                    None => {}
                }
                let track = track.and_then(Kind::track);
                cx.emit(SettingsWanted { kind, track });
            }))
    }

    fn select_track(&mut self, track: Kind, cx: &mut Context<Self>) {
        self.now_chosen(self.on_track(track), cx);
    }

    pub(super) fn open_track_menu(
        &mut self,
        track: Kind,
        pointer: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.rows(cx);
        let row = rows.iter().find(|row| row.kind == track);
        let Some(row) = row.filter(|_| !self.is_dragging()) else {
            return;
        };
        self.focus_track(track, window, cx);
        let kind = PieceKind::of_row(row);
        let beside = self.track_place(track, cx).unwrap_or_default();
        let all = MenuEntry::new(fl!("studio-menu-select-track"))
            .icon(IconName::SquareDashed)
            .disabled(self.on_track(track).is_empty())
            .on_click(cx.listener(move |t, _, _, cx| t.select_track(track, cx)));
        let adds = kind.parts().adds(self, None, cx);
        let own = kind.parts().track_own(self, cx).into_iter().collect();
        let choices = Choices {
            mute: kind.parts().track_mute(self, track, cx),
            own: vec![adds, vec![all], own],
            settings: Some(self.settings_row(kind, Some(track), cx)),
            ..Choices::default()
        };
        let at = pointer.unwrap_or(beside);
        self.show_menu(choices, at, self.track_focus.clone(), window, cx);
    }

    pub(super) fn names(
        &self,
        t: &Tokens,
        rows: &[Row],
        down: f64,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let stop = self.track_stop(cx);
        let has_ring = self.track_focus.is_focused(window) && window.last_input_was_keyboard();
        let has_menu = self.has_menu_about(&self.track_focus);
        let context = match self.arrows_go_along {
            true => TRACKS_DOWN,
            false => TRACKS,
        };
        let names = rows.iter().enumerate().map(|(i, row)| {
            let kind = row.kind;
            let is_stop = Some(kind) == stop;
            let is_more = row.is_more;
            let colour = if row.is_off || is_more {
                t.text_tertiary
            } else {
                t.text_secondary
            };
            let words = match row.icon {
                IconName::VolumeOff => {
                    format!("{}, {}", row.name, fl!("studio-sound-muted-a11y"))
                }
                _ => row.name.clone(),
            };
            div()
                .id(("lane-name", i))
                .accessible(Role::ListBoxOption, words)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(rows.len())
                .absolute()
                .left(px(BESIDE))
                .right(px(BESIDE))
                .top(px((row.top - down) as f32))
                .h(px(row.height as f32))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12. - BESIDE))
                .rounded(t.metrics.button_radius)
                .text_color(colour)
                .typeset(t.type_scale.label)
                .tip(row.name.clone())
                .when(is_stop, |d| {
                    d.key_context(context).track_focus(&self.track_focus)
                })
                .when(is_stop && has_menu, |d| d.bg(t.hover_fill))
                .child(match is_more {
                    true => div().w(px(14.)).flex_none().into_any_element(),
                    false => Icon::new(row.icon)
                        .size(px(14.))
                        .flex_none()
                        .into_any_element(),
                })
                .child(div().min_w_0().truncate().child(row.name.clone()))
                .when(is_stop && has_ring, |d| {
                    d.child(focus_ring(t, t.metrics.button_radius))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.focus_track(kind, window, cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_track_menu(kind, Some(event.position), window, cx);
                    }),
                )
        });
        let names: Vec<_> = names.collect();
        div()
            .id("tracks")
            .accessible(Role::ListBox, fl!("studio-tracks-a11y"))
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .children(names)
    }
}
