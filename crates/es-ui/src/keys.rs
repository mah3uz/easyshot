use es_protocol::{Modifiers, Trigger};

fn gpui_key(key: &str) -> Option<String> {
    Some(match key {
        "Equal" => "=".into(),
        "Minus" => "-".into(),
        "Plus" => "+".into(),
        "BracketLeft" => "[".into(),
        "BracketRight" => "]".into(),
        "Return" => "enter".into(),
        "Escape" => "escape".into(),
        "Backspace" => "backspace".into(),
        "Delete" => "delete".into(),
        "Tab" => "tab".into(),
        "Space" => "space".into(),
        "Up" => "up".into(),
        "Down" => "down".into(),
        "Left" => "left".into(),
        "Right" => "right".into(),
        "Home" => "home".into(),
        "End" => "end".into(),
        k if k.len() == 1 || k.starts_with('F') => k.to_ascii_lowercase(),
        _ => return None,
    })
}

/// A catalogue trigger as GPUI spells it, for example `ctrl-shift-c`.
pub fn keystroke(trigger: &Trigger) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for (flag, name) in [
        (Modifiers::CTRL, "ctrl"),
        (Modifiers::ALT, "alt"),
        (Modifiers::SHIFT, "shift"),
        (Modifiers::SUPER, "super"),
    ] {
        if trigger.modifiers.contains(flag) {
            parts.push(name.into());
        }
    }
    parts.push(gpui_key(&trigger.key)?);
    Some(parts.join("-"))
}
