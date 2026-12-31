use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc,
};
fn click_gain(percent: u32, peak: f32, accent: bool) -> f32 {
    let level = percent.min(100) as f32 * 0.01;
    level * (if accent { 0.96 } else { 0.78 }) / peak.max(0.001)
}

/// Clicks in the free exercise: the count-in and 16 bars.
const BEATS: usize = 68;
/// Tells which guide positions are silent, counted from the first click.
pub type Rest = Box<dyn Fn(usize) -> bool + Send>;
/// Another sound at a time from the first click, given the length of a beat.
pub type Extra = Box<dyn FnMut(f64, f64) -> f32 + Send>;

struct Guide {
    division: usize,
    last: usize,
    level: f32,
    samples: Vec<f32>,
    rate: f64,
    control: Arc<AtomicU32>,
}
impl Guide {
    fn new(division: usize, control: Arc<AtomicU32>, rate: f64, tick: &[f32], peak: f32) -> Self {
        // Shorter, lower click, derived from the same local metronome sample.
        let samples = tick
            .iter()
            .take((rate * 0.026) as usize)
            .enumerate()
            .map(|(i, x)| {
                let fade = ((0.026 - i as f64 / rate) / 0.008).clamp(0., 1.);
                *x * fade as f32 / peak.max(0.001)
            })
            .collect();
        Self {
            division,
            last: usize::MAX,
            level: 0.,
            samples,
            rate,
            control,
        }
    }
    /// `beats` is None in an endless exercise.
    fn sample(&mut self, now: f64, beat: f64, beats: Option<usize>, rest: Option<&Rest>) -> f32 {
        // Use the metronome clock directly so triplets never accumulate rounding error.
        let position = now / beat * self.division as f64;
        if position < 0. || beats.is_some_and(|n| position >= (n * self.division) as f64) {
            return 0.;
        }
        let slot = position.floor() as usize;
        if self.last != slot {
            self.last = slot;
            self.level = if rest.is_some_and(|rest| rest(slot)) {
                0.
            } else {
                self.control.load(Relaxed).min(100) as f32 * 0.0075
            };
        }
        let pos = position.fract() * beat * self.rate / self.division as f64;
        let i = pos as usize;
        if i + 1 >= self.samples.len() {
            return 0.;
        }
        self.level
            * (self.samples[i] + (self.samples[i + 1] - self.samples[i]) * pos.fract() as f32)
    }
}
#[test]
fn metronome_volume() {
    for peak in [0.1, 0.4466858, 1.] {
        for accent in [true, false] {
            let amplitude = |value| click_gain(value, peak, accent) * peak;
            assert_eq!(amplitude(0), 0.);
            assert!(amplitude(70) > 0.45);
            assert!(amplitude(100) > amplitude(70));
            assert!(amplitude(100) < 1.);
            assert_eq!(amplitude(150), amplitude(100));
        }
        assert!(click_gain(70, peak, true) > click_gain(70, peak, false));
    }
}

fn load_click() -> (f64, Vec<f32>) {
    let rate = 48000.;
    let samples = (0..2880)
        .map(|i| {
            let t = i as f64 / rate;
            let phase = std::f64::consts::TAU * t;
            let wood = (930. * phase).cos() + 0.42 * (1540. * phase).cos();
            (wood * (-100. * t).exp() * (1. - i as f64 / 2879.)) as f32
        })
        .collect();
    (rate, samples)
}

#[test]
fn click_has_immediate_attack_and_silent_tail() {
    let (rate, tick) = load_click();
    assert!(tick[0].abs() >= 0.015);
    assert_eq!(tick.last(), Some(&0.));
    assert!((tick.len() as f64 / rate - 0.060).abs() < 0.001);
    assert!(tick[..rate as usize / 100].iter().any(|v| v.abs() > 0.1));
}

#[test]
fn guide_matches_grid_and_switches_at_onsets() {
    let (rate, tick) = load_click();
    let peak = tick.iter().map(|x| x.abs()).fold(0., f32::max);
    for division in [1, 2, 3, 4, 6] {
        let control = Arc::new(AtomicU32::new(80));
        let mut g = Guide::new(division, control.clone(), rate, &tick, peak);
        let beat = 60. / 173.;
        let end = Some(BEATS);
        assert_ne!(g.sample(0., beat, end, None), 0.);
        for i in 0..68 * division {
            let onset = (i as f64 / division as f64) * beat;
            assert_eq!(g.sample(onset - 0.001, beat, end, None), 0.);
            let enabled = i % 5 != 1;
            control.store(if enabled { 80 } else { 0 }, Relaxed);
            assert_eq!(g.sample(onset + 1e-9, beat, end, None) != 0., enabled);
            assert_eq!(g.sample(onset + 0.03, beat, end, None), 0.);
        }
        assert_eq!(g.sample(68. * beat + 1e-9, beat, end, None), 0.);
        control.store(80, Relaxed);
        assert_ne!(g.sample(68. * beat + 1e-9, beat, None, None), 0.);
        assert_ne!(g.sample(400. * beat + 1e-9, beat, None, None), 0.);
    }
}

pub struct Metronome {
    pub click: Arc<AtomicU32>,
    pub guide_volume: Arc<AtomicU32>,
    /// Beats to play, count-in included, unless continuous.
    pub beats: usize,
    pub rest: Option<Rest>,
    /// Mixed with the click and guide before the limiter.
    pub extra: Option<Extra>,
    continuous: bool,
    guide: Guide,
    tick: Vec<f32>,
    peak: f32,
    last: i32,
    volume: f32,
}
impl Metronome {
    pub fn new(division: usize, continuous: bool) -> Self {
        let (rate, tick) = load_click();
        let peak = tick.iter().map(|x| x.abs()).fold(0., f32::max);
        let guide_volume = Arc::new(AtomicU32::new(0));
        let guide = Guide::new(division, guide_volume.clone(), rate, &tick, peak);
        Self {
            click: Arc::new(AtomicU32::new(0)),
            guide_volume,
            beats: BEATS,
            rest: None,
            extra: None,
            continuous,
            guide,
            tick,
            peak,
            last: -1,
            volume: 0.,
        }
    }
    pub fn reset(&mut self, division: usize, continuous: bool) {
        self.last = -1;
        self.guide.last = usize::MAX;
        self.guide.division = division;
        self.continuous = continuous;
    }
    pub fn sample(&mut self, now: f64, beat: f64, onset: impl FnOnce(u32)) -> f32 {
        let beats = (!self.continuous).then_some(self.beats);
        let k = (now / beat).floor();
        let accent = k as i32 % 4 == 0;
        if k as i32 != self.last {
            self.last = k as i32;
            self.volume = if self.last >= 0 && beats.is_none_or(|n| self.last < n as i32) {
                onset(self.last as u32 + 1);
                click_gain(self.click.load(Relaxed), self.peak, accent)
            } else {
                0.
            };
        }
        let pos = (now - k * beat) * self.guide.rate * if accent { 1.95 } else { 1.60 };
        let i = pos as usize;
        let value = if i + 1 < self.tick.len() {
            self.tick[i] + (self.tick[i + 1] - self.tick[i]) * pos.fract() as f32
        } else {
            0.
        };
        let extra = self.extra.as_mut().map_or(0., |sound| sound(now, beat));
        let guide = self.guide.sample(now, beat, beats, self.rest.as_ref());
        let combined = value * self.volume + guide + extra;
        let excess = combined.abs() - 0.85;
        if excess > 0. {
            combined.signum() * (0.85 + 0.15 * excess / (0.15 + excess))
        } else {
            combined
        }
    }
}
