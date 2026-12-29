use es_ui::a11y::{Accessible, Range, Role};
use es_ui::components::IconButton;
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    Div, ElementId, InteractiveElement, ParentElement, Pixels, SharedString, Stateful, Styled, div,
    prelude::FluentBuilder, px, relative,
};

const HEIGHT: Pixels = px(28.);

pub(crate) struct Progress {
    pub words: String,
    pub done: f64,
    pub is_stopping: bool,
}

impl Progress {
    pub fn share(&self) -> Option<String> {
        (!self.is_stopping).then(|| format!("{}%", self.percent()))
    }

    fn percent(&self) -> f64 {
        (self.done * 100.).floor()
    }

    pub fn bar(
        self,
        id: impl Into<ElementId>,
        spoken: impl Into<SharedString>,
        cancel: IconButton,
        t: &Tokens,
    ) -> Stateful<Div> {
        let range = Range {
            value: self.percent(),
            min: 0.,
            max: 100.,
            step: 1.,
        };
        let share = self.share();
        let filled = div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(relative(self.done as f32))
            .rounded(t.metrics.slider_radius)
            .when(!self.is_stopping, |d| d.bg(t.accent.opacity(0.35)));
        div()
            .id(id)
            .accessible(Role::ProgressIndicator, spoken)
            .range(range)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(HEIGHT)
            .pl(px(10.))
            .pr(px(3.))
            .rounded(t.metrics.slider_radius)
            .bg(t.segment_track)
            .typeset(t.type_scale.footer)
            .child(filled)
            .child(div().flex_1().min_w_0().truncate().child(self.words))
            .children(share.map(|share| div().pr(px(4.)).typeset(t.type_scale.value).child(share)))
            .child(cancel.disabled(self.is_stopping))
    }
}

pub(crate) fn cancel_button(id: impl Into<ElementId>, label: String) -> IconButton {
    IconButton::new(id, IconName::X, label).size(px(22.), px(14.))
}
