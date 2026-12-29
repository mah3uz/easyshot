use super::rows::{DIMMED, beside, choice_row, column, group, reason};
use super::thumbs::{Source, Thumb};
use super::{Inspector, Knob, Wanted, What};
use crate::strings::fl;
use es_geom::Rgba;
use es_model::PointerLevel;
use es_model::studio::{EditDocument, VideoAspect, VideoFit, VideoStyle};
use es_model::{BackgroundColor, BackgroundGradient, BackgroundStyle};
use es_render::beautify::gradients::{PRESETS, render_gradient};
use es_store::Paths;
use es_store::wallpapers::BUILT_IN;
use es_studio::ops::StyleSet;
use es_ui::a11y::{Accessible, Role};
use es_ui::background_names::{colour_name, gradient_name};
use es_ui::components::{ButtonKind, EditorButton, Segment, Segmented, Tile, TileGrid, Tip};
use es_ui::convert::{hsla, render_image};
use es_ui::icons::IconName;
use es_ui::motion::{FILL_SWITCH, since_change};
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, Hsla, Img, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Subscription, Window, div, img, prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const GRADIENT_PIXELS: u32 = 64;
const WALLPAPER_COLUMNS: u16 = 3;
const WALLPAPER_ASPECT: f32 = 1.35;
const SHOWN_RECENT: usize = 5;

const ASPECTS: [VideoAspect; 6] = [
    VideoAspect::Auto,
    VideoAspect::SixteenNine,
    VideoAspect::NineSixteen,
    VideoAspect::Square,
    VideoAspect::FourFive,
    VideoAspect::FourThree,
];
const FITS: [VideoFit; 3] = [VideoFit::Fit, VideoFit::Fill, VideoFit::FollowPointer];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Library {
    Color,
    Gradient,
    Wallpaper,
}

const LIBRARIES: [Library; 3] = [Library::Color, Library::Gradient, Library::Wallpaper];

pub(super) struct Fills {
    library: Library,
    built_in: bool,
    shown: Option<BackgroundStyle>,
    gradients: Vec<(BackgroundGradient, Option<Arc<RenderImage>>)>,
    recent: Vec<PathBuf>,
    picker: Entity<ColorPickerState>,
}

impl Fills {
    pub fn new(
        paths: &Paths,
        window: &mut Window,
        cx: &mut Context<Inspector>,
    ) -> (Fills, Subscription) {
        let picker = cx.new(|cx| ColorPickerState::new(window, cx));
        let picked = cx.subscribe(&picker, |this, _, event: &ColorPickerEvent, cx| {
            if let ColorPickerEvent::Change(Some(colour)) = event {
                this.pick_any_colour(*colour, cx);
            }
        });
        let fills = Fills {
            library: Library::Gradient,
            built_in: true,
            shown: None,
            gradients: gradients(paths),
            recent: recent(paths),
            picker,
        };
        (fills, picked)
    }
}

fn gradients(paths: &Paths) -> Vec<(BackgroundGradient, Option<Arc<RenderImage>>)> {
    let own = match es_store::presets::open_gradients(paths) {
        Ok(file) => file.value.gradients,
        Err(error) => {
            tracing::warn!(%error, "cannot read the saved gradients");
            Vec::new()
        }
    };
    let ours = PRESETS.iter().map(|preset| preset.style());
    ours.chain(own)
        .map(|gradient| {
            let pixels = render_gradient(&gradient, GRADIENT_PIXELS, GRADIENT_PIXELS);
            let picture = pixels.and_then(|pixels| render_image(&pixels));
            (gradient, picture)
        })
        .collect()
}

fn recent(paths: &Paths) -> Vec<PathBuf> {
    match es_store::state::open(paths) {
        Ok(state) => state.value.recent_wallpapers,
        Err(error) => {
            tracing::warn!(%error, "cannot read the recent wallpapers");
            Vec::new()
        }
    }
}

