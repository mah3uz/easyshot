use super::pictures::{gpu, nothing, pixels};
use super::*;

const TOKEN: &str = "ghp_16C7e42F292c6912E7710c838347Ae178B4a";

impl Fixture {
    fn captions(&self, redact: bool, more: &[&str]) -> (i32, Value) {
        let dir = self.dir.to_str().unwrap();
        let args = [&["captions", dir, "--format"], more].concat();
        let (code, reply, _) = self.ask(&self.teller(redact, ""), &args);
        (code, reply)
    }
}

#[test]
fn captions_are_printed_or_written_to_a_new_file() {
    let f = Fixture::new();
    let (code, reply) = f.captions(false, &["srt"]);
    assert_eq!((code, &reply["error"]["code"]), (5, &json!("not_found")));

    f.said(&[("Hello", 100, 400), ("there.", 400, 1300)]);
    let srt = "1\n00:00:00,100 --> 00:00:01,300\nHello there.\n\n";
    let (code, reply) = f.captions(false, &["srt"]);
    assert_eq!((code, &reply["text"]), (0, &json!(srt)), "{reply}");
    assert_eq!((&reply["cues"], &reply["path"]), (&json!(1), &Value::Null));

    let out = f.root.path().join("talk.vtt");
    let to = out.to_str().unwrap();
    let (code, reply) = f.captions(false, &["vtt", "--out", to]);
    assert_eq!((code, &reply["path"]), (0, &json!(to)), "{reply}");
    let vtt = "WEBVTT\n\n00:00:00.100 --> 00:00:01.300\nHello there.\n\n";
    assert_eq!(fs::read_to_string(&out).unwrap(), vtt);
    assert!(!f.saved());

    fs::write(&out, "mine").unwrap();
    assert_eq!(f.captions(false, &["vtt", "--out", to]).0, 4);
    assert_eq!(fs::read_to_string(&out).unwrap(), "mine");
    let wrong = f.root.path().join("talk.txt");
    let (code, _) = f.captions(false, &["srt", "--out", wrong.to_str().unwrap()]);
    assert_eq!((code, wrong.exists()), (4, false));
}

#[test]
fn a_secret_is_not_in_the_captions_an_agent_gets() {
    let f = Fixture::new();
    f.said(&[("Token", 100, 400), (TOKEN, 400, 1300)]);
    let out = f.root.path().join("talk.srt");
    let to = out.to_str().unwrap();
    let (code, reply) = f.captions(true, &["srt", "--out", to]);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["redaction"], json!({"applied": true, "regions": 1}));
    let written = fs::read_to_string(&out).unwrap();
    assert!(written.contains("Token [hidden]"), "{written}");
    let (_, reply) = f.captions(false, &["srt"]);
    let shown = reply["text"].as_str().unwrap().replace('\n', "");
    assert!(shown.contains(TOKEN), "{shown}");
}

#[test]
fn a_secret_is_not_drawn_in_the_caption_of_a_frame() {
    if !gpu() {
        return;
    }
    let f = Fixture::new();
    f.change(|doc| doc.captions.enabled = true);
    let shot = |name: &str, redact| {
        let out = f.root.path().join(name);
        let (code, reply) = f.frame(&f.host(nothing, redact), 1.0, &out);
        assert_eq!(code, 0, "{reply}");
        pixels(&out)
    };
    f.said(&[(TOKEN, 100, 1900)]);
    let (hidden, open) = (shot("hidden.png", true), shot("open.png", false));
    f.said(&[("[hidden]", 100, 1900)]);
    let expected = shot("expected.png", false);
    assert!(hidden == expected, "the caption is not the hidden word");
    assert!(open != expected, "the caption is not drawn");
}
