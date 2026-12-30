use crate::Engine;
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::sync::Arc;

enum Cycle {
    Attack(f64),
    Stable,
    Unknown,
}
enum Check {
    Pick,
    Later(f64),
    Reject,
}
enum Candidate {
    Clean(Engine),
    Gain(Box<Spectrum>),
}
pub struct Picking {
    source: Candidate,
    rate: f64,
    history: Vec<f32>,
    pending: Option<(f64, bool)>,
    sensitivity: usize,
    last: f64,
    retried: bool,
}
const THRESHOLD: [f32; 3] = [0.0006, 0.002, 0.007];
impl Picking {
    pub fn reset_sensitivity(&mut self, sensitivity: usize) {
        self.reset_gap();
        self.sensitivity = sensitivity;
        match &mut self.source {
            Candidate::Clean(e) => e.threshold = THRESHOLD[sensitivity],
            Candidate::Gain(s) => s.sense = sensitivity,
        }
    }
    pub fn new(rate: u32, gain: bool, sensitivity: usize) -> Self {
        let source = if gain {
            Candidate::Gain(Box::new(Spectrum::new(rate, sensitivity)))
        } else {
            Candidate::Clean(Engine::new(90., 1, THRESHOLD[sensitivity]))
        };
        Self {
            source,
            rate: rate as f64,
            history: vec![0.; rate as usize * 7 / 100 + 256],
            pending: None,
            sensitivity,
            last: -1.,
            retried: false,
        }
    }
    pub fn reset_gap(&mut self) {
        self.history.fill(0.);
        self.pending = None;
        self.retried = false;
        self.last = -1.;
        match &mut self.source {
            Candidate::Clean(e) => e.reset_detector(),
            Candidate::Gain(s) => {
                s.samples.fill(0.);
                s.floor = 0.;
                s.cursor = 0;
                for past in &mut s.past {
                    past.fill(0.);
                }
            }
        }
    }
    // Compare the new waveform with the preceding string cycle. A pick
    // disrupts periodicity even if a compressor holds overall level steady.
    fn cycle(&self, end: f64) -> Cycle {
        let x = &self.history;
        let rate = self.rate as usize;
        let len = x.len();
        let stride = (rate / 6000).max(1);
        let edge = len - 128 - rate / 1000;
        let start = edge - rate * 14 / 1000;
        let floor = [0.0015, 0.004, 0.012][self.sensitivity];
        let energy = |range: std::ops::Range<usize>| {
            let count = range.len().div_ceil(stride);
            range.step_by(stride).map(|i| x[i] * x[i]).sum::<f32>() / count as f32
        };
        let level = energy(start..edge).sqrt();
        let recent = energy(edge..len).sqrt();
        if recent < floor {
            return Cycle::Unknown;
        }
        if level < floor && recent > level * 5. {
            let Some(i) = (edge..len).find(|&i| x[i].abs() > floor) else {
                return Cycle::Unknown;
            };
            return Cycle::Attack(end - (len - i) as f64 / self.rate);
        }
        if level < floor || recent < level * 0.15 {
            return Cycle::Unknown;
        }
        // Coarse search at ~6 kHz, then refine only the best period.
        let error = |lag: usize| {
            (start..edge)
                .step_by(stride)
                .map(|i| (x[i] - x[i - lag]).powi(2))
                .sum::<f32>()
        };
        let mut period = 0;
        let mut best = f32::MAX;
        for lag in (rate / 170..=rate / 62).step_by(stride) {
            let err = error(lag);
            if err < best {
                best = err;
                period = lag;
            }
        }
        let count = (edge - start).div_ceil(stride) as f32;
        if best > level * level * count * 0.06 {
            return Cycle::Unknown;
        }
        for lag in period - stride..=period + stride {
            let err = error(lag);
            if err < best {
                best = err;
                period = lag;
            }
        }
        let residual = |i: usize| (x[i] - x[i - period]).abs();
        let noise = (best / count).sqrt();
        let gate = (noise * 5.)
            .max(level * [0.035, 0.055, 0.095][self.sensitivity])
            .max(floor * 0.55);
        // Require a sustained departure, not an isolated sample.
        let width = (rate / 8000).max(1);
        let Some(first) =
            (edge..=len - width).find(|&i| (i..i + width).all(|j| residual(j) > gate))
        else {
            // A stable clipped cycle can change FFT bins without a new attack.
            if noise < level * 0.012 && (edge..len).all(|i| residual(i) < level * 0.025) {
                return Cycle::Stable;
            }
            return Cycle::Unknown;
        };
        // Vibrato changes the period gradually. Check whether the newest
        // samples can still be explained by a nearby period and a small
        // phase drift. A pick should break that continuity.
        if self.smooth_cycle(period, edge, level) {
            return Cycle::Stable;
        }
        Cycle::Attack(end - (len - first) as f64 / self.rate)
    }
    fn smooth_cycle(&self, period: usize, start: usize, level: f32) -> bool {
        let x = &self.history;
        let width = x.len() - start;
        let radius = (period / 25).max(3);
        let budget = level * level * 0.00055 * width as f32;
        // Estimate amplitude decay from the preceding cycle only.
        let power = |i: usize| x[i - 128..i].iter().map(|v| v * v).sum::<f32>();
        let scale = (power(start) / power(start - period).max(1e-12))
            .sqrt()
            .clamp(0.94, 1.04);
        for lag in period - radius..=period + radius {
            for drift in -4..=4 {
                let mut error = 0.;
                for i in start..x.len() {
                    let at = (i - lag) as f32 + drift as f32 * 0.003 * (i - start) as f32;
                    let j = at as usize;
                    let estimate = x[j] + (x[j + 1] - x[j]) * at.fract();
                    error += (x[i] - scale * estimate).powi(2);
                    if error > budget {
                        break;
                    }
                }
                if error <= budget {
                    return true;
                }
            }
        }
        false
    }
    // Strings ringing together beat against each other, and a mute also breaks
    // the cycle. Neither is a pick: a pick adds a burst of high frequencies
    // above the last 40 ms and does not lower the level that follows it.
    fn confirm(&self, end: f64, attack: f64) -> Check {
        let x = &self.history;
        let ms = (self.rate / 1000.).round() as usize;
        let back = ((end - attack) * self.rate).round() as usize;
        let Some(at) = x.len().checked_sub(back).filter(|&at| at >= 41 * ms) else {
            return Check::Reject;
        };
        let level = |from: usize, to: usize| {
            x[from..to].iter().map(|v| v * v).sum::<f32>() / (to - from) as f32
        };
        let bright = |from: usize| {
            (from..from + 2 * ms)
                .map(|i| (x[i] - 2. * x[i - 1] + x[i - 2]).powi(2))
                .sum::<f32>()
        };
        // Skip the few loudest windows: the pick often touches the string
        // shortly before releasing it, and that noise must not hide the attack.
        let mut ringing: [f32; 36] = std::array::from_fn(|k| bright(at - (k + 3) * ms));
        ringing.sort_unstable_by(|a, b| b.total_cmp(a));
        // 3, 4.5 and 6 dB.
        let gate = ringing[4] * [2., 2.8, 4.][self.sensitivity] + 1e-12;
        let last = x.len() - 2 * ms;
        let burst = (0..5)
            .map(|k| (at + k * ms - ms).min(last))
            .any(|i| bright(i) > gate);
        let stop = (at + 11 * ms).min(x.len());
        if burst && level(at + ms, stop) >= level(at - 11 * ms, at - ms) * 0.5 {
            return Check::Pick;
        }
        // A pick can follow the contact or the mute while it was being checked.
        let step = ms / 2;
        (at + 4 * ms..last)
            .step_by(step)
            .find(|&i| bright(i) > gate && bright(i) > 2. * bright(i - 2 * ms))
            .map_or(Check::Reject, |i| {
                Check::Later(end - (x.len() - i - 2 * ms + step) as f64 / self.rate)
            })
    }
    // Share of the 8 ms from `at` that no recent cycle explains, and the change
    // in level from the cycle that explains it best.
    fn novelty(&self, at: usize) -> (f32, f32) {
        let x = &self.history;
        let ms = (self.rate / 1000.).round() as usize;
        // Keep the cost independent of the sample rate.
        let step = (self.rate / 44100.).round().max(1.) as usize;
        let segment = || (at..at + 8 * ms).step_by(3 * step);
        let energy = segment().map(|i| x[i] * x[i]).sum::<f32>() + 1e-9;
        let mut best = f32::MAX;
        let mut cycle = 8 * ms;
        for lag in (8 * ms..26 * ms).step_by(step) {
            let mut error = 0.;
            for i in segment() {
                error += (x[i] - x[i - lag]).powi(2);
                if error > best {
                    break;
                }
            }
            if error < best {
                best = error;
                cycle = lag;
            }
        }
        let (cross, power) = segment().fold((0., 1e-9), |(cross, power), i| {
            let old = x[i - cycle];
            (cross + x[i] * old, power + old * old)
        });
        (best / energy, cross / power)
    }
    // Clipped edges move slightly at every cycle and look like new picks one by
    // one. The whole shape still matches an earlier cycle, unlike after a pick.
    fn confirm_gain(&self, end: f64, attack: f64) -> bool {
        let x = &self.history;
        let ms = (self.rate / 1000.).round() as usize;
        let back = ((end - attack) * self.rate).round() as usize;
        let Some(at) = x.len().checked_sub(back).filter(|&at| at >= 48 * ms) else {
            return false;
        };
        let stop = (at + 11 * ms).min(x.len());
        if stop < at + 8 * ms {
            return false;
        }
        let level = |from: usize, to: usize| {
            x[from..to].iter().map(|v| v * v).sum::<f32>() / (to - from) as f32
        };
        let before = level(at - 11 * ms, at - ms);
        let after = level(at + ms, stop);
        // A mute lowers the level gradually, down to the amplifier noise.
        let loudest = [21, 31, 36]
            .map(|k| level(at - k * ms, at - (k - 10) * ms))
            .into_iter()
            .fold(0., f32::max);
        if after < before * 0.5 || after < loudest * 0.25 {
            return false;
        }
        let (new, fade) = self.novelty(at - ms);
        if new < 0.0003 {
            return false;
        }
        let past = [12, 16, 20].map(|k| self.novelty(at - k * ms).0);
        let calm = past.iter().copied().fold(f32::MAX, f32::min);
        let busy = past.iter().copied().fold(0., f32::max);
        // Amplifier noise and strings ringing together never repeat exactly
        // either: unless the level rises, compare with the calmest cycle.
        if new > [0.16, 0.22, 0.3][self.sensitivity] && (after > before * 2. || new > calm * 3.) {
            return true;
        }
        // A light pick on a ringing string changes less, but still more than
        // the cycles just before it. Ask for more when the change is tiny.
        // A string leaving saturation as it fades also changes, but gets quieter.
        let ratio = [4., 5., 6.][self.sensitivity] * if new < 0.03 { 2. } else { 1. };
        fade > 0.94 && new > busy * ratio
    }
    pub fn detect(&mut self, block: &[f32; 128], stamp: f64) -> Option<f64> {
        let len = self.history.len();
        self.history.copy_within(128.., 0);
        self.history[len - 128..].copy_from_slice(block);
        let candidate = match &mut self.source {
            Candidate::Clean(e) => e.candidate(block, stamp).then_some(stamp),
            Candidate::Gain(s) => s.analyze(block, stamp),
        };
        let end = stamp + 128. / self.rate;
        if self.pending.is_none() && end - self.last >= 0.028 {
            self.pending = match self.cycle(end) {
                Cycle::Attack(t) => Some((t, true)),
                Cycle::Stable => None,
                Cycle::Unknown => candidate
                    .filter(|t| t - self.last >= 0.028)
                    .map(|t| (t, false)),
            };
        }
        let (t, precise) = self.pending?;
        if end - t < 0.012 {
            return None;
        }
        self.pending = None;
        // Look ahead only to reject a mute. The score uses the original
        // samples around the leading edge, never the confirmation time.
        let center = len.checked_sub(((end - t) * self.rate).round() as usize)?;
        let ms = (self.rate / 1000.).round() as usize;
        if center < 13 * ms || center + 11 * ms > len {
            return None;
        }
        let energy = |samples: &[f32]| samples.iter().map(|x| x * x).sum::<f32>();
        let before = energy(&self.history[center - 12 * ms..center - 4 * ms]);
        let after = energy(&self.history[center + 3 * ms..center + 11 * ms]);
        let transient = energy(&self.history[center - 3 * ms..center + 3 * ms]);
        if after < before * 0.075 && transient < before * 2.0 || after + transient < 1e-12 {
            return None;
        }
        let start = center - 5 * ms;
        let stop = center + 3 * ms;
        let w = ms / 2;
        let slope = |i: usize| (self.history[i] - self.history[i - 1]).powi(2);
        let mut left = (start - w..start).map(slope).sum::<f32>();
        let mut right = (start..start + w).map(slope).sum::<f32>();
        let mut best = 0.;
        let mut onset = center;
        for i in start..stop {
            let change = right - left;
            if change > best {
                best = change;
                onset = i
            }
            left += slope(i) - slope(i - w);
            right += slope(i + w) - slope(i);
        }
        let attack = if precise {
            t
        } else {
            end - (len - onset) as f64 / self.rate
        };
        if attack - self.last < 0.028 {
            return None;
        }
        if matches!(self.source, Candidate::Clean(_)) {
            match self.confirm(end, attack) {
                Check::Pick => {}
                Check::Later(t) => {
                    self.pending = Some((t, true));
                    return None;
                }
                Check::Reject => return None,
            }
        } else if !self.confirm_gain(end, attack) {
            // The real pick can follow the contact or the mute just rejected.
            self.retried = !self.retried;
            if self.retried {
                self.pending = Some((attack + 0.006, false));
            }
            return None;
        }
        self.retried = false;
        self.last = attack;
        Some(attack)
    }
}

