use es_engine::player::Output;
use es_store::Paths;
use es_studio_ui::StudioWindow;
use es_studio_ui::keys::bind;
use es_studio_ui::window::MIN_SIZE;
use gpui::{
    App, AppContext, Bounds, WindowBounds, WindowDecorations, WindowOptions, point, px, size,
};
use gpui_component::{Root, TitleBar};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn main() {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: studio <recording folder>");
        std::process::exit(2);
    };
    if dir.as_os_str() == es_project::Worker::COMMAND {
        let ran = es_whisper::worker::run(std::io::stdin(), std::io::stdout());
        std::process::exit(i32::from(ran.is_err()));
    }
    let paths = match Paths::from_xdg() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("no settings folder: {error}");
            std::process::exit(1);
        }
    };
    gpui_platform::application()
        .with_assets(es_ui::assets::Assets)
        .run(move |cx: &mut App| {
            es_ui::init(cx);
            bind(cx, &BTreeMap::new());
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(0.), px(0.)),
                    size(px(1440.), px(900.)),
                ))),
                window_min_size: Some(MIN_SIZE),
                window_decorations: Some(WindowDecorations::Client),
                app_id: Some("es-studio-window".into()),
                ..TitleBar::window_options()
            };
            let opened = cx.open_window(options, |window, cx| {
                let studio =
                    cx.new(|cx| StudioWindow::open(dir, paths, Output::Speakers, window, cx));
                cx.new(|cx| Root::new(studio, window, cx))
            });
            if let Err(error) = opened {
                eprintln!("cannot open the Studio window: {error}");
                cx.quit();
            }
        });
}
