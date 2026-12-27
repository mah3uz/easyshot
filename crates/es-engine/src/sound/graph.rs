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
const FADE: i64 = 2 * SAMPLE_RATE as i64;

pub(super) struct Track {
    index: u32,
    later: i64,
    volume: f64,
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
        let rate = i64::from(SAMPLE_RATE);
        Track {
            index: track.audio_index,
            later: (2 * later.0 * rate + Ticks::PER_SECOND).div_euclid(2 * Ticks::PER_SECOND),
            volume: track.volume,
            // It is made for speech, and takes music and app sounds away.
            denoise: audio.denoise && track.role != Some(AudioTrack::System),
            mono: audio.mono,
        }
    }

    pub fn denoises(&self) -> bool {
        self.denoise
    }
}

pub(super) fn premix(tracks: &[Track], picture_sample: i64, model: &str) -> String {
    let mut graph = String::new();
    for (i, t) in tracks.iter().enumerate() {
        let first = picture_sample - t.later;
        graph += &format!(
            "[0:a:{}]aresample={SAMPLE_RATE}:async=1:min_comp=0.00001:min_hard_comp=0.04:first_pts={first},{SAMPLES}",
            t.index
        );
        if t.mono {
            graph += &format!(",{TO_MONO}");
        }
        if t.denoise {
            graph += &format!(
                ",apad=pad_len={DENOISE_DELAY},arnndn=m={model},atrim=start_sample={DENOISE_DELAY}"
            );
        }
        if t.volume != 1.0 {
            graph += &format!(",volume={}", t.volume);
        }
        graph += &format!(",{TO_STEREO},asetpts=N/SR/TB[t{i}];");
    }
    for i in 0..tracks.len() {
        graph += &format!("[t{i}]");
    }
    match tracks.len() {
        1 => graph += "anull[out]",
        n => graph += &format!("amix=inputs={n}:normalize=0:duration=longest[out]"),
    }
    graph
}

pub(super) fn premix_args(input: &Path, graph: String, out: &str) -> Vec<OsString> {
    let mut args = vec!["-copyts".into(), "-i".into(), file(input)];
    args.extend(["-filter_complex".into(), graph.into()]);
    args.extend(["-map", "[out]", "-f", "f32le", out].map(OsString::from));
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

pub(super) fn file(path: &Path) -> OsString {
    let mut url = OsString::from("file:");
    url.push(path);
    url
}
