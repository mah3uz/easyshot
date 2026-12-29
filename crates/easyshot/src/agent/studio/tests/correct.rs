use super::*;

impl Fixture {
    fn correct(&self, redact: bool, more: &[&str]) -> (i32, Value) {
        let dir = self.dir.to_str().unwrap();
        let args = [&["correct", dir], more].concat();
        let (code, reply, _) = self.ask(&self.teller(redact, ""), &args);
        (code, reply)
    }

    fn transcript_bytes(&self) -> Vec<u8> {
        fs::read(self.dir.join("transcript.json")).unwrap()
    }
}

#[test]
fn a_correction_is_told_with_its_line_and_a_dry_run_writes_nothing() {
    let f = Fixture::new();
    f.said(&[
        ("Easy", 100, 300),
        ("shot.", 600, 800),
        ("here", 1400, 1600),
    ]);
    let before = f.transcript_bytes();
    let ask = ["--find", "easy shot", "--with", "easyshot"];
    let (code, dry) = f.correct(false, &[&ask[..], &["--dry-run"]].concat());
    assert_eq!(code, 0, "{dry}");
    assert_eq!(f.transcript_bytes(), before);
    assert_eq!((&dry["places"], &dry["dry_run"]), (&json!(1), &json!(true)));
    let at = &dry["found"][0];
    assert_eq!((&at["start"], &at["end"]), (&json!(0.1), &json!(0.8)));
    assert_eq!(at["before"], "Easy shot. here");
    assert_eq!(at["after"], "easyshot. here");

    let (code, done) = f.correct(false, &ask);
    assert_eq!(code, 0, "{done}");
    assert_eq!(f.texts(false), ["easyshot.", "", "here"]);
    assert_eq!(f.words(false, &[])["runs"][0]["text"], "easyshot. here");
    assert!(!f.saved());

    let (code, one) = f.correct(false, &["--word", "w_3", "--with", "there"]);
    assert_eq!(code, 0, "{one}");
    assert_eq!(f.texts(false)[2], "there");

    let written = f.transcript_bytes();
    let (code, none) = f.correct(false, &["--find", "absent", "--with", "x"]);
    assert_eq!((code, &none["places"]), (0, &json!(0)), "{none}");
    assert!(none["note"].is_string(), "{none}");
    assert_ne!(f.correct(false, &["--word", "w_9", "--with", "x"]).0, 0);
    let (code, _) = f.correct(false, &["--find", "THERE", "--with", "x", "--match-case"]);
    assert_eq!(code, 0);
    assert_eq!(f.transcript_bytes(), written);
}

#[test]
fn a_correction_is_refused_while_the_video_is_open_in_a_window() {
    let f = Fixture::new();
    f.said(&[("one", 100, 300)]);
    let before = f.transcript_bytes();
    let held = f.lock();
    for more in [&["--dry-run"][..], &[]] {
        let args = [&["--find", "one", "--with", "two"][..], more].concat();
        let (code, reply) = f.correct(false, &args);
        assert_ne!(code, 0, "{reply}");
        let message = reply["error"]["message"].as_str().unwrap();
        assert!(message.contains("window"), "{message}");
    }
    assert_eq!(f.transcript_bytes(), before);
    drop(held);
    assert_eq!(f.correct(false, &["--find", "one", "--with", "two"]).0, 0);
}

#[test]
fn a_secret_stays_hidden_on_both_sides_of_a_correction() {
    let f = Fixture::new();
    f.said(&[
        ("card", 100, 200),
        ("4539", 300, 400),
        ("1488", 500, 600),
        ("0343", 700, 800),
        ("6467", 900, 1000),
    ]);
    let (code, reply) = f.correct(true, &["--find", "4539", "--with", "number"]);
    assert_eq!(code, 0, "{reply}");
    let text = reply.to_string();
    for part in ["4539", "1488", "0343", "6467"] {
        assert!(!text.contains(part), "{text}");
    }
    assert_eq!(
        reply["found"][0]["after"],
        "card [hidden] [hidden] [hidden] [hidden]"
    );
}
