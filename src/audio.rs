use crate::{picking::Picking, Preferences, PATTERNS};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    mpsc::{sync_channel, Receiver},
    Arc, Mutex,
};

fn click_gain(percent: u32, peak: f32, accent: bool) -> f32 {
    let level = percent.min(100) as f32 * 0.01;
    level * (if accent { 0.96 } else { 0.78 }) / peak.max(0.001)
}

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
    fn sample(&mut self, now: f64, beat: f64) -> f32 {
        // Use the metronome clock directly so triplets never accumulate rounding error.
        let position = now / beat * self.division as f64;
        if !(0. ..68. * self.division as f64).contains(&position) {
            return 0.;
        }
        let slot = position.floor() as usize;
        if self.last != slot {
            self.last = slot;
            self.level = self.control.load(Relaxed).min(100) as f32 * 0.0075;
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
pub struct PlaybackClock {
    epoch: std::time::Instant,
    zero: std::sync::atomic::AtomicU64,
}
impl PlaybackClock {
    fn new() -> Self {
        Self {
            epoch: std::time::Instant::now(),
            zero: std::sync::atomic::AtomicU64::new(f64::NAN.to_bits()),
        }
    }
    fn anchor(&self, base: f64, delay: f64) {
        let start = self.epoch.elapsed().as_secs_f64() + delay - base;
        self.zero.store(start.to_bits(), Relaxed);
    }
    pub fn seconds(&self) -> Option<f64> {
        let start = f64::from_bits(self.zero.load(Relaxed));
        start
            .is_finite()
            .then(|| self.epoch.elapsed().as_secs_f64() - start)
    }
}
pub struct Session {
    pub guide_volume: Arc<AtomicU32>,
    pub click_volume: Arc<AtomicU32>,
    pub count: Arc<AtomicU32>,
    slot: Slot,
    pub hits: Receiver<f64>,
    pub elapsed: Arc<PlaybackClock>,
    pub peak: Arc<AtomicU32>,
    pub failed: Arc<AtomicBool>,
    pub beat: f64,
    pub offset: f64,
}

type Render = Box<dyn FnMut(u32, &[f32], &mut [f32]) + Send>;
#[derive(Clone, Default)]
pub struct Slot(Arc<Mutex<Option<Render>>>);
impl Slot {
    // The JACK thread never waits for the UI. Both outputs are silent at rest.
    pub fn render(&self, frame: u32, input: &[f32], output: &mut [f32]) {
        output.fill(0.);
        if let Ok(mut slot) = self.0.try_lock() {
            if let Some(render) = slot.as_mut() {
                render(frame, input, output);
            }
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.slot.0.lock().unwrap().take();
    }
}
impl Session {
    pub fn start(
        slot: Slot,
        p: &Preferences,
        preview: bool,
        sample_rate: u32,
        capture: u32,
        playback: u32,
    ) -> Self {
        let bpm = p.bpm;
        let division = PATTERNS[p.pattern].1;
        let click_percent = p.click_percent;
        let guide_percent = if p.guide { p.guide_percent } else { 0 };
        let rate = sample_rate as f64;
        let offset = p.offset / 1000. + (capture as f64 + playback as f64) / rate;
        let mut detector = Picking::new(sample_rate, p.gain, p.sense);
        let (source_rate, tick) = load_click();
        let tick_peak = tick.iter().map(|x| x.abs()).fold(0., f32::max);
        let click_volume = Arc::new(AtomicU32::new(click_percent));
        let control = click_volume.clone();
        let guide_volume = Arc::new(AtomicU32::new(guide_percent));
        let mut guide = Guide::new(
            division,
            guide_volume.clone(),
            source_rate,
            &tick,
            tick_peak,
        );
        let mut last_beat = -1i32;
        let mut volume = 0.;
        let beat = 60. / bpm;
        let elapsed = Arc::new(PlaybackClock::new());
        let peak = Arc::new(AtomicU32::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let (tx, hits) = sync_channel(256);

        let count = Arc::new(AtomicU32::new(0));
        let counter = count.clone();
        let err = failed.clone();
        let level = peak.clone();
        let clock = elapsed.clone();
        let mut buf = [0.; 128];
        let mut n = 0;
        let mut origin = None;
        let mut next = 0;
        let render = move |frame: u32, input: &[f32], output: &mut [f32]| {
            let start = *origin.get_or_insert(frame);
            if frame != next {
                n = 0;
            }
            next = frame.wrapping_add(input.len() as u32);
            let base = frame.wrapping_sub(start) as f64 / rate;
            clock.anchor(base, playback as f64 / rate);
            let mut max = 0f32;
            for (i, (&sample, out)) in input.iter().zip(output).enumerate() {
                let now = base + i as f64 / rate;
                max = max.max(sample.abs());
                buf[n] = sample;
                n += 1;
                if n == buf.len() {
                    if let Some(onset) = detector.detect(&buf, now - 127. / rate) {
                        if preview {
                            counter.fetch_add(1, Relaxed);
                        } else if tx.try_send(onset - 4. * beat - offset).is_err() {
                            err.store(true, Relaxed);
                        }
                    }
                    n = 0;
                }
                if preview {
                    continue;
                }
                let k = (now / beat).floor();
                let speed = if (k as usize).is_multiple_of(4) {
                    1.95
                } else {
                    1.60
                };
                let pos = (now - k * beat) * source_rate * speed;
                let idx = pos as usize;
                // Latch the new volume at each onset, never midway through a click.
                if k as i32 != last_beat {
                    last_beat = k as i32;
                    volume = if (0..68).contains(&last_beat) {
                        click_gain(control.load(Relaxed), tick_peak, last_beat % 4 == 0)
                    } else {
                        0.
                    };
                }
                let value = if idx + 1 < tick.len() {
                    tick[idx] + (tick[idx + 1] - tick[idx]) * pos.fract() as f32
                } else {
                    0.
                };
                let combined = value * volume + guide.sample(now, beat);
                // Soft limit only coincident peaks above 85% of full scale.
                let excess = combined.abs() - 0.85;
                let value = if excess > 0. {
                    combined.signum() * (0.85 + 0.15 * excess / (0.15 + excess))
                } else {
                    combined
                };

                *out = value;
            }
            level.fetch_max(max.to_bits(), Relaxed);
        };
        *slot.0.lock().unwrap() = Some(Box::new(render));
        Self {
            slot,
            click_volume,
            guide_volume,
            hits,
            elapsed,
            peak,
            failed,
            beat,
            offset,
            count,
        }
    }
}
#[test]
fn jack_preview_and_stop_are_silent() {
    let slot = Slot::default();
    let mut out = [1.; 256];
    for preview in [true, false] {
        let session = Session::start(slot.clone(), &Preferences::default(), preview, 48000, 0, 0);
        slot.render(u32::MAX - 100, &[0.5; 256], &mut out);
        assert_eq!(out.iter().all(|v| *v == 0.), preview);
        assert_eq!(f32::from_bits(session.peak.load(Relaxed)), 0.5);
        slot.render(155, &[0.; 256], &mut out);
        drop(session);
        slot.render(411, &[1.; 256], &mut out);
        assert_eq!(out, [0.; 256]);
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
        assert_ne!(g.sample(0., beat), 0.);
        for i in 0..68 * division {
            let onset = (i as f64 / division as f64) * beat;
            assert_eq!(g.sample(onset - 0.001, beat), 0.);
            let enabled = i % 5 != 1;
            control.store(if enabled { 80 } else { 0 }, Relaxed);
            assert_eq!(g.sample(onset + 1e-9, beat) != 0., enabled);
            assert_eq!(g.sample(onset + 0.03, beat), 0.);
        }
        assert_eq!(g.sample(68. * beat + 1e-9, beat), 0.);
    }
}
