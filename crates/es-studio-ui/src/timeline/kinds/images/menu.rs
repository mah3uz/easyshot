use super::Image;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::menu::Choices;
use es_model::studio::ImagePlace;
use es_studio::ops::Order;
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::Context;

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
    let order = |words, icon, image: &Image, to: Order| {
        let (item, can_go) = match to {
            Order::Back | Order::ToBack => (image.item(), image.has_one_under_it()),
            Order::Forward | Order::ToFront => (image.item(), image.has_one_over_it),
        };
        MenuEntry::new(words)
            .icon(icon)
            .disabled(!can_edit || !can_go)
            .on_click(cx.listener(move |t, _, _, cx| t.order_image(item, to, cx)))
    };
    let forward = fl!("studio-menu-image-forward");
    let back = fl!("studio-menu-image-back");
    let orders = match chosen[..] {
        [image] => vec![
            order(forward, IconName::BringToFront, image, Order::Forward),
            order(back, IconName::SendToBack, image, Order::Back),
        ],
        _ => Vec::new(),
    };
    Choices {
        own: vec![places, orders],
        ..Choices::default()
    }
}
