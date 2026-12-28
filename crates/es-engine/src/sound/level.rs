use super::files::Partial;
use super::{Error, Result};
use crate::tool::{self, file};
use es_studio::SAMPLE_RATE;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

// What ebur128 says when nothing passes its gate: silence, or less than 400 ms.
const NOTHING: f64 = -70.0;
const MOST_GAIN: f64 = 30.0;
const CEILING: f64 = -1.5;
const CLOSE: f64 = 0.2;
const PASSES: u32 = 4;
// alimiter sees only samples, so it works at four times the rate to hold the true peak.
const LIMITER: &str = "aresample=192000,alimiter=limit=0.82:level=false:latency=1:attack=5:release=50,aresample=48000";

pub(super) fn level(
    work: &Path,
    mix: &str,
    name: &str,
    target: f64,
    samples: i64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<bool> {
    let length = samples as f64 / f64::from(SAMPLE_RATE);
    let mut done = 0.0;
    let mut run = |filter: Option<&str>, out: &[OsString], share: f64| {
        let heard = Partial::create(work, &format!("{name}.r128"))?;
        let meter = format!(
            "ebur128=peak=true:metadata=1:framelog=quiet,ametadata=mode=print:file={}",
            heard.name
        );
        let filter = filter.map_or(meter.clone(), |f| format!("{f},{meter}"));
        let mut args: Vec<OsString> = vec!["-i".into(), file(Path::new(mix))];
        args.extend(["-af".into(), filter.into()]);
        args.extend_from_slice(out);
        tool::ffmpeg(
            Path::new(tool::FFMPEG),
            work,
            &args,
            None,
            cancel,
            &mut |t| progress(done + share * (t / length).min(1.0)),
        )?;
        done += share;
        measured(&fs::read_to_string(work.join(&heard.name))?)
    };

    // Two runs are the usual; each one after them takes half of what is left.
    let third = 1.0 / 3.0;
    let null = ["-f", "null", "-"].map(OsString::from);
    let (loudness, peak) = run(None, &null, third)?;
    if loudness <= NOTHING {
        return Ok(false);
    }

    let mut gain = (target - loudness).min(MOST_GAIN);
    let mut share = third;
    let mut left = 1.0 - third;
    let mut nearest: Option<(f64, Partial)> = None;
    for pass in 0..PASSES {
        let mut filter = format!("volume={gain:.3}dB");
        if peak + gain > CEILING {
            filter = format!("{filter},{LIMITER}");
        }
        filter += &format!(",apad=whole_len={samples},atrim=end_sample={samples}");
        let partial = Partial::create(work, &format!("{name}.{pass}"))?;
        let out = ["-c:a", "pcm_f32le", "-rf64", "auto", "-f", "wav"].map(OsString::from);
        let out = [&out[..], &[partial.name.clone().into()]].concat();
        let (got, _) = run(Some(&filter), &out, share)?;
        left -= share;
        share = left / 2.0;

        let off = (got - target).abs();
        if nearest.as_ref().is_none_or(|(best, _)| off < *best) {
            nearest = Some((off, partial));
        }
        let next = (gain + target - got).min(MOST_GAIN);
        if off <= CLOSE || next == gain {
            break;
        }
        gain = next;
    }
    if let Some((_, partial)) = nearest {
        partial.keep(name)?;
    }
    Ok(true)
}

fn measured(printed: &str) -> Result<(f64, f64)> {
    let last = |key: &str| {
        let value = printed.lines().rev().find_map(|l| l.strip_prefix(key));
        value.and_then(|v| v.trim().parse::<f64>().ok())
    };
    // A sound shorter than one block of the meter prints nothing.
    if printed.is_empty() {
        return Ok((NOTHING, f64::NEG_INFINITY));
    }
    match (last("lavfi.r128.I="), last("lavfi.r128.true_peak=")) {
        (Some(loudness), Some(peak)) => Ok((loudness, 20.0 * peak.log10())),
        _ => Err(Error::Failed {
            tool: "ffmpeg",
            why: "the loudness could not be read".to_owned(),
        }),
    }
}
