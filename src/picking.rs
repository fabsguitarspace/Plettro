use plettro::Engine;
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::sync::Arc;

enum Cycle {
    Attack(f64),
    Stable,
    Unknown,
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
}
impl Picking {
    pub fn new(rate: u32, gain: bool, sensitivity: usize) -> Self {
        let source = if gain {
            Candidate::Gain(Box::new(Spectrum::new(rate, sensitivity)))
        } else {
            Candidate::Clean(Engine::new(90., 1, [0.0006, 0.002, 0.007][sensitivity]))
        };
        Self {
            source,
            rate: rate as f64,
            history: vec![0.; rate as usize / 25 + 256],
            pending: None,
            sensitivity,
            last: -1.,
        }
    }
    pub fn reset_gap(&mut self) {
        self.history.fill(0.);
        self.pending = None;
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
        if flux > threshold && power.sqrt() > [0.002, 0.006, 0.018][self.sense] {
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
