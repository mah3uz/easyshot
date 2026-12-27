use es_model::studio::*;
use es_model::{Envelope, FormatKind, Migrated, migrate};
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../../tests/fixtures/formats/transcript/v1.json");
const NEWER: &str = include_str!("../../../../tests/fixtures/formats/transcript/newer.json");

fn fixture() -> Transcript {
    let file: Envelope<Transcript> = serde_json::from_str(FIXTURE).expect("parses");
    file.body
}

fn word(t: &mut Transcript, index: usize) -> &mut TranscriptWord {
    let segments = &mut t.sources[0].segments;
    segments
        .iter_mut()
        .flat_map(|s| &mut s.words)
        .nth(index)
        .expect("a word")
}

#[test]
fn the_v1_fixture_is_valid_and_is_written_back_unchanged() {
    let value: Value = serde_json::from_str(FIXTURE).unwrap();
    let kind = FormatKind::Transcript;
    let migrated = migrate(kind, 1, value.clone()).unwrap();
    assert_eq!(migrated, Migrated::Current(value));
    let transcript = fixture();
    assert_eq!(transcript.check(), Ok(()));
    let written = serde_json::to_string_pretty(&Envelope::new(kind, &transcript)).unwrap();
    assert_eq!(written, FIXTURE.trim_end());
}

#[test]
fn a_newer_transcript_is_read_only() {
    let value = serde_json::from_str(NEWER).unwrap();
    assert_eq!(
        migrate(FormatKind::Transcript, 99, value).unwrap(),
        Migrated::NewerReadOnly { version: 99 }
    );
}

#[test]
fn a_transcript_that_breaks_a_rule_is_refused() {
    type Break = fn(&mut Transcript);
    let broken: [(&str, Break); 14] = [
        ("Counter", |t| {
            t.next_word = serde_json::from_str("0").unwrap();
        }),
        ("Counter", |t| {
            t.next_word = serde_json::from_str("9007199254740992").unwrap();
        }),
        ("SourceTwice", |t| t.sources[1].source = t.sources[0].source),
        ("Duration", |t| t.sources[1].duration = Ticks::ZERO),
        ("IdTwice", |t| {
            t.sources[1].segments[0].words[0].id = WordId::from_number(1);
        }),
        ("IdNotGiven", |t| word(t, 2).id = WordId::from_number(9)),
        ("Time", |t| word(t, 0).start = Ticks(-1)),
        ("Time", |t| word(t, 1).end = word(t, 1).start),
        ("Time", |t| word(t, 2).end = Ticks(540_001)),
        ("Overlap", |t| word(t, 1).start = Ticks(50_399)),
        ("Overlap", |t| t.sources[0].segments.swap(0, 1)),
        ("Confidence", |t| word(t, 0).confidence = 1.01),
        ("Confidence", |t| word(t, 0).confidence = f32::NAN),
        ("HeardIsText", |t| word(t, 1).text = "easy".into()),
    ];
    for (i, (rule, break_it)) in broken.into_iter().enumerate() {
        let mut transcript = fixture();
        break_it(&mut transcript);
        let problem = format!("{:?}", transcript.check().unwrap_err());
        assert!(problem.starts_with(rule), "{i}: {problem}, not {rule}");
    }
}

#[test]
fn what_was_heard_is_kept_until_the_text_says_it_again() {
    let mut transcript = fixture();
    let word = word(&mut transcript, 0);
    word.correct("Start".into());
    word.correct("Launch".into());
    assert_eq!(
        (word.text.as_str(), word.heard.as_deref()),
        ("Launch", Some("Open"))
    );
    word.correct("Open".into());
    assert_eq!((word.text.as_str(), word.heard.as_deref()), ("Open", None));
    word.correct("Open".into());
    assert_eq!(word.heard, None);
}
