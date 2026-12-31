pub fn swing(beat: f64, division: usize) -> f32 {
    ((beat * division as f64).rem_euclid(2.) * std::f64::consts::PI).sin() as f32
}
pub const DIVISIONS: [usize; 5] = [1, 2, 4, 3, 6];
pub mod metronome;
pub mod picking;
/// How far from the grid an attack is still on time, in milliseconds.
pub fn tolerance(step: f64) -> f64 {
    25.0_f64.min(step * 0.2)
}
#[derive(Default)]
pub struct Engine {
    pub notes: Vec<f64>,
    pub step: f64,
    shifted: bool,
    extra: usize,
    excluded: Vec<bool>,
    gaps: Vec<(f64, f64)>,
    attacks: Vec<f64>,
    prev: f32,
    base: f32,
    last: f64,
    threshold: f32,
    slope: f32,
    bright_base: f32,
    frame_time: f64,
}
impl Engine {
    pub fn new(bpm: f64, division: usize, threshold: f32) -> Self {
        Self {
            step: 60000. / bpm / division as f64,
            notes: vec![f64::NAN; 64 * division],
            excluded: vec![false; 64 * division],
            threshold,
            last: -1.,
            ..Default::default()
        }
    }
    pub fn reset_grid(&mut self, bpm: f64, division: usize) {
        self.step = 60000. / bpm / division as f64;
        self.notes.resize(64 * division, f64::NAN);
        self.excluded.resize(64 * division, false);
        self.shifted = false;
        self.clear_grid();
    }
    fn clear_grid(&mut self) {
        self.notes.fill(f64::NAN);
        self.excluded.fill(false);
        self.gaps.clear();
        self.attacks.clear();
        self.extra = 0;
    }
    pub fn display_range(&self) -> f64 {
        (self.step / 2.).min(150.)
    }
    pub fn limit(&self) -> f64 {
        tolerance(self.step)
    }
    pub fn excluded(&self, i: usize) -> bool {
        self.excluded[i]
    }
    pub fn eligible(&self) -> usize {
        self.excluded.iter().filter(|x| !**x).count()
    }
    pub fn count(&self) -> usize {
        self.attacks.len()
    }
    pub fn reset_detector(&mut self) {
        self.prev = 0.;
        self.base = 0.;
        self.last = -1.;
        self.slope = 0.;
        self.bright_base = 0.;
        self.frame_time = 0.;
    }
    // Output and capture callbacks can arrive out of order. Replay only valid
    // attacks, including any duplicates already assigned before a late gap.
    pub fn exclude(&mut self, from: f64, to: f64) -> f64 {
        let limit = self.limit();
        self.gaps.push((from, to));
        for (i, skip) in self.excluded.iter_mut().enumerate() {
            let grid = i as f64 * self.step;
            *skip |= grid + limit >= from && grid - limit <= to;
        }
        self.extra = 0;
        self.notes.fill(f64::NAN);
        let mut last = f64::NAN;
        let mut attacks = std::mem::take(&mut self.attacks);
        attacks.retain(|&t| {
            let d = self.assign(t);
            if d.is_finite() {
                last = d;
                true
            } else {
                false
            }
        });
        self.attacks = attacks;
        last
    }
    pub fn hit(&mut self, ms: f64) -> f64 {
        let d = self.assign(ms);
        if d.is_finite() {
            self.attacks.push(ms);
        }
        d
    }
    fn assign(&mut self, ms: f64) -> f64 {
        let pos = (ms / self.step + 0.5).floor();
        if !ms.is_finite()
            || (!self.shifted && ms < -150.)
            || pos < 0.
            || pos >= self.notes.len() as f64
        {
            return f64::NAN;
        }
        if self.excluded[pos as usize] || self.gaps.iter().any(|&(a, b)| ms >= a && ms <= b) {
            return f64::NAN;
        }
        let d = ms - pos * self.step;
        let old = &mut self.notes[pos as usize];
        if old.is_finite() {
            self.extra += 1
        }
        if old.is_nan() || old.abs() > d.abs() {
            *old = d
        }
        d
    }
    pub fn detect(&mut self, samples: &[f32], time: f64) -> bool {
        let attack = self.candidate(samples, time) && time - self.last >= 0.028;
        if attack {
            self.last = time;
        }
        attack
    }
    pub fn candidate(&mut self, samples: &[f32], time: f64) -> bool {
        // A pick transient can be much quieter than the ringing string.
        // Track the high-frequency component independently of overall level.
        let mut energy = 0.;
        let mut bright = 0.;
        for &x in samples {
            let slope = x - self.prev;
            bright += (slope - self.slope).powi(2);
            energy += slope * slope + 0.02 * x * x;
            self.slope = slope;
            self.prev = x;
        }
        let level = (energy / samples.len() as f32).sqrt();
        let edge = (bright / samples.len() as f32).sqrt();
        let dt = (time - self.frame_time).clamp(0., 0.01) as f32;
        self.frame_time = time;
        // Decay in seconds so the release time is independent of sample rate.
        let decay = (-dt / 0.016).exp();
        let attack = edge > self.threshold.max(self.bright_base * 1.85)
            || level > self.threshold.max(self.base * 2.15);
        self.bright_base = edge.max(self.bright_base * decay);
        self.base = level.max(self.base * decay);

        attack
    }
    pub fn result(&self) -> [f64; 5] {
        self.result_until(self.notes.len())
    }
    pub fn eligible_until(&self, n: usize) -> usize {
        self.excluded.iter().take(n).filter(|x| !**x).count()
    }
    pub fn result_until(&self, n: usize) -> [f64; 5] {
        let eligible = self.eligible_until(n);
        let mut good = 0;
        let mut hits = 0;
        let mut sum = 0.;
        for &d in self.notes.iter().take(n).filter(|x| x.is_finite()) {
            hits += 1;
            sum += d;
            if d.abs() <= self.limit() {
                good += 1
            }
        }
        let extra = if n >= self.notes.len() {
            self.extra
        } else {
            self.attacks
                .iter()
                .filter(|&&ms| (ms / self.step + 0.5).floor() < n as f64)
                .count()
                .saturating_sub(hits)
        };
        [
            (100. * good as f64 / (eligible + extra) as f64).round(),
            good as f64,
            (eligible - hits) as f64,
            extra as f64,
            sum / hits as f64,
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gaps_remove_misses_duplicates_and_early_or_late_hits() {
        let mut e = Engine::new(120., 1, 0.002);
        for i in 0..64 {
            if i != 2 {
                e.hit(i as f64 * 500.);
            }
        }
        e.hit(510.);
        e.hit(1700.);
        e.exclude(520., 1001.);
        e.exclude(499., 530.);
        e.exclude(1690., 1710.);
        assert!(e.hit(1001.).is_nan());
        assert_eq!(e.count(), 62);
        assert_eq!(e.result(), [100., 62., 0., 0., 0.]);
        e.exclude(0., 32000.);
        assert_eq!(e.eligible(), 0);
        assert!(e.result()[0].is_nan());
    }
    #[test]
    fn patterns() {
        for div in [1, 2, 3, 4, 6] {
            let mut e = Engine::new(90., div, 0.002);
            for i in 0..64 * div {
                e.hit(i as f64 * 60000. / 90. / div as f64);
            }
            assert_eq!(e.result()[0], 100.);
            assert_eq!(e.result()[1], 64. * div as f64);
        }
    }
    #[test]
    fn offsets() {
        let mut e = Engine::new(120., 1, 0.002);
        assert!(e.hit(-200.).is_nan());
        assert!(e.hit(32000.).is_nan());
        assert_eq!(e.hit(-20.), -20.);
        e.hit(10.);
        e.hit(530.);
        assert_eq!(
            [
                e.result()[0],
                e.result()[1],
                e.result()[2],
                e.result()[3],
                e.result()[4]
            ],
            [2., 1., 62., 1., 20.]
        );
    }
    #[test]
    fn attacks() {
        let mut e = Engine::new(200., 6, 0.002);
        assert!(!e.detect(&[0.; 128], 0.));
        let mut a = [0.; 128];
        a[0] = 0.5;
        assert!(e.detect(&a, 0.01));
        assert!(!e.detect(&a, 0.02));
        a[0] = 0.;
        for _ in 0..15 {
            assert!(!e.detect(&a, 0.03));
        }
        let mut a = [0.; 128];
        a[0] = 0.5;
        assert!(e.detect(&a, 0.06));
    }

    #[test]
    fn accelerating_attacks_over_sustain() {
        for rate in [44100, 48000, 96000] {
            let mut e = Engine::new(90., 2, 0.002);
            let mut expected = Vec::new();
            let mut t = 0.1;
            for k in 0..31 {
                expected.push(t);
                t += (110. - 2. * k as f64) / 1000.;
            }
            let mut found = Vec::new();
            let mut noise = 17u32;
            for frame in 0..(t * rate as f64 / 128.) as usize {
                let time = (frame * 128) as f64 / rate as f64;
                let mut a = [0.; 128];
                {
                    for (i, x) in a.iter_mut().enumerate() {
                        let now = time + i as f64 / rate as f64;
                        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                        let mut level = 0.0001;
                        for (k, &start) in expected.iter().enumerate() {
                            if (0.0..0.004).contains(&(now - start)) {
                                level = if k % 2 == 0 { 0.018 } else { 0.009 };
                            }
                        }
                        *x = if now < 0.1 {
                            0.
                        } else {
                            0.16 * (now * 110. * std::f64::consts::TAU).sin() as f32
                        } + level * (noise as f32 / u32::MAX as f32 - 0.5);
                    }
                }
                if e.detect(&a, time) {
                    found.push(time)
                }
            }
            assert_eq!(found.len(), expected.len(), "rate {rate}");
            for (a, b) in found.iter().zip(expected) {
                assert!((a - b).abs() < 0.004);
            }
        }
    }
}

#[test]
fn gap_between_targets_preserves_legitimate_misses_and_extras() {
    let mut engine = Engine::new(50., 2, 0.002);
    engine.hit(33600.);
    engine.hit(33610.);
    engine.hit(34067.);
    engine.exclude(34051., 34117.);
    assert_eq!(engine.eligible(), 128);
    assert_eq!(engine.result(), [1., 1., 127., 1., 0.]);
    assert!(engine.hit(34090.).is_nan());
    assert_eq!(engine.hit(34200.), 0.);
}

// Keep absolute timestamps for one rolling window and a short lookahead.
// This includes early attacks received before their target has entered the chart.
#[derive(Default)]
pub struct Rolling {
    pub first: usize,
    pub closed: usize,
    attacks: Vec<f64>,
    gaps: Vec<(f64, f64)>,
}
impl Rolling {
    pub fn prepare(&mut self, engine: &mut Engine, capacity: usize) {
        self.first = 0;
        self.closed = 0;
        self.gaps.clear();
        self.attacks.clear();
        self.attacks.reserve(capacity);
        engine.attacks.reserve(capacity);
    }
    pub fn record(&mut self, engine: &mut Engine, ms: f64, continuous: bool) -> f64 {
        if ms < (-150_f64).max(-engine.step / 2.) {
            return f64::NAN;
        }
        if continuous {
            self.hit(engine, ms)
        } else {
            engine.hit(ms)
        }
    }

    pub fn closed_targets(elapsed_ms: f64, step: f64) -> usize {
        ((elapsed_ms - 40.) / step + 0.5).floor() as usize
    }
    pub fn advance(&mut self, engine: &mut Engine, elapsed_ms: f64) {
        // Wait for the midpoint and detector confirmation before counting a miss.
        let closed = Self::closed_targets(elapsed_ms, engine.step).max(self.closed);
        self.closed = closed;
        let first = closed.saturating_sub(engine.notes.len());
        if first == self.first {
            return;
        }
        self.first = first;
        engine.shifted = true;
        let start = first as f64 * engine.step;
        let cutoff = start - engine.step / 2.;
        self.attacks.retain(|&t| t >= cutoff);
        self.gaps.retain(|&(_, to)| to >= cutoff);
        engine.clear_grid();
        for &(from, to) in &self.gaps {
            engine.exclude(from - start, to - start);
        }
        for &t in &self.attacks {
            engine.hit(t - start);
        }
    }
    pub fn hit(&mut self, engine: &mut Engine, ms: f64) -> f64 {
        let start = self.first as f64 * engine.step;
        if ms < start - engine.step / 2. || self.gaps.iter().any(|&(a, b)| ms >= a && ms <= b) {
            return f64::NAN;
        }
        self.attacks.push(ms);
        let t = ms - start;
        if t >= (engine.notes.len() as f64 - 0.5) * engine.step {
            return t - (t / engine.step).round() * engine.step;
        }
        engine.hit(t)
    }
    pub fn gap(&mut self, engine: &mut Engine, from: f64, to: f64) -> f64 {
        let start = self.first as f64 * engine.step;
        self.gaps.push((from, to));
        engine.exclude(from - start, to - start)
    }
}

#[test]
fn continuous_window_discards_old_extras_gaps_and_misses() {
    let mut e = Engine::new(120., 1, 0.002);
    let mut window = Rolling::default();
    window.hit(&mut e, 0.);
    window.hit(&mut e, 10.);
    window.advance(&mut e, 300.);
    assert_eq!(e.result_until(1)[0], 50.);
    window.gap(&mut e, 995., 1010.);
    for i in 3..=1000 {
        window.hit(&mut e, i as f64 * 500. - 10.);
        window.advance(&mut e, i as f64 * 500. + 300.);
    }
    assert_eq!(window.first, 937);
    assert_eq!(e.result(), [100., 64., 0., 0., -10.]);
    assert!(window.attacks.len() <= 65 && window.gaps.is_empty());
}
