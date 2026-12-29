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
        (&["studio"], Route::Studio(None)),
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

fn started_as(program: &str, args: &[&str]) -> std::result::Result<Cli, clap::Error> {
    assert!(is_estudio(Some(program.as_ref())), "{program}");
    Estudio::try_parse_from(std::iter::once(program).chain(args.iter().copied())).map(Cli::from)
}

#[test]
fn only_the_name_estudio_starts_the_studio() {
    assert!(is_estudio(Some("estudio".as_ref())));
    assert!(is_estudio(Some("/usr/bin/estudio".as_ref())));
    for other in ["easyshot", "/opt/estudio/easyshot", "estudio.bak", ""] {
        assert!(!is_estudio(Some(other.as_ref())), "{other}");
    }
    assert!(!is_estudio(None));
}

#[test]
fn estudio_opens_what_easyshot_studio_opens() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("a b.mp4");
    std::fs::write(&video, b"\0\0\0\x18ftypmp42").unwrap();
    let path = video.to_str().unwrap();
    let expected = Route::Studio(Some(video.canonicalize().unwrap()));
    assert_eq!(route(&["studio", path]), expected);
    let as_estudio = |args: &[&str]| started_as("/usr/bin/estudio", args).unwrap().request();
    assert_eq!(as_estudio(&[path]).unwrap(), Request::Route(expected));
    assert_eq!(
        as_estudio(&[]).unwrap(),
        Request::Route(Route::Studio(None))
    );
    assert_eq!(
        as_estudio(&["daemon"]).unwrap_err().to_string(),
        request(&["studio", "daemon"]).unwrap_err().to_string(),
        "every word is a file, never an easyshot command"
    );
    assert!(started_as("estudio", &[path, path]).is_err());
}

#[test]
fn a_file_the_studio_cannot_open_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("a.png");
    std::fs::write(&png, [0x89, b'P', b'N', b'G', 0]).unwrap();
    let said = request(&["studio", png.to_str().unwrap()]).unwrap_err();
    assert!(
        said.to_string()
            .ends_with("not a video or a recording folder")
    );
    assert!(request(&["studio", "easyshot://home"]).is_err());
}

#[test]
fn estudio_has_its_own_help_and_easyshot_lists_studio() {
    let help = started_as("estudio", &["--help"]).unwrap_err();
    assert_eq!(help.kind(), clap::error::ErrorKind::DisplayHelp);
    let help = help.to_string();
    assert!(help.contains("Usage: estudio [FILE]"), "{help}");
    let all = <Cli as clap::CommandFactory>::command().render_help();
    assert!(all.to_string().contains("\n  studio "), "{all}");
}
