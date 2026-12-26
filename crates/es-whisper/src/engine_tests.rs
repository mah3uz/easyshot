use super::*;
use std::io::Write;

fn model_file(
    magic: i32,
    vocabulary: i32,
    listening: i32,
    writing: i32,
) -> tempfile::NamedTempFile {
    let fields = [
        magic, vocabulary, 1500, 512, 8, listening, 448, 512, 8, writing, 80, 9,
    ];
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&fields.map(i32::to_le_bytes).concat())
        .unwrap();
    file
}

#[test]
fn a_model_whose_alignment_is_not_known_is_refused_before_it_loads() {
    let base = model_file(MODEL_MAGIC, 51_865, 6, 6);
    let model = identify(base.path()).unwrap();
    assert!(model.multilingual && matches!(model.preset, DtwModelPreset::Base));
    let english = model_file(MODEL_MAGIC, 51_864, 12, 12);
    let model = identify(english.path()).unwrap();
    assert!(!model.multilingual && matches!(model.preset, DtwModelPreset::SmallEn));

    for bad in [
        model_file(MODEL_MAGIC, 51_864, 12, 4),
        model_file(1, 51_865, 6, 6),
        tempfile::NamedTempFile::new().unwrap(),
    ] {
        assert!(matches!(identify(bad.path()), Err(EngineError::Model(_))));
    }
}

#[test]
fn a_language_the_model_can_not_hear_is_refused() {
    let model = |multilingual| Model {
        preset: DtwModelPreset::Base,
        multilingual,
    };
    assert_eq!(choose_language(&model(true), None), Ok(None));
    assert_eq!(choose_language(&model(true), Some("de")), Ok(Some("de")));
    assert_eq!(choose_language(&model(false), None), Ok(Some("en")));
    for (multilingual, code) in [(true, "xx"), (true, "e\0n"), (true, ""), (false, "de")] {
        assert_eq!(
            choose_language(&model(multilingual), Some(code)),
            Err(EngineError::Language(code.into()))
        );
    }
}

#[test]
fn the_word_list_becomes_one_line_the_model_can_take() {
    let list = |words: &[&str]| prompt(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    assert_eq!(list(&[]), None);
    assert_eq!(list(&[" ", "\0"]), None);
    assert_eq!(
        list(&["Verloc", " Phron\0sie\n", ""]).as_deref(),
        Some("Names: Verloc, Phron sie.")
    );
}

#[test]
fn sound_that_is_no_sound_is_refused() {
    for samples in [&[][..], &[0.0, f32::NAN], &[f32::INFINITY]] {
        let result = transcribe(samples, &Options::default(), |_| {});
        assert!(matches!(result, Err(EngineError::Sound(_))), "{result:?}");
    }
}

/// A build tuned to the machine that made it dies with an illegal instruction on an older one.
#[cfg(target_arch = "x86_64")]
#[test]
fn whisper_is_built_for_every_processor_with_avx2_and_not_for_this_one() {
    let built = whisper_rs::print_system_info();
    for used in ["AVX2 = 1", "FMA = 1", "F16C = 1", "BMI2 = 1"] {
        assert!(built.contains(used), "{used}: {built}");
    }
    assert!(
        !built.contains("AVX512") && !built.contains("AVX_VNNI"),
        "{built}"
    );
}
