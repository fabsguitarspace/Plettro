//! Checks the note played at each attack of a guided exercise, on a worker
//! thread: the audio callback only hands over samples and attack times.
use crate::audio::Event;
use crate::exercises::Plan;
use crate::tuner::{minimum, normalized, period};
use std::sync::{
    mpsc::{sync_channel, SyncSender},
    Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Right,
    /// The MIDI number that was heard instead.
    Wrong(u8),
    /// Too short, too quiet or several strings at once.
    Unclear,
}
enum Input {
    Block(f64, [f32; 128]),
    /// Capture time of the attack, and the same instant on the exercise grid.
    Attack(f64, f64),
    Reset,
}
pub struct Feed(SyncSender<Input>);
impl Feed {
    /// Capture time in seconds of the first sample.
    pub fn block(&self, time: f64, data: [f32; 128]) {
        let _ = self.0.try_send(Input::Block(time, data));
    }
    pub fn attack(&self, time: f64, grid: f64) {
        let _ = self.0.try_send(Input::Attack(time, grid));
    }
    pub fn reset(&self) {
        let _ = self.0.try_send(Input::Reset);
    }
}
pub fn start(rate: u32, plan: Arc<Plan>, tx: SyncSender<Event>) -> std::io::Result<Feed> {
    let (feed, rx) = sync_channel(256);
    std::thread::Builder::new()
        .name("pitch".into())
        .spawn(move || {
            let mut listener = Listener::new(rate, plan);
            while let Ok(input) = rx.recv() {
                let found = match input {
                    Input::Block(time, data) => listener.block(time, &data),
                    Input::Attack(time, grid) => listener.attack(time, grid),
                    Input::Reset => listener.reset(),
                };
                if let Some((grid, verdict)) = found {
                    let _ = tx.try_send(Event::Pitch(grid, verdict));
                }
            }
        })?;
    Ok(Feed(feed))
}

/// The pick noise hides the pitch for the first few milliseconds.
const SKIP: f64 = 0.012;
/// Shortest and longest stretch of the note to analyse.
const SHORT: f64 = 0.03;
const LONG: f64 = 0.08;
struct Listener {
    plan: Arc<Plan>,
    rate: f64,
    stride: usize,
    sum: f32,
    count: usize,
    /// The last 300 ms, decimated to 22-24 kHz: high notes need the resolution.
    samples: Vec<f32>,
    /// Capture time after the last sample.
    end: f64,
    pending: Option<(f64, f64)>,
}
impl Listener {
    fn new(rate: u32, plan: Arc<Plan>) -> Self {
        let stride = (rate / 22000).max(1) as usize;
        Self {
            plan,
            rate: rate as f64 / stride as f64,
            stride,
            sum: 0.,
            count: 0,
            samples: Vec::new(),
            end: 0.,
            pending: None,
        }
    }
    fn reset(&mut self) -> Option<(f64, Verdict)> {
        self.samples.clear();
        self.sum = 0.;
        self.count = 0;
        self.pending
            .take()
            .map(|(_, grid)| (grid, Verdict::Unclear))
    }
    fn block(&mut self, time: f64, data: &[f32; 128]) -> Option<(f64, Verdict)> {
        for x in data {
            self.sum += x;
            self.count += 1;
            if self.count == self.stride {
                self.samples.push(self.sum / self.stride as f32);
                self.sum = 0.;
                self.count = 0;
            }
        }
        self.end = time + 128. / (self.rate * self.stride as f64);
        let keep = (self.rate * 0.3) as usize;
        if self.samples.len() > 2 * keep {
            self.samples.drain(..self.samples.len() - keep);
        }
        let (start, _) = self.pending?;
        // Leave room for a slightly early next pick.
        let long = (self.plan.step() * 0.85 - SKIP).clamp(SHORT, LONG);
        (self.end >= start + SKIP + long).then(|| self.close(start + SKIP + long))?
    }
    /// The previous note ends here, even if it was too short.
    fn attack(&mut self, time: f64, grid: f64) -> Option<(f64, Verdict)> {
        let found = self.close(time - 0.003);
        self.pending = Some((time, grid));
        found
    }
    fn close(&mut self, stop: f64) -> Option<(f64, Verdict)> {
        let (start, grid) = self.pending.take()?;
        let (_, note) = self.plan.nearest(grid)?;
        let index = |t: f64| {
            let back = ((self.end - t) * self.rate).round().max(0.) as usize;
            self.samples.len().saturating_sub(back)
        };
        let (from, to) = (index(start + SKIP), index(stop));
        let verdict = if to < from + (SHORT * self.rate) as usize {
            Verdict::Unclear
        } else {
            judge(&self.samples[from..to], self.rate, note.midi())
        };
        Some((grid, verdict))
    }
}

