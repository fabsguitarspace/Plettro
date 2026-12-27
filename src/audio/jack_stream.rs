use super::*;
use crate::{Preferences, PATTERNS};
use std::sync::Mutex;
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
pub struct Guard {
    slot: Slot,
}
impl Drop for Guard {
    fn drop(&mut self) {
        self.slot.0.lock().unwrap().take();
    }
}
impl Session {
    pub fn start_jack(
        trace: Arc<Trace>,
        slot: Slot,
        p: &Preferences,
        preview: bool,
        sample_rate: u32,
        capture: u32,
        playback: u32,
    ) -> (Self, Arc<AtomicU32>) {
        trace.input.jack(sample_rate, 1);
        trace.output.jack(sample_rate, 2);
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

        let (tx, hits) = sync_channel(256);

        let count = Arc::new(AtomicU32::new(0));
        let counter = count.clone();

        let level = peak.clone();
        let clock = elapsed.clone();
        let mut buf = [0.; 128];
        let mut n = 0;
        let mut origin = None;
        let mut next = 0;
        let render = move |frame: u32, input: &[f32], output: &mut [f32]| {
            trace.input.block(input.len(), trace.ms());
            trace.output.block(output.len(), trace.ms());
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
                            trace.fail("attacks.queue", None);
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
                        trace.clicks.fetch_add(1, Relaxed);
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
        (
            Self {
                driver: Driver {
                    _stop: None,
                    _jack: Some(Guard { slot }),
                    ready: Arc::new(AtomicBool::new(true)),
                    started: std::time::Instant::now(),
                },
                click_volume,
                guide_volume,
                hits,
                elapsed,
                peak,

                beat,
                offset,
            },
            count,
        )
    }
}
#[test]
fn jack_preview_and_stop_are_silent() {
    let slot = Slot::default();
    let mut out = [1.; 256];
    for preview in [true, false] {
        let session = Session::start_jack(
            Arc::new(Trace::new(&Preferences::default(), "test")),
            slot.clone(),
            &Preferences::default(),
            preview,
            48000,
            0,
            0,
        )
        .0;
        slot.render(u32::MAX - 100, &[0.5; 256], &mut out);
        assert_eq!(out.iter().all(|v| *v == 0.), preview);
        assert_eq!(f32::from_bits(session.peak.load(Relaxed)), 0.5);
        slot.render(155, &[0.; 256], &mut out);
        drop(session);
        slot.render(411, &[1.; 256], &mut out);
        assert_eq!(out, [0.; 256]);
    }
}
