use anyhow::{Result, anyhow, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_complete::engine::ArgValueCompleter;
use es_protocol::{
    ArgValue, DAYS_ARG, PATH_ARG, Route, RouteArgs, SettingsPage, TITLE_ARG, TimedMode,
};

#[derive(Parser, Debug)]
#[command(
    name = "easyshot",
    version,
    about = "Screenshot, annotation and screen recording",
    after_help = "With no command, opens the Home window: the media gallery and settings."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Take a screenshot
    Capture(CaptureArgs),
    /// Recognise text in a region
    Ocr {
        /// Read one line and copy it without line breaks
        #[arg(long)]
        single_line: bool,
    },
    /// Pick a colour from the screen
    ColorPicker,
    /// Record the screen
    Record { action: Option<RecordAction> },
    /// Show or hide the capture bar
    CaptureBar,
    /// Open the gallery
    Gallery,
    /// Open settings, optionally on one page
    Settings {
        #[arg(value_parser = PageParser)]
        page: Option<SettingsPage>,
    },
    /// Open an image in the editor or a video in the trim viewer, or handle an easyshot:// URL;
    /// with nothing, open the Home window
    Open {
        #[arg(add = ArgValueCompleter::new(crate::complete::open_target))]
        target: Option<String>,
    },
    /// Open Easy Studio, the video editor, on a video or a recording folder; with nothing, open its
    /// start window
    Studio(StudioArgs),
    /// Upload an image, a video or a recording and print its share link
    Share {
        #[arg(add = ArgValueCompleter::new(crate::complete::share_target))]
        file: String,
        /// How many days the link lasts; without it, the sharing setting
        #[arg(long, value_name = "DAYS", value_parser = clap::builder::TypedValueParser::try_map(clap::builder::PossibleValuesParser::new(["1", "3", "7"]), |d| d.parse::<u8>()))]
        days: Option<u8>,
        /// A title shown on the share page
        #[arg(long)]
        title: Option<String>,
    },
    /// Edit the image on the clipboard
    EditClipboard,
    /// Act on the deck
    Deck { action: DeckAction },
    /// Reopen the last capture
    RestoreLast,
    /// Pin the last capture
    PinLast,
    /// Close every pin
    UnpinAll,
    /// Quit the running daemon
    Quit,
    /// Report what this machine supports and which providers were chosen
    Doctor {
        /// Machine-readable output
        #[arg(long, conflicts_with = "raw")]
        json: bool,
        /// The full report: rejected providers, Wayland globals, portals and tool versions
        #[arg(long)]
        raw: bool,
        /// Write a tarball of the report and the logs
        #[arg(long)]
        bundle: bool,
    },
    /// Commands for AI agents and scripts
    Agent(crate::agent::AgentArgs),
    /// The same as `agent`
    // A clap alias is left out of completion whenever its command's own name is offered.
    Ai(crate::agent::AgentArgs),
    /// Run the daemon
    Daemon,
    #[command(hide = true)]
    TranscribeWorker,
    /// Print a shell completion script
    Completions { shell: clap_complete::Shell },
}

#[derive(Args, Debug)]
pub struct StudioArgs {
    /// A video, or a recording folder ending in .easyshotrec
    #[arg(add = ArgValueCompleter::new(crate::complete::studio_target))]
    pub file: Option<String>,
}

/// The whole command line of the binary started under the name `estudio`.
#[derive(Parser, Debug)]
#[command(
    name = ESTUDIO,
    version,
    about = "Easy Studio: edit a video or a screen recording",
    after_help = "With no file, opens the start window: your latest videos, and recording the screen."
)]
pub struct Estudio {
    #[command(flatten)]
    pub studio: StudioArgs,
}

pub const ESTUDIO: &str = "estudio";

pub fn is_estudio(program: Option<&std::ffi::OsStr>) -> bool {
    program.and_then(|p| std::path::Path::new(p).file_name()) == Some(ESTUDIO.as_ref())
}

impl From<Estudio> for Cli {
    fn from(estudio: Estudio) -> Cli {
        Cli {
            command: Some(Command::Studio(estudio.studio)),
        }
    }
}

