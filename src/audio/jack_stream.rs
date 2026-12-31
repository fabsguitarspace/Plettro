use super::*;
use crate::{Preferences, PATTERNS};
use std::sync::Mutex;

pub enum Mode {
    Exercise,
    Practice(Arc<Plan>),
    Preview { tuning: bool },
    Calibration(Arc<crate::calibration::Probe>),
}
type Render = Box<dyn FnMut(u32, &[f32], &mut [f32]) + Send>;
#[derive(Clone, Default)]
pub struct Slot {
    render: Arc<Mutex<Option<Render>>>,
    pub xrun: Arc<AtomicBool>,
}
impl Slot {
    // The JACK thread never waits for the UI. Both outputs are silent at rest.
    pub fn render(&self, frame: u32, input: &[f32], output: &mut [f32]) {
        output.fill(0.);
        if let Ok(mut slot) = self.render.try_lock() {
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
        self.slot.render.lock().unwrap().take();
    }
}
impl Session {
    pub fn start_jack(
        trace: Arc<Trace>,
        slot: Slot,
        p: &Preferences,
        mode: Mode,
        route: crate::calibration::Route,
        capture: u32,
        playback: u32,
    ) -> std::io::Result<(Self, Arc<AtomicU32>, Arc<AtomicU32>)> {
        let sample_rate = route.rates[0];
        trace.input.jack(sample_rate, 1);
        trace.output.jack(sample_rate, 2);
        let bpm = p.bpm;
        let division = PATTERNS[p.pattern].1;
        let click_percent = p.click_percent;
        let guide_percent = if p.guide { p.guide_percent } else { 0 };
        let rate = sample_rate as f64;
        // JACK reports port latencies. The manual offset or profile only
        // corrects the residual, as with the other drivers.
        let capture_latency = capture as f64 / rate;
        trace.input.delay(capture_latency);
        trace.output.delay(playback as f64 / rate);
        let latency = capture_latency + playback as f64 / rate;
        let correction = p.correction(&route);
        let offset = correction / 1000. + latency;
        trace
            .timing
            .matched
            .store(p.automatic && p.profile(&route).is_some(), Relaxed);
        let _ = trace.timing.applied.set(correction);
        for (stored, frames) in trace.timing.buffers.iter().zip(route.buffers) {
            stored.store(frames, Relaxed);
        }
        let _ = trace.timing.route.set(route);
        let preview = matches!(mode, Mode::Preview { .. });
        let pitch = Arc::new(AtomicU32::new(0));
        let feed = match mode {
            Mode::Preview { tuning: true } => {
                Some(crate::tuner::start(sample_rate, pitch.clone())?)
            }
            _ => None,
        };
        let plan = match &mode {
            Mode::Practice(plan) => Some(plan.clone()),
            _ => None,
        };
        let probe = match mode {
            Mode::Calibration(probe) => Some((probe.capture(sample_rate)?, probe)),
            _ => None,
        };
        let continuous = p.continuous;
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
        guide.continuous = continuous;
        let beats = plan
            .as_ref()
            .and_then(|p| p.beats())
            .map_or(BEATS, |n| n + 4);
        guide.beats = beats;
        guide.plan = plan.clone();
        let melody_volume = Arc::new(AtomicU32::new(p.melody_level()));
        let mut melody = plan.clone().map(|p| Melody::new(p, melody_volume.clone()));
        let mut last_beat = -1i32;
        let mut volume = 0.;
        let beat = 60. / bpm;
        let elapsed = Arc::new(PlaybackClock::new());
        let peak = Arc::new(AtomicU32::new(0));

        let (tx, hits) = sync_channel(256);
        let notes = plan
            .map(|p| crate::pitch::start(sample_rate, p, tx.clone()))
            .transpose()?;

        let count = Arc::new(AtomicU32::new(0));
        let counter = count.clone();

        let level = peak.clone();
        let clock = elapsed.clone();
        let mut buf = [0.; 128];
        let mut n = 0;
        let mut origin = None;
        let mut next = 0;
        let mut previous = None;
        let mut elapsed_frames = 0u64;
        let xrun = slot.xrun.clone();
        xrun.store(false, Relaxed);
        let mut capture = Timeline::default();
        let mut playback_timeline = Timeline::default();
        let render = move |frame: u32, input: &[f32], output: &mut [f32]| {
            trace.input.block(input.len(), trace.ms());
            trace.output.block(output.len(), trace.ms());
            let lost = xrun.swap(false, Relaxed) || (origin.is_some() && frame != next);
            let start = *origin.get_or_insert(frame);
            if lost {
                n = 0;
                detector.reset_gap();
                if let Some(notes) = &notes {
                    notes.reset();
                }
                trace.input.xrun();
                trace.output.xrun();
            }
            next = frame.wrapping_add(input.len() as u32);
            // Unwrap the 32-bit JACK frame counter so continuous exercises can
            // run past its limit (about 24 hours at 48 kHz).
            elapsed_frames += frame.wrapping_sub(previous.replace(frame).unwrap_or(start)) as u64;
            let base = elapsed_frames as f64 / rate;
            if let Some((recording, probe)) = &probe {
                recording.push(base - latency, rate, input.iter().copied());
                // An Xrun invalidates the measurement: leave it pending and stay silent.
                if probe.result.get().is_none() && !trace.failed() && !trace.input.pending() {
                    for (i, out) in output.iter_mut().enumerate() {
                        *out = crate::calibration::signal(base + i as f64 / rate);
                    }
                }
                return;
            }
            if !preview {
                let grid = base - 4. * beat;
                let duration = input.len() as f64 / rate;
                capture.block(grid - offset, duration, true, &trace.input, &trace, &tx);
                playback_timeline.block(grid, duration, false, &trace.output, &trace, &tx);
            } else if lost {
                trace.input.resume(trace.input.generation());
                trace.output.resume(trace.output.generation());
            }
            clock.anchor(base, playback as f64 / rate);
            let mut max = 0f32;
            for (i, (&sample, out)) in input.iter().zip(output).enumerate() {
                let now = base + i as f64 / rate;
                max = max.max(sample.abs());
                buf[n] = sample;
                n += 1;
                if n == buf.len() {
                    if let Some(notes) = &notes {
                        notes.block(now - 127. / rate, buf);
                    }
                    if let Some(tuner) = &feed {
                        tuner.send(buf);
                    } else if let Some(onset) = detector.detect(&buf, now - 127. / rate) {
                        let grid = onset - 4. * beat - offset;
                        if preview {
                            counter.fetch_add(1, Relaxed);
                        } else if tx.try_send(Event::Attack(grid)).is_err() {
                            trace.fail("attacks.queue", None);
                        }
                        if let Some(notes) = &notes {
                            notes.attack(onset, grid);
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
                    volume = if last_beat >= 0 && (continuous || last_beat < beats as i32) {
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
                let notes = melody.as_mut().map_or(0., |p| p.sample(now, beat));
                let combined = value * volume + guide.sample(now, beat) + notes;
                // Soft limit only coincident peaks above 85% of full scale.
                let excess = combined.abs() - 0.85;
                let value = if excess > 0. {
                    combined.signum() * (0.85 + 0.15 * excess / (0.15 + excess))
                } else {
                    combined
                };

                *out = value;
            }
            trace.levels(max, 0, 0.);
            level.fetch_max(max.to_bits(), Relaxed);
        };
        *slot.render.lock().unwrap() = Some(Box::new(render));
        Ok((
            Self {
                driver: Driver {
                    _stop: None,
                    _jack: Some(Guard { slot }),
                    ready: Arc::new(AtomicBool::new(true)),
                    started: std::time::Instant::now(),
                },
                click_volume,
                guide_volume,
                melody_volume,
                hits,
                elapsed,
                peak,
                beat,
                latency: capture_latency,
            },
            count,
            pitch,
        ))
    }
}
#[cfg(test)]
fn test_route() -> crate::calibration::Route {
    crate::calibration::Route {
        devices: ["jack:in".into(), "jack:out".into()],
        asio: false,
        channel: 1,
        rates: [48000; 2],
        buffers: [256; 2],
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
            if preview {
                Mode::Preview { tuning: false }
            } else {
                Mode::Exercise
            },
            test_route(),
            0,
            0,
        )
        .unwrap()
        .0;
        slot.render(u32::MAX - 100, &[0.5; 256], &mut out);
        assert_eq!(out.iter().all(|v| *v == 0.), preview);
        assert_eq!(f32::from_bits(session.peak.load(Relaxed)), 0.5);
        slot.render(155, &[0.; 256], &mut out);
        if !preview {
            assert!(session
                .hits
                .try_iter()
                .all(|e| !matches!(e, Event::Gap { .. })));
            slot.render(923, &[0.; 256], &mut out);
            assert_eq!(
                session
                    .hits
                    .try_iter()
                    .filter(|e| matches!(e, Event::Gap { .. }))
                    .count(),
                2
            );
        }
        drop(session);
        slot.render(411, &[1.; 256], &mut out);
        assert_eq!(out, [0.; 256]);
    }
}

#[test]
fn jack_profile_corrects_attacks_without_double_latency() {
    let mut prefs = Preferences {
        offset: 7.,
        ..Default::default()
    };
    prefs.save_profile(crate::calibration::Profile {
        route: test_route(),
        ms: 24.,
        acoustic: false,
    });
    for (automatic, buffers, expected) in [
        (true, [256; 2], 24.),
        (true, [512; 2], 0.),
        (false, [256; 2], 7.),
    ] {
        prefs.automatic = automatic;
        let trace = Arc::new(Trace::new(&prefs, "test"));
        let slot = Slot::default();
        let route = crate::calibration::Route {
            buffers,
            ..test_route()
        };
        let session = Session::start_jack(
            trace.clone(),
            slot.clone(),
            &prefs,
            Mode::Exercise,
            route.clone(),
            480,
            960,
        )
        .unwrap()
        .0;
        assert_eq!(trace.timing.applied.get(), Some(&expected));
        assert_eq!(trace.timing.matched.load(Relaxed), expected == 24.);
        assert_eq!(trace.timing.ready(), Some(route));
        assert_eq!(session.latency, 0.01);
    }
}

#[test]
fn jack_continuous_keeps_clicking_after_16_bars() {
    for continuous in [false, true] {
        let prefs = Preferences {
            continuous,
            bpm: 200.,
            ..Default::default()
        };
        let trace = Arc::new(Trace::new(&prefs, "test"));
        let slot = Slot::default();
        let _session = Session::start_jack(
            trace.clone(),
            slot.clone(),
            &prefs,
            Mode::Exercise,
            test_route(),
            0,
            0,
        )
        .unwrap()
        .0;
        let mut out = [0.; 256];
        let mut late = 0f32;
        // Start close to the frame counter limit to cover the wrap as well.
        let start = u32::MAX - 48000;
        for i in 0..(80. * 0.3 * 48000. / 256.) as u32 {
            slot.render(start.wrapping_add(i * 256), &[0.; 256], &mut out);
            if i as f64 * 256. / 48000. > 70. * 0.3 {
                late = out.iter().fold(late, |m, v| m.max(v.abs()));
            }
        }
        assert_eq!(late > 0.1, continuous);
        assert_eq!(trace.clicks.load(Relaxed) > 68, continuous);
    }
}

#[test]
fn jack_guided_exercise_hears_the_notes_and_stops() {
    // One loop of a single C4 at 200 BPM: 4 beats of count-in and 8 of notes.
    let plan = Arc::new(Plan::new(0, 200., Some(1), 0));
    let prefs = Preferences {
        bpm: 200.,
        pattern: 3,
        gain: false,
        melody: true,
        ..Default::default()
    };
    let trace = Arc::new(Trace::new(&prefs, "test"));
    let slot = Slot::default();
    let session = Session::start_jack(
        trace.clone(),
        slot.clone(),
        &prefs,
        Mode::Practice(plan.clone()),
        test_route(),
        0,
        0,
    )
    .unwrap()
    .0;
    let mut out = [0.; 256];
    let mut found = Vec::new();
    let mut loud = Vec::new();
    for i in 0..(14. * 0.3 * 48000. / 256.) as u32 {
        let input: [f32; 256] = std::array::from_fn(|j| {
            let t = (i * 256 + j as u32) as f64 / 48000. - 1.2;
            if !(0. ..2.4).contains(&t) {
                return 0.;
            }
            let age = t % 0.1;
            let phase = std::f64::consts::TAU * age;
            let tone = (phase * 261.63).sin() + 0.4 * (phase * 523.25).sin();
            let pick = 0.4 * (phase * 3100.).sin() * (-age * 400.).exp();
            (0.2 * (tone * (-age * 4.).exp() + pick)) as f32
        });
        slot.render(i * 256, &input, &mut out);
        // Halfway through a note only the melody is heard.
        let t = i as f64 * 256. / 48000. - 1.2;
        if (0.05..0.08).contains(&t.rem_euclid(0.1)) {
            let top = out.iter().fold(0f32, |a, x| a.max(x.abs()));
            loud.push(((0. ..2.4).contains(&t), top));
        }
        // Let the worker keep up: this runs much faster than real time.
        std::thread::sleep(std::time::Duration::from_micros(500));
        found.extend(session.hits.try_iter());
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    found.extend(session.hits.try_iter());
    let right = found
        .iter()
        .filter(|e| matches!(e, Event::Pitch(_, crate::pitch::Verdict::Right)))
        .count();
    assert_eq!(right, 24, "{found:?}");
    assert_eq!(trace.clicks.load(Relaxed), 12);
    for (note, top) in loud {
        assert_eq!(note, top > 0.02, "{top}");
    }
}

#[test]
fn jack_calibration_measures_only_the_residual_and_stops_on_xrun() {
    // The loop returns the signal after the declared latency plus 480 frames (10 ms).
    let (capture, playback, extra) = (240usize, 720usize, 480usize);
    for interrupted in [false, true] {
        let probe = Arc::new(crate::calibration::Probe::default());
        let trace = Arc::new(Trace::new(&Preferences::default(), "test"));
        let slot = Slot::default();
        let _session = Session::start_jack(
            trace.clone(),
            slot.clone(),
            &Preferences::default(),
            Mode::Calibration(probe.clone()),
            test_route(),
            capture as u32,
            playback as u32,
        )
        .unwrap()
        .0;
        let delay = capture + playback + extra;
        let mut line = std::collections::VecDeque::from(vec![0.; delay]);
        let mut out = [0.; 256];
        for i in 0..(23. * 48000. / 256.) as u32 {
            if interrupted && i == 200 {
                slot.xrun.store(true, Relaxed);
            }
            let input: [f32; 256] = std::array::from_fn(|j| line[j]);
            slot.render(i * 256, &input, &mut out);
            line.drain(..256);
            line.extend(out);
            if interrupted && i > 200 {
                assert_eq!(out, [0.; 256]);
            }
            // Rendering faster than real time must not overflow the worker queue:
            // wait until it has measured every return that is already complete.
            let heard = (i as f64 - 1.) * 256. / 48000. - (capture + playback) as f64 / 48000.;
            let complete = (heard - crate::calibration::FIRST - 0.57) / crate::calibration::PERIOD;
            for _ in 0..2000 {
                if (probe.progress.load(Relaxed) as f64) > complete || probe.result.get().is_some()
                {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if interrupted && i == 260 {
                break;
            }
        }
        if interrupted {
            assert!(trace.input.pending() && trace.output.pending());
            continue;
        }
        for _ in 0..200 {
            if probe.result.get().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let reading = probe.result.get().unwrap().as_ref().unwrap();
        assert!(reading.verified);
        assert!((reading.ms - 10.).abs() < 0.1, "{}", reading.ms);
    }
}
