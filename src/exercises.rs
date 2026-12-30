//! Guided exercises: the catalogue, the order in which loops and pauses follow
//! each other, and the score of what was played.
use crate::i18n::Message as M;
use crate::pitch::Verdict;

/// To add an exercise append it here. The tablature is written as in print:
/// `string/fret`, with string 1 the high E, `*n` to repeat a note and `|`
/// between bars. Every note lasts one subdivision of a 4/4 beat, so each bar
/// holds four times `division` notes (2 eighths, 3 triplets, 4 sixteenths).
pub struct Exercise {
    /// Stored in the preferences: never reuse or rename.
    pub id: &'static str,
    pub chord: &'static str,
    pub kind: M,
    pub division: usize,
    /// Print an accent on every beat.
    pub accents: bool,
    /// Name the black keys as flats.
    pub flats: bool,
    tab: &'static str,
}
pub const CATALOGUE: [Exercise; 10] = [
    Exercise {
        id: "am7-single-note",
        chord: "Am7",
        kind: M::SingleNote,
        division: 3,
        accents: true,
        flats: false,
        tab: "3/5*12 | 3/5*12",
    },
    Exercise {
        id: "am7-two-strings",
        chord: "Am7",
        kind: M::ThreePicks,
        division: 3,
        accents: false,
        flats: false,
        tab: "3/2*3 2/1*3 3/4*3 2/3*3 | 3/5*3 2/5*3 2/3*3 3/4*3",
    },
    Exercise {
        id: "am7-three-strings",
        chord: "Am7",
        kind: M::ThreePicks,
        division: 3,
        accents: false,
        flats: false,
        tab: "4/2*3 3/2*3 2/1*3 3/2*3 | 4/5*3 3/4*3 2/3*3 3/4*3 \
              | 4/7*3 3/5*3 2/5*3 3/7*3 | 4/5*3 3/4*3 2/3*3 3/5*3",
    },
    Exercise {
        id: "am7-four-strings",
        chord: "Am7",
        kind: M::ThreePicks,
        division: 3,
        accents: false,
        flats: false,
        tab: "4/10*3 3/9*3 2/8*3 1/8*3 | 1/7*3 2/8*3 3/7*3 4/9*3 \
              | 4/7*3 3/5*3 2/5*3 1/5*3 | 1/3*3 2/3*3 3/4*3 4/5*3",
    },
    Exercise {
        id: "am7-six-strings",
        chord: "Am7",
        kind: M::ThreePicks,
        division: 3,
        accents: false,
        flats: false,
        tab: "6/5*3 6/8*3 5/7*3 4/7*3 | 3/5*3 2/5*3 1/5*3 1/8*3 \
              | 1/7*3 1/3*3 2/3*3 3/4*3 | 4/5*3 5/5*3 6/7*3 6/3*3",
    },
    Exercise {
        id: "am7-scale-two-strings",
        chord: "Am7",
        kind: M::OnePick,
        division: 3,
        accents: false,
        flats: false,
        tab: "4/5 4/7 4/9 3/5 3/7 3/9 4/5 4/7 4/9 3/5 3/7 3/9 \
              | 4/5 4/7 4/9 3/5 3/7 3/9 4/5 4/7 4/9 3/5 3/7 3/9",
    },
    Exercise {
        id: "am7-scale-three-strings",
        chord: "Am7",
        kind: M::OnePick,
        division: 3,
        accents: false,
        flats: true,
        tab: "4/5 4/7 4/9 3/5 3/7 3/9 2/8 2/7 2/6 3/9 3/7 3/5 \
              | 4/5 4/7 4/9 3/5 3/7 3/9 2/8 2/7 2/6 3/9 3/7 3/5",
    },
    Exercise {
        id: "am7-scale-five-strings",
        chord: "Am7",
        kind: M::OnePick,
        division: 3,
        accents: false,
        flats: false,
        tab: "5/3 5/5 5/7 4/5 4/6 4/7 3/4 3/5 3/7 2/5 2/6 2/8 \
              | 3/5 3/9 3/7 4/5 4/9 4/7 5/5 5/8 5/7 6/3 6/7 6/5",
    },
    Exercise {
        id: "am7-pentatonic",
        chord: "Am7",
        kind: M::OnePick,
        division: 3,
        accents: false,
        flats: false,
        tab: "6/5 6/8 5/5 5/7 4/5 4/7 3/5 3/7 2/5 2/8 1/5 1/8 \
              | 2/5 2/8 3/5 3/7 4/5 4/7 3/5 3/7 4/5 4/7 5/5 5/7",
    },
    Exercise {
        id: "cm7-single-note",
        chord: "Cm7",
        kind: M::SingleNote,
        division: 4,
        accents: false,
        flats: true,
        tab: "3/8*16 | 3/8*16",
    },
];

