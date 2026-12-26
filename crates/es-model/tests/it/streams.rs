use es_model::recording::PressPhase;
use es_model::studio::{Ticks, UnitRect};
use es_model::{
    BadRecord, ClickRecord, FocusRecord, KeyName, KeyRecord, MarkerRecord, Modifier, PointerRecord,
    StreamRecord,
};

const T: Ticks = Ticks::from_millis(10);

#[test]
fn a_key_that_types_is_kept_only_in_a_shortcut_and_special_keys_stand_alone() {
    use Modifier::*;
    let typed = ["A", "Z", "0", "9", "Space", "/", "'"];
    let special = ["Enter", "Esc", "Tab", "Backspace", "Left", "PageUp", "F12"];
    let key = |label| KeyName::from_label(label).unwrap();
    for label in typed {
        for mods in [vec![], vec![Shift], vec![Shift, Shift]] {
            assert_eq!(
                KeyRecord::new(T, mods, key(label)),
                Err(BadRecord::TypedText),
                "{label}"
            );
        }
        for mods in [vec![Ctrl], vec![Alt], vec![Super], vec![Shift, Ctrl]] {
            assert!(KeyRecord::new(T, mods, key(label)).is_ok(), "{label}");
        }
    }
    for label in special {
        assert!(KeyRecord::new(T, vec![], key(label)).is_ok(), "{label}");
    }
}

#[test]
fn a_file_cannot_bring_typed_text_in() {
    for line in [
        r#"{"t":1,"mods":[],"key":"P"}"#,
        r#"{"t":1,"mods":["shift"],"key":"P"}"#,
        r#"{"t":1,"mods":["ctrl"],"key":"password"}"#,
        r#"{"t":1,"mods":["ctrl"],"key":"p"}"#,
        r#"{"t":1,"mods":["hyper"],"key":"P"}"#,
        r#"{"t":1,"key":"P"}"#,
    ] {
        assert!(serde_json::from_str::<KeyRecord>(line).is_err(), "{line}");
    }
    assert!(serde_json::from_str::<KeyRecord>(r#"{"t":1,"mods":["ctrl"],"key":"P"}"#).is_ok());
}

#[test]
fn a_key_label_is_its_name_in_the_file() {
    for label in ["A", "7", "\\", "`", "Space", "PageDown", "F1"] {
        let key = KeyName::from_label(label).unwrap();
        assert_eq!(serde_json::to_value(key).unwrap(), label);
    }
    for unknown in ["", "a", "AB", "Digit7", "Slash", "Ж"] {
        assert_eq!(KeyName::from_label(unknown), None, "{unknown}");
    }
}

#[test]
fn positions_are_inside_the_picture_and_a_click_may_have_none() {
    let pointer = |x, y| {
        PointerRecord {
            t: T,
            x,
            y,
            shape: None,
        }
        .check()
    };
    assert_eq!(pointer(0.0, 1.0), Ok(()));
    for (x, y) in [
        (-0.01, 0.5),
        (0.5, 1.01),
        (f64::NAN, 0.5),
        (0.5, f64::INFINITY),
    ] {
        assert_eq!(pointer(x, y), Err(BadRecord::Position));
    }
    let click = |x, y| {
        ClickRecord {
            t: T,
            x,
            y,
            button: 0,
            phase: PressPhase::Down,
        }
        .check()
    };
    assert_eq!(click(None, None), Ok(()));
    assert_eq!(click(Some(0.2), Some(0.3)), Ok(()));
    assert_eq!(click(Some(0.2), None), Err(BadRecord::Position));
    assert_eq!(click(Some(0.2), Some(2.0)), Err(BadRecord::Position));
}

#[test]
fn a_window_may_leave_the_picture_but_has_a_size() {
    let focus = |rect| {
        FocusRecord {
            t: T,
            app_id: "foot".into(),
            title: None,
            rect,
        }
        .check()
    };
    let rect = |x, w| {
        Some(UnitRect {
            x,
            y: 0.0,
            w,
            h: 1.0,
        })
    };
    assert_eq!(focus(None), Ok(()));
    assert_eq!(focus(rect(-0.5, 2.0)), Ok(()));
    for bad in [rect(0.0, 0.0), rect(0.0, -1.0), rect(f64::NAN, 1.0)] {
        assert_eq!(focus(bad), Err(BadRecord::WindowRect));
    }
}

#[test]
fn a_time_before_the_start_or_beyond_any_recording_is_refused() {
    for t in [Ticks(-1), Ticks(Ticks::MAX.0 + 1), Ticks(i64::MIN)] {
        assert_eq!(MarkerRecord { t }.check(), Err(BadRecord::Time(t)));
        let key = KeyRecord::new(t, vec![], KeyName::Enter).unwrap();
        assert_eq!(key.check(), Err(BadRecord::Time(t)));
    }
    assert_eq!(MarkerRecord { t: Ticks::MAX }.check(), Ok(()));
}
