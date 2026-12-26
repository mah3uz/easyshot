use super::*;
use es_app::toast::{MemorySink, install_toasts};
use es_desktop::{Notification, NotificationId, Notifier};

struct Silent;

impl Notifier for Silent {
    fn notify(&self, _: Notification) -> es_desktop::Result<NotificationId> {
        Ok(NotificationId(1))
    }
    fn actions(&self) -> async_channel::Receiver<(NotificationId, String)> {
        async_channel::unbounded().1
    }
    fn supports_actions(&self) -> bool {
        false
    }
}

pub(super) fn dp1() -> es_model::platform::OutputInfo {
    es_model::platform::OutputInfo {
        id: OutputId("DP-1".into()),
        description: String::new(),
        logical: Rect::new(0., 0., 800., 600.),
        physical: (800, 600),
        scale: 1.0,
        transform: es_model::platform::Transform::Normal,
        refresh_mhz: 60_000,
        focused: None,
    }
}

fn hidden(target: RecordingTarget) -> Start {
    let area = matches!(target, RecordingTarget::Area)
        .then(|| (OutputId("DP-1".into()), Rect::new(0., 0., 64., 64.)));
    Start {
        request: RecordingRequest {
            target,
            cursor: false,
            ..display().request
        },
        area,
        options: Default::default(),
    }
}

fn record(rig: &Rig, start: Start, cx: &mut TestAppContext) {
    cx.update(|cx| rig.recordings.start(start, cx)).unwrap();
    cx.run_until_parked();
    cx.update(|cx| rig.recordings.stop(cx)).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
async fn a_hidden_cursor_reaches_the_recorder_for_every_source(cx: &mut TestAppContext) {
    let window = WindowInfo {
        id: es_model::platform::WindowId("w".into()),
        app_id: "app".into(),
        title: "t".into(),
        pid: None,
        logical: Some(Rect::new(0., 0., 100., 80.)),
        output: Some(OutputId("DP-1".into())),
        workspace: None,
        floating: false,
        focus_rank: None,
    };
    for target in [
        RecordingTarget::Display(OutputId("DP-1".into())),
        RecordingTarget::Area,
        RecordingTarget::Window(window),
    ] {
        let fake = FakeRecorder::default();
        let rig = rig_full(cx, fake.clone(), Some(fake.clone()), false);
        record(&rig, hidden(target), cx);
        assert_eq!(*fake.cursors.lock().unwrap(), [false]);
        assert!(!rig.stored::<RecordingCapture>().cursor_in_video);
    }
}

#[gpui::test]
async fn a_route_recording_takes_the_cursor_setting(cx: &mut TestAppContext) {
    let fake = FakeRecorder::default();
    let rig = rig_with(cx, fake.clone());
    let settings = rig.recordings.0.deps.settings.clone();
    cx.update(|cx| {
        settings.update(cx, |s, cx| {
            s.update(|c| c.recording.show_cursor = false, cx)
        })
    });
    let request = cx.update(|cx| {
        rig.recordings
            .configured(RecordingTarget::Display(OutputId("DP-1".into())), cx)
    });
    record(&rig, Start::new(request, None), cx);
    assert_eq!(*fake.cursors.lock().unwrap(), [false]);
}

#[gpui::test]
async fn a_recorder_that_cannot_hide_the_cursor_records_it_and_says_so(cx: &mut TestAppContext) {
    let fake = FakeRecorder {
        keeps_cursor: true,
        ..FakeRecorder::default()
    };
    let rig = rig_with(cx, fake.clone());
    let sink = MemorySink::new();
    cx.update(|cx| install_toasts(sink.clone(), Arc::new(Silent), cx));
    record(
        &rig,
        hidden(RecordingTarget::Display(OutputId("DP-1".into()))),
        cx,
    );
    assert_eq!(*fake.cursors.lock().unwrap(), [true]);
    assert!(rig.stored::<RecordingCapture>().cursor_in_video);
    let titles: Vec<_> = sink.shown().into_iter().map(|t| t.title).collect();
    assert_eq!(
        titles
            .iter()
            .filter(|t| *t == "The cursor will show in this recording")
            .count(),
        1,
        "{titles:?}"
    );
}
