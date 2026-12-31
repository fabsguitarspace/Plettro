//! Plays the notes of a guided exercise along with the user, with a plucked
//! string synthesized before the exercise starts.
use crate::exercises::Plan;
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc,
};

const RATE: f64 = 48000.;
/// Each note fades out just before the next one.
const FADE: f64 = 0.008;

/// A sum of harmonics: the lower ones are louder and last longer.
fn pluck(midi: u8, seconds: f64) -> Vec<f32> {
    let pitch = 440. * 2f64.powf((midi as f64 - 69.) / 12.);
    let mut samples = vec![0f32; (seconds * RATE) as usize + 2];
    let mut n = 1.;
    while n <= 24. && n * pitch < 8000. {
        let level = (std::f64::consts::PI * n * 0.18).sin() / n;
        let decay = (-(1.2 + 0.9 * n) / RATE).exp();
        // A decaying rotation gives the next sample without a sine each time.
        let (sin, cos) = (std::f64::consts::TAU * n * pitch / RATE).sin_cos();
        let (mut re, mut im) = (level, 0.);
        for x in &mut samples {
            *x += im as f32;
            (re, im) = ((re * cos - im * sin) * decay, (re * sin + im * cos) * decay);
        }
        n += 1.;
    }
    let peak = samples.iter().fold(0f32, |a, x| a.max(x.abs()));
    samples.iter_mut().for_each(|x| *x /= peak.max(0.001));
    samples
}

pub struct Melody {
    plan: Arc<Plan>,
    /// Percentage, 0 when it is off.
    control: Arc<AtomicU32>,
    /// By MIDI number, empty if the exercise does not use it.
    notes: Vec<Vec<f32>>,
    slot: usize,
    note: Option<usize>,
    level: f32,
    last: f64,
}
impl Melody {
    pub fn new(plan: Arc<Plan>, control: Arc<AtomicU32>) -> Self {
        let mut notes = vec![Vec::new(); 128];
        for note in &plan.notes {
            let samples = &mut notes[note.midi() as usize];
            if samples.is_empty() {
                *samples = pluck(note.midi(), plan.step());
            }
        }
        Self {
            plan,
            control,
            notes,
            slot: usize::MAX,
            note: None,
            level: 0.,
            last: f64::NAN,
        }
    }
    /// Time from the first click, as for the other sounds.
    pub fn sample(&mut self, now: f64, beat: f64) -> f32 {
        // The volume can change in the middle of a note: glide in about 10 ms.
        let target = self.control.load(Relaxed).min(100) as f32 * 0.006;
        let glide = ((now - self.last) / 0.01).clamp(0., 1.);
        self.level += (target - self.level) * if glide.is_nan() { 1. } else { glide as f32 };
        self.last = now;

        let position = (now / beat - 4.) * self.plan.division as f64;
        if position < 0. {
            return 0.;
        }
        let slot = position as usize;
        if self.slot != slot {
            self.slot = slot;
            self.note = self.plan.note(slot).map(|n| n.midi() as usize);
        }
        let Some(note) = self.note else { return 0. };
        let step = beat / self.plan.division as f64;
        let age = position.fract() * step;
        let pos = age * RATE;
        let i = pos as usize;
        let Some([a, b]) = self.notes[note].get(i..i + 2) else {
            return 0.;
        };
        let fade = ((step - age) / FADE).min(1.) as f32;
        self.level * fade * (a + (b - a) * pos.fract() as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exercises::CATALOGUE;
    use crate::pitch::{judge, Verdict};

    #[test]
    fn every_exercise_plays_its_own_notes_in_time() {
        for (i, e) in CATALOGUE.iter().enumerate() {
            let plan = Arc::new(Plan::new(i, 90., Some(2), 1));
            let mut p = Melody::new(plan.clone(), Arc::new(AtomicU32::new(100)));
            let (beat, rate) = (60. / plan.bpm, 24000.);
            let mut heard = |from: f64, to: f64| -> Vec<f32> {
                ((from * rate) as usize..(to * rate) as usize)
                    .map(|n| p.sample(n as f64 / rate, beat))
                    .collect()
            };
            assert!(heard(0., 4. * beat - 0.001).iter().all(|x| *x == 0.));
            for slot in 0..plan.slots().unwrap() + 4 {
                let at = 4. * beat + slot as f64 * plan.step();
                let sound = heard(at + 0.001, at + plan.step() - 0.001);
                let Some(note) = plan.note(slot) else {
                    assert!(sound.iter().all(|x| *x == 0.), "{} {slot}", e.id);
                    continue;
                };
                assert!(sound[..240].iter().any(|x| x.abs() > 0.2));
                assert!(sound.iter().all(|x| x.abs() <= 0.601));
                let part = &sound[288..288 + 1920];
                assert_eq!(judge(part, rate, note.midi()), Verdict::Right, "{}", e.id);
                assert_ne!(judge(part, rate, note.midi() + 1), Verdict::Right);
            }
        }
    }
    #[test]
    fn the_volume_changes_during_a_note_without_clicks() {
        let plan = Arc::new(Plan::new(0, 60., None, 0));
        let control = Arc::new(AtomicU32::new(0));
        let mut p = Melody::new(plan, control.clone());
        let mut run = |from: f64, to: f64| {
            let mut jump = 0f32;
            let (mut last, mut top) = (f32::NAN, 0f32);
            for n in (from * RATE) as usize..(to * RATE) as usize {
                let x = p.sample(n as f64 / RATE, 1.);
                jump = jump.max((x - last).abs());
                top = top.max(x.abs());
                last = x;
            }
            (top, jump)
        };
        assert_eq!(run(4., 4.1).0, 0.);
        control.store(100, Relaxed);
        let (top, jump) = run(4.1, 4.2);
        assert!(top > 0.1 && jump < 0.06, "{top} {jump}");
        control.store(0, Relaxed);
        assert!(run(4.2, 4.3).1 < 0.06);
        assert!(run(4.3, 4.6).0 < 0.001);
    }
}
