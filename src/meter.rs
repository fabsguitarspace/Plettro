#[derive(Default)]
pub struct Meter {
    level: f32,
    peak: f32,
    hold: f64,
    clip: f64,
    last: f64,
}
fn db(value: f32) -> f32 {
    20. * value.log10()
}
impl Meter {
    pub fn update(&mut self, amp: f32, time: f64) {
        let dt = (time - self.last).max(0.) as f32;
        self.last = time;
        self.level = amp.max(self.level * 10f32.powf(-1.6 * dt));
        if amp >= self.peak {
            self.peak = amp;
            self.hold = time + 0.9;
        } else if time > self.hold {
            self.peak = self.level.max(self.peak * 10f32.powf(-dt));
        }
        if amp >= 0.99997 {
            self.clip = time + 1.5
        }
    }
    pub fn values(&self) -> (f32, f32, bool) {
        (db(self.level), db(self.peak), self.clip > self.last)
    }
}
#[test]
fn peak_hold_and_clip() {
    let mut m = Meter::default();
    m.update(0.5, 1.);
    m.update(0., 1.5);
    assert!((db(m.peak) + 6.02).abs() < 0.01);
    assert!(m.level < m.peak);
    m.update(1., 2.);
    assert!(m.clip > m.last);
    m.update(0., 4.);
    assert!(m.clip < m.last && m.peak < 0.1);
}
