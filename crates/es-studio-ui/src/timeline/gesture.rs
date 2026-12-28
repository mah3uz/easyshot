use super::Timeline;
use super::arrange::Moving;
use super::bar::Dragging;
use super::edit::Tool;
use super::layout::{edges, grip};
use super::slide::{Mark, Sliding};
use super::trim::{Edge, Trimming};
use crate::Item;
use crate::keys::Command;
use es_model::studio::ClipId;
use gpui::{Context, Modifiers, MouseButton, MouseMoveEvent, Pixels, Window, px};
use std::time::Duration;

const LEAST_DRAG: Pixels = px(4.);
/// A trim is pulled only at the very edge, since the first clip starts close to it.
const TRIM_PULL_ROOM: f64 = 8.;
const MOVE_PULL_ROOM: f64 = 40.;
const FASTEST_PULL: f64 = 14.;
const PULL_EVERY: Duration = Duration::from_millis(16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    Edge(Edge),
    Body,
}

pub enum Gesture {
    Pressed {
        item: Item,
        bar: usize,
        grip: Grip,
        x: Pixels,
    },
    MarkPressed {
        mark: Mark,
        x: Pixels,
    },
    Trimming(Box<Trimming>),
    Moving(Moving),
    Sliding(Box<Sliding>),
    Dragging(Box<Dragging>),
    /// Ended or cancelled, until the button is up: that must not count as a click.
    Over,
}

fn pull(x: f64, width: f64, room: f64) -> f64 {
    let into = |away: f64| ((room - away) / room).clamp(0., 1.);
    FASTEST_PULL * (into(width - x) - into(x))
}

impl Timeline {
    pub(super) fn across(&self, x: Pixels) -> f64 {
        f64::from(x - self.room.left())
    }

    pub(super) fn press(
        &mut self,
        clip: ClipId,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tool(cx) != Tool::Select || !self.can_edit(cx) {
            return;
        }
        let mapped = self.map.clips().iter().find(|c| c.id == clip);
        let edge = mapped.and_then(|mapped| grip(edges(&self.scale, mapped), self.across(x)));
        let grip = edge.map_or(Grip::Body, Grip::Edge);
        window.focus(&self.focus, cx);
        self.gesture = Some(Gesture::Pressed {
            item: Item::Clip(clip),
            bar: 0,
            grip,
            x,
        });
    }

    pub(super) fn trimming(&self) -> Option<&Trimming> {
        match &self.gesture {
            Some(Gesture::Trimming(trimming)) => Some(trimming),
            _ => None,
        }
    }

    pub(super) fn moving(&self) -> Option<&Moving> {
        match &self.gesture {
            Some(Gesture::Moving(moving)) => Some(moving),
            _ => None,
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.trimming().is_some()
            || self.moving().is_some()
            || self.sliding().is_some()
            || self.dragging().is_some()
    }

    pub(super) fn pointer_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.gesture.is_none() {
            return;
        }
        if event.pressed_button == Some(MouseButton::Left) {
            self.drag(event.position.x, event.modifiers, cx);
        } else {
            self.release(cx);
        }
    }

    fn drag(&mut self, x: Pixels, keys: Modifiers, cx: &mut Context<Self>) {
        if let Some(Gesture::Pressed {
            item,
            bar,
            grip,
            x: at,
        }) = self.gesture
            && (x - at).abs() >= LEAST_DRAG
        {
            // One that something else left open would take this drag into its own step.
            self.session.update(cx, |s, _| s.end_drag());
            self.refused = None;
            let is_alone = !matches!(item, Item::Clip(_));
            if is_alone || !self.session.read(cx).selection().contains(&item) {
                self.session.update(cx, |s, cx| s.select([item], cx));
            }
            self.gesture = match item {
                Item::Clip(clip) => {
                    self.current = Some(clip);
                    match grip {
                        Grip::Body => Some(Gesture::Moving(self.start_move(at, cx))),
                        Grip::Edge(edge) => self
                            .start_trim(clip, edge, at, cx)
                            .map(|trimming| Gesture::Trimming(Box::new(trimming))),
                    }
                }
                Item::Zoom(zoom) => self
                    .start_zoom_drag(zoom, bar, grip, at, cx)
                    .map(|dragging| Gesture::Dragging(Box::new(dragging))),
                Item::TiedSound(..) | Item::FreeSound(_) => self
                    .start_sound_drag(item, grip, at, cx)
                    .map(|dragging| Gesture::Dragging(Box::new(dragging))),
                _ => None,
            };
        }
        if let Some(Gesture::MarkPressed { mark, x: at }) = self.gesture
            && (x - at).abs() >= LEAST_DRAG
        {
            self.session.update(cx, |s, _| s.end_drag());
            self.refused = None;
            let sliding = self.start_slide(mark, at, cx);
            self.gesture = sliding.map(|sliding| Gesture::Sliding(Box::new(sliding)));
        }
        self.follow(x, keys, cx);
        if self.is_dragging() {
            self.held = Some((x, keys));
            self.start_pulling(cx);
        }
    }

