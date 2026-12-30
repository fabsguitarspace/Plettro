//! The exercise clock already compensates device timestamps. Estimate only
//! the residual on that clock. Correlation and statistics run off the audio thread.
use crate::Preferences;
use rustfft::{num_complex::Complex32, FftPlanner};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    mpsc::{sync_channel, SyncSender},
    Arc, OnceLock,
};

pub const PERIOD: f64 = 0.82;
pub const FIRST: f64 = 0.75;
const LENGTH: f64 = 0.035;
pub const N: usize = 20;
pub const TOTAL: usize = N + 6;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub devices: [String; 2],
    pub asio: bool,
    pub channel: usize,
    pub rates: [u32; 2],
    pub buffers: [u32; 2],
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub route: Route,
    pub ms: f64,
    pub acoustic: bool,
}
impl Preferences {
    pub fn save_profile(&mut self, profile: Profile) {
        self.profiles.retain(|p| p.route != profile.route);
        if self.profiles.len() >= 64 {
            self.profiles.remove(0);
        }
        self.profiles.push(profile);
        self.automatic = true;
    }
    pub fn profile(&self, route: &Route) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.route == *route && (-200. ..=500.).contains(&p.ms))
    }
    pub fn correction(&self, route: &Route) -> f64 {
        if self.automatic {
            if let Some(p) = self.profile(route) {
                return p.ms;
            }
            return 0.;
        }
        self.offset
    }
}
#[derive(Default)]
pub struct Timing {
    pub route: OnceLock<Route>,
    pub matched: std::sync::atomic::AtomicBool,
    pub applied: OnceLock<f64>,
    pub buffers: [AtomicU32; 2],
}
impl Timing {
    pub fn ready(&self) -> Option<Route> {
        let mut r = self.route.get()?.clone();
        r.buffers = std::array::from_fn(|i| self.buffers[i].load(Relaxed));
        Some(r)
    }
}
#[derive(Debug)]
pub struct Reading {
    pub ms: f64,
    pub jitter: f64,
    pub valid: usize,
    pub residual: f64,
    pub verified: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    Weak,
    Clipped,
    Unstable,
    Audio,
}
#[derive(Default)]
pub struct Probe {
    pub progress: AtomicU32,
    pub result: OnceLock<Result<Reading, Failure>>,
}
struct Packet {
    start: f64,
    len: usize,
    data: [f32; 512],
}
pub struct Capture(SyncSender<Packet>, Arc<Probe>);
impl Capture {
    pub fn push(&self, t: f64, rate: f64, samples: impl Iterator<Item = f32>) {
        let mut iter = samples.enumerate().peekable();
        while let Some(&(i, _)) = iter.peek() {
            let mut p = Packet {
                start: t + i as f64 / rate,
                len: 0,
                data: [0.; 512],
            };
            for (_, v) in iter.by_ref().take(512) {
                p.data[p.len] = v;
                p.len += 1;
            }
            if self.0.try_send(p).is_err() {
                let _ = self.1.result.set(Err(Failure::Audio));
                break;
            }
        }
    }
}
// Windowed sweep with a sharp correlation peak, below -22 dBFS.
fn chirp(t: f64) -> f32 {
    if !(0. ..LENGTH).contains(&t) {
        return 0.;
    }
    let phase = std::f64::consts::TAU * (420. * t + 0.5 * 3000. * t * t / LENGTH);
    (0.075 * phase.sin() * (std::f64::consts::PI * t / LENGTH).sin().powi(2)) as f32
}
pub fn signal(t: f64) -> f32 {
    let t = t - FIRST;
    if !(0. ..PERIOD * TOTAL as f64).contains(&t) {
        return 0.;
    }
    chirp(t % PERIOD)
}
impl Probe {
    pub fn capture(self: &Arc<Self>, rate: u32) -> std::io::Result<Capture> {
        let (tx, rx) = sync_channel::<Packet>(256);
        let probe = self.clone();
        std::thread::Builder::new()
            .name("latency".into())
            .spawn(move || {
                let r = rate as f64;
                let mut window = vec![0.; (0.78 * r).ceil() as usize];
                let mut values = Vec::new();
                let mut index = 0;
                let mut matcher = Matcher::new(rate, window.len());
                while let Ok(p) = rx.recv() {
                    if probe.result.get().is_some() {
                        break;
                    }
                    let start = FIRST + index as f64 * PERIOD - 0.22;
                    let at = ((p.start - start) * r).round() as isize;
                    for (i, &sample) in p.data[..p.len].iter().enumerate() {
                        if sample.abs() >= 0.996 {
                            let _ = probe.result.set(Err(Failure::Clipped));
                            return;
                        }
                        if let Some(v) = window.get_mut((at + i as isize) as usize) {
                            *v = sample;
                        }
                    }
                    if at + p.len as isize >= window.len() as isize {
                        values.push(matcher.measure(&window, r));
                        window.fill(0.);
                        index += 1;
                        probe.progress.store(index as u32, Relaxed);
                        if index == TOTAL {
                            let _ = probe.result.set(summarize(&values));
                            return;
                        }
                    }
                }
            })?;
        Ok(Capture(tx, self.clone()))
    }
}
struct Matcher {
    spectrum: Vec<Complex32>,
    work: Vec<Complex32>,
    len: usize,
    energy: f32,
    planner: FftPlanner<f32>,
}
impl Matcher {
    fn new(rate: u32, width: usize) -> Self {
        let len = (LENGTH * rate as f64).ceil() as usize;
        let size = (width + len).next_power_of_two();
        let mut spectrum = vec![Complex32::default(); size];
        for (i, c) in spectrum[..len].iter_mut().enumerate() {
            c.re = chirp(i as f64 / rate as f64);
        }
        let energy = spectrum.iter().map(|c| c.norm_sqr()).sum();
        let mut planner = FftPlanner::new();
        planner.plan_fft_forward(size).process(&mut spectrum);
        Self {
            spectrum,
            work: vec![Complex32::default(); size],
            len,
            energy,
            planner,
        }
    }
    fn measure(&mut self, x: &[f32], rate: f64) -> Option<f64> {
        let size = self.work.len();
        self.work.fill(Complex32::default());
        for (c, &v) in self.work.iter_mut().zip(x) {
            c.re = v;
        }
        self.planner.plan_fft_forward(size).process(&mut self.work);
        for (v, w) in self.work.iter_mut().zip(&self.spectrum) {
            *v *= w.conj();
        }
        self.planner.plan_fft_inverse(size).process(&mut self.work);
        let peaks = &self.work[..x.len() - self.len];
        let (i, peak) = peaks
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.re.abs().total_cmp(&b.1.re.abs()))?;
        let energy = x[i..i + self.len].iter().map(|v| v * v).sum::<f32>();
        let corr = peak.re.abs() / size as f32 / (energy * self.energy).sqrt();
        if energy < self.len as f32 * 1e-8 || !corr.is_finite() || corr < 0.32 {
            return None;
        }
        if peaks
            .iter()
            .enumerate()
            .any(|(j, v)| i.abs_diff(j) as f64 > rate * 0.003 && v.re.abs() > peak.re.abs() * 0.8)
        {
            return None;
        }
        let ms = 1000. * i as f64 / rate - 220.;
        (-200. ..=500.).contains(&ms).then_some(ms)
    }
}
fn median(x: &mut [f64]) -> f64 {
    x.sort_by(f64::total_cmp);
    (x[x.len() / 2] + x[(x.len() - 1) / 2]) / 2.
}
fn summarize(samples: &[Option<f64>]) -> Result<Reading, Failure> {
    let mut a: Vec<_> = samples[..N].iter().flatten().copied().collect();
    if a.len() < 15 {
        return Err(Failure::Weak);
    }
    let center = median(&mut a);
    a.retain(|v| (v - center).abs() <= 5.);
    if a.len() < 15 {
        return Err(Failure::Unstable);
    }
    let ms = median(&mut a);
    let jitter = (a.iter().map(|v| (v - ms).powi(2)).sum::<f64>() / a.len() as f64).sqrt();
    let mut check: Vec<_> = samples[N..].iter().flatten().map(|t| t - ms).collect();
    if check.len() < 5 {
        return Err(Failure::Weak);
    }
    let residual = median(&mut check);
    let verified = jitter <= 1.5 && residual.abs() <= 1. && check.iter().all(|v| v.abs() <= 3.);
    Ok(Reading {
        ms,
        jitter,
        valid: a.len(),
        residual,
        verified,
    })
}

