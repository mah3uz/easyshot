use super::buttons;
use crate::Item;
use crate::inspector::Inspector;
use es_ui::components::{ButtonKind, EditorButton};
use gpui::{AnyElement, Context};

impl Inspector {
    pub(super) fn order_row(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        let orders = self.timeline.read(cx).orders(item, cx)?;
        let [forward, back] = orders.map(|choice| {
            EditorButton::new(("picked-order", choice.to as usize))
                .kind(ButtonKind::Bordered)
                .icon(choice.icon)
                .label(choice.words)
                .disabled(!choice.can_go)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let to = choice.to;
                    (this.timeline).update(cx, |t, cx| t.put_in_order(item, to, cx));
                }))
        });
        Some(buttons(Some(forward), back))
    }
}
