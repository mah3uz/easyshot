use super::*;
use es_model::recording::RecordingCapture;

#[gpui::test]
async fn the_agents_cursor_choice_wins_over_the_setting_and_leaves_it(cx: &mut TestAppContext) {
    for (setting, asked, shown) in [
        (true, Some(false), false),
        (false, Some(true), true),
        (false, None, false),
    ] {
        let rig = rig(cx);
        let settings = rig.gate.settings.clone();
        cx.update(|cx| {
            settings.update(cx, |s, cx| {
                s.update(|c| c.recording.show_cursor = setting, cx)
            })
        });
        let spec = RecordSpec {
            cursor: asked,
            ..RecordSpec::new(AgentTarget::Fullscreen)
        };
        let started = rig.ask(RecordRoute::Start(spec), cx);
        assert_eq!(started["ok"], true, "{started}");
        rig.ask(RecordRoute::Stop(None), cx);
        let dir = std::fs::read_dir(rig.paths.recordings_dir())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let capture = es_store::recording::read::<RecordingCapture>(&dir)
            .unwrap()
            .unwrap();
        assert_eq!(capture.value.cursor_in_video, shown, "{setting} {asked:?}");
        let kept = cx.update(|cx| settings.read(cx).config().recording.show_cursor);
        assert_eq!(kept, setting);
    }
}
