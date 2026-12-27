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
    let mut args = RouteArgs::default();
    args.0
        .insert(PATH_ARG.to_owned(), ArgValue::Str(target.to_owned()));
    Route::parse("open", &args).map_err(|e| anyhow!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(args: &[&str]) -> Result<Request> {
        let cli = Cli::try_parse_from(std::iter::once("easyshot").chain(args.iter().copied()))
            .map_err(|e| anyhow!("{e}"))?;
        cli.request()
    }

    fn route(args: &[&str]) -> Route {
        match request(args).unwrap_or_else(|e| panic!("{args:?}: {e}")) {
            Request::Route(r) => r,
            other => panic!("not a route: {other:?}"),
        }
    }

    #[test]
    fn every_catalogue_snippet_command_parses_back_to_its_route() {
        for entry in es_protocol::CATALOGUE {
            let es_protocol::Target::Route(expected) = &entry.target else {
                continue;
            };
            if matches!(expected, Route::Open(_)) {
                continue;
            }
            let args = expected.command_args();
            assert_eq!(&route(&args), expected, "{}: {args:?}", entry.id);
        }
    }

    #[test]
    fn every_subcommand_maps_to_its_route() {
        let table: &[(&[&str], Route)] = &[
            (&["capture", "region"], Route::CaptureRegion),
            (&["capture", "fullscreen"], Route::CaptureFullscreen),
            (&["capture", "window"], Route::CaptureWindow),
            (&["capture", "previous"], Route::CapturePrevious),
            (&["capture", "timed"], Route::CaptureTimed),
            (&["capture", "region", "--timed"], Route::CaptureTimed),
            (
                &["capture", "region", "--timed", "5"],
                Route::timed(TimedMode::Region, Some(5)),
            ),
            (
                &["capture", "window", "--timed"],
                Route::timed(TimedMode::Window, None),
            ),
            (
                &["capture", "fullscreen", "--timed", "10"],
                Route::timed(TimedMode::Fullscreen, Some(10)),
            ),
            (
                &["capture", "timed", "--timed", "3"],
                Route::timed(TimedMode::Region, Some(3)),
            ),
            (&["capture", "scroll"], Route::CaptureScroll),
            (
                &["capture", "scroll", "--window"],
                Route::CaptureScrollWindow,
            ),
            (&["capture", "region", "--copy"], Route::CaptureRegionCopy),
            (&["capture", "region", "--save"], Route::CaptureRegionSave),
            (
                &["capture", "region", "--annotate"],
                Route::CaptureRegionAnnotate,
            ),
            (&["capture", "region", "--pin"], Route::CaptureRegionPin),
            (&["ocr"], Route::Ocr),
            (&["ocr", "--single-line"], Route::OcrSingleLine),
            (&["color-picker"], Route::ColorPicker),
            (&["record"], Route::Record),
            (&["record", "area"], Route::RecordArea),
            (&["record", "stop"], Route::RecordStop),
            (&["record", "pause"], Route::RecordPause),
            (&["record", "restart"], Route::RecordRestart),
            (&["record", "discard"], Route::RecordDiscard),
            (&["capture-bar"], Route::CaptureBar),
            (&["gallery"], Route::Gallery),
            (&["settings"], Route::Settings(None)),
            (
                &["settings", "shortcuts"],
                Route::Settings(Some(SettingsPage::Shortcuts)),
            ),
            (&["edit-clipboard"], Route::EditClipboard),
            (&["deck", "toggle"], Route::DeckToggle),
            (&["deck", "save-all"], Route::DeckSaveAll),
            (&["deck", "close-all"], Route::DeckCloseAll),
            (&["restore-last"], Route::RestoreLast),
            (&["pin-last"], Route::PinLast),
            (&["unpin-all"], Route::UnpinAll),
            (&["quit"], Route::Quit),
        ];
        for (args, expected) in table {
            assert_eq!(&route(args), expected, "{args:?}");
        }
    }

    #[test]
    fn a_bare_easyshot_opens_home_and_help_still_prints() {
        assert_eq!(route(&[]), Route::Home);
        assert!(Route::Home.command_args().is_empty());
        let help = Cli::try_parse_from(["easyshot", "--help"]).unwrap_err();
        assert_eq!(help.kind(), clap::error::ErrorKind::DisplayHelp);
        assert!(request(&["bogus"]).is_err());
    }

    fn launcher_entry() -> (&'static str, Vec<&'static str>) {
        let entry = include_str!("../../../packaging/data/app.desktop.in");
        let exec = entry
            .lines()
            .find_map(|l| l.strip_prefix("Exec="))
            .expect("an Exec line");
        let mut words = exec.split_whitespace();
        let program = words.next().expect("a program");
        (program, words.collect())
    }

    #[test]
    fn the_launcher_entry_opens_home() {
        let (program, args) = launcher_entry();
        assert_eq!(program, "easyshot");
        let args: Vec<&str> = args.into_iter().filter(|a| !a.starts_with('%')).collect();
        assert_eq!(route(&args), Route::Home);
    }

    #[test]
    fn the_launcher_entry_takes_one_file_and_lists_images_and_videos() {
        let (_, args) = launcher_entry();
        assert_eq!(args, ["open", "%f"]);
        let entry = include_str!("../../../packaging/data/app.desktop.in");
        let mimes = entry
            .lines()
            .find_map(|l| l.strip_prefix("MimeType="))
            .expect("a MimeType line");
        for mime in [
            "image/png",
            "image/jpeg",
            "video/mp4",
            "video/webm",
            "video/x-matroska",
            "video/quicktime",
        ] {
            assert!(mimes.split(';').any(|m| m == mime), "{mime}");
        }
    }

    #[test]
    fn every_settings_page_is_reachable() {
        for page in SettingsPage::ALL {
            assert_eq!(
                route(&["settings", page.as_str()]),
                Route::Settings(Some(page))
            );
        }
        assert!(request(&["settings", "nope"]).is_err());
    }

    #[test]
    fn action_flags_belong_to_region_and_exclude_each_other() {
        assert!(request(&["capture", "fullscreen", "--copy"]).is_err());
        assert!(request(&["capture", "region", "--copy", "--pin"]).is_err());
        assert!(request(&["capture", "region", "--save", "--annotate"]).is_err());
        assert!(request(&["capture", "bogus"]).is_err());
        assert!(request(&["record", "bogus"]).is_err());
    }

    #[test]
    fn timed_belongs_to_region_window_and_fullscreen_with_one_to_sixty_seconds() {
        for bad in [
            &["capture", "previous", "--timed"][..],
            &["capture", "scroll", "--timed", "3"],
            &["capture", "region", "--timed", "0"],
            &["capture", "window", "--timed", "61"],
            &["capture", "region", "--timed", "3", "--copy"],
        ] {
            assert!(request(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn open_takes_an_image_or_an_allowed_url() {
        assert_eq!(route(&["open", "easyshot://ocr"]), Route::Ocr);
        assert_eq!(route(&["open", "easyshot://home"]), Route::Home);
        assert_eq!(
            route(&["open", "easyshot://settings"]),
            Route::Settings(None)
        );
        for denied in [
            "easyshot://quit",
            "easyshot://settings/general",
            "easyshot://capture/region?copy=1",
            "easyshot://capture/region#x",
            "easyshot://user@capture/region",
            "easyshot://capture/previous",
            "https://capture/region",
            "file:///etc/passwd",
        ] {
            assert!(request(&["open", denied]).is_err(), "{denied}");
        }
        assert!(request(&["open", "/definitely/not/here.png"]).is_err());
    }

    #[test]
    fn open_canonicalises_an_image_path() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G', 0]).unwrap();
        let sneaky = dir.path().join(".").join("a.png");
        assert_eq!(
            route(&["open", sneaky.to_str().unwrap()]),
            Route::Open(png.canonicalize().unwrap())
        );
        let text = dir.path().join("a.txt");
        std::fs::write(&text, b"hi").unwrap();
        assert!(request(&["open", text.to_str().unwrap()]).is_err());
    }

    #[test]
    fn doctor_and_daemon_are_not_routes() {
        assert_eq!(
            request(&["doctor", "--json", "--bundle"]).unwrap(),
            Request::Doctor {
                json: true,
                raw: false,
                bundle: true
            }
        );
        assert_eq!(
            request(&["doctor", "--raw"]).unwrap(),
            Request::Doctor {
                json: false,
                raw: true,
                bundle: false
            }
        );
        assert!(request(&["doctor", "--raw", "--json"]).is_err());
        assert_eq!(request(&["daemon"]).unwrap(), Request::Daemon);
    }

    #[test]
    fn the_command_a_transcription_starts_exists_and_is_not_in_the_help() {
        let name = es_project::Worker::COMMAND;
        assert_eq!(request(&[name]).unwrap(), Request::TranscribeWorker);
        let help = <Cli as clap::CommandFactory>::command().render_long_help();
        assert!(!help.to_string().contains(name));
    }

    #[test]
    fn completions_are_not_routes() {
        for shell in [
            clap_complete::Shell::Bash,
            clap_complete::Shell::Zsh,
            clap_complete::Shell::Fish,
        ] {
            assert_eq!(
                request(&["completions", &shell.to_string()]).unwrap(),
                Request::Completions(shell)
            );
        }
    }
}
