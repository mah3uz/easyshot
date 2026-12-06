use super::*;
use gpui::TestAppContext;

#[test]
fn an_event_loop_that_ends_on_its_own_exits_with_an_error_so_the_daemon_restarts() {
    let error = outcome(&Asked::default(), None).expect_err("a lost display is a failure");
    assert!(error.to_string().contains("display server"), "{error}");
}

#[test]
fn a_failed_start_reports_its_own_reason() {
    let error = outcome(&Asked::default(), Some("reading the settings".into()))
        .expect_err("a failed start is a failure");
    assert_eq!(error.to_string(), "reading the settings");
}

#[gpui::test]
fn quitting_on_purpose_exits_cleanly(cx: &mut TestAppContext) {
    let asked = Asked::default();
    cx.update(|cx| {
        cx.set_global(asked.clone());
        quit(cx);
    });
    assert!(outcome(&asked, None).is_ok());
}
