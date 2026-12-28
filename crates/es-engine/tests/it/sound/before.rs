use super::media::*;
use es_model::studio::*;

fn edited(volumes: [f64; 3], speeds: [u32; 3]) -> Project {
    let mut p = Project::new();
    let stereo = Sound {
        channels: 2,
        ..sound(|i| 0.2 * noise(i), 6)
    };
    p.source(&[stereo, sound(|i| 0.3 * noise(i + 5000), 5)]);
    p.source(&[sound(|i| 0.4 * noise(i - 99), 4)]);
    p.doc.sources[0].offsets.mic = Ticks::from_millis(35);
    for (track, volume) in p.doc.audio.tracks.iter_mut().zip(volumes) {
        track.volume = volume;
    }
    p.clip(0, 13..1717, speeds[0]);
    p.clip(0, 1717..2500, speeds[0]);
    p.clip(1, 300..2300, speeds[1]);
    p.clip(0, 2500..3000, 200);
    p.clip(0, 3100..5900, speeds[2]);
    p.doc.clips[3].sped_audio = SpedAudio::Mute;
    p
}

/// Taken from this module as it was when it mixed the tracks of a source in ffmpeg.
const PLAIN: u64 = 0x3FA7_7FF6_4D33_A12F;
const LOUDER: [[f64; 2]; 12] = [
    [-0.19119865, -0.11931029],
    [-0.21509646, -0.14748222],
    [0.16328512, 0.27684012],
    [0.15531716, 0.24300790],
    [0.11340977, 0.11340977],
    [-0.12999772, -0.12999772],
    [0.06652009, 0.06652009],
    [-0.09505019, -0.09505019],
    [-0.21541521, -0.20609012],
    [0.00520934, 0.02630540],
    [-0.22547844, -0.23618111],
    [0.11439060, 0.01645879],
];
const FASTER: [[f64; 2]; 12] = [
    [-0.03134046, -0.00068862],
    [0.01720176, -0.09446500],
    [0.13313776, 0.12711313],
    [0.30271408, 0.29100108],
    [0.04350039, 0.05842954],
    [0.05028445, -0.00903449],
    [-0.42839447, -0.27834967],
    [0.15449682, 0.05391562],
    [-0.00114539, -0.00114539],
    [-0.12197817, -0.12197817],
    [0.00000000, 0.00000000],
    [-0.44153717, -0.24042290],
];

#[test]
fn a_document_without_pieces_sounds_bit_for_bit_as_it_did() {
    let got = edited([1.0; 3], [100; 3]).heard();
    assert_eq!(got.len(), 361_600);
    let bytes = got.iter().flatten().flat_map(|x| x.to_le_bytes());
    let sum = bytes.fold(0xCBF2_9CE4_8422_2325, |sum: u64, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3)
    });
    assert_eq!(sum, PLAIN);
}

#[test]
fn volumes_and_speeds_sound_as_they_did() {
    for (speeds, want) in [([100; 3], LOUDER), ([50, 150, 400], FASTER)] {
        let got = edited([0.7, 1.3, 0.35], speeds).heard();
        for (frame, want) in got[5000..].iter().step_by(30_000).zip(want) {
            for (got, want) in frame.iter().zip(want) {
                assert!((f64::from(*got) - want).abs() < 1e-6, "{got} {want}");
            }
        }
    }
}
