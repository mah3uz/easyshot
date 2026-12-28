use crate::tool::file;
use es_model::AudioTrack;
use es_model::studio::{Audio, Music, Offsets, SoundTrack, Ticks};
use es_studio::SAMPLE_RATE;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const SAMPLES: &str = "aformat=sample_fmts=fltp:channel_layouts=mono|stereo";
// ffmpeg's own mono to stereo is 3 dB quieter, and its stereo to mono 3 dB louder.
const TO_STEREO: &str = "pan=stereo|FL=FL+FC|FR=FR+FC";
const TO_MONO: &str = "pan=mono|FC=FC+0.5*FL+0.5*FR";
const DENOISE_DELAY: u32 = 480;
const DENOISE_BLOCK: u32 = 480;
const FADE: i64 = 2 * SAMPLE_RATE as i64;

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

pub(super) fn music(music: &Music, samples: i64) -> String {
    let fade = FADE.min(samples);
    let bed = format!(
        "[1:a:0]aresample={SAMPLE_RATE},{SAMPLES},{TO_STEREO},volume={},asetpts=N/SR/TB,\
         atrim=end_sample={samples},afade=t=out:ss={}:ns={fade}[bed]",
        music.volume,
        samples - fade
    );
    let mix = "amix=inputs=2:normalize=0:duration=first[out]";
    let ducking = &music.ducking;
    if !ducking.enabled {
        return format!("{bed};[0:a][bed]{mix}");
    }
    // Unequal blocks of the two inputs would change the result from run to run.
    format!(
        "{bed};[0:a]asplit[voice][key];[bed]asetnsamples=1024[b];[key]asetnsamples=1024[k];\
         [b][k]sidechaincompress=threshold={}:ratio={}:attack=20:release=400[duck];\
         [voice][duck]{mix}",
        ducking.threshold, ducking.ratio
    )
}

pub(super) fn finish_args(music: Option<&(PathBuf, String)>, out: &str) -> Vec<OsString> {
    let rate = SAMPLE_RATE.to_string();
    let mut args: Vec<OsString> = ["-f", "f32le", "-ar", &rate, "-ac", "2", "-i", "pipe:0"]
        .map(OsString::from)
        .into();
    match music {
        Some((path, graph)) => {
            args.extend(["-stream_loop", "-1", "-i"].map(OsString::from));
            args.extend([file(path), "-filter_complex".into(), graph.into()]);
            args.extend(["-map", "[out]"].map(OsString::from));
        }
        None => args.extend(["-map", "0:a"].map(OsString::from)),
    }
    args.extend(["-c:a", "pcm_f32le", "-rf64", "auto", "-f", "wav", out].map(OsString::from));
    args
}