// Positive spectral flux over ~8 ms. Local maxima in the reference spectrum
// tolerate small pitch changes. Allocate all FFT storage before capture.
pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex32>,
    bins: Vec<Complex32>,
    samples: Vec<f32>,
    window: Vec<f32>,
    past: Vec<Vec<f32>>,
    cursor: usize,
    rate: f64,

    floor: f32,
    sense: usize,
}
impl Spectrum {
    fn new(rate: u32, sense: usize) -> Self {
        let n = (rate as usize / 64).next_power_of_two().max(512);
        let fft = FftPlanner::new().plan_fft_forward(n);
        let size = fft.get_inplace_scratch_len();
        let bins = (10000 * n / rate as usize).min(n / 2 - 1);
        Self {
            fft,
            scratch: vec![Complex32::default(); size],
            bins: vec![Complex32::default(); n],
            samples: vec![0.; n],
            window: (0..n)
                .map(|i| (std::f32::consts::PI * i as f32 / n as f32).sin().powi(2))
                .collect(),
            past: vec![vec![0.; bins + 2]; ((rate as usize + 8000) / 16000).max(1)],
            cursor: 0,
            rate: rate as f64,

            floor: 0.,
            sense,
        }
    }
    fn analyze(&mut self, block: &[f32; 128], stamp: f64) -> Option<f64> {
        let n = self.samples.len();
        self.samples.copy_within(128.., 0);
        self.samples[n - 128..].copy_from_slice(block);
        for ((x, w), z) in self.samples.iter().zip(&self.window).zip(&mut self.bins) {
            *z = Complex32::new(x * w, 0.)
        }
        self.fft
            .process_with_scratch(&mut self.bins, &mut self.scratch);
        let old = &mut self.past[self.cursor];
        let mut rise = 0.;
        let mut total = 0.;
        let mut power = 0.;
        let mut left = 0f32;
        for i in 1..old.len() - 1 {
            let mag = self.bins[i].norm() * 4. / n as f32;
            power += mag * mag;
            let v = (1. + mag * 600.).ln();
            let reference = left.max(old[i]).max(old[i + 1]);
            left = old[i];
            old[i] = v;
            rise += (v - reference).max(0.);
            total += v;
        }
        self.cursor = (self.cursor + 1) % self.past.len();
        let flux = rise / (total + 2.);
        let threshold = [0.035f32, 0.065, 0.11][self.sense]
            .max(self.floor * [1.8, 2.2, 2.8][self.sense] + 0.012);
        let alpha = 1. - (-128. / (self.rate as f32 * 0.040)).exp();
        self.floor += alpha * (flux.min(0.25) - self.floor);
        // Timestamp the emerging attack, compensating the analysis window.
        let time = stamp + (128. - 0.13 * n as f64) / self.rate;
        // Propose generously: every attack is confirmed against recent cycles.
        if flux > threshold * 0.6 && power.sqrt() > [0.002, 0.006, 0.018][self.sense] {
            Some(time)
        } else {
            None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saturated_changes_and_sustain() {
        for rate in [44100, 48000, 96000] {
            let mut clean = Picking::new(rate, false, 1);
            let mut gain = Picking::new(rate, true, 1);
            let mut found = Vec::new();
            let mut baseline = 0;
            for frame in 0..rate / 128 {
                let mut a = [0.; 128];
                for (i, x) in a.iter_mut().enumerate() {
                    let t = (128 * frame + i as u32) as f64 / rate as f64;
                    if t < 0.05 {
                        continue;
                    }
                    let age = (t - 0.05) % 0.05;
                    let burst = if t < 0.64 && age < 0.006 {
                        0.055 * (t * 1217. * std::f64::consts::TAU).sin()
                    } else {
                        0.
                    };
                    *x = (4. * ((t * 110. * std::f64::consts::TAU).sin() + burst)).tanh() as f32
                        * 0.35;
                }
                let time = (128 * frame) as f64 / rate as f64;
                if clean.detect(&a, time).is_some() {
                    baseline += 1
                }
                if let Some(t) = gain.detect(&a, time) {
                    found.push(t)
                }
            }
            println!("{rate} clean {baseline} gain {found:?}");
            assert_eq!(found.len(), 12);
            for (i, t) in found.iter().enumerate() {
                assert!((t - (i + 1) as f64 * 0.05).abs() < 0.01);
            }
        }
    }
}

#[test]
fn attack_time_independent_of_release() {
    for gain in [false, true] {
        for rate in [44100, 48000, 96000] {
            for length in [0.006, 0.038, 0.107, 0.215, 0.25] {
                let mut detector = Picking::new(rate, gain, 1);
                let mut hits = Vec::new();
                for frame in 0..rate / 128 {
                    let mut block = [0.; 128];
                    for (i, x) in block.iter_mut().enumerate() {
                        let t = (128 * frame + i as u32) as f64 / rate as f64;
                        if !(0.041..0.791).contains(&t) {
                            continue;
                        }
                        let age = (t - 0.041) % 0.25;
                        if age >= length {
                            continue;
                        }
                        let phase = age * std::f64::consts::TAU;
                        let v = (phase * 113.).sin()
                            + 0.2 * (phase * 2217.).sin() * (-age * 500.).exp();
                        *x = 0.25 * if gain { (4. * v).tanh() } else { v } as f32;
                    }
                    if let Some(t) = detector.detect(&block, frame as f64 * 128. / rate as f64) {
                        hits.push(t)
                    }
                }

                assert_eq!(hits.len(), 3);
                for (i, hit) in hits.iter().enumerate() {
                    assert!((hit - 0.041 - i as f64 * 0.25).abs() < 0.003)
                }
            }
        }
    }
}

#[test]
fn low_string_repicks() {
    for gain in [false, true] {
        for rate in [44100, 48000, 96000] {
            for hz in [73.42, 82.41, 110., 146.83] {
                let mut p = Picking::new(rate, gain, 1);
                let mut found = Vec::new();
                for frame in 0..rate / 128 {
                    let mut block = [0.; 128];
                    for (i, x) in block.iter_mut().enumerate() {
                        let t = (128 * frame + i as u32) as f64 / rate as f64;
                        let age = t - 0.05;
                        if age < 0. {
                            continue;
                        }
                        let a = age % 0.08;
                        let phase = std::f64::consts::TAU * age * hz;
                        let body = phase.sin() + 0.12 * (phase * 2.).sin();
                        let pick = if age < 0.63 {
                            0.11 * (a * 780. * std::f64::consts::TAU).sin() * (-a * 240.).exp()
                        } else {
                            0.
                        };
                        *x = if gain {
                            (3. * body).tanh() as f32 * 0.22 + pick as f32 * 0.22
                        } else {
                            (body + pick) as f32 * 0.06
                        };
                    }
                    if let Some(t) = p.detect(&block, frame as f64 * 128. / rate as f64) {
                        found.push(t)
                    }
                }
                assert_eq!(found.len(), 8, "gain {gain} rate {rate} Hz {hz} {found:?}");
                for (i, t) in found.iter().enumerate() {
                    assert!(
                        (t - 0.05 - i as f64 * 0.08).abs() < 0.004,
                        "{gain} {rate} {hz} {found:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn quiet_low_e_decay_is_one_attack() {
    for gain in [false, true] {
        for rate in [44100, 48000, 96000] {
            let mut p = Picking::new(rate, gain, 1);
            let mut found = Vec::new();
            for frame in 0..rate / 128 {
                let mut block = [0.; 128];
                for (i, x) in block.iter_mut().enumerate() {
                    let t = (128 * frame + i as u32) as f64 / rate as f64 - 0.05;
                    if t < 0. {
                        continue;
                    }
                    let v = (std::f64::consts::TAU * 82.41 * t).sin();
                    *x = (0.012 * (-2. * t).exp() * if gain { (3. * v).tanh() } else { v }) as f32;
                }
                if let Some(t) = p.detect(&block, frame as f64 * 128. / rate as f64) {
                    found.push(t)
                }
            }
            assert_eq!(found.len(), 1, "{gain} {rate} {found:?}");
            assert!((found[0] - 0.05).abs() < 0.004);
        }
    }
}

#[test]
fn slow_eighths_with_vibrato() {
    for rate in [44100, 48000, 96000] {
        for gain in [false, true] {
            let mut detector = Picking::new(rate, gain, 2);
            let mut hits = vec![];
            for frame in 0..(rate as usize * 5 / 128) {
                let mut block = [0.; 128];
                for (i, s) in block.iter_mut().enumerate() {
                    let t = (128 * frame + i) as f64 / rate as f64 - 0.05;
                    if !(0. ..4.8).contains(&t) {
                        continue;
                    }
                    let age = t % 0.6;
                    let p = std::f64::consts::TAU * age;
                    let phase = p * 110. + 0.65 * (p * 5.).sin();
                    let tone = phase.sin()
                        + 0.27 * (phase * 3.).sin()
                        + 0.17 * (phase * 6.).sin()
                        + 0.08 * (phase * 11.).sin();
                    let pick = 0.36 * (p * 2460.).sin() * (-age * 310.).exp();
                    *s = (0.21 * (tone + pick) * (-age * 2.7).exp()) as f32;
                }
                if let Some(t) = detector.detect(&block, frame as f64 * 128. / rate as f64) {
                    hits.push(t);
                }
            }
            assert_eq!(hits.len(), 8, "{rate} Hz gain {gain} {hits:?}");
            for (i, t) in hits.iter().enumerate() {
                assert!((t - 0.05 - i as f64 * 0.6).abs() < 0.004);
            }
        }
    }
}

// Eighths at 50 BPM on a clean guitar: power chords whose strings beat against
// each other, or single notes muted before the next one.
#[test]
fn clean_chords_and_mutes_are_not_extra_attacks() {
    let tau = std::f64::consts::TAU;
    for rate in [44100usize, 48000] {
        for muted in [false, true] {
            for sensitivity in 0..3 {
                let mut p = Picking::new(rate as u32, false, sensitivity);
                let mut hits = vec![];
                let mut seed = 7u32;
                for frame in 0..rate * 6 / 128 {
                    let mut block = [0.; 128];
                    for (i, s) in block.iter_mut().enumerate() {
                        let t = (128 * frame + i) as f64 / rate as f64 - 0.1;
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let noise = seed as f64 / u32::MAX as f64 * 2. - 1.;
                        *s = 0.0003 * noise as f32;
                        if !(0. ..5.4).contains(&t) {
                            continue;
                        }
                        let age = t % 0.6;
                        let root = [82.41, 110., 98.][(t / 0.6) as usize % 3];
                        let strings: &[f64] = if muted { &[1.] } else { &[1., 1.4983, 2.003] };
                        let mut v = 0.;
                        for ratio in strings {
                            for h in 1..=16 {
                                let n = h as f64;
                                let hz = root * ratio * n * (1. + 8e-5 * n * n).sqrt();
                                let level = (n * 0.53).sin().abs() / n;
                                v += level
                                    * (tau * hz * age).sin()
                                    * (-age * (0.6 + 0.06 * n)).exp();
                            }
                        }
                        if muted && age > 0.45 {
                            v *= (-(age - 0.45) * 90.).exp();
                        }
                        v += 0.3 * noise * (-age * 500.).exp();
                        *s += (0.16 * v) as f32;
                    }
                    if let Some(t) = p.detect(&block, frame as f64 * 128. / rate as f64) {
                        hits.push(t);
                    }
                }
                let context = format!("{rate} muted {muted} sense {sensitivity} {hits:?}");
                assert_eq!(hits.len(), 9, "{context}");
                for (i, t) in hits.iter().enumerate() {
                    assert!((t - 0.1 - i as f64 * 0.6).abs() < 0.004, "{context}");
                }
            }
        }
    }
}

// A clipped sustain whose string beats slowly moves the edges of every cycle.
// The amplifier noise left after a mute never repeats. Neither is a pick.
#[test]
fn distorted_sustain_and_noise_are_not_extra_attacks() {
    let tau = std::f64::consts::TAU;
    for rate in [44100usize, 48000, 96000] {
        for muted in [false, true] {
            for sensitivity in 1..3 {
                let mut p = Picking::new(rate as u32, true, sensitivity);
                let mut hits = vec![];
                let mut seed = 7u32;
                for frame in 0..rate * 6 / 128 {
                    let mut block = [0.; 128];
                    for (i, s) in block.iter_mut().enumerate() {
                        let t = (128 * frame + i) as f64 / rate as f64 - 0.1;
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let noise = seed as f64 / u32::MAX as f64 * 2. - 1.;
                        let mut v = 0.;
                        if (0. ..5.4).contains(&t) {
                            let age = t % 0.6;
                            let root = [110., 146.83, 196.][(t / 0.6) as usize % 3];
                            for h in 1..=16 {
                                let n = h as f64;
                                let phase = tau * root * n * (1. + 8e-5 * n * n).sqrt() * age;
                                let level = (n * 0.53).sin().abs() / n;
                                v += level
                                    * (0.7 * phase.sin() + 0.3 * (phase * 1.0006).sin())
                                    * (-age * (0.6 + 0.06 * n)).exp();
                            }
                            if muted && age > 0.45 {
                                v *= (-(age - 0.45) * 90.).exp();
                            }
                            v += 0.3 * noise * (-age * 500.).exp();
                        }
                        *s = (0.4 * (20. * (v + 0.001 * noise)).tanh()) as f32;
                    }
                    let hit = p.detect(&block, frame as f64 * 128. / rate as f64);
                    // Skip the switch from digital silence to amplifier noise.
                    hits.extend(hit.filter(|&t| t > 0.05));
                }
                let context = format!("{rate} muted {muted} sense {sensitivity} {hits:?}");
                // Low sensitivity may miss picks on a saturated string, but
                // no setting may report one that was not played.
                let found = if sensitivity == 1 { 9..=9 } else { 7..=9 };
                assert!(found.contains(&hits.len()), "{context}");
                for t in &hits {
                    let beat = ((t - 0.1) / 0.6).round();
                    assert!((t - 0.1 - beat * 0.6).abs() < 0.007, "{context}");
                }
            }
        }
    }
}
