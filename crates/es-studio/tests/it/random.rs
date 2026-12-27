use es_model::studio::*;

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn from(&mut self, low: i64, high: i64) -> i64 {
        low + (self.next() % (high - low + 1) as u64) as i64
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.from(0, items.len() as i64 - 1) as usize]
    }

    pub fn speed(&mut self) -> Speed {
        if self.from(0, 1) == 0 {
            self.pick(&Speed::PRESETS)
        } else {
            Speed::from_percent(self.from(25, 800) as u32).expect("a speed")
        }
    }

    /// Half of the lengths are whole milliseconds, where ties between two frames happen.
    pub fn span(&mut self, source: &Source, shortest: Ticks) -> SourceSpan {
        let grain = self.pick(&[1, 90]);
        let longest = self.pick(&[shortest.0 * 2 + 180, source.duration.0]);
        let length = self.from(shortest.0 / grain + 1, longest / grain) * grain;
        let start = self.from(0, (source.duration.0 - length) / grain) * grain;
        SourceSpan {
            source: source.id,
            start: Ticks(start),
            end: Ticks(start + length),
        }
    }

    pub fn document(&mut self, fps: FrameRate) -> EditDocument {
        let mut doc = empty(fps);
        for _ in 0..self.from(1, 12) {
            let speed = self.speed();
            let source = doc.sources[self.from(0, 2) as usize].clone();
            let span = self.span(&source, shortest_at(speed));
            let mut clip = Clip::new(doc.next_id.mint(), span);
            clip.speed_percent = speed;
            doc.clips.push(clip);
        }
        self.add_lane_items(&mut doc);
        assert_eq!(doc.check(), Ok(()));
        doc
    }

    fn add_lane_items(&mut self, doc: &mut EditDocument) {
        for source in doc.sources.clone() {
            let span = self.span(&source, Ticks(1));
            let id = doc.next_id.mint();
            doc.zoom.cues.push(ZoomCue::new(id, span, CueOrigin::Auto));
            doc.masks.push(Mask {
                id: doc.next_id.mint(),
                span: self.span(&source, Ticks(1)),
                rect: UnitRect::FULL,
                effect: MaskEffect::BLUR,
            });
            doc.markers.push(Marker {
                id: doc.next_id.mint(),
                time: SourceTime {
                    source: source.id,
                    at: span.start,
                },
                name: String::new(),
            });
        }
    }
}

pub fn shortest_at(speed: Speed) -> Ticks {
    Ticks(MIN_CLIP.0 * i64::from(speed.percent()).max(100) / 100 + 1)
}

pub fn empty(fps: FrameRate) -> EditDocument {
    let mut doc = EditDocument {
        fps,
        ..EditDocument::default()
    };
    for seconds in [20, 45, 130] {
        let id = doc.next_id.mint();
        doc.sources.push(Source {
            id,
            kind: SourceKind::Recorded,
            path: "screen.mkv".into(),
            camera_path: None,
            duration: Ticks(seconds * Ticks::PER_SECOND + seconds),
            width: 1920,
            height: 1080,
            rotation: 0,
            fps: FrameRate::FPS_60,
            offsets: Offsets::default(),
        });
    }
    doc
}

pub fn add(doc: &mut EditDocument, source: usize, ms: std::ops::Range<i64>, percent: u32) {
    let mut clip = Clip::new(
        doc.next_id.mint(),
        SourceSpan {
            source: doc.sources[source].id,
            start: Ticks::from_millis(ms.start),
            end: Ticks::from_millis(ms.end),
        },
    );
    clip.speed_percent = Speed::from_percent(percent).expect("a speed");
    doc.clips.push(clip);
}

pub fn rates() -> Vec<FrameRate> {
    [
        (24, 1),
        (25, 1),
        (30_000, 1001),
        (30, 1),
        (60_000, 1001),
        (60, 1),
        (144, 1),
        (16_777, 280),
    ]
    .into_iter()
    .map(|(num, den)| FrameRate::new(num, den).expect("a frame rate"))
    .collect()
}

pub fn for_many(mut check: impl FnMut(&mut Random, EditDocument)) {
    for (i, fps) in rates().into_iter().enumerate() {
        for seed in 0..400 {
            let mut random = Random::new(seed + 1000 * i as u64);
            let doc = random.document(fps);
            check(&mut random, doc);
        }
    }
}
