use super::ramp;
use super::zoom::is_shortcut;
use es_model::streams::{KeyName, KeyRecord, Modifier};
use es_model::studio::{KeysStyle, Ticks};

const GROUP_GAP: Ticks = Ticks::from_millis(500);

fn name(key: KeyName) -> String {
    use KeyName::*;
    let symbol = match key {
        Digit0 => "0",
        Digit1 => "1",
        Digit2 => "2",
        Digit3 => "3",
        Digit4 => "4",
        Digit5 => "5",
        Digit6 => "6",
        Digit7 => "7",
        Digit8 => "8",
        Digit9 => "9",
        Minus => "-",
        Equal => "=",
        BracketLeft => "[",
        BracketRight => "]",
        Backslash => "\\",
        Semicolon => ";",
        Quote => "'",
        Backquote => "`",
        Comma => ",",
        Period => ".",
        Slash => "/",
        _ => return format!("{key:?}"),
    };
    symbol.into()
}

fn modifier(m: Modifier) -> &'static str {
    match m {
        Modifier::Ctrl => "Ctrl",
        Modifier::Alt => "Alt",
        Modifier::Shift => "Shift",
        Modifier::Super => "Super",
    }
}

fn caps(key: &KeyRecord) -> Vec<String> {
    let mods = key.mods().iter().map(|&m| modifier(m));
    if is_shortcut(key) {
        mods.map(String::from).chain([name(key.key())]).collect()
    } else {
        let parts: Vec<String> = mods.map(String::from).chain([name(key.key())]).collect();
        vec![parts.join("+")]
    }
}

struct Chip {
    shortcut: bool,
    caps: Vec<(Ticks, String)>,
    start: Ticks,
    last: Ticks,
}

pub(crate) struct Shown {
    pub keys: Vec<String>,
    pub opacity: f64,
    /// From -1, still above, through 0, to 1, gone below.
    pub slide: f64,
}

pub(crate) struct Chips(Vec<Chip>);

impl Chips {
    pub fn new(pressed: &[(Ticks, &KeyRecord)]) -> Chips {
        let mut chips: Vec<Chip> = Vec::new();
        for &(at, key) in pressed {
            let shortcut = is_shortcut(key);
            let added = caps(key).into_iter().map(|c| (at, c));
            match chips.last_mut() {
                Some(chip) if !shortcut && !chip.shortcut && at - chip.last <= GROUP_GAP => {
                    chip.caps.extend(added);
                    chip.last = at;
                }
                _ => chips.push(Chip {
                    shortcut,
                    caps: added.collect(),
                    start: at,
                    last: at,
                }),
            }
        }
        Chips(chips)
    }

    pub fn at(&self, style: &KeysStyle, out: Ticks) -> Option<Shown> {
        let i = self.0.partition_point(|c| c.start <= out);
        let chip = &self.0[i.checked_sub(1)?];
        let mut end = chip.last + style.linger;
        if let Some(next) = self.0.get(i) {
            end = end.min(next.start);
        }
        if out >= end {
            return None;
        }
        let coming = ramp(out - chip.start, style.fade);
        let staying = ramp(end - out, style.fade);
        let opacity = coming.min(staying);
        (opacity > 0.0).then(|| Shown {
            keys: chip
                .caps
                .iter()
                .filter(|c| c.0 <= out)
                .map(|c| c.1.clone())
                .collect(),
            opacity,
            slide: if coming < staying {
                coming - 1.0
            } else {
                1.0 - staying
            },
        })
    }
}
