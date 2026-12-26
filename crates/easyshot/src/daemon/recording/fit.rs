use es_app::toast::{IconName, Toast, show_toast};
use es_overlays::record::RecordingRequest;
use es_record::Recorder;
use gpui::App;

pub(super) fn to_recorder(request: &mut RecordingRequest, recorder: &dyn Recorder, cx: &mut App) {
    if request.system_audio && !recorder.can_record_system_audio(request.mic.is_some()) {
        request.system_audio = false;
        show_toast(
            Toast::new("toast-recording-no-system-audio", IconName::Info),
            cx,
        );
    }
    if !request.cursor && !recorder.can_hide_cursor() {
        request.cursor = true;
        show_toast(
            Toast::new("toast-recording-cursor-shows", IconName::Info),
            cx,
        );
    }
}
