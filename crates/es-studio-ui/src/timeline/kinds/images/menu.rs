use super::Image;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::menu::Choices;
use es_model::studio::ImagePlace;
use es_studio::ops::Order;
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::Context;

pub(crate) struct OrderChoice {
    pub words: String,
    pub icon: IconName,
    pub can_go: bool,
    pub to: Order,
}

pub(crate) fn orders(image: &Image) -> [OrderChoice; 2] {
    [
        OrderChoice {
            words: fl!("studio-menu-image-forward"),
            icon: IconName::BringToFront,
            can_go: image.has_one_over_it,
            to: Order::Forward,
        },
        OrderChoice {
            words: fl!("studio-menu-image-back"),
            icon: IconName::SendToBack,
            can_go: image.has_one_under_it(),
            to: Order::Back,
        },
    ]
}

pub fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
    let can_edit = timeline.can_edit(cx);
    let chosen = timeline.selected_images(cx);
    let chosen = chosen.iter().filter_map(|item| timeline.image(*item));
    let chosen: Vec<&Image> = chosen.collect();
    let place = |words, icon, place: ImagePlace| {
        MenuEntry::new(words)
            .icon(icon)
            .checked(chosen.iter().all(|image| image.piece.place == place))
            .disabled(!can_edit)
            .on_click(cx.listener(move |t, _, _, cx| t.place_images(place, cx)))
    };
    let fit = fl!("studio-menu-image-fit");
    let fill = fl!("studio-menu-image-fill");
    let places = vec![
        place(fit, IconName::RectangleHorizontal, ImagePlace::Fit),
        place(fill, IconName::Scan, ImagePlace::Fill),
    ];
    let order = |choice: OrderChoice, item| {
        MenuEntry::new(choice.words)
            .icon(choice.icon)
            .disabled(!can_edit || !choice.can_go)
            .on_click(cx.listener(move |t, _, _, cx| t.order_image(item, choice.to, cx)))
    };
    let orders = match chosen[..] {
        [image] => Vec::from(orders(image).map(|to| order(to, image.item()))),
        _ => Vec::new(),
    };
    Choices {
        own: vec![places, orders],
        ..Choices::default()
    }
}
