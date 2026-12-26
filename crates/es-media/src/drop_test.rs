use crate::Decoder;
use es_model::studio::Ticks;
use std::process::Command;
use std::sync::Arc;

#[test]
fn dropping_the_decoder_ends_its_thread_and_pipeline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.mkv");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
        .args(["testsrc2=s=320x240:r=30:d=2", "-pix_fmt", "yuv420p"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let decoder = Decoder::open(&path).unwrap();
    let playing = decoder.play(Ticks::ZERO);
    playing.next_blocking().unwrap().unwrap();
    let pipeline = decoder.pipeline.clone();
    assert!(pipeline.lock().unwrap().upgrade().is_some());
    // The thread holds this until it returns.
    let thread = Arc::downgrade(&decoder.shared);
    drop(decoder);
    assert!(thread.upgrade().is_none());
    assert!(pipeline.lock().unwrap().upgrade().is_none());
}
