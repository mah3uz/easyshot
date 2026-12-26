#![allow(clippy::unwrap_used)]

mod client;
mod speech;
mod worker;

use es_whisper::engine::Options;
use es_whisper::worker::Request;
use std::path::{Path, PathBuf};

fn worker_program() -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let built = test.parent().and_then(Path::parent).unwrap();
    built.join("examples/worker")
}

fn request(sound: &Path, model: &Path) -> Request {
    Request {
        sound: sound.into(),
        options: Options {
            model: model.into(),
            language: Some("en".into()),
            ..Options::default()
        },
    }
}
