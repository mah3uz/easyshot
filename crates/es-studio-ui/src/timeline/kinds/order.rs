use super::levelled::OnLevels;
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use es_model::studio::Annotation;
use es_studio::ops::{AnnotationOrder, ImageOrder, Op, Order};
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::{App, Context};

pub(crate) struct OrderChoice {
    pub words: String,
    pub icon: IconName,
    pub can_go: bool,
    pub to: Order,
}

fn order(item: Item, to: Order) -> Option<Op> {
    match item {
        Item::Image(id) => Some(ImageOrder { id: id.into(), to }.into()),
        Item::Annotation(id) => Some(AnnotationOrder { id: id.into(), to }.into()),
        _ => None,
    }
}

impl Timeline {
    fn has_over_and_under(&self, item: Item, cx: &App) -> Option<[bool; 2]> {
        if let Some(image) = self.image(item) {
            return Some([image.has_one_over_it, image.has_one_under_it()]);
        }
        let places = self.levelled::<Annotation>(item)?.places();
        let is_seen_with = |other: &Annotation| {
            let other = self.levelled::<Annotation>(other.item());
            let theirs = other.map(|on| on.places()).unwrap_or_default();
            let mut theirs = theirs.iter();
            theirs.any(|a| places.iter().any(|b| a.start < b.end && b.start < a.end))
        };
        let all = &self.session.read(cx).document()?.annotations;
        let at = all.iter().position(|a| a.item() == item)?;
        let (under, over) = (&all[..at], &all[at + 1..]);
        Some([over, under].map(|others| others.iter().any(is_seen_with)))
    }

    pub(crate) fn orders(&self, item: Item, cx: &App) -> Option<[OrderChoice; 2]> {
        let [has_over, has_under] = self.has_over_and_under(item, cx)?;
        Some([
            OrderChoice {
                words: fl!("studio-menu-forward"),
                icon: IconName::BringToFront,
                can_go: self.can_edit(cx) && has_over,
                to: Order::Forward,
            },
            OrderChoice {
                words: fl!("studio-menu-back"),
                icon: IconName::SendToBack,
                can_go: self.can_edit(cx) && has_under,
                to: Order::Back,
            },
        ])
    }

    pub(super) fn order_rows(&self, item: Item, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let row = |choice: OrderChoice| {
            MenuEntry::new(choice.words)
                .icon(choice.icon)
                .disabled(!choice.can_go)
                .on_click(cx.listener(move |t, _, _, cx| t.put_in_order(item, choice.to, cx)))
        };
        let orders = self.orders(item, cx).into_iter().flatten();
        orders.map(row).collect()
    }

    pub(crate) fn put_in_order(&mut self, item: Item, to: Order, cx: &mut Context<Self>) {
        let Some(op) = order(item, to) else {
            return;
        };
        let name = match self.levelled::<Annotation>(item) {
            Some(on) => on.what.name(),
            None => fl!("studio-image"),
        };
        let label = match to {
            Order::Forward | Order::ToFront => fl!("studio-step-forward", name = name),
            Order::Back | Order::ToBack => fl!("studio-step-back", name = name),
        };
        if self.change_all(label, vec![op], cx) {
            self.bring_later(item, cx);
        }
    }
}
