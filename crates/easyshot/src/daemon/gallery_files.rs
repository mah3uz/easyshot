use super::windows::Wiring;
use es_app::history::Bin;
use gpui::App;
use std::path::PathBuf;
use std::sync::Arc;

/// Where captures over the history limit go.
pub fn bin() -> Bin {
    Arc::new(|file| es_desktop::move_to_trash(file).map_err(|e| e.to_string()))
}

pub fn copy(_w: &Wiring, _files: &[PathBuf], _cx: &mut App) {}

pub fn save_copies(_w: &Wiring, _files: &[(PathBuf, String)], _cx: &mut App) {}