#[derive(Args, Debug)]
pub struct CaptureArgs {
    pub mode: CaptureMode,
    /// Copy the region to the clipboard
    #[arg(long, conflicts_with_all = ["save", "annotate", "pin"])]
    pub copy: bool,
    /// Save the region to the library
    #[arg(long, conflicts_with_all = ["annotate", "pin"])]
    pub save: bool,
    /// Open the region in the editor
    #[arg(long, conflicts_with = "pin")]
    pub annotate: bool,
    /// Pin the region on screen
    #[arg(long)]
    pub pin: bool,
    /// Pick the window to scroll instead of drawing an area
    #[arg(long, conflicts_with_all = ["copy", "save", "annotate", "pin", "timed"])]
    pub window: bool,
    /// Count down N seconds after you pick, then capture; without N, the self-timer setting
    #[arg(
        long,
        value_name = "N",
        num_args = 0..=1,
        value_parser = clap::value_parser!(u32).range(1..=i64::from(es_protocol::MAX_TIMED_SECONDS)),
        conflicts_with_all = ["copy", "save", "annotate", "pin"]
    )]
    pub timed: Option<Option<u32>>,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    Region,
    Fullscreen,
    Window,
    Previous,
    Timed,
    Scroll,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordAction {
    Area,
    Stop,
    Pause,
    Restart,
    Discard,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckAction {
    Toggle,
    SaveAll,
    CloseAll,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Route(Route),
    Doctor { json: bool, raw: bool, bundle: bool },
    Agent(crate::agent::AgentCall),
    Skill(crate::agent::SkillCall),
    Annotate(crate::agent::AnnotateCall),
    Studio(crate::agent::StudioCall),
    AgentMcp,
    Daemon,
    TranscribeWorker,
    Completions(clap_complete::Shell),
}

#[derive(Clone)]
struct PageParser;

impl clap::builder::TypedValueParser for PageParser {
    type Value = SettingsPage;

    fn parse_ref(
        &self,
        cmd: &clap::Command,
        _arg: Option<&clap::Arg>,
        value: &std::ffi::OsStr,
    ) -> std::result::Result<SettingsPage, clap::Error> {
        value
            .to_str()
            .and_then(SettingsPage::from_name)
            .ok_or_else(|| {
                let known: Vec<_> = SettingsPage::ALL.iter().map(|p| p.as_str()).collect();
                clap::Error::raw(
                    clap::error::ErrorKind::InvalidValue,
                    format!(
                        "unknown settings page, expected one of: {}\n",
                        known.join(", ")
                    ),
                )
                .with_cmd(cmd)
            })
    }

    fn possible_values(
        &self,
    ) -> Option<Box<dyn Iterator<Item = clap::builder::PossibleValue> + '_>> {
        Some(Box::new(
            SettingsPage::ALL
                .iter()
                .map(|p| clap::builder::PossibleValue::new(p.as_str())),
        ))
    }
}

impl Cli {
    pub fn request(&self) -> Result<Request> {
        let Some(command) = &self.command else {
            return Ok(Request::Route(Route::Home));
        };
        Ok(match command {
            Command::Capture(a) => Request::Route(capture_route(a)?),
            Command::Ocr { single_line } => Request::Route(if *single_line {
                Route::OcrSingleLine
            } else {
                Route::Ocr
            }),
            Command::ColorPicker => Request::Route(Route::ColorPicker),
            Command::Record { action } => Request::Route(match action {
                None => Route::Record,
                Some(RecordAction::Area) => Route::RecordArea,
                Some(RecordAction::Stop) => Route::RecordStop,
                Some(RecordAction::Pause) => Route::RecordPause,
                Some(RecordAction::Restart) => Route::RecordRestart,
                Some(RecordAction::Discard) => Route::RecordDiscard,
            }),
            Command::CaptureBar => Request::Route(Route::CaptureBar),
            Command::Gallery => Request::Route(Route::Gallery),
            Command::Settings { page } => Request::Route(Route::Settings(*page)),
            Command::Open {
                target: Some(target),
            } => Request::Route(open_route(target)?),
            Command::Open { target: None } => Request::Route(Route::Home),
            Command::Studio(StudioArgs { file }) => Request::Route(match file {
                Some(file) => path_route("studio", file)?,
                None => Route::Studio(None),
            }),
            Command::Share { file, days, title } => {
                Request::Route(share_route(file, *days, title.as_deref())?)
            }
            Command::EditClipboard => Request::Route(Route::EditClipboard),
            Command::Deck { action } => Request::Route(match action {
                DeckAction::Toggle => Route::DeckToggle,
                DeckAction::SaveAll => Route::DeckSaveAll,
                DeckAction::CloseAll => Route::DeckCloseAll,
            }),
            Command::RestoreLast => Request::Route(Route::RestoreLast),
            Command::PinLast => Request::Route(Route::PinLast),
            Command::UnpinAll => Request::Route(Route::UnpinAll),
            Command::Quit => Request::Route(Route::Quit),
            Command::Doctor { json, raw, bundle } => Request::Doctor {
                json: *json,
                raw: *raw,
                bundle: *bundle,
            },
            Command::Agent(args) | Command::Ai(args) => {
                if let Some(studio) = args.studio() {
                    return Ok(Request::Studio(studio));
                }
                match (args.skill(), args.annotate(), args.call()) {
                    (Some(skill), ..) => Request::Skill(skill),
                    (None, Some(annotate), _) => Request::Annotate(annotate),
                    (None, None, Some(call)) => Request::Agent(call),
                    (None, None, None) if args.is_mcp() => Request::AgentMcp,
                    (None, None, None) => bail!("unknown agent command"),
                }
            }
            Command::Daemon => Request::Daemon,
            Command::TranscribeWorker => Request::TranscribeWorker,
            Command::Completions { shell } => Request::Completions(*shell),
        })
    }
}

