use crate::tool::file;
use es_model::AudioTrack;
use es_model::studio::{Audio, Ducking, Music, Offsets, SoundTrack, Ticks};
use es_studio::{MUSIC_FADE_OUT, SAMPLE_RATE};
use std::ffi::OsString;
use std::path::Path;

const SAMPLES: &str = "aformat=sample_fmts=fltp:channel_layouts=mono|stereo";
// ffmpeg's own mono to stereo is 3 dB quieter, and its stereo to mono 3 dB louder.
const TO_STEREO: &str = "pan=stereo|FL=FL+FC|FR=FR+FC";
const TO_MONO: &str = "pan=mono|FC=FC+0.5*FL+0.5*FR";
const DENOISE_DELAY: u32 = 480;
const DENOISE_BLOCK: u32 = 480;

pub(super) struct Track {
    index: u32,
    later: i64,
    denoise: bool,
    mono: bool,
}

impl Track {
    pub fn new(track: &SoundTrack, offsets: Offsets, audio: &Audio) -> Track {
        let later = match track.role {
            Some(AudioTrack::Mic) => offsets.mic,
            Some(AudioTrack::System) => offsets.system,
            None => Ticks::ZERO,
        };
        Track {
            index: track.audio_index,
            later: samples_in(later),
            // It is made for speech, and takes music and app sounds away.
            denoise: audio.denoise && track.role != Some(AudioTrack::System),
            mono: audio.mono,
        }
    }

    pub fn of_file() -> Track {
        Track {
            index: 0,
            later: 0,
            denoise: false,
            mono: false,
        }
    }

    pub fn denoises(&self) -> bool {
        self.denoise
    }
}

pub(super) fn samples_in(time: Ticks) -> i64 {
    let (n, d) = (time.0 * i64::from(SAMPLE_RATE), Ticks::PER_SECOND);
    (2 * n + d).div_euclid(2 * d)
}

pub(super) fn prepare(track: &Track, picture_sample: i64, model: &str) -> String {
    let first = picture_sample - track.later;
    let mut graph = format!(
        "[0:a:{}]aresample={SAMPLE_RATE}:async=1:min_comp=0.00001:min_hard_comp=0.04:first_pts={first},{SAMPLES}",
        track.index
    );
    if track.mono {
        graph += &format!(",{TO_MONO}");
    }
    if track.denoise {
        // arnndn reads past the end of a last block that is not whole, and gives noise as loud as can be.
        graph += &format!(
            ",apad=pad_len={DENOISE_DELAY},asetnsamples={DENOISE_BLOCK},arnndn=m={model},atrim=start_sample={DENOISE_DELAY}"
        );
    }
    graph + &format!(",{TO_STEREO},asetpts=N/SR/TB")
}

pub(super) fn prepare_args(
    input: &Path,
    is_recording: bool,
    outputs: &[(String, String)],
) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    // Without it a file begins at 0, whatever its first time is.
    if is_recording {
        args.push("-copyts".into());
    }
    args.extend(["-i".into(), file(input)]);
    for (i, (graph, _)) in outputs.iter().enumerate() {
        args.extend(["-filter_complex".into(), format!("{graph}[t{i}]").into()]);
    }
    for (i, (_, out)) in outputs.iter().enumerate() {
        args.extend(["-map", &format!("[t{i}]"), "-f", "f32le", out].map(OsString::from));
    }
    args
}

/// ffmpeg's `pan` takes 64 channels: two of what is not ducked, and two for each ducking.
pub(super) const MOST_DUCKINGS: usize = 31;

fn labels(name: &str, count: usize) -> String {
    (0..count).map(|i| format!("[{name}{i}]")).collect()
}

/// Input 0 is what is not ducked and then what has each of `duckings`; input 1 is the music.
pub(super) fn finish(duckings: &[Ducking], music: Option<&Music>, samples: i64) -> Option<String> {
    let mut beds: Vec<Option<&Ducking>> = duckings.iter().map(Some).collect();
    let mut graph = String::new();
    let mut main = "[0:a]";
    if !duckings.is_empty() {
        let count = duckings.len() + 1;
        graph += &format!("[0:a]asplit={count}{};", labels("in", count));
        graph += "[in0]pan=stereo|c0=c0|c1=c1[main];";
        for i in 0..duckings.len() {
            let (from, left, right) = (i + 1, 2 * i + 2, 2 * i + 3);
            graph += &format!("[in{from}]pan=stereo|c0=c{left}|c1=c{right}[bed{i}];");
        }
        main = "[main]";
    }
    if let Some(music) = music {
        let fade = samples_in(MUSIC_FADE_OUT).min(samples);
        graph += &format!(
            "[1:a:0]aresample={SAMPLE_RATE},{SAMPLES},{TO_STEREO},volume={},asetpts=N/SR/TB,\
             atrim=end_sample={samples},afade=t=out:ss={}:ns={fade}[bed{}];",
            music.volume,
            samples - fade,
            beds.len()
        );
        beds.push(Some(&music.ducking).filter(|d| d.enabled));
    }
    if beds.is_empty() {
        return None;
    }

    let keys = beds.iter().flatten().count();
    graph += &format!("{main}asplit={}[voice]{};", keys + 1, labels("key", keys));
    let mut heard = "[voice]".to_owned();
    let mut key = 0;
    for (i, ducking) in beds.iter().enumerate() {
        let Some(ducking) = ducking else {
            heard += &format!("[bed{i}]");
            continue;
        };
        // Unequal blocks of the two inputs would change the result from run to run.
        graph += &format!(
            "[bed{i}]asetnsamples=1024[b{i}];[key{key}]asetnsamples=1024[k{i}];\
             [b{i}][k{i}]sidechaincompress=threshold={}:ratio={}:attack=20:release=400[duck{i}];",
            ducking.threshold, ducking.ratio
        );
        heard += &format!("[duck{i}]");
        key += 1;
    }
    let count = beds.len() + 1;
    Some(graph + &format!("{heard}amix=inputs={count}:normalize=0:duration=first[out]"))
}

pub(super) fn finish_args(
    duckings: &[Ducking],
    music: Option<&Path>,
    graph: Option<&str>,
    out: &str,
) -> Vec<OsString> {
    let rate = SAMPLE_RATE.to_string();
    let channels = (2 * (duckings.len() + 1)).to_string();
    let input = [
        "-f", "f32le", "-ar", &rate, "-ac", &channels, "-i", "pipe:0",
    ];
    let mut args: Vec<OsString> = input.map(OsString::from).into();
    if let Some(path) = music {
        args.extend(["-stream_loop", "-1", "-i"].map(OsString::from));
        args.push(file(path));
    }
    match graph {
        Some(graph) => {
            args.extend(["-filter_complex", graph, "-map", "[out]"].map(OsString::from));
        }
        None => args.extend(["-map", "0:a"].map(OsString::from)),
    }
    args.extend(["-c:a", "pcm_f32le", "-rf64", "auto", "-f", "wav", out].map(OsString::from));
    args
}
