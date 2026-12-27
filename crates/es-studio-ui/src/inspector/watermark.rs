use super::rows::{DIMMED, column, group, heading};
use super::{Inspector, Knob, Wanted};
use crate::strings::fl;
use es_model::Alignment;
use es_model::studio::{Corner, VideoStyle};
use es_studio::ops::WatermarkSet;
use es_ui::components::{
    ButtonKind, EditorButton, IconButton, Tile, TileGrid, Tip, alignment_title,
};
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use std::path::{Path, PathBuf};

const CORNERS: [Corner; 4] = [
    Corner::TopLeft,
    Corner::TopRight,
    Corner::BottomLeft,
    Corner::BottomRight,
];
const CORNER_ASPECT: f32 = 1.7;

fn corner_tile(corner: Corner, is_chosen: bool, t: &Tokens) -> Tile {
    let at = Alignment::from(corner);
    let name = alignment_title(at);
    let mark = div().w(px(16.)).h(px(8.)).rounded(px(2.)).bg(if is_chosen {
        t.accent
    } else {
        t.text_tertiary
    });
    let place = div()
        .size_full()
        .flex()
        .p(px(5.))
        .when(at.x_factor() > 0.5, |d| d.justify_end())
        .when(at.y_factor() > 0.5, |d| d.items_end())
        .child(mark);
    Tile::new(corner as usize, name)
        .aspect(CORNER_ASPECT)
        .fill(t.track)
        .child(place)
}

impl Inspector {
    pub(super) fn set_watermark(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let op = WatermarkSet {
            image: Some(Some(path)),
            ..WatermarkSet::default()
        };
        self.change(fl!("studio-step-watermark"), op, cx);
    }

    pub fn remove_watermark(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        let op = WatermarkSet {
            image: Some(None),
            ..WatermarkSet::default()
        };
        self.change(fl!("studio-step-no-watermark"), op, cx);
    }

    fn image_row(&self, image: &Path, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let can_edit = self.can_edit(cx);
        let name = image.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        let shown = div()
            .id("watermark-image")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(6.))
            .typeset(t.type_scale.footer)
            .tip(image.display().to_string())
            .child(
                Icon::new(IconName::Image)
                    .size(px(14.))
                    .flex_none()
                    .text_color(t.text_secondary),
            )
            .child(div().min_w_0().truncate().child(name));
        let change = EditorButton::new("watermark-change")
            .kind(ButtonKind::Bordered)
            .height(px(28.))
            .label(fl!("studio-watermark-change"))
            .accessible_label(fl!("studio-choose-watermark"))
            .disabled(!can_edit)
            .on_click(cx.listener(|this, _, _, cx| this.choose(Wanted::Watermark, cx)));
        let remove = IconButton::new(
            "watermark-remove",
            IconName::Trash,
            fl!("studio-step-no-watermark"),
        )
        .size(px(28.), px(14.))
        .disabled(!can_edit)
        .on_click(cx.listener(|this, _, _, cx| this.remove_watermark(cx)));
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(shown)
            .child(change)
            .child(remove)
            .into_any_element()
    }

    fn corners(&self, chosen: Corner, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let can_edit = self.can_edit(cx);
        let tiles = CORNERS.map(|corner| corner_tile(corner, corner == chosen, t));
        let pick = cx.listener(|this, i: &usize, _, cx| {
            let op = WatermarkSet {
                corner: Some(CORNERS[*i]),
                ..WatermarkSet::default()
            };
            this.change(fl!("studio-step-mark-corner"), op, cx);
        });
        let grid = TileGrid::new("watermark-corner", fl!("studio-watermark-corner"), tiles)
            .columns(CORNERS.len() as u16)
            .selected(CORNERS.iter().position(|c| *c == chosen))
            .when(can_edit, |grid| {
                grid.on_select(move |i, window, cx| pick(&i, window, cx))
            });
        group(fl!("studio-watermark-corner"), t)
            .child(div().when(!can_edit, |d| d.opacity(DIMMED)).child(grid))
            .into_any_element()
    }

    pub(super) fn watermark_rows(
        &self,
        style: &VideoStyle,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = vec![heading(fl!("studio-watermark"), t)];
        let refusal = self.refusal(Wanted::Watermark, t);
        let Some(mark) = &style.watermark else {
            let add = EditorButton::new("watermark-add")
                .kind(ButtonKind::Bordered)
                .icon(IconName::Plus)
                .label(fl!("studio-watermark-add"))
                .disabled(!self.can_edit(cx))
                .on_click(cx.listener(|this, _, _, cx| this.choose(Wanted::Watermark, cx)));
            rows.push(div().flex().child(add).into_any_element());
            rows.extend(refusal);
            return rows;
        };
        rows.push(self.image_row(&mark.image, t, cx));
        rows.extend(refusal);
        rows.push(self.corners(mark.corner, t, cx));
        let sliders = [Knob::MarkSize, Knob::MarkOpacity].map(|knob| self.slider_row(knob));
        let sliders = column(t.metrics.row_spacing).children(sliders);
        rows.push(sliders.into_any_element());
        rows
    }
}