    fn follow(&mut self, x: Pixels, keys: Modifiers, cx: &mut Context<Self>) {
        match self.gesture.take() {
            Some(Gesture::Trimming(mut trimming)) => {
                self.trim_to(&mut trimming, x, keys, cx);
                self.gesture = Some(Gesture::Trimming(trimming));
            }
            Some(Gesture::Moving(mut moving)) => {
                self.move_to(&mut moving, x, cx);
                self.gesture = Some(Gesture::Moving(moving));
            }
            Some(Gesture::Sliding(mut sliding)) => {
                self.slide_to(&mut sliding, x, keys, cx);
                self.gesture = Some(Gesture::Sliding(sliding));
            }
            Some(Gesture::Dragging(mut dragging)) => {
                self.bar_to(&mut dragging, x, keys, cx);
                self.gesture = Some(Gesture::Dragging(dragging));
            }
            other => self.gesture = other,
        }
    }

    fn start_pulling(&mut self, cx: &mut Context<Self>) {
        if self.pulling.is_some() {
            return;
        }
        self.pulling = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PULL_EVERY).await;
                let goes_on = this.update(cx, |this, cx| this.pull_view(cx));
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
            let _ = this.update(cx, |this, _| this.pulling = None);
        }));
    }

    fn pull_view(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((x, keys)) = self.held.filter(|_| self.is_dragging()) else {
            return false;
        };
        let room = match self.gesture {
            Some(Gesture::Trimming(_) | Gesture::Sliding(_)) => TRIM_PULL_ROOM,
            Some(Gesture::Dragging(ref d)) if d.held.grip != Grip::Body => TRIM_PULL_ROOM,
            _ => MOVE_PULL_ROOM,
        };
        let by = pull(self.across(x), self.scale.width(), room);
        let before = self.scale.scroll();
        if by == 0. {
            return false;
        }
        match &mut self.gesture {
            Some(Gesture::Trimming(trimming)) if trimming.is_stopped => return false,
            Some(Gesture::Dragging(dragging)) if dragging.is_stopped => return false,
            Some(Gesture::Trimming(trimming)) => trimming.scale = trimming.scale.shifted(-by),
            _ => {
                self.scale.pan(by);
                if self.scale.scroll() == before {
                    return false;
                }
            }
        }
        self.follow(x, keys, cx);
        true
    }

    pub(super) fn release(&mut self, cx: &mut Context<Self>) -> bool {
        match self.gesture.take() {
            None | Some(Gesture::Pressed { .. } | Gesture::MarkPressed { .. }) => return false,
            Some(Gesture::Trimming(trimming)) => {
                self.gesture = Some(Gesture::Over);
                self.end_trim(&trimming, true, cx);
            }
            Some(Gesture::Moving(moving)) => {
                self.gesture = Some(Gesture::Over);
                self.drop_clips(moving, cx);
            }
            Some(Gesture::Sliding(sliding)) => {
                self.gesture = Some(Gesture::Over);
                self.end_slide(&sliding, true, cx);
            }
            Some(Gesture::Dragging(dragging)) => {
                self.gesture = Some(Gesture::Over);
                self.end_bar(&dragging, true, cx);
            }
            Some(Gesture::Over) => {}
        }
        // What the player says about its last seek is told before this, and must not move the view.
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, _| this.gesture = None);
            });
        });
        true
    }

    /// An edit under a drag or an open menu would take away what they are for.
    pub(crate) fn keeps_keys(&self, command: Command) -> bool {
        if self.has_menu() {
            return true;
        }
        let goes_on = matches!(command, Command::StepBack | Command::ToggleSnapping);
        self.is_dragging() && !goes_on
    }

    pub(super) fn cancel_gesture(&mut self, cx: &mut Context<Self>) -> bool {
        match self.gesture.take() {
            None => return false,
            Some(Gesture::Trimming(trimming)) => self.end_trim(&trimming, false, cx),
            Some(Gesture::Sliding(sliding)) => {
                self.gesture = Some(Gesture::Over);
                self.end_slide(&sliding, false, cx);
            }
            Some(Gesture::Dragging(dragging)) => {
                self.gesture = Some(Gesture::Over);
                self.end_bar(&dragging, false, cx);
            }
            Some(_) => self.redraw(cx),
        }
        self.gesture = Some(Gesture::Over);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_is_pulled_only_near_its_edges_and_towards_them() {
        let at = |x| pull(x, 1000., MOVE_PULL_ROOM);
        assert_eq!((at(500.), at(MOVE_PULL_ROOM)), (0., 0.));
        assert!(at(10.) < 0. && at(990.) > 0.);
        assert!(at(995.) > at(980.));
        assert_eq!((at(5000.), at(-5000.)), (FASTEST_PULL, -FASTEST_PULL));
    }
}
