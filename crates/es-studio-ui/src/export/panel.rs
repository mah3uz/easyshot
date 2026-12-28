use super::{Export, Finished, outcome, words};
use crate::strings::fl;
use crate::window::clock;
use es_model::studio::{ExportFormat, ExportQuality, ExportSettings, ExportSize, FrameRate};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton, Segment, Segmented};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, App, Context, Div, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Styled, Window, div, px,
};
use gpui_component::{Icon, Sizable, input::Input, switch::Switch};

const CHOICE_HEIGHT: Pixels = px(28.);
const LEADING: Pixels = px(18.);
const SIZES: [ExportSize; 3] = [ExportSize::P720, ExportSize::P1080, ExportSize::P2160];
const QUALITIES: [ExportQuality; 3] = [
    ExportQuality::Small,
    ExportQuality::Balanced,
    ExportQuality::High,
];
const WEBM: [ExportFormat; 2] = [ExportFormat::WebmAv1, ExportFormat::WebmVp9];

fn at<T: PartialEq>(all: &[T], chosen: &T) -> usize {
    all.iter().position(|one| one == chosen).unwrap_or(0)
}

fn heading(text: String, icon: Option<(IconName, Hsla)>, t: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .typeset(t.type_scale.title)
        .children(icon.map(|(icon, colour)| {
            let icon = Icon::new(icon).size(px(16.)).flex_none();
            icon.text_color(colour)
        }))
        .child(text)
}

fn quiet(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .typeset(t.type_scale.footer)
        .line_height(LEADING)
        .text_color(t.text_secondary)
        .child(text.into())
}

fn captioned(caption: String, control: impl IntoElement, t: &Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(5.))
        .child(
            div()
                .typeset(t.type_scale.label)
                .text_color(t.text_secondary)
                .child(caption),
        )
        .child(control)
}

fn buttons() -> Div {
    div().flex().justify_end().gap(px(8.))
}

