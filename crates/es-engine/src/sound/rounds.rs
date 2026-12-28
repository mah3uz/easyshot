use super::curve::SEAM;
use super::graph::samples_in;
use super::prepared::Reader;
use es_model::studio::{MIN_CLIP, Ticks};
use es_studio::{Frame, FreeSound, SAMPLE_RATE, SoundSource};
use std::io;
use std::ops::Range;

#[derive(Clone, Copy)]
enum Seam {
    /// The file from its first to its last sample goes on as it is, as a loop is made to.
    Plain,
    /// The end fades into what the file has before the start.
    Before(i64),
    /// The start fades in over what the file has after the end.
    After(i64),
}

pub(super) struct Rounds {
    reader: Reader,
    /// Where to read from first, counted on through the rounds.
    pub first: Ticks,
    start: i64,
    length: i64,
    seam: Seam,
    scratch: Vec<Frame>,
}

fn time_of(sample: i64) -> Ticks {
    let (n, d) = (sample * Ticks::PER_SECOND, i64::from(SAMPLE_RATE));
    Ticks((2 * n + d).div_euclid(2 * d))
}

impl Rounds {
    pub fn new(reader: Reader, piece: &FreeSound) -> io::Result<Rounds> {
        let mut rounds = Rounds {
            reader,
            first: piece.start,
            start: 0,
            length: i64::MAX,
            seam: Seam::Plain,
            scratch: Vec::new(),
        };
        if !piece.repeats {
            return Ok(rounds);
        }
        let (start, mut end) = (samples_in(piece.start), samples_in(piece.end));
        let whole = rounds.reader.length()?;
        if piece.plays_out && whole - start >= samples_in(MIN_CLIP) {
            end = whole;
        }
        rounds.seam = match (start.min(SEAM), (whole - end).min(SEAM)) {
            (before @ 1.., _) => Seam::Before(before),
            (_, after @ 1..) => Seam::After(after),
            _ => Seam::Plain,
        };
        (rounds.start, rounds.length) = (start, end - start);
        if piece.begins != piece.start {
            // A round later, so that there is one before it to go over from.
            rounds.first = time_of(samples_in(piece.begins) + rounds.length);
        }
        Ok(rounds)
    }

    /// In samples of a round: what is not plain, and how far from there the other sound is.
    fn mixed(&self, is_first: bool) -> (Range<i64>, i64) {
        match self.seam {
            Seam::Before(n) => (self.length - n..self.length, -self.length),
            Seam::After(n) if !is_first => (0..n, self.length),
            Seam::After(_) | Seam::Plain => (self.length..self.length, 0),
        }
    }

    fn read_whole(&mut self, first: i64, out: &mut [Frame]) -> io::Result<()> {
        let n = self.reader.read(first, out)?;
        out[n..].fill([0.0; 2]);
        Ok(())
    }
}

impl SoundSource<()> for Rounds {
    fn read(&mut self, (): (), first: i64, out: &mut [Frame]) -> io::Result<usize> {
        let mut done = 0;
        while done < out.len() {
            let at = first + done as i64 - self.start;
            let is_first = at < self.length;
            let into = if is_first { at } else { at % self.length };
            let (mixed, apart) = self.mixed(is_first);
            let until = [mixed.start, mixed.end, self.length];
            let until = until.into_iter().find(|&u| into < u);
            let left = until.map_or(1, |until| until - into);
            let n = left.min((out.len() - done) as i64) as usize;
            let part = &mut out[done..done + n];
            self.read_whole(self.start + into, part)?;
            if mixed.contains(&into) {
                let mut other = std::mem::take(&mut self.scratch);
                other.resize(n, [0.0; 2]);
                self.read_whole(self.start + into + apart, &mut other)?;
                let length = (mixed.end - mixed.start) as f32;
                for (i, (frame, other)) in (into - mixed.start..).zip(part.iter_mut().zip(&other)) {
                    let along = i as f32 / length;
                    let gain = if apart < 0 { along } else { 1.0 - along };
                    *frame = [0, 1].map(|c| frame[c] + gain * (other[c] - frame[c]));
                }
                self.scratch = other;
            }
            done += n;
        }
        Ok(done)
    }
}