/// Knowing the expected note tells a string left ringing from a wrong note:
/// two notes together repeat with a longer common period, but the expected
/// one still nearly repeats at its own.
pub fn judge(x: &[f32], rate: f64, expected: u8) -> Verdict {
    let target = 440. * 2f64.powf((expected as f64 - 69.) / 12.);
    // Down to a low E tuned a tone lower, or less on a short note.
    let max = ((rate / 72.) as usize).min(x.len() / 2);
    let Some(diff) = normalized(x, max) else {
        return Verdict::Unclear;
    };
    let lag = rate / target;
    let radius = (lag * 0.03).max(1.);
    let (from, to) = ((lag - radius) as usize, (lag + radius).ceil() as usize);
    if to + 1 >= diff.len() {
        return Verdict::Unclear;
    }
    // Only a minimum counts: next to it the curve is also low for a note one
    // fret away, but it is still going down at the edge.
    let dip = (from.max(1)..=to)
        .filter(|&i| diff[i] <= diff[i - 1] && diff[i] <= diff[i + 1])
        .fold(1f32, |low, i| low.min(minimum(&diff, i).1));
    let Some((found, depth)) = period(&diff, (rate / 1400.) as usize) else {
        return if dip < 0.25 {
            Verdict::Right
        } else {
            Verdict::Unclear
        };
    };
    let heard = (69. + 12. * (rate / found / 440.).log2()).round();
    if heard == expected as f64 {
        return Verdict::Right;
    }
    let whole = |ratio: f64| ratio > 1.5 && (ratio - ratio.round()).abs() < 0.06;
    // A strong overtone looks like a higher note, but only the real one
    // repeats just as well at its own period.
    let overtone = whole(lag / found) && depth > 0.08 && dip < 0.3 * depth;
    // The common period of this note and of a string left ringing.
    let common = whole(found / lag) && dip < 0.25;
    if overtone || common {
        return Verdict::Right;
    }
    // Both the expected note and another one: do not call it wrong.
    let higher = whole(lag / found);
    if !higher && (heard - expected as f64).abs() > 2. && dip < 0.45 {
        return Verdict::Unclear;
    }
    Verdict::Wrong(heard.clamp(0., 127.) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exercises::{CATALOGUE, OPEN};
    use std::f64::consts::TAU;

    fn hz(midi: f64) -> f64 {
        440. * 2f64.powf((midi - 69.) / 12.)
    }
    /// A plucked string with slightly sharp overtones, picked at 1/7 or near
    /// the middle, where the odd and the even ones have very different levels.
    fn string(midi: f64, age: f64, place: f64) -> f64 {
        (1..=14)
            .map(|h| {
                let n = h as f64;
                let level = (n * std::f64::consts::PI * place).sin() / n;
                let f = hz(midi) * n * (1. + 6e-5 * n * n).sqrt();
                level * (TAU * f * age).sin() * (-age * (1.2 + 0.4 * n)).exp()
            })
            .sum()
    }
    /// Each string is computed once and then read back at every pick.
    #[derive(Default)]
    struct Strings(std::collections::HashMap<(i64, i64), Vec<f64>>);
    impl Strings {
        fn add(&mut self, midi: f64, place: f64, rate: u32, length: f64) {
            self.0.entry(Self::key(midi, place)).or_insert_with(|| {
                (0..(length * rate as f64) as usize + 2)
                    .map(|i| string(midi, i as f64 / rate as f64, place))
                    .collect()
            });
        }
        fn key(midi: f64, place: f64) -> (i64, i64) {
            ((midi * 100.).round() as i64, (place * 100.) as i64)
        }
    }
    /// Silence before the first note, in seconds.
    const BEGIN: f64 = 0.1;
    /// Plays `heard` instead of the notes of the plan.
    #[allow(clippy::too_many_arguments)]
    fn signal(
        strings: &mut Strings,
        plan: &Arc<Plan>,
        rate: u32,
        gain: bool,
        ring: f64,
        place: f64,
        heard: impl Fn(usize, u8) -> f64,
    ) -> Vec<[f32; 128]> {
        let step = plan.step();
        let slots = plan.slots().unwrap();
        let notes: Vec<_> = (0..slots)
            .map(|i| heard(i, plan.note(i).unwrap().midi()))
            .collect();
        for &n in &notes {
            strings.add(n, place, rate, (2. * step).max(step + 0.4));
        }
        let waves: Vec<_> = notes
            .iter()
            .map(|&n| &strings.0[&Strings::key(n, place)])
            .collect();
        let mut blocks = Vec::new();
        let mut seed = 7u32;
        for frame in 0..((slots as f64 * step + 0.4) * rate as f64 / 128.) as usize {
            let time = frame as f64 * 128. / rate as f64;
            let mut block = [0.; 128];
            for (i, s) in block.iter_mut().enumerate() {
                let t = time + i as f64 / rate as f64 - BEGIN;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = seed as f64 / u32::MAX as f64 * 2. - 1.;
                let mut v = 0.002 * noise;
                if t >= 0. {
                    let k = ((t / step) as usize).min(slots - 1);
                    let age = t - k as f64 * step;
                    v +=
                        waves[k][(age * rate as f64) as usize] + 0.25 * noise * (-age * 400.).exp();
                    // The previous string keeps ringing when the note changes.
                    if k > 0 && notes[k - 1] != notes[k] {
                        let at = ((age + step) * rate as f64) as usize;
                        v += ring * waves[k - 1].get(at).copied().unwrap_or(0.);
                    }
                }
                *s = if gain { 0.4 * (6. * v).tanh() } else { 0.2 * v } as f32;
            }
            blocks.push(block);
        }
        blocks
    }
    /// What the listener says when every attack is reported exactly.
    #[allow(clippy::too_many_arguments)]
    fn play(
        strings: &mut Strings,
        plan: &Arc<Plan>,
        rate: u32,
        gain: bool,
        ring: f64,
        place: f64,
        heard: impl Fn(usize, u8) -> f64,
    ) -> Vec<Verdict> {
        let step = plan.step();
        let slots = plan.slots().unwrap();
        let mut listener = Listener::new(rate, plan.clone());
        let mut found = Vec::new();
        let mut next = 0;
        let blocks = signal(strings, plan, rate, gain, ring, place, heard);
        for (frame, block) in blocks.iter().enumerate() {
            let time = frame as f64 * 128. / rate as f64;
            found.extend(listener.block(time, block));
            // The detector reports an attack some time after it happened.
            while next < slots && time > BEGIN + next as f64 * step + 0.02 {
                let t = next as f64 * step;
                found.extend(listener.attack(BEGIN + t, t));
                next += 1;
            }
        }
        assert_eq!(found.len(), slots);
        for (i, (grid, _)) in found.iter().enumerate() {
            assert!((grid - i as f64 * step).abs() < 1e-9);
        }
        found.into_iter().map(|f| f.1).collect()
    }
    fn plans(bpm: f64) -> impl Iterator<Item = Arc<Plan>> {
        (0..CATALOGUE.len()).map(move |i| Arc::new(Plan::new(i, bpm, Some(1), 0)))
    }
    fn all_right(bpm: f64, rate: u32) {
        let mut strings = Strings::default();
        for plan in plans(bpm) {
            for gain in [false, true] {
                for place in [0.14, 0.45] {
                    let found = play(&mut strings, &plan, rate, gain, 0., place, |_, n| n as f64);
                    assert!(
                        found.iter().all(|v| *v == Verdict::Right),
                        "{} {bpm} gain {gain} {place} {found:?}",
                        CATALOGUE[plan.exercise].id
                    );
                }
            }
        }
    }
    #[test]
    fn right_notes_slow() {
        all_right(60., 48000);
    }
    #[test]
    fn right_notes_medium() {
        all_right(120., 44100);
    }
    #[test]
    fn right_notes_fast() {
        all_right(200., 96000);
    }
    /// A fret off, the next string, or an octave off.
    fn all_wrong(bpm: f64, rate: u32) {
        let mut strings = Strings::default();
        for plan in plans(bpm) {
            for gain in [false, true] {
                for shift in [-1., 1., 2., 5., 12., -12.] {
                    let low = OPEN[5] as f64;
                    let found = play(&mut strings, &plan, rate, gain, 0., 0.14, |_, n| {
                        (n as f64 + shift).max(low)
                    });
                    for (i, v) in found.iter().enumerate() {
                        let n = plan.notes[i].midi() as f64 + shift;
                        assert!(
                            n < low || *v == Verdict::Wrong(n as u8),
                            "{} {bpm} gain {gain} shift {shift} note {i}: {v:?}",
                            CATALOGUE[plan.exercise].id
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn wrong_notes_slow() {
        all_wrong(60., 48000);
    }
    #[test]
    fn wrong_notes_medium() {
        all_wrong(120., 44100);
    }
    #[test]
    fn wrong_notes_fast() {
        all_wrong(200., 48000);
    }
    #[test]
    fn slightly_out_of_tune_is_right() {
        let mut strings = Strings::default();
        for plan in plans(90.) {
            for cents in [-0.3, 0.3] {
                let found = play(&mut strings, &plan, 48000, false, 0., 0.14, |_, n| {
                    n as f64 + cents
                });
                assert!(found.iter().all(|v| *v == Verdict::Right), "{found:?}");
            }
        }
    }
    #[test]
    fn a_ringing_string_is_not_a_wrong_note() {
        let mut strings = Strings::default();
        for plan in plans(100.) {
            for gain in [false, true] {
                let found = play(&mut strings, &plan, 48000, gain, 0.4, 0.14, |_, n| n as f64);
                let context = format!("{} {gain} {found:?}", CATALOGUE[plan.exercise].id);
                assert!(
                    !found.iter().any(|v| matches!(v, Verdict::Wrong(_))),
                    "{context}"
                );
                let right = found.iter().filter(|v| **v == Verdict::Right).count();
                assert!(right * 10 >= found.len() * 8, "{context}");
            }
        }
    }
    /// The whole path of a real exercise: pick detector, pitch and score.
    #[test]
    fn detected_picks_are_scored_with_their_pitch() {
        let mut strings = Strings::default();
        for (exercise, bpm) in [(0, 90.), (3, 80.), (6, 100.), (8, 70.), (9, 80.)] {
            for gain in [false, true] {
                let plan = Arc::new(Plan::new(exercise, bpm, Some(2), 0));
                // One wrong fret in every loop.
                let wrong = |i: usize| i % plan.notes.len() == 10;
                let blocks = signal(&mut strings, &plan, 48000, gain, 0., 0.14, |i, n| {
                    n as f64 + if wrong(i) { 1. } else { 0. }
                });
                let mut detector = plettro::picking::Picking::new(48000, gain, 1);
                let mut listener = Listener::new(48000, plan.clone());
                let mut take = crate::exercises::Take::new(plan.clone());
                for (frame, block) in blocks.iter().enumerate() {
                    let time = frame as f64 * 128. / 48000.;
                    let mut found = vec![listener.block(time, block)];
                    if let Some(onset) = detector.detect(block, time) {
                        take.hit(onset - BEGIN);
                        found.push(listener.attack(onset, onset - BEGIN));
                    }
                    for (grid, verdict) in found.into_iter().flatten() {
                        take.pitch(grid, verdict);
                    }
                }
                take.finish();
                let s = take.total();
                let context = format!("{} gain {gain} {s:?}", CATALOGUE[exercise].id);
                // The detector has its own tests: here it may skip a few picks,
                // but those it reports must be paired with the right note.
                assert!(s.missed * 100 <= s.expected * 6, "{context}");
                assert_eq!(s.on_time + s.missed, s.expected, "{context}");
                assert_eq!(s.wrong, 2, "{context}");
                assert!(s.unclear <= 1, "{context}");
                for turn in 0..2 {
                    let slot = plan.start(turn) + 10;
                    let heard = plan.notes[10].midi() + 1;
                    assert_eq!(take.mark(slot).pitch, Some(Verdict::Wrong(heard)));
                }
            }
        }
    }
    #[test]
    fn silence_noise_and_cut_notes_are_unclear() {
        assert_eq!(judge(&[0.; 900], 12000., 60), Verdict::Unclear);
        let mut seed = 7u32;
        let noise: Vec<f32> = (0..900)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as f32 / u32::MAX as f32 - 0.5
            })
            .collect();
        assert_eq!(judge(&noise, 12000., 60), Verdict::Unclear);
        let mut l = Listener::new(48000, Arc::new(Plan::new(0, 60., Some(1), 0)));
        l.block(0., &[0.1; 128]);
        assert!(l.attack(0.001, 0.).is_none());
        assert_eq!(l.attack(0.02, 0.02), Some((0., Verdict::Unclear)));
        assert_eq!(l.reset(), Some((0.02, Verdict::Unclear)));
        assert!(l.reset().is_none());
    }
}