impl Export {
    /// Hands the index of the picked segment and the settings as they are then to `change`.
    fn picks(
        &self,
        cx: &Context<Self>,
        change: impl Fn(&mut ExportSettings, usize) + 'static,
    ) -> impl Fn(usize, &mut Window, &mut App) + 'static {
        let this = cx.entity().downgrade();
        move |i, _, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(mut settings) = this.settings(cx) {
                    change(&mut settings, i);
                    this.set(settings, cx);
                }
            });
        }
    }

    fn choice(
        id: &'static str,
        label: String,
        segments: impl IntoIterator<Item = Segment>,
        chosen: usize,
    ) -> Segmented {
        Segmented::new(id, label, segments)
            .height(CHOICE_HEIGHT)
            .selected(chosen)
            .glide()
    }

    fn segment(&self, format: ExportFormat, label: String) -> Segment {
        match self.can_make(format) {
            true => Segment::text(label),
            false => Segment::text(label).disabled(words::no_encoder(format)),
        }
    }

    fn formats(&self, chosen: ExportFormat, t: &Tokens, cx: &Context<Self>) -> Vec<AnyElement> {
        let webm = WEBM.into_iter().find(|f| self.can_make(*f));
        let is_webm = WEBM.contains(&chosen);
        let webm_or_none = webm.unwrap_or(ExportFormat::WebmAv1);
        let webm_segment = match webm {
            Some(_) => Segment::text(fl!("studio-export-webm")),
            None => {
                Segment::text(fl!("studio-export-webm")).disabled(fl!("studio-export-needs-webm"))
            }
        };
        let segments = [
            self.segment(ExportFormat::Mp4, fl!("studio-export-mp4")),
            webm_segment,
            self.segment(ExportFormat::Gif, fl!("studio-export-gif")),
        ];
        let formats = [ExportFormat::Mp4, webm_or_none, ExportFormat::Gif];
        let index = if is_webm { 1 } else { at(&formats, &chosen) };
        let format = Self::choice(
            "export-format",
            fl!("studio-export-format"),
            segments,
            index,
        )
        .on_select(self.picks(cx, move |s, i| s.format = formats[i]));
        let mut rows = vec![captioned(fl!("studio-export-format"), format, t).into_any_element()];

        let mut missing = Vec::new();
        if !self.can_make(ExportFormat::Mp4) {
            missing.push(words::no_encoder(ExportFormat::Mp4));
        }
        if webm.is_none() {
            missing.push(fl!("studio-export-needs-webm"));
        }
        if is_webm {
            let segments = [
                self.segment(WEBM[0], fl!("studio-export-av1")),
                self.segment(WEBM[1], fl!("studio-export-vp9")),
            ];
            let codec = Self::choice(
                "export-codec",
                fl!("studio-export-codec"),
                segments,
                at(&WEBM, &chosen),
            )
            .on_select(self.picks(cx, |s, i| s.format = WEBM[i]));
            rows.push(captioned(fl!("studio-export-codec"), codec, t).into_any_element());
            if webm.is_some() {
                let without = WEBM.into_iter().filter(|f| !self.can_make(*f));
                missing.extend(without.map(words::no_encoder));
            }
        }
        if !missing.is_empty() {
            let lines = missing.into_iter().map(|line| quiet(line, t));
            rows.push(div().flex().flex_col().children(lines).into_any_element());
        }
        rows
    }

    fn picture(&self, chosen: &ExportSettings, t: &Tokens, cx: &Context<Self>) -> Vec<AnyElement> {
        let sizes = [
            fl!("studio-export-720"),
            fl!("studio-export-1080"),
            fl!("studio-export-4k"),
        ];
        let size = Self::choice(
            "export-size",
            fl!("studio-export-size"),
            sizes.map(Segment::text),
            at(&SIZES, &chosen.size),
        )
        .on_select(self.picks(cx, |s, i| s.size = SIZES[i]));
        let mut rates = vec![FrameRate::FPS_30, FrameRate::FPS_60];
        let has_other = !rates.contains(&chosen.fps);
        if has_other {
            rates.push(chosen.fps);
            rates.sort_by(|a, b| a.as_f64().total_cmp(&b.as_f64()));
        }
        let labels: Vec<Segment> = rates
            .iter()
            .map(|fps| Segment::text(words::frame_rate(*fps)))
            .collect();
        let fps = Self::choice(
            "export-fps",
            fl!("studio-export-fps"),
            labels,
            at(&rates, &chosen.fps),
        )
        .on_select(self.picks(cx, move |s, i| s.fps = rates[i]));
        let qualities = [
            fl!("studio-export-small"),
            fl!("studio-export-balanced"),
            fl!("studio-export-high"),
        ];
        let quality = Self::choice(
            "export-quality",
            fl!("studio-export-quality"),
            qualities.map(Segment::text),
            at(&QUALITIES, &chosen.quality),
        )
        .on_select(self.picks(cx, |s, i| s.quality = QUALITIES[i]));
        let size = captioned(fl!("studio-export-size"), size, t);
        let fps = captioned(fl!("studio-export-fps"), fps, t);
        let size_and_fps = match has_other {
            true => div().flex_col().child(size).child(fps),
            false => div().child(size.flex_1()).child(fps.w(px(116.))),
        };
        vec![
            size_and_fps.flex().gap(px(12.)).into_any_element(),
            captioned(fl!("studio-export-quality"), quality, t).into_any_element(),
        ]
    }

    fn chapters(&self, chosen: &ExportSettings, t: &Tokens, cx: &Context<Self>) -> AnyElement {
        let pick = self.picks(cx, |s, on| s.chapters = on == 1);
        div()
            .flex()
            .items_center()
            .justify_between()
            .typeset(t.type_scale.footer)
            .child(fl!("studio-export-chapters"))
            .child(
                Switch::new("export-chapters")
                    .checked(chosen.chapters)
                    .small()
                    .accessibility_label(fl!("studio-export-chapters"))
                    .on_click(move |on, window, cx| pick(usize::from(*on), window, cx)),
            )
            .into_any_element()
    }

    pub(super) fn choices(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let t = tokens(cx).clone();
        let field = self.name_field(window, cx);
        let Some(doc) = self.document(cx) else {
            return Vec::new();
        };
        let chosen = &doc.export;
        let is_gif = chosen.format == ExportFormat::Gif;
        let mut rows = vec![heading(fl!("studio-export-title"), None, &t).into_any_element()];
        rows.extend(self.formats(chosen.format, &t, cx));
        if is_gif {
            rows.push(quiet(fl!("studio-export-gif-limits"), &t).into_any_element());
        } else {
            rows.extend(self.picture(chosen, &t, cx));
            if !doc.markers.is_empty() {
                rows.push(self.chapters(chosen, &t, cx));
            }
        }

        let ext = format!(".{}", words::extension(chosen.format));
        let name = Input::new(&field)
            .small()
            .typeset(t.type_scale.footer)
            .aria_label(fl!("studio-export-name"))
            .suffix(div().text_color(t.text_secondary).child(ext));
        let folder = words::place(&self.paths.videos_dir());
        let glyph = Icon::new(IconName::Folder).size(px(14.)).flex_none();
        let folder = div()
            .id("export-folder")
            .accessible(
                Role::Label,
                fl!("studio-export-folder-a11y", folder = folder.clone()),
            )
            .flex()
            .items_center()
            .gap(px(6.))
            .typeset(t.type_scale.footer)
            .text_color(t.text_secondary)
            .child(glyph)
            .child(div().min_w_0().truncate().child(folder));
        rows.push(
            div()
                .h(t.metrics.hairline)
                .mx(px(-12.))
                .bg(t.border)
                .into_any_element(),
        );
        let name = captioned(fl!("studio-export-name"), name, &t).child(folder);
        rows.push(name.into_any_element());

        let (words, is_wrong) = match outcome(&doc) {
            Ok(made) => {
                let (width, height) = made.size;
                let length = clock(made.length);
                let words = fl!(
                    "studio-export-outcome",
                    width = width.to_string(),
                    height = height.to_string(),
                    length = length
                );
                (words, false)
            }
            Err(error) => (words::sentence(&error, &doc), true),
        };
        let go = EditorButton::new("export-go")
            .kind(ButtonKind::Prominent)
            .label(fl!("studio-export"))
            .padding_x(px(14.))
            .disabled(!self.can_start(cx))
            .on_click(cx.listener(|this, _, _, cx| this.start(cx)));
        rows.push(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id("export-outcome")
                        .accessible(Role::Status, words.clone())
                        .flex_1()
                        .min_w_0()
                        .typeset(t.type_scale.footer)
                        .text_color(if is_wrong {
                            t.destructive
                        } else {
                            t.text_secondary
                        })
                        .child(words),
                )
                .child(go)
                .into_any_element(),
        );
        rows
    }

    fn again(&self, cx: &Context<Self>) -> EditorButton {
        EditorButton::new("export-again")
            .kind(ButtonKind::Bordered)
            .label(fl!("studio-export-again"))
            .on_click(cx.listener(|this, _, window, cx| this.choose_again(window, cx)))
    }

    fn share_control(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let host = self.share.clone()?;
        let button = EditorButton::new("export-share")
            .kind(ButtonKind::Bordered)
            .icon(IconName::CloudUpload)
            .label(fl!("studio-export-share"))
            .accessible_label(fl!("studio-export-share-a11y"))
            .selected(host.is_open())
            .on_click(cx.listener(|this, _, _, cx| this.share(cx)));
        Some(host.around(button, gpui::Anchor::TopRight, window, cx))
    }

    pub(super) fn finished(
        &self,
        finished: &Finished,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let t = tokens(cx).clone();
        let done = &finished.done;
        let name = done.path.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        let size = words::bytes(done.bytes);
        let mut notes = words::left_out(&done.left_out);
        if done.nvenc_failed {
            notes.push(fl!("studio-export-nvenc-failed"));
        }
        let title = fl!("studio-export-done");
        let facts = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .typeset(t.type_scale.footer)
                    .line_height(LEADING)
                    .child(name),
            )
            .child(quiet(size, &t));
        let copy = finished.chapters.is_some().then(|| {
            let (icon, label) = match finished.copied {
                true => (IconName::Check, fl!("studio-export-copied")),
                false => (IconName::Copy, fl!("studio-export-copy-chapters")),
            };
            EditorButton::new("export-copy")
                .kind(ButtonKind::Bordered)
                .icon(icon)
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| this.copy_chapters(cx)))
        });
        let show = EditorButton::new("export-show")
            .kind(ButtonKind::Prominent)
            .label(fl!("studio-export-show"))
            .on_click(cx.listener(|this, _, _, cx| this.show_in_folder(cx)));
        let head = div()
            .id("export-result")
            .accessible(Role::Status, title.clone())
            .child(heading(title, Some((IconName::CircleCheck, t.success)), &t));
        let mut rows = vec![head.into_any_element(), facts.into_any_element()];
        if !notes.is_empty() {
            let notes = notes.into_iter().map(|note| quiet(note, &t));
            let notes = div().flex().flex_col().gap(px(4.)).children(notes);
            rows.push(notes.into_any_element());
        }
        rows.extend(copy.map(|copy| div().flex().child(copy).into_any_element()));
        let share = self.share_control(window, cx);
        rows.push(
            buttons()
                .child(self.again(cx))
                .children(share)
                .child(show)
                .into_any_element(),
        );
        rows
    }

    pub(super) fn failed(&self, why: SharedString, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = tokens(cx).clone();
        let title = fl!("studio-export-failed");
        let icon = Some((IconName::CircleAlert, t.destructive));
        let words = div()
            .id("export-result")
            .accessible(Role::Alert, why.clone())
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(heading(title, icon, &t))
            .child(quiet(why, &t));
        vec![
            words.into_any_element(),
            buttons().child(self.again(cx)).into_any_element(),
        ]
    }
}
