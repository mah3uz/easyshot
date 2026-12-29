use super::PieceKind;
use super::drawings::{edit_text_row, in_a_line};
use super::levelled::{Levelled, OnLevels};
use crate::Item;
use crate::strings::fl;
use crate::timeline::menu::Choices;
use crate::timeline::rows::Kind;
use crate::timeline::{Timeline, TypingWanted};
use es_model::studio::{EditDocument, SourceSpan, Ticks, TitleCard};
use es_model::{Swatch, TextAlign, TextProps};
use es_studio::ops::{Op, TitleCardAdd, TitleCardRemove, TitleCardSet};
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::{Context, Window};

pub type Titled = Levelled<TitleCard>;

const SIZE: f64 = 84.;
const PADDING: f64 = 32.;
pub const STRENGTH: f64 = 0.6;

fn made(last: Option<&TitleCard>) -> TextProps {
    let style = last.map(|card| card.text.clone());
    let style = style.unwrap_or_else(|| TextProps {
        swatch: Swatch::white(),
        font_size: SIZE,
        is_bold: true,
        align: TextAlign::Middle,
        fill: Some(Swatch {
            alpha: STRENGTH,
            ..Swatch::black()
        }),
        padding: PADDING,
        ..TextProps::default()
    });
    TextProps {
        text: fl!("studio-title-words"),
        ..style
    }
}

impl OnLevels for TitleCard {
    const KIND: PieceKind = PieceKind::Titles;

    fn all(document: &EditDocument) -> &[Self] {
        &document.title_cards
    }

    fn on(timeline: &Timeline) -> &[Levelled<Self>] {
        &timeline.titles
    }

    fn row(level: usize) -> Kind {
        Kind::Titles(level)
    }

    fn item(&self) -> Item {
        Item::TitleCard(self.id)
    }

    fn span(&self) -> SourceSpan {
        self.span
    }

    fn name(&self) -> String {
        fl!("studio-title-card")
    }

    fn own_words(&self) -> Option<String> {
        in_a_line(&self.text.text)
    }

    fn icon(&self) -> IconName {
        IconName::Heading
    }

    fn fade_in(&self) -> Ticks {
        self.fade_in
    }

    fn copy(&self, span: SourceSpan) -> Op {
        let add = TitleCardAdd {
            range: span.into(),
            text: self.text.clone(),
            fade_in: Some(self.fade_in),
            fade_out: Some(self.fade_out),
            r#as: None,
        };
        add.into()
    }

    fn spanning(&self, span: SourceSpan) -> Op {
        let set = TitleCardSet {
            range: Some(span.into()),
            ..TitleCardSet::new(self.id)
        };
        set.into()
    }

    fn removal(item: Item) -> Option<Op> {
        match item {
            Item::TitleCard(id) => Some(TitleCardRemove { id: id.into() }.into()),
            _ => None,
        }
    }

    fn removal_label(titles: usize) -> String {
        fl!("studio-step-title-remove", titles = titles)
    }

    fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
        let only = match timeline.chosen_levelled::<TitleCard>(cx)[..] {
            [one] => Some(one.item()),
            _ => None,
        };
        let edit = only.map(|item| edit_text_row(timeline, item, cx));
        Choices {
            own: vec![Vec::from_iter(edit)],
            ..Choices::default()
        }
    }

    fn adds(timeline: &Timeline, here: Option<i64>, cx: &mut Context<Timeline>) -> Vec<MenuEntry> {
        let words = if here.is_some() {
            fl!("studio-menu-add-title-here")
        } else {
            fl!("studio-menu-add-title")
        };
        vec![add_row(timeline, words, here, cx)]
    }
}

pub(in crate::timeline) fn add_row(
    timeline: &Timeline,
    words: String,
    here: Option<i64>,
    cx: &mut Context<Timeline>,
) -> MenuEntry {
    MenuEntry::new(words)
        .icon(IconName::Heading)
        .disabled(!timeline.can_edit(cx) || !timeline.has_clips())
        .on_click(cx.listener(move |t, _, window, cx| {
            t.add_title(here.unwrap_or_else(|| t.now(cx)), window, cx);
        }))
}

impl Timeline {
    pub fn titles(&self) -> &[Titled] {
        &self.titles
    }

    fn add_title(&mut self, frame: i64, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document();
        let text = made(document.and_then(|doc| doc.title_cards.last()));
        let add = |span: SourceSpan| {
            let add = TitleCardAdd {
                range: span.into(),
                text,
                fade_in: None,
                fade_out: None,
                r#as: None,
            };
            add.into()
        };
        let label = fl!("studio-step-placed-add", name = fl!("studio-title-card"));
        let added = self.add_levelled::<TitleCard>((frame, label), add, window, cx);
        if let Some(item) = added {
            cx.emit(TypingWanted {
                item,
                selects_all: true,
            });
        }
    }
}
