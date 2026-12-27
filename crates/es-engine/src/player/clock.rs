use super::sound::Sound;
use es_model::studio::Ticks;
use std::time::{Duration, Instant};

const NEAR_THE_END: Ticks = Ticks::from_millis(100);

enum Run {
    Held,
    Wall(Instant),
    Sound,
}

pub(super) struct Clock {
    rate: u32,
    at: Ticks,
    run: Run,
    sound: Option<Sound>,
}

impl Clock {
    pub fn new() -> Clock {
        Clock {
            rate: 1,
            at: Ticks::ZERO,
            run: Run::Held,
            sound: None,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn running(&self) -> bool {
        !matches!(self.run, Run::Held)
    }

    pub fn now(&mut self) -> Ticks {
        match &self.run {
            Run::Held => self.at,
            Run::Wall(since) => {
                let ticks = since.elapsed().as_nanos() * u128::from(self.rate) * 9 / 100_000;
                self.at + Ticks(ticks as i64)
            }
            Run::Sound => {
                let position = self.sound.as_ref().and_then(Sound::position);
                self.at = self.at.max(position.unwrap_or(self.at));
                self.at
            }
        }
    }

    pub fn until(&mut self, t: Ticks) -> Duration {
        let left = (t - self.now()).0.max(0).unsigned_abs();
        Duration::from_nanos(left * 100_000 / 9 / u64::from(self.rate))
    }

    pub fn hold(&mut self) {
        self.at = self.now();
        if matches!(self.run, Run::Sound)
            && let Some(sound) = &self.sound
        {
            sound.pause();
        }
        self.run = Run::Held;
    }

    pub fn move_to(&mut self, t: Ticks) {
        self.hold();
        self.at = t;
    }

    pub fn start(&mut self) {
        if self.running() {
            return;
        }
        self.run = Run::Wall(Instant::now());
        if let Some(sound) = self.sound.as_ref().filter(|s| self.at < s.length()) {
            match sound.play_from(self.at, self.rate) {
                Ok(()) => self.run = Run::Sound,
                Err(error) => tracing::warn!(error, "the sound did not start"),
            }
        }
    }

    pub fn set_rate(&mut self, rate: u32) {
        self.held(|clock| clock.rate = rate);
    }

    pub fn set_sound(&mut self, sound: Option<Sound>) -> Option<Sound> {
        self.held(|clock| std::mem::replace(&mut clock.sound, sound))
    }

    fn held<T>(&mut self, change: impl FnOnce(&mut Clock) -> T) -> T {
        let running = self.running();
        self.hold();
        let result = change(self);
        if running {
            self.start();
        }
        result
    }

    /// An end reported just before a seek away from it is out of date.
    pub fn sound_ended(&mut self) {
        let Some(length) = self.sound.as_ref().map(Sound::length) else {
            return;
        };
        if matches!(self.run, Run::Sound) && self.now() + NEAR_THE_END >= length {
            self.hold();
            self.at = self.at.max(length);
            self.run = Run::Wall(Instant::now());
        }
    }
}