fn colour_of(colour: &BackgroundColor) -> Hsla {
    let channel = |value: f64| value as f32;
    let (r, g, b) = (colour.red, colour.green, colour.blue);
    hsla(Rgba::new(channel(r), channel(g), channel(b), 1.))
}

fn stem(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// A tile clips its picture to a square, not to its own round corners.
fn rounded(picture: Img, t: &Tokens) -> Img {
    picture.size_full().rounded(t.metrics.tile_radius)
}

fn wallpaper_tile(source: &Source, thumb: Thumb, t: &Tokens) -> Tile {
    let (id, name) = match source {
        Source::BuiltIn(i) => {
            let name = fl!("studio-wallpaper-numbered", number = (i + 1).to_string());
            (format!("built-in-{i}"), name)
        }
        Source::File(path) => (path.display().to_string(), stem(path)),
    };
    let name = match thumb {
        Thumb::Missing => fl!("studio-wallpaper-missing", name = name),
        _ => name,
    };
    let tile = Tile::new(SharedString::from(id), name)
        .aspect(WALLPAPER_ASPECT)
        .fill(t.track);
    match thumb {
        Thumb::Ready(image) => tile.child(rounded(img(image), t).object_fit(ObjectFit::Cover)),
        Thumb::Loading => tile,
        Thumb::Missing => tile.child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(px(14.))
                        .text_color(t.text_tertiary),
                ),
        ),
    }
}

impl Inspector {
    pub fn library(&self) -> Library {
        self.fills.library
    }

    pub fn show_library(&mut self, library: Library, cx: &mut Context<Self>) {
        self.fills.library = library;
        match library {
            Library::Color => {}
            Library::Gradient => self.fills.gradients = gradients(&self.paths),
            Library::Wallpaper => self.fills.recent = recent(&self.paths),
        }
        cx.notify();
    }

    pub fn show_built_in(&mut self, built_in: bool, cx: &mut Context<Self>) {
        self.fills.built_in = built_in;
        cx.notify();
    }

    /// Only when the background itself changed, so that a slider leaves the open library open.
    pub(super) fn follow_fill(&mut self, style: &BackgroundStyle) {
        if self.fills.shown.as_ref() == Some(style) {
            return;
        }
        self.fills.shown = Some(style.clone());
        self.refused
            .take_if(|(wanted, _)| *wanted == Wanted::Wallpaper);
        self.fills.library = match style {
            BackgroundStyle::None => return,
            BackgroundStyle::Solid(_) => Library::Color,
            BackgroundStyle::Gradient(_) => Library::Gradient,
            BackgroundStyle::Wallpaper { path } => {
                self.fills.built_in = self.built_in_index(path).is_some();
                Library::Wallpaper
            }
        };
    }

    fn built_in_index(&self, path: &Path) -> Option<usize> {
        BUILT_IN.iter().position(|b| b.path(&self.paths) == path)
    }

    pub fn set_background(&mut self, background: BackgroundStyle, cx: &mut Context<Self>) {
        self.refused = None;
        let op = StyleSet {
            background: Some(background),
            ..StyleSet::default()
        };
        self.change(fl!("studio-step-background"), op, cx);
    }

    fn pick_any_colour(&mut self, colour: Hsla, cx: &mut Context<Self>) {
        let c = gpui::Rgba::from(colour);
        let [r, g, b] = [c.r, c.g, c.b].map(f64::from);
        let op = StyleSet {
            background: Some(BackgroundStyle::Solid(BackgroundColor::custom(r, g, b))),
            ..StyleSet::default()
        };
        self.keep_changing(What::Fill, fl!("studio-step-background"), [op.into()], cx);
    }

    fn pick_built_in(&mut self, index: usize, cx: &mut Context<Self>) {
        match BUILT_IN.get(index).map(|b| b.install(&self.paths)) {
            Some(Ok(path)) => self.set_background(BackgroundStyle::Wallpaper { path }, cx),
            Some(Err(error)) => tracing::warn!(%error, "cannot write the built-in wallpaper"),
            None => {}
        }
    }

