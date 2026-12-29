use es_model::FontFamily;
use gpui::{
    AppContext, Context, Entity, EventEmitter, IntoElement, Pixels, Render, SharedString, Styled,
    Subscription, Window, px,
};
use gpui_component::{
    IndexPath,
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
};

use crate::fl;

const SEARCH_AFTER: usize = 12;
const MENU_HEIGHT: Pixels = px(320.);

type FontList = SelectState<SearchableVec<FontChoice>>;

#[derive(Clone)]
struct FontChoice {
    family: FontFamily,
    title: SharedString,
}

impl SelectItem for FontChoice {
    type Value = FontFamily;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &FontFamily {
        &self.family
    }
}

/// The bundled families first, then the installed ones in the order given.
fn font_choices(installed: &[String]) -> Vec<FontFamily> {
    [FontFamily::Pro, FontFamily::Compact, FontFamily::Rounded]
        .into_iter()
        .chain(installed.iter().cloned().map(FontFamily::System))
        .collect()
}

fn choices_of(families: Vec<FontFamily>) -> Vec<FontChoice> {
    families
        .into_iter()
        .map(|family| FontChoice {
            title: family_title(&family, true).into(),
            family,
        })
        .collect()
}

fn family_title(family: &FontFamily, installed: bool) -> String {
    match family {
        FontFamily::Pro => fl!("font-pro"),
        FontFamily::Compact => fl!("font-compact"),
        FontFamily::Rounded => fl!("font-rounded"),
        FontFamily::System(name) if installed => name.clone(),
        FontFamily::System(name) => fl!("font-missing", family = name.clone()),
    }
}

pub struct FontPicked(pub FontFamily);

pub struct FontPicker {
    list: Entity<FontList>,
    families: Vec<FontFamily>,
    shown: Option<FontFamily>,
    is_disabled: bool,
    _on_pick: Subscription,
}

impl EventEmitter<FontPicked> for FontPicker {}

impl FontPicker {
    pub fn new(installed: &[String], window: &mut Window, cx: &mut Context<Self>) -> Self {
        let families = font_choices(installed);
        let is_searchable = families.len() > SEARCH_AFTER;
        let choices = SearchableVec::new(choices_of(families.clone()));
        let list =
            cx.new(|cx| SelectState::new(choices, None, window, cx).searchable(is_searchable));
        let on_pick = cx.subscribe(&list, |_, _, event: &SelectEvent<_>, cx| {
            if let SelectEvent::Confirm(Some(family)) = event {
                cx.emit(FontPicked(FontFamily::clone(family)));
            }
        });
        FontPicker {
            list,
            families,
            shown: None,
            is_disabled: false,
            _on_pick: on_pick,
        }
    }

    pub fn show(
        &mut self,
        family: Option<&FontFamily>,
        is_disabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if (self.shown.as_ref(), self.is_disabled) == (family, is_disabled) {
            return;
        }
        self.is_disabled = is_disabled;
        if self.shown.as_ref() != family {
            self.shown = family.cloned();
            let row = self.families.iter().position(|f| Some(f) == family);
            let row = row.map(|row| IndexPath::default().row(row));
            self.list
                .update(cx, |l, cx| l.set_selected_index(row, window, cx));
        }
        cx.notify();
    }
}

impl Render for FontPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let placeholder = match &self.shown {
            Some(family) => family_title(family, self.families.contains(family)),
            None => fl!("controls-slider-mixed"),
        };
        Select::new(&self.list)
            .id("font-family")
            .placeholder(placeholder)
            .search_placeholder(fl!("font-search"))
            .accessibility_label(fl!("font-family-a11y"))
            .menu_max_h(MENU_HEIGHT)
            .disabled(self.is_disabled)
            .w_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use gpui_component::{IndexPath, searchable_list::SearchableListDelegate as _};

    fn shown(list: &SearchableVec<FontChoice>) -> Vec<String> {
        (0..list.items_count(0))
            .filter_map(|row| list.item(IndexPath::default().row(row)))
            .map(|c| c.title.to_string())
            .collect()
    }

    // The select's search box hands its text to `perform_search`; typed characters cannot
    // reach that box in a headless window.
    #[gpui::test]
    fn searching_the_font_list_keeps_the_families_whose_name_holds_the_text(
        cx: &mut TestAppContext,
    ) {
        let installed: Vec<String> = ["Cantarell", "DejaVu Serif", "Noto Serif", "Fira Code"]
            .map(String::from)
            .to_vec();
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            let mut list = SearchableVec::new(choices_of(font_choices(&installed)));
            assert_eq!(shown(&list).len(), 7);

            drop(list.perform_search("serif", window, cx));
            assert_eq!(shown(&list), ["DejaVu Serif", "Noto Serif"]);

            drop(list.perform_search("FIRA", window, cx));
            assert_eq!(shown(&list), ["Fira Code"]);

            drop(list.perform_search("no such family", window, cx));
            assert!(shown(&list).is_empty());

            drop(list.perform_search("", window, cx));
            assert_eq!(shown(&list).len(), 7);
        });
    }

    #[test]
    fn the_bundled_families_come_before_the_installed_ones_in_their_given_order() {
        let installed = ["Cantarell".to_owned(), "DejaVu Serif".to_owned()];
        assert_eq!(
            font_choices(&installed),
            [
                FontFamily::Pro,
                FontFamily::Compact,
                FontFamily::Rounded,
                FontFamily::System("Cantarell".into()),
                FontFamily::System("DejaVu Serif".into()),
            ]
        );
        assert_eq!(font_choices(&[]).len(), 3);
    }

    #[test]
    fn a_family_that_is_not_installed_says_so_and_an_installed_one_is_its_name() {
        let gone = FontFamily::System("Gone Sans".into());
        assert_eq!(family_title(&gone, false), "Gone Sans (not installed)");
        assert_eq!(family_title(&gone, true), "Gone Sans");
        assert_eq!(family_title(&FontFamily::Compact, false), "Inter Tight");
    }
}
