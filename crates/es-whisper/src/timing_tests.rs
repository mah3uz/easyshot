use super::*;

/// Sound of `frames` frames that is loud in `loud` and at `floor` elsewhere.
fn sound(frames: usize, floor: f32, loud: &[std::ops::Range<usize>]) -> Sound {
    let samples: Vec<f32> = (0..frames * FRAME_SAMPLES)
        .map(|i| {
            let frame = i / FRAME_SAMPLES;
            let level = if loud.iter().any(|r| r.contains(&frame)) {
                0.5
            } else {
                floor
            };
            if i % 2 == 0 { level } else { -level }
        })
        .collect();
    Sound::new(&samples)
}

fn token(text: &str, aligned: usize) -> Token {
    Token {
        text: text.into(),
        aligned: Some(aligned),
        guessed: aligned,
        probability: 0.5,
    }
}

fn frames(segments: &[Segment]) -> Vec<(&str, i64, i64)> {
    segments
        .iter()
        .flat_map(|s| &s.words)
        .map(|w| (w.text.as_str(), w.start.0 / FRAME, w.end.0 / FRAME))
        .collect()
}

fn texts(segments: &[Segment]) -> Vec<&str> {
    segments
        .iter()
        .flat_map(|s| &s.words)
        .map(|w| w.text.as_str())
        .collect()
}

#[test]
fn a_word_starts_where_the_token_before_it_is_aligned() {
    let tokens = [vec![
        token(" the", 40),
        token(" gar", 60),
        token("den", 80),
        token(" at", 95),
    ]];
    let words = segments(&tokens, &sound(100, 0.5, &[]), true);
    assert_eq!(
        frames(&words),
        [("the", 10, 40), ("garden", 40, 80), ("at", 80, 95)]
    );
}

#[test]
fn a_word_after_a_pause_starts_with_its_sound_and_the_one_before_ends_with_its_own() {
    let tokens = [vec![token(" house", 60), token(" again", 230)]];
    for floor in [0.0, 0.004] {
        let words = segments(&tokens, &sound(300, floor, &[20..70, 200..240]), true);
        assert_eq!(
            frames(&words),
            [("house", 30, 70), ("again", 200, 240)],
            "floor {floor}"
        );
    }
}

#[test]
fn an_alignment_inside_the_pause_is_pulled_back_to_the_end_of_the_sound() {
    let tokens = [vec![
        token(" house", 110),
        token(".", 190),
        token(" again", 230),
    ]];
    let words = segments(&tokens, &sound(300, 0.0, &[75..100, 200..240]), true);
    assert_eq!(frames(&words), [("house.", 80, 100), ("again", 200, 240)]);
}

#[test]
fn full_stops_aligned_past_a_pause_do_not_stretch_the_word() {
    let tokens = [vec![
        token(" cry", 60),
        token(".", 250),
        token(" Night", 280),
    ]];
    let words = segments(&tokens, &sound(300, 0.0, &[30..65, 200..290]), true);
    assert_eq!(frames(&words)[0], ("cry.", 30, 65));
}

#[test]
fn tokens_without_an_alignment_use_the_time_whisper_guessed() {
    let mut tokens = vec![token(" one", 20), token(" two", 0)];
    tokens[1].aligned = None;
    tokens[1].guessed = 70;
    tokens.push(token(" three", 90));
    let words = segments(&[tokens], &sound(100, 0.5, &[]), true);
    assert_eq!(frames(&words)[1].0, "two");
    assert_eq!(frames(&words)[2], ("three", 60, 90));
}

#[test]
fn words_never_overlap_or_run_backwards_whatever_the_alignment_says() {
    let mut seed = 7_u64;
    let mut random = |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((seed >> 33) % below) as usize
    };
    for round in 0..500 {
        let length = 1 + random(400);
        let loud: Vec<_> = (0..random(5))
            .map(|_| {
                let from = random(400);
                from..from + random(60)
            })
            .collect();
        let sound = sound(length, 0.0, &loud);
        let tokens: Vec<Token> = (0..1 + random(if round % 5 == 0 { 900 } else { 40 }))
            .map(|_| {
                let mut token = token([" a", "b", "."][random(3)], random(500));
                if random(6) == 0 {
                    token.aligned = None;
                }
                token
            })
            .collect();
        let segments = segments(&[tokens], &sound, true);
        let mut before = Ticks::ZERO;
        for word in segments.iter().flat_map(|s| &s.words) {
            assert!(before <= word.start && word.start < word.end, "{round}");
            before = word.end;
        }
        assert!(before.0 <= sound.length, "{round}");
    }
}

#[test]
fn annotations_are_dropped_and_spoken_brackets_kept() {
    let all = sound(100, 0.5, &[]);
    let tokens = [
        vec![
            token(" [", 5),
            token("BLANK", 6),
            token("_AUDIO", 7),
            token("]", 8),
        ],
        vec![
            token(" (", 10),
            token("upbeat", 11),
            token(" music", 12),
            token(")", 13),
        ],
        vec![
            token(" Press", 20),
            token(" [", 25),
            token(" Silence", 26),
            token(" ]", 27),
            token(" it", 30),
            token(" (", 40),
            token("now", 41),
            token(")", 42),
            token(" a", 50),
            token("[", 51),
            token("0", 52),
            token("]", 53),
            token(" [", 60),
            token("open", 61),
        ],
    ];
    let segments = segments(&tokens, &all, true);
    assert_eq!(segments.len(), 1);
    assert_eq!(texts(&segments), ["Press", "it", "(now)", "a[0]", "[open"]);
    assert_eq!(segments[0].text, "Press it (now) a[0] [open");
}

#[test]
fn words_keep_their_segment_and_a_confidence_from_all_their_tokens() {
    let mut tokens = [
        vec![token(" un", 10), token("sure", 20)],
        vec![token(" ", 25), token(" yes", 30)],
    ];
    tokens[0][0].probability = 1.0;
    let segments = segments(&tokens, &sound(50, 0.5, &[]), true);
    let texts: Vec<_> = segments.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["unsure", "yes"]);
    assert_eq!(segments[0].words[0].confidence, 0.75);
}

#[test]
fn a_language_without_spaces_is_split_by_token_but_never_inside_a_character() {
    let mut split = [token("", 20), token("", 30)];
    let bytes = "語".as_bytes();
    split[0].text = bytes[..2].to_vec();
    split[1].text = bytes[2..].to_vec();
    let [head, tail] = split;
    let tokens = [vec![
        token("日本", 10),
        head,
        tail,
        token("。", 35),
        token("はい", 40),
    ]];
    let segments = segments(&tokens, &sound(50, 0.5, &[]), false);
    assert_eq!(texts(&segments), ["日本", "語。", "はい"]);
    assert_eq!(segments[0].text, "日本語。はい");
}
