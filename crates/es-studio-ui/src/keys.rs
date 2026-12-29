use crate::window::StudioWindow;
use es_protocol::{CATALOGUE, Scope, Trigger};
use es_ui::keys::keystroke;
use gpui::{Action, App, Context, KeyBinding, KeyBindingContextPredicate, Window};
use std::collections::BTreeMap;
use std::rc::Rc;

pub const CONTEXT: &str = "StudioWindow";
pub(crate) const CHOICE: &str = "StudioChoice";
pub(crate) const PLACED: &str = "StudioChoice StudioPlaced";
pub(crate) const PIECES: &str = "StudioPieces";
pub(crate) const MARKERS: &str = "StudioMarkers";
pub(crate) const TRACKS: &str = "StudioTracks";
pub(crate) const PANEL: &str = "StudioPanel";
pub(crate) const PIECES_ALONG: &str = "StudioPieces StudioAlong";
pub(crate) const MARKERS_ALONG: &str = "StudioMarkers StudioAlong";
pub(crate) const TRACKS_DOWN: &str = "StudioTracks StudioDown";
const ALONG: &str = "StudioAlong";
const DOWN: &str = "StudioDown";
const ANY_LANE: &str = "StudioPieces || StudioMarkers || StudioTracks";
const NOT_IN_A_FIELD: &str = "StudioWindow && !Input";
const NOT_IN_A_PANEL: &str = "StudioWindow && !StudioPanel && !Input";
const NOT_ON_THE_PLACED: &str = "StudioWindow && !StudioPlaced && !StudioPanel && !Input";
const NOT_ON_A_CHOICE: &str = "StudioWindow && !StudioChoice && !StudioPanel && !Input";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    PlayOrPause,
    Pause,
    PlayFaster,
    BackFive,
    BackOne,
    ForwardOne,
    PreviousFrame,
    NextFrame,
    Start,
    End,
    Undo,
    Redo,
    Save,
    ToggleInspector,
    StepBack,
    Split,
    ToggleSplitTool,
    DeleteClips,
    SelectAll,
    ToggleSnapping,
    ZoomIn,
    ZoomOut,
    Fit,
    NextClip,
    PreviousClip,
    MoveClipEarlier,
    MoveClipLater,
    ClipMenu,
    RangeStart,
    RangeEnd,
    ClearRange,
    Marker,
    AddZoom,
    AddBlur,
    AddHighlight,
    AddMenu,
    Duplicate,
    Rename,
    FindWords,
    Crop,
    PreviousEdit,
    NextEdit,
    Export,
    StartExport,
    CopyFrame,
    ToggleTimeline,
    NextStop,
    PreviousStop,
    NextPart,
    PreviousPart,
    Close,
}

impl Command {
    fn repeats(self) -> bool {
        matches!(
            self,
            Self::BackFive
                | Self::BackOne
                | Self::ForwardOne
                | Self::PreviousFrame
                | Self::NextFrame
                | Self::PreviousEdit
                | Self::NextEdit
                | Self::Undo
                | Self::Redo
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::NextClip
                | Self::PreviousClip
                | Self::MoveClipEarlier
                | Self::MoveClipLater
                | Self::NextStop
                | Self::PreviousStop
                | Self::NextPart
                | Self::PreviousPart
        )
    }

    pub(crate) fn waits_for_the_crop(self) -> bool {
        matches!(
            self,
            Self::Undo
                | Self::Redo
                | Self::Split
                | Self::DeleteClips
                | Self::MoveClipEarlier
                | Self::MoveClipLater
                | Self::AddZoom
                | Self::AddBlur
                | Self::AddHighlight
                | Self::Duplicate
                | Self::Rename
                | Self::Marker
                | Self::Export
        )
    }

    /// A key that types, or edits what is typed, is left to the text field that has it.
    fn context(self, key: &str) -> &'static str {
        match self {
            Self::PreviousFrame | Self::NextFrame | Self::PreviousEdit | Self::NextEdit => {
                NOT_ON_A_CHOICE
            }
            Self::BackOne | Self::ForwardOne => NOT_ON_THE_PLACED,
            Self::MoveClipEarlier | Self::MoveClipLater => PIECES,
            Self::NextClip | Self::PreviousClip if matches!(key, "up" | "down") => DOWN,
            Self::NextClip | Self::PreviousClip => ALONG,
            Self::ClipMenu | Self::NextStop | Self::PreviousStop => ANY_LANE,
            Self::StartExport => PANEL,
            Self::Export
            | Self::Undo
            | Self::Redo
            | Self::Save
            | Self::ToggleInspector
            | Self::ToggleTimeline
            | Self::FindWords
            | Self::NextPart
            | Self::PreviousPart
            | Self::Close => match is_typed(key) {
                true => NOT_IN_A_FIELD,
                false => CONTEXT,
            },
            Self::StepBack => CONTEXT,
            _ => NOT_IN_A_PANEL,
        }
    }
}

fn is_typed(key: &str) -> bool {
    let is_held = ["ctrl-", "alt-", "super-"].iter().any(|m| key.contains(m));
    let name = key.rsplit('-').next().unwrap_or(key);
    let is_function_key = name.len() > 1 && name.starts_with('f');
    !(is_held || is_function_key)
}

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = easyshot_studio, no_json)]
pub struct Run(pub Command);

