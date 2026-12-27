use crate::strings::fl;
use es_model::studio::{Ticks, VideoStyle, Watermark};
use es_studio::ops::{CursorSet, KeysSet, Op, StyleSet, WatermarkSet};
use es_ui::components::ValueFormat;
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knob {
    Padding,
    Corners,
    Shadow,
    MarkSize,
    MarkOpacity,
    CursorSize,
    Blur,
    Delay,
    Shrink,
    KeysSize,
}

impl Knob {
    pub const ALL: [Knob; 10] = [
        Knob::Padding,
        Knob::Corners,
        Knob::Shadow,
        Knob::MarkSize,
        Knob::MarkOpacity,
        Knob::CursorSize,
        Knob::Blur,
        Knob::Delay,
        Knob::Shrink,
        Knob::KeysSize,
    ];

    pub(super) fn label(self) -> String {
        match self {
            Knob::Padding => fl!("studio-look-padding"),
            Knob::Corners => fl!("studio-look-corners"),
            Knob::Shadow => fl!("studio-look-shadow"),
            Knob::MarkSize | Knob::CursorSize | Knob::KeysSize => fl!("studio-look-size"),
            Knob::MarkOpacity => fl!("studio-look-opacity"),
            Knob::Blur => fl!("studio-look-blur"),
            Knob::Delay => fl!("studio-look-delay"),
            Knob::Shrink => fl!("studio-look-shrink"),
        }
    }

    pub(super) fn step(self) -> String {
        match self {
            Knob::Padding => fl!("studio-step-padding"),
            Knob::Corners => fl!("studio-step-corners"),
            Knob::Shadow => fl!("studio-step-shadow"),
            Knob::MarkSize => fl!("studio-step-mark-size"),
            Knob::MarkOpacity => fl!("studio-step-mark-opacity"),
            Knob::CursorSize => fl!("studio-step-cursor-size"),
            Knob::Blur => fl!("studio-step-blur"),
            Knob::Delay => fl!("studio-step-delay"),
            Knob::Shrink => fl!("studio-step-shrink"),
            Knob::KeysSize => fl!("studio-step-keys-size"),
        }
    }

    pub(super) fn range(self) -> RangeInclusive<f64> {
        match self {
            Knob::Padding => 0.0..=0.45,
            Knob::Corners => 0.0..=0.5,
            Knob::Shadow | Knob::MarkOpacity | Knob::Blur => 0.0..=1.0,
            Knob::MarkSize => 0.01..=1.0,
            Knob::CursorSize | Knob::KeysSize => 0.25..=5.0,
            Knob::Delay => 0.0..=10.0,
            Knob::Shrink => 0.0..=0.9,
        }
    }

    pub(super) fn format(self) -> ValueFormat {
        match self {
            Knob::Corners => ValueFormat::percent().digits(1),
            Knob::CursorSize | Knob::KeysSize => ValueFormat::magnification(2).step(0.05),
            Knob::Delay => ValueFormat::seconds().digits(1),
            _ => ValueFormat::percent(),
        }
    }

    pub(super) fn read(self, style: &VideoStyle) -> f64 {
        let mark = |read: fn(&Watermark) -> f64| {
            let none = || Watermark::new(Default::default());
            read(&style.watermark.clone().unwrap_or_else(none))
        };
        match self {
            Knob::Padding => style.padding,
            Knob::Corners => style.corner_radius,
            Knob::Shadow => style.shadow,
            Knob::MarkSize => mark(|w| w.size),
            Knob::MarkOpacity => mark(|w| w.opacity),
            Knob::CursorSize => style.cursor.scale,
            Knob::Blur => style.cursor.motion_blur,
            Knob::Delay => style.cursor.idle_delay.to_seconds(),
            Knob::Shrink => 1.0 - style.cursor.click_scale,
            Knob::KeysSize => style.keys.scale,
        }
    }

    pub(super) fn op(self, value: f64) -> Op {
        let style = StyleSet::default();
        let cursor = CursorSet::default();
        let mark = WatermarkSet::default();
        let value = Some(value);
        match self {
            Knob::Padding => StyleSet {
                padding: value,
                ..style
            }
            .into(),
            Knob::Corners => StyleSet {
                corner_radius: value,
                ..style
            }
            .into(),
            Knob::Shadow => StyleSet {
                shadow: value,
                ..style
            }
            .into(),
            Knob::MarkSize => WatermarkSet {
                size: value,
                ..mark
            }
            .into(),
            Knob::MarkOpacity => WatermarkSet {
                opacity: value,
                ..mark
            }
            .into(),
            Knob::CursorSize => CursorSet {
                scale: value,
                ..cursor
            }
            .into(),
            Knob::Blur => CursorSet {
                motion_blur: value,
                ..cursor
            }
            .into(),
            Knob::Delay => CursorSet {
                idle_delay: value.and_then(Ticks::from_seconds),
                ..cursor
            }
            .into(),
            Knob::Shrink => CursorSet {
                click_scale: value.map(|shrunk| (1.0 - shrunk).max(0.1)),
                ..cursor
            }
            .into(),
            Knob::KeysSize => KeysSet {
                scale: value,
                ..KeysSet::default()
            }
            .into(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use es_model::studio::EditDocument;
    use es_studio::ops::{Batch, Editor};

    #[test]
    fn a_slider_reads_back_what_it_wrote_over_its_whole_range() {
        let mut document = EditDocument::default();
        document.style.watermark = Some(Watermark::new("logo.png".into()));
        for knob in Knob::ALL {
            let (least, most) = knob.range().into_inner();
            for value in [least, (least + most) / 2.0, most] {
                let mut editor = Editor::new(document.clone()).unwrap();
                editor.apply(&Batch::new([knob.op(value)])).unwrap();
                let style = &editor.document().style;
                assert!((knob.read(style) - value).abs() < 1e-9, "{knob:?} {value}");
                let others = Knob::ALL.iter().filter(|other| **other != knob);
                for other in others {
                    assert_eq!(other.read(style), other.read(&document.style), "{other:?}");
                }
            }
        }
    }
}
