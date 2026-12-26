use super::*;

#[test]
fn the_options_start_from_the_given_defaults_and_requests_carry_them() {
    let mut s = Surface::open(WIDTH as f32, 360., |_| {
        RecordingOptions::new(vec![output("A", 0., 1280., 720.)], devices())
    });
    let view = s.view.clone();
    s.app.cx.update(|cx| {
        view.update(cx, |o, cx| {
            o.set_defaults(
                RecordingDefaults {
                    mic: Some("default".into()),
                    system_audio: true,
                    cursor: false,
                    delay_secs: 3,
                },
                cx,
            )
        })
    });
    let request = s
        .app
        .cx
        .update(|cx| view.read(cx).request(RecordingTarget::Area));
    assert_eq!(request.mic.as_deref(), Some("default"));
    assert!(request.system_audio && !request.cursor);
    assert_eq!(request.delay_secs, 3);
}
