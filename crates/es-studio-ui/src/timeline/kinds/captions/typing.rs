use super::CaptionsWanted;
use crate::Item;
use crate::field;
use crate::inspector::Text;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::PieceKind;
use crate::timeline::rows::{BARS, Kind};
use es_model::studio::WordId;
use es_ui::tokens::Tokens;
use gpui::{Context, Entity, IntoElement, Styled, Subscription, Window, px};
use gpui_component::input::InputState;

const NARROWEST_FIELD: f64 = 120.;
const FROM_THE_EDGE: f64 = 4.;

pub struct Typing {
    item: Item,
    words: Vec<WordId>,
    field: Entity<InputState>,
    _typed: Subscription,
}

impl Timeline {
    fn field_edges(&self, item: Item) -> Option<(f64, f64)> {
        let frames = &self.caption(item)?.frames;
        let x = |frame: i64| self.scale.x(frame as f64);
        let end = self.scale.width() - FROM_THE_EDGE;
        Some((x(frames.start).max(FROM_THE_EDGE), x(frames.end).min(end)))
    }

    pub(in crate::timeline) fn edit_caption(
        &mut self,
        item: Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_typed(cx);
        let session = self.session.read(cx);
        let (Some(document), Some(transcript)) = (session.document(), session.transcript()) else {
            return;
        };
        let edges = self.field_edges(item).filter(|_| self.can_edit(cx));
        let (Some(caption), Some((left, right))) = (self.caption(item), edges) else {
            return;
        };
        if right - left < NARROWEST_FIELD {
            cx.emit(CaptionsWanted::Typing(caption.run));
            return;
        }
        let text = Text::new(document, transcript);
        let Some(words) = text.words_of(&caption.run) else {
            return;
        };
        let said = text.said(words.clone());
        let (field, typed) = field::open(said, window, cx, |this, has_entered, window, cx| {
            if has_entered {
                window.focus(this.focus_of(PieceKind::Captions), cx);
            }
            this.keep_typed(cx);
        });
        self.set_current(item);
        self.bring_row(Kind::Captions, cx);
        self.captions.typing = Some(Typing {
            item,
            words: text.ids(words),
            field,
            _typed: typed,
        });
        self.redraw(cx);
    }

    pub fn caption_field(&self) -> Option<&Entity<InputState>> {
        self.captions.typing.as_ref().map(|typing| &typing.field)
    }

    pub(super) fn typed_caption(&self) -> Option<Item> {
        self.captions.typing.as_ref().map(|typing| typing.item)
    }

    pub(crate) fn keep_typed(&mut self, cx: &mut Context<Self>) {
        if let Some(Typing { words, field, .. }) = self.captions.typing.take() {
            let text = field.read(cx).value();
            self.session.update(cx, |s, cx| s.reword(&words, &text, cx));
            self.redraw(cx);
        }
    }

    pub(super) fn keep_typed_of_a_gone_caption(&mut self, cx: &mut Context<Self>) {
        let typing = self.captions.typing.as_ref();
        if typing.is_some_and(|typing| self.caption(typing.item).is_none()) {
            self.keep_typed(cx);
        }
    }

    /// A press on another piece leaves the keyboard in the field.
    pub(in crate::timeline) fn keep_typed_of_an_unselected_caption(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        let typed = self.typed_caption();
        if typed.is_some_and(|item| !self.session.read(cx).selection().contains(&item)) {
            self.keep_typed(cx);
        }
    }

    pub(in crate::timeline) fn cancel_typing(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_open = self.captions.typing.take().is_some();
        if is_open {
            window.focus(self.focus_of(PieceKind::Captions), cx);
            self.redraw(cx);
        }
        is_open
    }

    pub(in crate::timeline) fn words_field(
        &self,
        t: &Tokens,
        cx: &gpui::App,
    ) -> Option<impl IntoElement + use<>> {
        let typing = self.captions.typing.as_ref()?;
        let (left, right) = self.field_edges(typing.item)?;
        // It stays in the window when its caption is moved out of view, or it would lose the keyboard.
        let left = left.min(self.scale.width() - NARROWEST_FIELD - FROM_THE_EDGE);
        let wide = (right - left).max(NARROWEST_FIELD);
        let middle = self.middle_of(Kind::Captions, cx)? - self.room.top();
        let label = fl!("studio-script-correct-a11y");
        let field = field::over("caption-words", &typing.field, label, t)
            .left(px(left as f32))
            .top(middle - px(BARS as f32 / 2.))
            .w(px(wide as f32))
            .h(px(BARS as f32))
            .flex()
            .items_center();
        Some(field)
    }
}