/// MIDI number of the open strings, from the high E.
pub const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// 0 is the high E, the top line of the tablature.
    pub string: usize,
    pub fret: u8,
}
impl Note {
    pub fn midi(self) -> u8 {
        OPEN[self.string] + self.fret
    }
}
impl Exercise {
    pub fn notes(&self) -> Vec<Note> {
        let mut notes = Vec::new();
        for token in self.tab.split_whitespace().filter(|t| *t != "|") {
            let (note, times) = token.split_once('*').unwrap_or((token, "1"));
            let (string, fret) = note.split_once('/').expect("string/fret");
            let note = Note {
                string: string.parse::<usize>().expect("string") - 1,
                fret: fret.parse().expect("fret"),
            };
            notes.extend(std::iter::repeat_n(note, times.parse().expect("times")));
        }
        notes
    }
    pub fn bars(&self) -> usize {
        self.tab.split('|').count()
    }
    /// Note name with its octave, spelled as in the tablature.
    pub fn name(&self, midi: u8) -> String {
        let name = crate::tuner::name(midi as i32);
        if !self.flats {
            return name;
        }
        [
            ("C♯", "D♭"),
            ("D♯", "E♭"),
            ("F♯", "G♭"),
            ("G♯", "A♭"),
            ("A♯", "B♭"),
        ]
        .iter()
        .fold(name, |n, (sharp, flat)| n.replace(sharp, flat))
    }
    pub fn find(id: &str) -> usize {
        CATALOGUE.iter().position(|e| e.id == id).unwrap_or(0)
    }
}

/// One run of an exercise. Positions count subdivisions from the first note,
/// pauses included.
#[derive(Clone)]
pub struct Plan {
    pub exercise: usize,
    pub notes: Vec<Note>,
    pub division: usize,
    pub bpm: f64,
    /// None goes on until stopped.
    pub loops: Option<usize>,
    /// Rest for one bar after this many loops, 0 to never rest.
    pub pause: usize,
}
impl Plan {
    pub fn new(exercise: usize, bpm: f64, loops: Option<usize>, pause: usize) -> Self {
        let e = &CATALOGUE[exercise];
        Self {
            exercise,
            notes: e.notes(),
            division: e.division,
            bpm,
            loops,
            pause,
        }
    }
    pub fn bar(&self) -> usize {
        4 * self.division
    }
    /// Seconds between two notes.
    pub fn step(&self) -> f64 {
        60. / self.bpm / self.division as f64
    }
    /// First position of a loop, counted from 0.
    pub fn start(&self, turn: usize) -> usize {
        turn * self.notes.len() + turn.checked_div(self.pause).unwrap_or(0) * self.bar()
    }
    /// Positions in the whole exercise. It never ends with a pause.
    pub fn slots(&self) -> Option<usize> {
        self.loops
            .map(|n| self.start(n.max(1) - 1) + self.notes.len())
    }
    /// Beats after the count-in.
    pub fn beats(&self) -> Option<usize> {
        self.slots().map(|n| n / self.division)
    }
    /// The loop at this position and the index of its note, None in a pause.
    /// A pause belongs to the loop before it.
    pub fn locate(&self, slot: usize) -> (usize, Option<usize>) {
        let len = self.notes.len();
        if self.pause == 0 {
            return (slot / len, Some(slot % len));
        }
        let played = self.pause * len;
        let (group, at) = (slot / (played + self.bar()), slot % (played + self.bar()));
        if at < played {
            (group * self.pause + at / len, Some(at % len))
        } else {
            ((group + 1) * self.pause - 1, None)
        }
    }
    pub fn note(&self, slot: usize) -> Option<Note> {
        if self.slots().is_some_and(|n| slot >= n) {
            return None;
        }
        self.locate(slot).1.map(|i| self.notes[i])
    }
    /// The position nearest to a time in seconds, if a note is expected there.
    pub fn nearest(&self, seconds: f64) -> Option<(usize, Note)> {
        let slot = (seconds / self.step() + 0.5).floor();
        if slot.is_nan() || slot < 0. {
            return None;
        }
        let slot = slot as usize;
        self.note(slot).map(|n| (slot, n))
    }
}