fn capture_route(a: &CaptureArgs) -> Result<Route> {
    if let Some(seconds) = a.timed {
        let mode = match a.mode {
            CaptureMode::Region | CaptureMode::Timed => TimedMode::Region,
            CaptureMode::Window => TimedMode::Window,
            CaptureMode::Fullscreen => TimedMode::Fullscreen,
            CaptureMode::Previous | CaptureMode::Scroll => {
                bail!("--timed applies to `capture region`, `window` and `fullscreen` only")
            }
        };
        return Ok(Route::timed(mode, seconds));
    }
    if a.window {
        return match a.mode {
            CaptureMode::Scroll => Ok(Route::CaptureScrollWindow),
            _ => bail!("--window applies to `capture scroll` only"),
        };
    }
    let variant = match (a.copy, a.save, a.annotate, a.pin) {
        (false, false, false, false) => None,
        (true, ..) => Some(Route::CaptureRegionCopy),
        (_, true, ..) => Some(Route::CaptureRegionSave),
        (_, _, true, _) => Some(Route::CaptureRegionAnnotate),
        _ => Some(Route::CaptureRegionPin),
    };
    match (a.mode, variant) {
        (CaptureMode::Region, Some(r)) => Ok(r),
        (_, Some(_)) => {
            bail!("--copy, --save, --annotate and --pin apply to `capture region` only")
        }
        (CaptureMode::Region, None) => Ok(Route::CaptureRegion),
        (CaptureMode::Fullscreen, None) => Ok(Route::CaptureFullscreen),
        (CaptureMode::Window, None) => Ok(Route::CaptureWindow),
        (CaptureMode::Previous, None) => Ok(Route::CapturePrevious),
        (CaptureMode::Timed, None) => Ok(Route::CaptureTimed),
        (CaptureMode::Scroll, None) => Ok(Route::CaptureScroll),
    }
}

fn share_route(file: &str, days: Option<u8>, title: Option<&str>) -> Result<Route> {
    let mut args = RouteArgs::default();
    args.0
        .insert(PATH_ARG.to_owned(), ArgValue::Str(file.to_owned()));
    if let Some(days) = days {
        args.0
            .insert(DAYS_ARG.to_owned(), ArgValue::Int(i64::from(days)));
    }
    if let Some(title) = title {
        args.0
            .insert(TITLE_ARG.to_owned(), ArgValue::Str(title.to_owned()));
    }
    Route::parse("share", &args).map_err(|e| anyhow!("{e}"))
}

fn open_route(target: &str) -> Result<Route> {
    if target.contains("://") {
        return Route::from_url(target).map_err(|e| anyhow!("{e}"));
    }
    path_route("open", target)
}

fn path_route(route: &str, path: &str) -> Result<Route> {
    let mut args = RouteArgs::default();
    args.0
        .insert(PATH_ARG.to_owned(), ArgValue::Str(path.to_owned()));
    Route::parse(route, &args).map_err(|e| anyhow!("{e}"))
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