use crate::{permission, App, Session, Trace, M};

#[derive(Default)]
pub struct Dialog {
    pub open: bool,
    pub acoustic: bool,
    pub waiting: bool,
    pub stream: Option<Session>,
    pub probe: Arc<Probe>,
    pub route: Option<Route>,
    pub failure: Option<Failure>,
}
impl Dialog {
    pub fn busy(&self) -> bool {
        self.waiting || self.stream.is_some()
    }
    pub fn reading(&self) -> Option<&Reading> {
        self.probe.result.get()?.as_ref().ok()
    }
}
impl App {
    pub fn begin_calibration(&mut self) {
        self.cal = Dialog {
            open: true,
            acoustic: self.cal.acoustic,
            ..Default::default()
        };
        self.preview = None;
        self.trace = Arc::new(Trace::new(&self.prefs, "calibration"));
        self.cal.waiting = true;
        self.poll_calibration();
    }
    pub fn poll_calibration(&mut self) {
        if self.cal.waiting {
            match permission::microphone() {
                permission::Access::Waiting => return,
                permission::Access::Denied => {
                    self.trace.fail("permission", None);
                    self.cal.waiting = false;
                    self.cal.failure = Some(Failure::Audio);
                    self.status = M::Privacy;
                    return;
                }
                permission::Access::Ready => {}
            }
            self.cal.waiting = false;
            if self.prefs.use_jack() {
                #[cfg(target_os = "linux")]
                {
                    let probe = self.cal.probe.clone();
                    self.start_jack(crate::audio::jack_stream::Mode::Calibration(probe));
                    // Without connections the routing panel replaces the dialog.
                    if !self.cal.open {
                        return;
                    }
                }
            } else {
                self.cal.stream = self.devices.get(self.device).and_then(|(_, (dev, _))| {
                    self.open_audio(dev, Some(self.cal.probe.clone())).ok()
                });
            }
            if self.cal.stream.is_none() {
                self.trace.fail("calibration.open", None);
                self.cal.failure = Some(Failure::Audio);
                return;
            }
        }
        let Some(s) = self.cal.stream.as_ref() else {
            return;
        };
        if s.driver.expired() || self.trace.ms() > 35000 {
            self.trace.fail("calibration.timeout", None);
        }
        if self.trace.input.pending() || self.trace.output.pending() {
            self.trace
                .fail("calibration.xrun", Some(cpal::ErrorKind::Xrun));
        }
        if self.trace.failed() {
            self.cal.failure = Some(Failure::Audio);
        } else if let Some(result) = self.cal.probe.result.get() {
            self.cal.route = self.trace.timing.ready();
            self.cal.failure = result.as_ref().err().copied();
            if self
                .cal
                .route
                .as_ref()
                .is_none_or(|r| r.buffers.contains(&0) || r.devices.iter().any(String::is_empty))
            {
                self.cal.failure = Some(Failure::Audio);
            }
        } else {
            return;
        }
        self.cal.stream = None;
    }
    pub fn apply_calibration(&mut self) {
        if self.cal.busy() || self.cal.failure.is_some() {
            return;
        }
        let Some(r) = self.cal.reading().filter(|r| r.verified) else {
            return;
        };
        let Some(route) = self.cal.route.clone() else {
            return;
        };
        self.prefs.save_profile(Profile {
            route,
            ms: r.ms,
            acoustic: self.cal.acoustic,
        });
        self.cal = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route() -> Route {
        Route {
            devices: ["usb-in".into(), "usb-out".into()],
            channel: 1,
            asio: false,
            rates: [44100, 48000],
            buffers: [441, 480],
        }
    }
    #[test]
    fn clipped_probe_cannot_save_or_override_preferences() {
        let probe = Arc::new(Probe::default());
        let capture = probe.capture(48000).unwrap();
        capture.push(0., 48000., std::iter::once(1.));
        drop(capture);
        for _ in 0..200 {
            if probe.result.get().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(matches!(probe.result.get(), Some(Err(Failure::Clipped))));
        let mut app = App::default();
        let original = app.prefs.clone();
        app.cal.probe = probe;
        app.cal.route = Some(route());
        app.apply_calibration();
        assert_eq!(app.prefs, original);
    }
    #[test]
    fn signed_delays_across_rates_and_ambiguous_returns() {
        for rate in [44100, 48000, 96000] {
            let size = (rate as f64 * 0.78) as usize;
            let mut matcher = Matcher::new(rate, size);
            let r = rate as f64;
            let samples = |delay: f64| {
                (0..size)
                    .map(|i| chirp(i as f64 / r - 0.22 - delay))
                    .collect::<Vec<_>>()
            };
            for delay in [-0.037, 0., 0.0357, 0.475] {
                let mut x = samples(delay);
                for (i, v) in x.iter_mut().enumerate() {
                    *v = -*v * 0.6 + 0.001 * (i as f32 * 0.63).sin();
                }
                assert!((matcher.measure(&x, r).unwrap() - delay * 1000.).abs() < 0.04);
            }
            assert!(matcher.measure(&vec![0.; size], r).is_none());
            let mut x = samples(0.01);
            for (v, w) in x.iter_mut().zip(samples(0.08)) {
                *v += w;
            }
            assert!(matcher.measure(&x, r).is_none());
        }
    }
    #[test]
    fn streamed_probe_uses_timestamps_and_independent_checks() {
        let probe = Arc::new(Probe::default());
        let capture = probe.capture(48000).unwrap();
        let mut i = 0;
        while i < 22 * 48000 {
            let n = if i % 3 == 0 { 441 } else { 512 };
            let packet = Packet {
                start: i as f64 / 48000.,
                len: n,
                data: std::array::from_fn(|j| {
                    let t = (i + j) as f64 / 48000.;
                    signal(
                        t - if t < FIRST + N as f64 * PERIOD - 0.1 {
                            0.0357
                        } else {
                            0.0361
                        },
                    )
                }),
            };
            if capture.0.send(packet).is_err() {
                break;
            }
            i += n;
        }
        drop(capture);
        for _ in 0..200 {
            if probe.result.get().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let result = probe.result.get().unwrap().as_ref().unwrap();
        assert!(result.verified && result.valid == N);
        assert!((result.ms - 35.7).abs() < 0.05);
        assert!((result.residual - 0.4).abs() < 0.05);
    }
    #[test]
    fn reject_unstable_missing_and_failed_checks() {
        let mut samples = [Some(5.); TOTAL];
        samples[0] = Some(108.);
        samples[1] = None;
        let r = summarize(&samples).unwrap();
        assert!(r.verified && r.valid == 18);
        samples[N..].fill(Some(9.));
        assert!(!summarize(&samples).unwrap().verified);
        samples[..10].fill(Some(80.));
        assert!(matches!(summarize(&samples), Err(Failure::Unstable)));
        samples.fill(None);
        assert!(summarize(&samples).is_err());
    }
    #[test]
    fn profiles_round_trip_without_double_correction() {
        let mut prefs = Preferences {
            offset: 7.,
            ..Default::default()
        };
        prefs.save_profile(Profile {
            route: route(),
            ms: 24.,
            acoustic: false,
        });
        prefs.save_profile(Profile {
            route: route(),
            ms: 35.7,
            acoustic: true,
        });
        let mut p: Preferences =
            serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
        assert_eq!(p.profiles.len(), 1);
        assert_eq!(p.correction(&route()), 35.7);
        for i in 0..5 {
            let mut changed = route();
            match i {
                0 => changed.asio = true,
                1 => changed.channel = 2,
                2 => changed.devices[1] = "speaker".into(),
                3 => changed.rates[0] = 48000,
                _ => changed.buffers[1] = 256,
            }
            assert_eq!(p.correction(&changed), 0.);
        }
        p.automatic = false;
        assert_eq!(p.correction(&route()), 7.);
    }
}