    pub(super) fn add_wallpaper(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let saved = es_store::state::open(&self.paths).and_then(|mut state| {
            state.value.push_recent_wallpaper(path.clone());
            state.save()?;
            Ok(state.value.recent_wallpapers)
        });
        match saved {
            Ok(recent) => self.fills.recent = recent,
            Err(error) => tracing::warn!(%error, "cannot save the recent wallpapers"),
        }
        self.thumbs.forget(&Source::File(path.clone()));
        self.set_background(BackgroundStyle::Wallpaper { path }, cx);
    }

    fn colours(&self, style: &BackgroundStyle, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let can_edit = self.can_edit(cx);
        let presets = BackgroundColor::plain_presets();
        let (chosen, custom) = match style {
            BackgroundStyle::Solid(c) => {
                let preset = presets.iter().position(|p| p.id == c.id);
                (preset, preset.is_none().then(|| colour_of(c)))
            }
            _ => (None, None),
        };
        let tile = |c: &BackgroundColor| {
            let id = SharedString::from(c.id.clone());
            Tile::new(id, colour_name(&c.id)).fill(colour_of(c))
        };
        let tiles: Vec<Tile> = presets.iter().map(tile).collect();
        let grid = TileGrid::new("colors", fl!("studio-fill-color"), tiles)
            .selected(chosen)
            .when(can_edit, |grid| {
                grid.on_select(cx.processor(move |this, i: usize, _, cx| {
                    if let Some(colour) = presets.get(i) {
                        this.set_background(BackgroundStyle::Solid(colour.clone()), cx);
                    }
                }))
            });
        let well = custom.map(|c| {
            div()
                .size(px(18.))
                .rounded(px(4.))
                .border(t.metrics.hairline)
                .border_color(t.border)
                .bg(c)
        });
        let picker = can_edit.then(|| {
            ColorPicker::new(&self.fills.picker)
                .icon(Icon::new(IconName::Pipette).size(px(14.)))
                .accessibility_label(fl!("studio-fill-any-color"))
        });
        let any = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(well)
            .children(picker);
        column(t.metrics.row_spacing)
            .child(grid)
            .child(beside(fl!("studio-fill-any-color"), any, t).h(px(24.)))
            .into_any_element()
    }

    fn gradients(&self, style: &BackgroundStyle, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let all = &self.fills.gradients;
        let chosen = match style {
            BackgroundStyle::Gradient(g) => all.iter().position(|(one, _)| one.id == g.id),
            _ => None,
        };
        let tiles = all.iter().map(|(gradient, picture)| {
            let name = if gradient.is_user() {
                gradient.title.clone()
            } else {
                gradient_name(&gradient.id)
            };
            let tile = Tile::new(SharedString::from(gradient.id.clone()), name);
            match picture {
                Some(picture) => tile.child(rounded(img(picture.clone()), t)),
                None => tile,
            }
        });
        TileGrid::new("gradients", fl!("studio-fill-gradient"), tiles)
            .selected(chosen)
            .when(self.can_edit(cx), |grid| {
                grid.on_select(cx.processor(|this, i: usize, _, cx| {
                    if let Some((gradient, _)) = this.fills.gradients.get(i).cloned() {
                        this.set_background(BackgroundStyle::Gradient(gradient), cx);
                    }
                }))
            })
            .into_any_element()
    }

    fn recent_shown(&self, style: &BackgroundStyle) -> Vec<PathBuf> {
        let mut shown = self.fills.recent.clone();
        shown.truncate(SHOWN_RECENT);
        if let BackgroundStyle::Wallpaper { path } = style
            && self.built_in_index(path).is_none()
            && !shown.contains(path)
        {
            shown.truncate(SHOWN_RECENT - 1);
            shown.insert(0, path.clone());
        }
        shown
    }

