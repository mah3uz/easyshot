use crate::timing::{self, FRAME_SAMPLES, Sound, Token};
use crate::{Segment, Transcript};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use whisper_rs::{
    DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext,
    WhisperContextParameters, WhisperState,
};

pub const SAMPLE_RATE: usize = FRAME_SAMPLES * 100;

const DEFAULT_THREADS: usize = 8;
const MODEL_MAGIC: i32 = 0x6767_6d6c;
const ENGLISH: &str = "en";
const UNSPACED: [&str; 6] = ["zh", "ja", "th", "lo", "my", "yue"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    pub model: PathBuf,
    /// A code such as `en`; none lets the model tell from the first 30 seconds.
    pub language: Option<String>,
    pub words: Vec<String>,
    pub threads: Option<NonZero<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum EngineError {
    #[error("the sound can't be used: {0}")]
    Sound(String),
    #[error("the speech model can't be used: {0}")]
    Model(String),
    #[error("the speech model does not know the language {0:?}")]
    Language(String),
    #[error("this processor lacks AVX2, which speech recognition needs")]
    Processor,
    #[error("speech recognition failed: {0}")]
    Failed(String),
    #[error("the request can't be read: {0}")]
    Request(String),
}

struct Model {
    preset: DtwModelPreset,
    multilingual: bool,
}

/// The alignment reads fixed parts of the network, which differ by model, so an unknown one is refused.
fn identify(path: &Path) -> Result<Model, EngineError> {
    let unreadable = |e: std::io::Error| EngineError::Model(e.to_string());
    let mut header = [0; 48];
    let mut file = File::open(path).map_err(unreadable)?;
    file.read_exact(&mut header).map_err(unreadable)?;
    let field = |i: usize| {
        let at = i * 4;
        i32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    if field(0) != MODEL_MAGIC {
        return Err(EngineError::Model("it is not a ggml model".into()));
    }
    let (vocabulary, listening, writing) = (field(1), field(5), field(9));
    let preset = match (vocabulary, listening, writing) {
        (51_864, 4, 4) => DtwModelPreset::TinyEn,
        (51_865, 4, 4) => DtwModelPreset::Tiny,
        (51_864, 6, 6) => DtwModelPreset::BaseEn,
        (51_865, 6, 6) => DtwModelPreset::Base,
        (51_864, 12, 12) => DtwModelPreset::SmallEn,
        (51_865, 12, 12) => DtwModelPreset::Small,
        (51_864, 24, 24) => DtwModelPreset::MediumEn,
        (51_865, 24, 24) => DtwModelPreset::Medium,
        (51_866, 32, 32) => DtwModelPreset::LargeV3,
        (51_866, 32, 4) => DtwModelPreset::LargeV3Turbo,
        _ => {
            return Err(EngineError::Model(format!(
                "its size is not supported ({vocabulary} tokens, {listening}+{writing} layers)"
            )));
        }
    };
    Ok(Model {
        preset,
        multilingual: vocabulary > 51_864,
    })
}

fn choose_language<'a>(
    model: &Model,
    wanted: Option<&'a str>,
) -> Result<Option<&'a str>, EngineError> {
    match wanted {
        None if model.multilingual => Ok(None),
        None | Some(ENGLISH) => Ok(Some(ENGLISH)),
        Some(code)
            if model.multilingual
                && !code.contains('\0')
                && whisper_rs::get_lang_id(code).is_some() =>
        {
            Ok(Some(code))
        }
        Some(code) => Err(EngineError::Language(code.to_owned())),
    }
}

fn prompt(words: &[String]) -> Option<String> {
    let words: Vec<String> = words
        .iter()
        .map(|w| w.replace(|c: char| c.is_control(), " ").trim().to_owned())
        .filter(|w| !w.is_empty())
        .collect();
    (!words.is_empty()).then(|| format!("Names: {}.", words.join(", ")))
}

fn thread_count(wanted: Option<NonZero<usize>>) -> i32 {
    let available = std::thread::available_parallelism().map_or(1, NonZero::get);
    let wanted = wanted.map_or(num_cpus::get_physical().min(DEFAULT_THREADS), NonZero::get);
    i32::try_from(wanted.min(available)).unwrap_or(1)
}

pub fn processor_is_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("fma")
        && std::is_x86_feature_detected!("f16c")
        && std::is_x86_feature_detected!("bmi2");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

/// `samples` are mono at [`SAMPLE_RATE`]. Blocks for as long as it takes, and only ending the process stops it.
pub fn transcribe(
    samples: &[f32],
    options: &Options,
    mut on_progress: impl FnMut(u8) + 'static,
) -> Result<Transcript, EngineError> {
    if !processor_is_supported() {
        return Err(EngineError::Processor);
    }
    if samples.is_empty() {
        return Err(EngineError::Sound("it is empty".into()));
    }
    if i32::try_from(samples.len()).is_err() {
        return Err(EngineError::Sound("it is too long".into()));
    }
    if samples.iter().any(|s| !s.is_finite()) {
        return Err(EngineError::Sound(
            "it holds values that are no sound".into(),
        ));
    }
    let model = identify(&options.model)?;
    let language = choose_language(&model, options.language.as_deref())?;

    whisper_rs::install_logging_hooks();
    let mut context = WhisperContextParameters::default();
    context.use_gpu(false);
    // Flash attention keeps no record of what the alignment reads.
    context.flash_attn(false);
    context.dtw_parameters(DtwParameters {
        mode: DtwMode::ModelPreset {
            model_preset: model.preset,
        },
        ..Default::default()
    });
    let failed = |e: whisper_rs::WhisperError| EngineError::Failed(e.to_string());
    let context = WhisperContext::new_with_params(&options.model, context)
        .map_err(|e| EngineError::Model(e.to_string()))?;
    let mut state = context.create_state().map_err(failed)?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(thread_count(options.threads));
    params.set_language(language);
    params.set_token_timestamps(true);
    params.set_no_context(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    if let Some(prompt) = prompt(&options.words) {
        params.set_initial_prompt(&prompt);
    }
    params.set_progress_callback_safe(move |percent: i32| on_progress(percent.clamp(0, 100) as u8));
    state.full(params, samples).map_err(failed)?;

    let language = match language {
        Some(code) => code,
        None => whisper_rs::get_lang_str(state.full_lang_id_from_state()).unwrap_or(ENGLISH),
    };
    Ok(Transcript {
        language: language.to_owned(),
        segments: read_segments(&context, &state, samples, !UNSPACED.contains(&language))?,
    })
}

fn read_segments(
    context: &WhisperContext,
    state: &WhisperState,
    samples: &[f32],
    spaced: bool,
) -> Result<Vec<Segment>, EngineError> {
    let mut segments = Vec::new();
    for segment in state.as_iter() {
        let mut tokens = Vec::new();
        for token in (0..segment.n_tokens()).filter_map(|i| segment.get_token(i)) {
            if token.token_id() >= context.token_eot() {
                continue;
            }
            let data = token.token_data();
            tokens.push(Token {
                text: token
                    .to_bytes()
                    .map_err(|e| EngineError::Failed(e.to_string()))?
                    .to_vec(),
                aligned: usize::try_from(data.t_dtw).ok(),
                guessed: usize::try_from(data.t0).unwrap_or(0),
                probability: data.p,
            });
        }
        segments.push(tokens);
    }
    Ok(timing::segments(&segments, &Sound::new(samples), spaced))
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