pub fn command_for(id: &str) -> Option<Command> {
    Some(match id {
        "video-play" => Command::PlayOrPause,
        "video-pause" => Command::Pause,
        "video-play-faster" => Command::PlayFaster,
        "video-back-five" => Command::BackFive,
        "video-back-one" => Command::BackOne,
        "video-forward-one" => Command::ForwardOne,
        "video-previous-frame" => Command::PreviousFrame,
        "video-next-frame" => Command::NextFrame,
        "video-start" => Command::Start,
        "video-end" => Command::End,
        "video-undo" => Command::Undo,
        "video-redo" => Command::Redo,
        "video-save" => Command::Save,
        "video-inspector" => Command::ToggleInspector,
        "video-cut" | "video-cut-also" => Command::Split,
        "video-split-tool" => Command::ToggleSplitTool,
        "video-delete" => Command::DeleteClips,
        "video-select-all" => Command::SelectAll,
        "video-snapping" => Command::ToggleSnapping,
        "video-zoom-in" => Command::ZoomIn,
        "video-zoom-out" => Command::ZoomOut,
        "video-fit" | "video-fit-also" => Command::Fit,
        "video-move-earlier" => Command::MoveClipEarlier,
        "video-move-later" => Command::MoveClipLater,
        "video-in" => Command::RangeStart,
        "video-out" => Command::RangeEnd,
        "video-clear-range" => Command::ClearRange,
        "video-marker" => Command::Marker,
        "video-add-zoom" => Command::AddZoom,
        "video-add-blur" => Command::AddBlur,
        "video-add-highlight" => Command::AddHighlight,
        "video-add-menu" => Command::AddMenu,
        "video-duplicate" => Command::Duplicate,
        "video-rename" => Command::Rename,
        "video-find-words" => Command::FindWords,
        "video-crop" => Command::Crop,
        "video-previous-edit" => Command::PreviousEdit,
        "video-next-edit" => Command::NextEdit,
        "video-export" => Command::Export,
        "video-copy-frame" => Command::CopyFrame,
        "video-timeline" => Command::ToggleTimeline,
        "video-next-part" => Command::NextPart,
        "video-previous-part" => Command::PreviousPart,
        "video-close" => Command::Close,
        _ => return None,
    })
}

/// Before the catalogue's keys, so that one the user chose wins.
pub const EXTRAS: &[(&str, Command)] = &[
    ("escape", Command::StepBack),
    ("tab", Command::NextStop),
    ("shift-tab", Command::PreviousStop),
    ("right", Command::NextClip),
    ("left", Command::PreviousClip),
    ("down", Command::NextClip),
    ("up", Command::PreviousClip),
    ("menu", Command::ClipMenu),
    ("shift-f10", Command::ClipMenu),
    ("enter", Command::StartExport),
];

pub fn bindings(overrides: &BTreeMap<String, String>) -> Vec<(String, Command)> {
    let catalogue = CATALOGUE.iter().filter(|e| e.scope == Scope::Editor);
    let mut catalogue: Vec<_> = catalogue.collect();
    // The last binding of a command is the one that menus and tooltips name.
    catalogue.sort_by_key(|e| !e.id.ends_with("-also"));
    let chosen = catalogue.into_iter().filter_map(|entry| {
        let command = command_for(entry.id)?;
        let trigger = overrides.get(entry.id).map(String::as_str);
        let trigger = Trigger::parse(trigger.or(entry.default_trigger)?).ok()?;
        Some((keystroke(&trigger)?, command))
    });
    let extras = EXTRAS.iter();
    extras
        .map(|(key, command)| ((*key).to_owned(), *command))
        .chain(chosen)
        .collect()
}

/// Can run again when the overrides change, so it replaces only its own bindings.
pub fn bind(cx: &mut App, overrides: &BTreeMap<String, String>) {
    let ours: Vec<KeyBinding> = bindings(overrides)
        .into_iter()
        .filter_map(|(key, command)| {
            let context = KeyBindingContextPredicate::parse(command.context(&key)).ok();
            let run = Box::new(Run(command));
            KeyBinding::load(&key, run, context.map(Rc::new), false, None, cx).ok()
        })
        .collect();
    let kept: Vec<KeyBinding> = cx
        .key_bindings()
        .borrow()
        .bindings()
        .filter(|b| !b.action().as_any().is::<Run>())
        .cloned()
        .collect();
    cx.clear_key_bindings();
    cx.bind_keys(kept.into_iter().chain(ours));
}

impl StudioWindow {
    /// `false` when the key must go on to whatever has the focus, as it does while a question is open.
    pub(crate) fn on_key(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_asking() {
            if command == Command::StepBack {
                self.answer(crate::window::Answer::Cancel, cx);
                return true;
            }
            return false;
        }
        if command == Command::StartExport {
            return self
                .export()
                .clone()
                .update(cx, |export, cx| export.on_enter(window, cx));
        }
        if self.timeline().read(cx).keeps_keys(command) {
            return true;
        }
        if let Command::NextStop | Command::PreviousStop = command {
            return self.go_to_track(command, window, cx);
        }
        let repeat = self.held.replace(command) == Some(command);
        if !repeat || command.repeats() {
            self.run(command, window, cx);
        }
        true
    }
}