    fn wallpapers(
        &mut self,
        style: &BackgroundStyle,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_edit = self.can_edit(cx);
        let built_in = self.fills.built_in;
        let from = Segmented::new(
            "wallpapers-from",
            fl!("studio-wallpapers-from"),
            [
                Segment::text(fl!("studio-wallpapers-built-in")),
                Segment::text(fl!("studio-wallpapers-own")),
            ],
        )
        .selected(usize::from(!built_in))
        .on_select(cx.processor(|this, i, _, cx| this.show_built_in(i == 0, cx)));

        let sources: Vec<Source> = match built_in {
            true => (0..BUILT_IN.len()).map(Source::BuiltIn).collect(),
            false => {
                let shown = self.recent_shown(style);
                shown.into_iter().map(Source::File).collect()
            }
        };
        self.load_thumbs(sources.clone(), cx);
        let chosen = match style {
            BackgroundStyle::Wallpaper { path } if built_in => self.built_in_index(path),
            BackgroundStyle::Wallpaper { path } => sources
                .iter()
                .position(|s| *s == Source::File(path.clone())),
            _ => None,
        };
        let tiles: Vec<Tile> = sources
            .iter()
            .map(|source| wallpaper_tile(source, self.thumbs.get(source), t))
            .collect();
        let pick = cx.processor(move |this, i: usize, _, cx| match sources.get(i) {
            Some(Source::BuiltIn(i)) => this.pick_built_in(*i, cx),
            Some(Source::File(path)) => {
                let path = path.clone();
                this.set_background(BackgroundStyle::Wallpaper { path }, cx);
            }
            None => {}
        });
        let name = match built_in {
            true => fl!("studio-wallpapers-built-in"),
            false => fl!("studio-wallpapers-own"),
        };
        let grid = TileGrid::new("wallpapers", name, tiles)
            .columns(WALLPAPER_COLUMNS)
            .spacing(px(7.))
            .selected(chosen)
            .when(can_edit, |grid| {
                let grid = grid.on_select(pick);
                match built_in {
                    true => grid,
                    false => grid.trailing(self.add_tile(t, cx)),
                }
            });
        column(t.metrics.row_spacing)
            .child(from)
            .child(grid)
            .into_any_element()
    }

