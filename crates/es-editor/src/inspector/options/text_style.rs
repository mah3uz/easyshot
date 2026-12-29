use es_anno::{CurrentStyle, StylePatch};
use es_ui::components::drawing::{
    Emphasis, FontPicked, FontPicker, SizeField, SizePicked, align_picker, emphasis_picker,
};
use es_ui::theme::tokens;
use gpui::{AppContext, Context, Div, Entity, ParentElement, Styled, Window, div};

use super::{Control, ToolOptions, section, text_box};
use crate::strings::fl;
use crate::toolbar::track;

impl ToolOptions {
    /// Built on first draw, since the field needs a window.
    fn size_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<SizeField> {
        if let Some(field) = &self.font_size {
            return field.clone();
        }
        let field = cx.new(|cx| SizeField::new(window, cx));
        let on_pick = cx.subscribe(&field, |this, _, SizePicked(size), cx| {
            this.apply_style(StylePatch::FontSize(*size), None, cx);
        });
        self._subscriptions.push(on_pick);
        self.font_size.insert(field).clone()
    }

    /// Built on first draw, since the list needs a window.
    fn font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<FontPicker> {
        if let Some(picker) = &self.fonts {
            return picker.clone();
        }
        let installed = self.doc.read(cx).text().installed_families();
        let picker = cx.new(|cx| FontPicker::new(&installed, window, cx));
        let on_pick = cx.subscribe(&picker, |this, _, FontPicked(family), cx| {
            this.apply_style(StylePatch::FontFamily(family.clone()), None, cx);
        });
        self._subscriptions.push(on_pick);
        self.fonts.insert(picker).clone()
    }
}

pub(super) fn content(
    page: &mut ToolOptions,
    style: &CurrentStyle,
    window: &mut Window,
    cx: &mut Context<ToolOptions>,
) -> Div {
    let t = tokens(cx).clone();
    let family = page.font_picker(window, cx);
    family.update(cx, |f, cx| {
        f.show(Some(&style.font_family), false, window, cx);
    });
    let size = page.size_field(window, cx);
    size.update(cx, |f, cx| {
        f.show(Some(style.font_size), false, window, cx);
    });
    let emphasis = page.picks(
        |(emphasis, is_on)| match emphasis {
            Emphasis::Bold => StylePatch::Bold(is_on),
            Emphasis::Italic => StylePatch::Italic(is_on),
            Emphasis::Underline => StylePatch::Underline(is_on),
        },
        cx,
    );
    let emphasis = emphasis_picker(
        [style.bold, style.italic, style.underline],
        Some(&emphasis),
        &t,
    );
    let align = align_picker(
        Some(style.align),
        Some(page.picks(StylePatch::Align, cx)),
        cx,
    );
    div()
        .flex()
        .flex_col()
        .child(section(
            fl!("editor-font"),
            track(&page.drawn, Control::FontFamily, family).w_full(),
            &t,
        ))
        .child(section(
            fl!("editor-color"),
            page.swatches(&style.swatch, cx),
            &t,
        ))
        .child(section(
            fl!("editor-text-style"),
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(page.track(Control::FontSize, size))
                .child(emphasis),
            &t,
        ))
        .child(section(fl!("editor-text-align"), align, &t))
        .child(text_box::fill(page, style, cx))
        .child(text_box::border(page, style, cx))
}
