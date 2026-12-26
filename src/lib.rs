#[cfg(not(target_os = "linux"))]
compile_error!("Plettro richiede Linux");

#[derive(Default)]
pub struct Engine {
    pub notes: Vec<f64>,
    pub step: f64,
    extra: usize,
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
            threshold,
            last: -1.,
            ..Default::default()
        }
    }
    pub fn limit(&self) -> f64 {
        25.0_f64.min(self.step * 0.2)
    }
    pub fn hit(&mut self, ms: f64) -> f64 {
        let pos = (ms / self.step + 0.5).floor();
        if ms < -150. || pos < 0. || pos >= self.notes.len() as f64 {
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
        let mut good = 0;
        let mut hits = 0;
        let mut sum = 0.;
        for &d in self.notes.iter().filter(|x| x.is_finite()) {
            hits += 1;
            sum += d;
            if d.abs() <= self.limit() {
                good += 1
            }
        }
        [
            (100. * good as f64 / (self.notes.len() + self.extra) as f64).round(),
            good as f64,
            (self.notes.len() - hits) as f64,
            self.extra as f64,
            sum / hits as f64,
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