    fn add_tile(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let help = fl!("studio-choose-wallpaper");
        let (accent, hover) = (t.accent, t.hover_fill);
        div()
            .id("wallpaper-add")
            .p(px(2.5))
            .accessible(Role::Button, help.clone())
            .tip(help)
            .tab_index(0)
            .rounded(t.metrics.tile_radius)
            .focus_visible(move |s| s.bg(accent.opacity(0.72)))
            .child(
                div()
                    .w_full()
                    .aspect_ratio(WALLPAPER_ASPECT)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.metrics.tile_radius)
                    .border(px(1.2))
                    .border_dashed()
                    .border_color(t.text_tertiary.opacity(0.6))
                    .bg(t.inspector)
                    .text_color(t.text_secondary)
                    .hover(move |s| s.bg(hover))
                    .child(Icon::new(IconName::Plus).size(px(14.))),
            )
            .on_click(cx.listener(|this, _, _, cx| this.choose(Wanted::Wallpaper, cx)))
    }

    fn fill(
        &mut self,
        style: &BackgroundStyle,
        t: &Tokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_edit = self.can_edit(cx);
        let open = self.fills.library;
        let library = Segmented::new(
            "fill",
            fl!("studio-fill"),
            [
                Segment::text(fl!("studio-fill-color")),
                Segment::text(fl!("studio-fill-gradient")),
                Segment::text(fl!("studio-fill-wallpaper")),
            ],
        )
        .selected(LIBRARIES.iter().position(|l| *l == open).unwrap_or(0))
        .on_select(cx.processor(|this, i: usize, _, cx| this.show_library(LIBRARIES[i], cx)));
        let choices = match open {
            Library::Color => self.colours(style, t, cx),
            Library::Gradient => self.gradients(style, t, cx),
            Library::Wallpaper => self.wallpapers(style, t, cx),
        };
        let shown = since_change("fill-switch", open, FILL_SWITCH, window, cx);
        let choices = div()
            .opacity(if can_edit { shown } else { DIMMED })
            .child(choices);
        choice_row(library, t)
            .child(div().pt(px(4.)).child(choices))
            .children(self.refusal(Wanted::Wallpaper, t))
            .into_any_element()
    }

    fn shape(&self, style: &VideoStyle, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let names = [
            fl!("studio-shape-auto"),
            fl!("studio-shape-16-9"),
            fl!("studio-shape-9-16"),
            fl!("studio-shape-1-1"),
            fl!("studio-shape-4-5"),
            fl!("studio-shape-4-3"),
        ];
        let chosen = ASPECTS.iter().position(|a| *a == style.aspect);
        let choice = Segmented::new("shape", fl!("studio-shape"), names.map(Segment::text))
            .selected(chosen.unwrap_or(0))
            .disabled(!self.can_edit(cx))
            .on_select(cx.processor(|this, i: usize, _, cx| {
                let op = StyleSet {
                    aspect: Some(ASPECTS[i]),
                    ..StyleSet::default()
                };
                this.change(fl!("studio-step-shape"), op, cx);
            }));
        choice_row(choice, t).into_any_element()
    }

    /// Why following the pointer cannot be picked, or why the choice of fit hardly matters.
    pub fn fit_note(&self, cx: &App) -> Option<SharedString> {
        if self.session.read(cx).pointer() == PointerLevel::None {
            return Some(fl!("studio-no-pointer-follow").into());
        }
        let auto = self.document(cx)?.style.aspect == VideoAspect::Auto;
        auto.then(|| fl!("studio-fit-auto").into())
    }

    fn fit(&self, style: &VideoStyle, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let follow = Segment::text(fl!("studio-fit-follow"));
        let follow = match self.session.read(cx).pointer() {
            PointerLevel::None => follow.disabled(fl!("studio-no-pointer-follow")),
            _ => follow.help(fl!("studio-fit-follow-help")),
        };
        let segments = [
            Segment::text(fl!("studio-fit-fit")).help(fl!("studio-fit-fit-help")),
            Segment::text(fl!("studio-fit-fill")).help(fl!("studio-fit-fill-help")),
            follow,
        ];
        let chosen = FITS.iter().position(|f| *f == style.fit);
        let choice = Segmented::new("fit", fl!("studio-fit"), segments)
            .selected(chosen.unwrap_or(0))
            .disabled(!self.can_edit(cx))
            .on_select(cx.processor(|this, i: usize, _, cx| {
                let op = StyleSet {
                    fit: Some(FITS[i]),
                    ..StyleSet::default()
                };
                this.change(fl!("studio-step-fit"), op, cx);
            }));
        let note = self.fit_note(cx).map(|why| reason(why, t));
        choice_row(choice, t).children(note).into_any_element()
    }

    pub(super) fn background_rows(
        &mut self,
        document: &EditDocument,
        t: &Tokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let style = &document.style;
        let is_none = style.background == BackgroundStyle::None;
        let none = EditorButton::new("no-background")
            .kind(ButtonKind::Bordered)
            .icon(if is_none {
                IconName::Check
            } else {
                IconName::SquareSlash
            })
            .label(fl!("studio-no-background"))
            .toggle(true)
            .selected(is_none)
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !is_none {
                    this.set_background(BackgroundStyle::None, cx);
                }
            }));
        let layout = [Knob::Padding, Knob::Corners, Knob::Shadow];
        let layout = layout.map(|knob| self.slider_row(knob));
        let layout = column(t.metrics.row_spacing).children(layout);
        let mut rows = vec![
            self.look_row(document, t, cx),
            div().flex().child(none).into_any_element(),
            self.fill(&style.background, t, window, cx),
            group(fl!("studio-layout"), t)
                .child(layout)
                .into_any_element(),
            self.shape(style, t, cx),
            self.fit(style, t, cx),
        ];
        rows.extend(self.watermark_rows(style, t, cx));
        rows
    }
}