/// What happened at one position.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    /// Milliseconds from the grid, NaN without an attack.
    pub offset: f64,
    pub pitch: Option<Verdict>,
    pub excluded: bool,
    extra: u32,
}
const EMPTY: Mark = Mark {
    offset: f64::NAN,
    pitch: None,
    excluded: false,
    extra: 0,
};
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub expected: usize,
    pub on_time: usize,
    pub missed: usize,
    pub extra: usize,
    pub mean: f64,
    pub right: usize,
    pub wrong: usize,
    pub unclear: usize,
    /// Notes whose pitch counts: all but the unclear and the pending ones.
    pub judged: usize,
}
impl Stats {
    /// Attacks on time out of those expected plus the extra ones.
    pub fn timing(&self) -> f64 {
        100. * self.on_time as f64 / (self.expected + self.extra) as f64
    }
    /// Right notes out of those expected. A missed note is not a right one.
    pub fn pitch(&self) -> f64 {
        100. * self.right as f64 / self.judged as f64
    }
}
pub struct Take {
    pub plan: std::sync::Arc<Plan>,
    marks: Vec<Mark>,
    gaps: Vec<(f64, f64)>,
    /// Positions already over: the notes before this one count.
    pub closed: usize,
    pub last: Option<usize>,
}
impl Take {
    pub fn new(plan: std::sync::Arc<Plan>) -> Self {
        Self {
            plan,
            marks: Vec::new(),
            gaps: Vec::new(),
            closed: 0,
            last: None,
        }
    }
    /// Tolerance in milliseconds, the same as in the free exercise.
    pub fn limit(&self) -> f64 {
        plettro::tolerance(self.plan.step() * 1000.)
    }
    pub fn mark(&self, slot: usize) -> Mark {
        self.marks.get(slot).copied().unwrap_or(EMPTY)
    }
    fn edit(&mut self, slot: usize) -> &mut Mark {
        if self.marks.len() <= slot {
            self.marks.resize(slot + 1, EMPTY);
        }
        &mut self.marks[slot]
    }
    pub fn advance(&mut self, seconds: f64) {
        let slot = ((seconds - 0.04) / self.plan.step() + 0.5).floor().max(0.) as usize;
        let slot = self.plan.slots().map_or(slot, |n| slot.min(n));
        self.closed = self.closed.max(slot);
    }
    pub fn finish(&mut self) {
        if let Some(n) = self.plan.slots() {
            self.closed = n;
        }
    }
    /// Attacks during a pause, such as muting the strings, do not count.
    pub fn hit(&mut self, seconds: f64) {
        let Some((slot, _)) = self.plan.nearest(seconds) else {
            return;
        };
        if self.gaps.iter().any(|&(a, b)| seconds >= a && seconds <= b) {
            return;
        }
        let offset = (seconds - slot as f64 * self.plan.step()) * 1000.;
        let mark = self.edit(slot);
        if mark.offset.is_finite() {
            mark.extra += 1;
            if mark.offset.abs() <= offset.abs() {
                return;
            }
        }
        mark.offset = offset;
        mark.pitch = None;
        self.last = Some(slot);
    }
    /// The pitch heard after the attack at the same time.
    pub fn pitch(&mut self, seconds: f64, verdict: Verdict) {
        let Some((slot, _)) = self.plan.nearest(seconds) else {
            return;
        };
        let offset = (seconds - slot as f64 * self.plan.step()) * 1000.;
        let mark = self.edit(slot);
        if (mark.offset - offset).abs() < 0.001 {
            mark.pitch = Some(verdict);
        }
    }
    /// Lost audio: leave out every note whose tolerance touches it.
    pub fn gap(&mut self, from: f64, to: f64) {
        let (step, limit) = (self.plan.step(), self.limit() / 1000.);
        let first = ((from - limit) / step).ceil().max(0.) as usize;
        let last = ((to + limit) / step).floor();
        self.gaps.push((from, to));
        if last < 0. {
            return;
        }
        for slot in first..=last as usize {
            if self.plan.note(slot).is_some() {
                self.edit(slot).excluded = true;
            }
        }
    }
    pub fn excluded(&self) -> usize {
        self.marks.iter().filter(|m| m.excluded).count()
    }
    pub fn total(&self) -> Stats {
        self.stats(0..self.closed)
    }
    /// The last loop played to the end.
    pub fn last_loop(&self) -> Option<Stats> {
        let len = self.plan.notes.len();
        let mut turn = self.plan.locate(self.closed).0;
        if self.closed < self.plan.start(turn) + len {
            turn = turn.checked_sub(1)?;
        }
        let start = self.plan.start(turn);
        Some(self.stats(start..start + len))
    }
    pub fn stats(&self, range: std::ops::Range<usize>) -> Stats {
        let mut s = Stats::default();
        let mut sum = 0.;
        let limit = self.limit();
        for slot in range {
            let mark = self.mark(slot);
            if mark.excluded || self.plan.note(slot).is_none() {
                continue;
            }
            s.expected += 1;
            s.extra += mark.extra as usize;
            if mark.offset.is_nan() {
                s.missed += 1;
                s.judged += 1;
                continue;
            }
            sum += mark.offset;
            s.on_time += (mark.offset.abs() <= limit) as usize;
            match mark.pitch {
                Some(Verdict::Right) => s.right += 1,
                Some(Verdict::Wrong(_)) => s.wrong += 1,
                Some(Verdict::Unclear) => s.unclear += 1,
                None => {}
            }
        }
        s.judged += s.right + s.wrong;
        s.mean = sum / (s.expected - s.missed) as f64;
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn every_bar_is_full_and_playable() {
        for (i, e) in CATALOGUE.iter().enumerate() {
            assert_eq!(e.notes().len(), e.bars() * 4 * e.division, "{}", e.id);
            for bar in e.tab.split('|') {
                let bar = Exercise {
                    tab: Box::leak(bar.to_owned().into_boxed_str()),
                    ..CATALOGUE[i]
                };
                assert_eq!(bar.notes().len(), 4 * e.division, "{} {}", e.id, bar.tab);
            }
            assert!(e.notes().iter().all(|n| n.string < 6 && n.fret <= 12));
            assert!(crate::PATTERNS.iter().any(|p| p.1 == e.division));
            assert_eq!(Exercise::find(e.id), i, "duplicate {}", e.id);
        }
    }
    /// The staff above each tablature names the same notes, an octave higher.
    #[test]
    fn tablature_matches_the_staff() {
        let staff = [
            "C4 C4 C4 C4 C4 C4 C4 C4",
            "A3 C4 B3 D4 C4 E4 D4 B3",
            "E3 A3 C4 A3 G3 B3 D4 B3 A3 C4 E4 D4 G3 B3 D4 C4",
            "C4 E4 G4 C5 B4 G4 D4 B3 A3 C4 E4 A4 G4 D4 B3 G3",
            "A2 C3 E3 A3 C4 E4 A4 C5 B4 G4 D4 B3 G3 D3 B2 G2",
            "G3 A3 B3 C4 D4 E4 G3 A3 B3 C4 D4 E4 G3 A3 B3 C4 D4 E4 G3 A3 B3 C4 D4 E4",
            "G3 A3 B3 C4 D4 E4 G4 G♭4 F4 E4 D4 C4 G3 A3 B3 C4 D4 E4 G4 G♭4 F4 E4 D4 C4",
            "C3 D3 E3 G3 G♯3 A3 B3 C4 D4 E4 F4 G4 C4 E4 D4 G3 B3 A3 D3 F3 E3 G2 B2 A2",
            "A2 C3 D3 E3 G3 A3 C4 D4 E4 G4 A4 C5 E4 G4 C4 D4 G3 A3 C4 D4 G3 A3 D3 E3",
            "E♭4 E♭4 E♭4 E♭4 E♭4 E♭4 E♭4 E♭4",
        ];
        for (e, staff) in CATALOGUE.iter().zip(staff) {
            // One name per beat where the whole beat repeats the same note.
            let each = if e.kind == M::OnePick { 1 } else { e.division };
            let notes = e.notes();
            let names: Vec<_> = notes
                .chunks(each)
                .map(|c| {
                    assert!(c.iter().all(|n| n == &c[0]));
                    e.name(c[0].midi())
                })
                .collect();
            assert_eq!(names.join(" "), staff, "{}", e.id);
        }
    }
    #[test]
    fn loops_and_pauses_follow_each_other() {
        // Two bars of triplets: 24 notes, with a 12-position pause every 2 loops.
        let p = Plan::new(0, 60., Some(5), 2);
        assert_eq!([0, 1, 2, 3, 4].map(|i| p.start(i)), [0, 24, 60, 84, 120]);
        assert_eq!(p.slots(), Some(144));
        assert_eq!(p.beats(), Some(48));
        assert_eq!(p.locate(47), (1, Some(23)));
        assert_eq!(p.locate(48), (1, None));
        assert_eq!(p.locate(59), (1, None));
        assert_eq!(p.locate(60), (2, Some(0)));
        assert!(p.note(143).is_some() && p.note(144).is_none());
        assert_eq!((0..144).filter(|&i| p.note(i).is_some()).count(), 5 * 24);
        // The last loop is not followed by a pause, even when one is due.
        assert_eq!(Plan::new(0, 60., Some(4), 2).slots(), Some(108));
        assert_eq!(Plan::new(0, 60., Some(3), 0).slots(), Some(72));
        let endless = Plan::new(9, 60., None, 1);
        assert_eq!((endless.slots(), endless.beats()), (None, None));
        assert!(endless.note(48 * 100_000).is_some());
        assert!(endless.note(48 * 100_000 + 32).is_none());
    }
    #[test]
    fn timing_and_pitch_score_separately() {
        let plan = Arc::new(Plan::new(1, 60., Some(2), 1));
        let mut take = Take::new(plan.clone());
        let step = plan.step();
        for i in 0..plan.slots().unwrap() {
            let t = i as f64 * step;
            match i {
                // Missed.
                3 => continue,
                // Late, but the right note.
                4 => {
                    take.hit(t + 0.06);
                    take.pitch(t + 0.06, Verdict::Right);
                }
                // On time, but the wrong note.
                5 => {
                    take.hit(t);
                    take.pitch(t, Verdict::Wrong(61));
                }
                6 => {
                    take.hit(t);
                    take.pitch(t, Verdict::Unclear);
                }
                // A double pick keeps the closer attack and its pitch.
                7 => {
                    take.hit(t - 0.05);
                    take.hit(t + 0.01);
                    take.pitch(t - 0.05, Verdict::Wrong(50));
                    take.pitch(t + 0.01, Verdict::Right);
                }
                // Includes the pause, where nothing counts.
                _ => {
                    take.hit(t + 0.01);
                    take.pitch(t + 0.01, Verdict::Right);
                }
            }
            if i == 23 {
                take.advance(t + 0.3);
                assert_eq!(take.last_loop().unwrap().expected, 24);
            }
        }
        take.finish();
        let s = take.total();
        assert_eq!((s.expected, s.on_time, s.missed, s.extra), (48, 46, 1, 1));
        assert_eq!((s.right, s.wrong, s.unclear, s.judged), (45, 1, 1, 47));
        let last = take.last_loop().unwrap();
        assert_eq!((last.timing(), last.pitch()), (100., 100.));
        // Lost audio removes notes and whatever was heard there.
        take.gap(3. * step - 0.01, 7. * step);
        assert_eq!(take.excluded(), 5);
        let s = take.total();
        assert_eq!((s.timing(), s.pitch(), s.expected), (100., 100., 43));
        take.gap(-3., -2.);
        assert_eq!(take.excluded(), 5);
    }
    #[test]
    fn nothing_counts_before_the_first_note_or_after_the_last() {
        let mut take = Take::new(Arc::new(Plan::new(0, 90., Some(1), 0)));
        let step = take.plan.step();
        take.hit(-0.8 * step);
        take.hit(24. * step);
        take.hit(f64::NAN);
        assert!(take.last.is_none() && take.last_loop().is_none());
        take.hit(-0.2 * step);
        assert_eq!(take.last, Some(0));
        assert!(take.total().timing().is_nan());
    }
}
