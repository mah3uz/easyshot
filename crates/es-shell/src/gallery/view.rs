use super::files::GalleryFiles;
use super::layout::{self, Layout, Spec, Step};
use super::marquee::Marquee;
use super::model::{self, Category, Item, MediaKind, Section, SortOrder, ViewMode};
use super::preview::Preview;
use super::projects::IsOpen;
use super::selection::Selection;
use super::shared;
use super::thumbs::{self, Thumbs};
use crate::settings::ClipboardSink;
use crate::strings::fl;
use es_app::history::History;
use es_app::platform_ui::ToastHost;
use es_app::settings_model::SettingsModel;
use es_app::share::{ShareDeleted, Shares, SharesChanged};
use es_app::toast::ToastRequest;
use es_store::Paths;
use gpui::{
    App, AppContext, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels,
    ScrollStrategy, Subscription, Task, Window,
};
use gpui_component::{
    VirtualListScrollHandle,
    input::{InputEvent, InputState},
};
use std::any::Any;
use std::cell::Cell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GalleryEvent {
    Open(PathBuf),
    Edit(PathBuf),
    OpenStudio(PathBuf),
    OpenUrl(String),
    CopyFiles(Vec<PathBuf>),
    SaveCopies(Vec<(PathBuf, String)>),
}

