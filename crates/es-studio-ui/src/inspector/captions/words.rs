use super::job::Trouble;
use crate::export::bytes;
use crate::session::explain;
use crate::strings::fl;
use es_project::Error;
use es_whisper::client::Error as Worker;
use es_whisper::engine::EngineError;
use es_whisper::models;
use gpui::SharedString;

/// In the order of their names.
pub(super) const LANGUAGES: [&str; 38] = [
    "ar", "bn", "bg", "ca", "zh", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el", "he",
    "hi", "hu", "id", "it", "ja", "ko", "ms", "no", "fa", "pl", "pt", "ro", "ru", "sr", "sk", "es",
    "sv", "ta", "th", "tr", "uk", "vi",
];

pub(super) fn language(code: Option<&str>) -> SharedString {
    match code {
        Some(code) => fl!("studio-captions-language-name", code = code),
        None => fl!("studio-captions-automatic"),
    }
    .into()
}

pub(super) fn trouble(trouble: &Trouble) -> Option<SharedString> {
    Some(match trouble {
        Trouble::Stopped => return None,
        Trouble::Download(error) => download(error).into(),
        Trouble::Project(error) => project(error),
        Trouble::Thread(error) => failed(error.to_string()).into(),
        Trouble::NoWords => fl!("studio-captions-no-words").into(),
    })
}

fn failed(reason: String) -> String {
    fl!("studio-captions-failed", reason = reason)
}

fn download(error: &models::Error) -> String {
    use models::Error as Download;
    match error {
        Download::Offline(_) => fl!("studio-captions-offline"),
        Download::Server(_) => fl!("studio-captions-server"),
        Download::NoSpace { needed, free } => fl!(
            "studio-captions-no-space",
            needed = bytes(*needed),
            free = bytes(*free)
        ),
        Download::WrongHash => fl!("studio-captions-wrong-model"),
        Download::AlreadyDownloading => fl!("studio-captions-downloading-already"),
        Download::Cancelled | Download::Disk(_) => {
            fl!("studio-captions-not-kept", reason = error.to_string())
        }
    }
}

fn project(error: &Error) -> SharedString {
    match error {
        Error::NoSound(_) => fl!("studio-captions-no-sound"),
        Error::ToolMissing(tool) => fl!("studio-captions-needs", tool = (*tool)),
        Error::AlreadyTranscribing => fl!("studio-captions-listening-already"),
        Error::SourceChanged(_) => fl!("studio-captions-source-changed"),
        Error::AppReplaced => fl!("studio-captions-app-replaced"),
        Error::ModelMissing(_) => fl!("studio-captions-bad-model"),
        Error::Sound { problem, .. } => failed(problem.clone()),
        Error::Transcription(error) => match error {
            Worker::OutOfMemory => fl!("studio-captions-no-memory"),
            Worker::Engine(EngineError::Processor) => fl!("studio-captions-processor"),
            Worker::Engine(EngineError::Model(_)) => fl!("studio-captions-bad-model"),
            error => failed(error.to_string()),
        },
        error => return explain(error),
    }
    .into()
}