pub struct Gallery {
    pub(super) history: Entity<History>,
    pub(super) settings: Entity<SettingsModel>,
    pub(super) paths: Paths,
    pub(super) files: Arc<dyn GalleryFiles>,
    pub(super) shares: Option<Entity<Shares>>,
    pub(super) studio: Option<IsOpen>,
    pub(super) clipboard: Option<Rc<dyn ClipboardSink>>,
    pub(super) items: Vec<Item>,
    pub(super) cloud: Vec<Item>,
    pub(super) shown: Vec<Item>,
    pub(super) section: Section,
    pub(super) category: Category,
    /// Links whose delete has been sent and not yet answered.
    pub(super) deleting: HashSet<String>,
    pub(super) trashing: HashSet<Uuid>,
    pub(super) sort: SortOrder,
    pub(super) view: ViewMode,
    pub(super) query: String,
    pub(super) selection: Selection,
    pub(super) layout: Layout,
    pub(super) preview: Option<Preview>,
    pub(super) toast: Option<(ToastRequest, Entity<ToastHost>)>,
    pub(super) on_screen: bool,
    pub(super) marquee: Option<Marquee>,
    pub(super) area: Rc<Cell<Bounds<Pixels>>>,
    pub(super) thumbs: Thumbs,
    pub(super) edited: HashSet<PathBuf>,
    pub(super) looking_for_edits: Option<Task<()>>,
    pub(super) error: Option<String>,
    pub(super) search: Entity<InputState>,
    pub(super) focus: FocusHandle,
    pub(super) scroll: VirtualListScrollHandle,
    pub(super) size_focus: FocusHandle,
    pub(super) size_track: Rc<Cell<Bounds<Pixels>>>,
    pub(super) size_dragging: bool,
    _watch: Option<Box<dyn Any>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<GalleryEvent> for Gallery {}

impl Focusable for Gallery {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Gallery {
    pub fn new(
        history: Entity<History>,
        settings: Entity<SettingsModel>,
        paths: Paths,
        files: Arc<dyn GalleryFiles>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("gallery-search-prompt")));
        let on_search = cx.subscribe(&search, |this: &mut Self, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.query = input.read(cx).value().to_string();
                this.refilter(cx);
            }
        });
        let on_history = cx.observe(&history, |this, _, cx| this.sync(cx));
        let on_settings = cx.observe(&settings, |this, settings, cx| {
            let gallery = &settings.read(cx).config().gallery;
            let (view, sort) = (gallery.view, gallery.sort);
            if (view, sort) != (this.view, this.sort) {
                (this.view, this.sort) = (view, sort);
                this.refilter(cx);
            }
            cx.notify();
        });
        let (view, sort) = {
            let gallery = &settings.read(cx).config().gallery;
            (gallery.view, gallery.sort)
        };
        let spec = Spec {
            view,
            size: model::SIZE_MIN,
            width: 0.,
            today: None,
        };
        let mut gallery = Self {
            history,
            settings,
            paths,
            files,
            shares: None,
            studio: None,
            clipboard: None,
            items: Vec::new(),
            cloud: Vec::new(),
            shown: Vec::new(),
            section: Section::default(),
            category: Category::All,
            deleting: HashSet::new(),
            trashing: HashSet::new(),
            sort,
            view,
            query: String::new(),
            selection: Selection::default(),
            layout: Layout::new(&[], spec),
            preview: None,
            toast: None,
            on_screen: true,
            marquee: None,
            area: Rc::default(),
            thumbs: Thumbs::default(),
            edited: HashSet::new(),
            looking_for_edits: None,
            error: None,
            search,
            focus: cx.focus_handle(),
            scroll: VirtualListScrollHandle::new(),
            size_focus: cx.focus_handle().tab_stop(true),
            size_track: Rc::default(),
            size_dragging: false,
            _watch: None,
            _subscriptions: vec![
                on_search,
                on_history,
                on_settings,
                cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
                        this.look_for_edits(cx);
                    }
                }),
            ],
        };
        gallery.watch(cx);
        gallery.sync(cx);
        gallery
    }

    /// Lists every link in `shares` and copies them through `clipboard`.
    pub fn with_shares(
        mut self,
        shares: Option<Entity<Shares>>,
        clipboard: Rc<dyn ClipboardSink>,
        cx: &mut Context<Self>,
    ) -> Self {
        if let Some(shares) = &shares {
            self._subscriptions
                .push(cx.subscribe(shares, |this, _, _: &SharesChanged, cx| this.sync(cx)));
            self._subscriptions
                .push(cx.subscribe(shares, |this, _, e: &ShareDeleted, cx| {
                    this.on_deleted(e, cx)
                }));
        }
        self.shares = shares;
        self.clipboard = Some(clipboard);
        self.sync(cx);
        self
    }

    pub fn shown(&self) -> &[Item] {
        &self.shown
    }

    pub fn count(&self, category: Category) -> usize {
        model::count(&self.items, category)
    }

    pub fn count_in(&self, section: Section, category: Category) -> usize {
        model::count(self.section_items(section), category)
    }

    fn section_items(&self, section: Section) -> &[Item] {
        match section {
            Section::Local => &self.items,
            Section::Cloud => &self.cloud,
        }
    }

    pub fn section(&self) -> Section {
        self.section
    }

    pub fn set_section(&mut self, section: Section, category: Category, cx: &mut Context<Self>) {
        self.section = section;
        self.category = category;
        self.refilter(cx);
    }

    pub fn category(&self) -> Category {
        self.category
    }

    pub fn sort(&self) -> SortOrder {
        self.sort
    }

    pub fn view_mode(&self) -> ViewMode {
        self.view
    }

    pub fn selected(&self) -> Option<Uuid> {
        self.selection
            .cursor()
            .filter(|id| self.selection.contains(*id))
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.index_of(self.selected()?)
    }

    pub fn selected_ids(&self) -> Vec<Uuid> {
        self.selection.ids(&self.shown)
    }

    pub(super) fn picked_items(&self) -> impl Iterator<Item = &Item> {
        self.shown.iter().filter(|i| self.selection.contains(i.id))
    }

    fn index_of(&self, id: Uuid) -> Option<usize> {
        self.shown.iter().position(|i| i.id == id)
    }

    pub fn columns(&self) -> usize {
        self.layout.columns
    }

    pub fn grid_scrolled(&self) -> f32 {
        -self.scroll.offset().y.as_f32()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn search_field(&self) -> Entity<InputState> {
        self.search.clone()
    }

    pub fn thumbnails_ready(&self) -> usize {
        self.thumbs.ready()
    }

    /// Thumbnails cached sharp enough for the current item size.
    pub fn thumbnails_sharp(&self, cx: &App) -> usize {
        self.thumbs
            .ready_at(model::thumb_pixels(self.item_size(cx)))
    }

    /// The icon view's preview side in pixels, from the config.
    pub fn item_size(&self, cx: &App) -> u32 {
        model::item_size(self.settings.read(cx).config().gallery.item_size)
    }

    pub fn set_item_size(&mut self, size: u32, cx: &mut Context<Self>) {
        let size = model::item_size(size);
        if size == self.item_size(cx) {
            return;
        }
        self.settings
            .update(cx, |s, cx| s.update(|c| c.gallery.item_size = size, cx));
        cx.notify();
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        let dirs = [
            self.paths.library_dir(),
            self.paths.videos_dir(),
            self.paths.recordings_dir(),
        ];
        let (changed, changes) = async_channel::bounded::<()>(1);
        self._watch = self.files.watch(
            &dirs,
            Box::new(move || {
                let _ = changed.try_send(());
            }),
        );
        if self._watch.is_some() {
            cx.spawn(async move |this, cx| {
                while changes.recv().await.is_ok() {
                    if this.update(cx, |this, cx| this.rescan(cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    fn rescan(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.history.update(cx, |h, cx| h.rescan(cx)) {
            tracing::warn!(%error, "history");
        }
        self.sync(cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.thumbs = Thumbs::default();
        self.rescan(cx);
    }

    pub(super) fn sync(&mut self, cx: &mut Context<Self>) {
        let records = match &self.shares {
            Some(shares) => shares.read(cx).all().to_vec(),
            None => Vec::new(),
        };
        let entries = self.history.read(cx).entries();
        self.items = model::local(&self.paths, entries);
        self.items.extend(self.imports());
        shared::attach(&mut self.items, &records, OffsetDateTime::now_utc());
        self.cloud = shared::cloud(&records, &self.items, entries);
        self.deleting
            .retain(|id| records.iter().any(|r| &r.id == id));
        let (items, cloud) = (&self.items, &self.cloud);
        self.thumbs
            .retain(|file| items.iter().chain(cloud).any(|i| i.file.as_path() == file));
        self.look_for_edits(cx);
        self.refilter(cx);
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let shown = model::visible(
            self.section_items(self.section),
            self.category,
            &self.query,
            self.sort,
        );
        let before = std::mem::replace(&mut self.shown, shown);
        self.selection.retain(&before, &self.shown);
        self.marquee = None;
        self.lay_out(self.layout.spec.width, cx);
        self.follow_preview(cx);
        cx.notify();
    }

    fn spec(&self, width: f32, cx: &App) -> Spec {
        Spec {
            view: self.view,
            size: self.item_size(cx),
            width,
            today: self
                .sort
                .by_date()
                .then(|| layout::local(OffsetDateTime::now_utc()).date()),
        }
    }

    fn lay_out(&mut self, width: f32, cx: &App) {
        self.layout = Layout::new(&self.shown, self.spec(width, cx));
    }

    pub(super) fn fit(&mut self, width: f32, cx: &App) {
        if self.layout.spec != self.spec(width, cx) {
            self.lay_out(width, cx);
        }
    }

    pub fn set_category(&mut self, category: Category, cx: &mut Context<Self>) {
        self.category = category;
        self.refilter(cx);
    }

    pub fn set_sort(&mut self, sort: SortOrder, cx: &mut Context<Self>) {
        self.sort = sort;
        self.refilter(cx);
        self.reveal_selection();
        self.settings
            .update(cx, |s, cx| s.update(|c| c.gallery.sort = sort, cx));
    }

    pub fn set_view(&mut self, view: ViewMode, cx: &mut Context<Self>) {
        if view == self.view {
            return;
        }
        self.view = view;
        self.refilter(cx);
        self.scroll.set_offset(Default::default());
        self.reveal_selection();
        self.settings
            .update(cx, |s, cx| s.update(|c| c.gallery.view = view, cx));
    }

    pub fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |input, cx| {
            input.set_value(query.to_owned(), window, cx)
        });
        self.query = query.to_owned();
        self.refilter(cx);
    }

    pub fn select(&mut self, id: Option<Uuid>, cx: &mut Context<Self>) {
        match id.filter(|id| self.index_of(*id).is_some()) {
            Some(id) => self.selection.only(id),
            None => self.selection.clear(),
        }
        self.reveal_selection();
        cx.notify();
    }

    pub fn toggle(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.selection.toggle(id);
        cx.notify();
    }

    pub fn select_to(&mut self, id: Uuid, keep: bool, cx: &mut Context<Self>) {
        self.selection.extend(id, &self.shown, keep);
        self.reveal_selection();
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection.all(&self.shown);
        cx.notify();
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selection.clear();
        cx.notify();
    }

    pub(super) fn stepped(&self, step: Step) -> Option<Uuid> {
        let at = self.selection.cursor().and_then(|id| self.index_of(id));
        let page = self.area.get().size.height.as_f32();
        let to = match (at, step) {
            (_, Step::First | Step::Last) => self.layout.step(0, step, page),
            (Some(at), _) if self.selection.is_empty() => at,
            (Some(at), _) => self.layout.step(at, step, page),
            (None, _) => 0,
        };
        self.shown.get(to).map(|i| i.id)
    }

    pub fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        self.select(self.stepped(step), cx);
    }

    pub(super) fn reveal_selection(&self) {
        let row = self
            .selection
            .cursor()
            .and_then(|id| self.index_of(id))
            .and_then(|index| self.layout.row_of(index));
        if let Some(row) = row {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    pub(super) fn item(&self, id: Uuid) -> Option<&Item> {
        self.items.iter().chain(&self.cloud).find(|i| i.id == id)
    }

    pub fn open(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if self.is_import(id) {
            return self.open_studio(id, cx);
        }
        if let Some(file) = self.live_file(id, cx) {
            cx.emit(GalleryEvent::Open(file));
        }
    }

    pub fn activate(&mut self, id: Uuid, cx: &mut Context<Self>) {
        match self.item(id).map(|i| i.kind) {
            Some(MediaKind::Screenshot) => self.edit(id, cx),
            Some(MediaKind::Video) => self.open(id, cx),
            None => {}
        }
    }

    pub fn edit(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(item) = self.item(id) else { return };
        if item.kind != MediaKind::Screenshot {
            return;
        }
        if let Some(file) = self.live_file(id, cx) {
            cx.emit(GalleryEvent::Edit(file));
        }
    }

    pub fn open_studio(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if self.item(id).is_some_and(|i| i.kind == MediaKind::Video)
            && let Some(file) = self.live_file(id, cx)
        {
            cx.emit(GalleryEvent::OpenStudio(file));
        }
    }

    fn live_file(&mut self, id: Uuid, cx: &mut Context<Self>) -> Option<PathBuf> {
        let item = self.item(id)?;
        let file = item.file.clone();
        if file.is_file() || (item.is_import() && file.is_dir()) {
            return Some(file);
        }
        self.error = Some(fl!("gallery-error-missing"));
        cx.notify();
        None
    }

    pub fn show_in_folder(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(file) = self.live_file(id, cx) else {
            return;
        };
        let request = self.files.show_in_folder(file);
        self.report(request, cx);
    }

    pub(super) fn report(
        &self,
        request: futures::future::BoxFuture<'static, super::FileResult>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            if let Err(error) = request.await {
                tracing::warn!(%error, "cannot show the capture in its folder");
                let _ = this.update(cx, |this, cx| {
                    this.error = Some(error);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn dismiss_error(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        cx.notify();
    }

    /// Starts loading the thumbnails of items about to be drawn; each loads once.
    pub(super) fn request_thumbs(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let pixels = match self.view {
            ViewMode::Icons => model::thumb_pixels(self.item_size(cx)),
            ViewMode::List => model::thumb_pixels(model::SIZE_MIN),
        };
        let wanted: Vec<(PathBuf, MediaKind)> = self.shown
            [range.start.min(self.shown.len())..range.end.min(self.shown.len())]
            .iter()
            .map(|i| (i.file.clone(), i.kind))
            .collect();
        for (file, kind) in wanted {
            if !self.thumbs.claim(&file, pixels) {
                continue;
            }
            let (paths, files, source) = (self.paths.clone(), self.files.clone(), file.clone());
            let load = cx.background_spawn(async move {
                thumbs::load(&paths, files.as_ref(), kind, &source, pixels)
            });
            cx.spawn(async move |this, cx| {
                let image = load.await;
                let _ = this.update(cx, |this, cx| {
                    this.thumbs.finish(&file, pixels, image);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}
