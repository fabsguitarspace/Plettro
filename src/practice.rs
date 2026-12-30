//! State of the guided exercises. They have their own window, but share the
//! audio device, its settings and the compensation with the free exercise.
use super::*;
use exercises::{Exercise, Plan, Take, CATALOGUE};

pub struct Practice {
    /// The window is on screen.
    pub open: bool,
    /// The list of exercises, over the main window.
    pub catalogue: bool,
    pub session: Option<Session>,
    waiting: bool,
    pub take: Take,
    pub status: M,
    /// Beats from the first note, negative during the count-in.
    pub beat: f64,
}
impl Default for Practice {
    fn default() -> Self {
        Self {
            open: false,
            catalogue: false,
            session: None,
            waiting: false,
            take: Take::new(Arc::new(Plan::new(0, 60., Some(1), 0))),
            status: M::Ready,
            beat: -4.,
        }
    }
}
impl Practice {
    pub fn active(&self) -> bool {
        self.waiting || self.session.is_some()
    }
}
/// Time for the last note to be heard and recognized, in seconds.
const TAIL: f64 = 0.25;
impl App {
    pub fn reset_practice(&mut self) {
        let p = &self.prefs.practice;
        self.practice.take = Take::new(Arc::new(Plan::new(
            Exercise::find(&p.exercise),
            p.bpm,
            (!p.endless).then_some(p.loops),
            p.pause,
        )));
        self.practice.status = M::Ready;
        self.practice.beat = -4.;
    }
    /// The audio engine reads tempo, subdivision and duration from here.
    pub fn practice_prefs(&self) -> Preferences {
        let plan = &self.practice.take.plan;
        Preferences {
            bpm: plan.bpm,
            continuous: plan.loops.is_none(),
            pattern: PATTERNS
                .iter()
                .position(|p| p.1 == plan.division)
                .unwrap_or_default(),
            ..self.prefs.clone()
        }
    }
    /// Another part of the app is using the audio device.
    pub fn practice_blocked(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.jack_scan.is_some() {
            return true;
        }
        self.session.is_some() || self.waiting || self.cal.open || self.scan.is_some()
    }
    pub fn choose_exercise(&mut self, index: usize) {
        if self.practice.active() {
            return;
        }
        self.prefs.practice.exercise = CATALOGUE[index].id.into();
        self.reset_practice();
    }
    pub fn stop_practice(&mut self) {
        self.practice.waiting = false;
        if self.practice.session.take().is_some() {
            self.trace.stopped();
            self.practice.status = M::Stopped;
            self.meter = Default::default();
        }
    }
    pub fn toggle_practice(&mut self) {
        if self.practice.active() {
            self.stop_practice();
        } else if !self.practice_blocked() {
            self.preview = None;
            self.preview_wait = false;
            self.tuning = false;
            self.reset_practice();
            self.start_practice();
        }
    }
    fn start_practice(&mut self) {
        self.practice.waiting = false;
        self.meter = Default::default();
        let prefs = self.practice_prefs();
        let plan = self.practice.take.plan.clone();
        self.trace = Arc::new(Trace::new(&prefs, "guided"));
        match permission::microphone() {
            permission::Access::Waiting => {
                self.practice.waiting = true;
                self.practice.status = M::Permission;
                return;
            }
            permission::Access::Denied => {
                self.trace.fail("permission", None);
                self.practice.status = M::Privacy;
                return;
            }
            permission::Access::Ready => {}
        }
        #[cfg(target_os = "linux")]
        if self.prefs.jack {
            self.start_jack(audio::jack_stream::Mode::Practice(plan));
            self.practice.status = if self.practice.session.is_some() {
                M::Opening
            } else {
                self.status
            };
            return;
        }
        let Some((_, (dev, _))) = self.devices.get(self.device) else {
            self.trace.fail("input.missing", None);
            self.practice.status = M::NoInputs;
            return;
        };
        let session = Session::start(
            self.trace.clone(),
            dev,
            prefs.output.clone(),
            prefs.channel - 1,
            prefs.bpm,
            prefs.gain,
            prefs.sense,
            prefs.clone(),
            None,
            prefs.click_percent,
            plan.division,
            if prefs.guide { prefs.guide_percent } else { 0 },
            Some(plan),
        );
        match session {
            Ok(s) => {
                self.practice.session = Some(s);
                self.practice.status = M::Opening;
            }
            Err(e) => {
                self.trace.fail("driver.start", None);
                eprintln!("Audio: {e}");
                self.practice.status = M::AudioError;
            }
        }
    }
    pub fn poll_practice(&mut self) {
        if self.practice.waiting {
            self.start_practice();
        }
        let late = self.effective_ms().max(0.) / 1000.;
        let p = &mut self.practice;
        let Some(s) = &p.session else { return };
        if s.driver.expired() {
            self.trace.fail("driver.timeout", None);
        }
        let recovering = self.trace.recovering();
        if self.trace.failed() {
            p.session = None;
            p.status = M::AudioError;
            return;
        }
        if s.driver.opening() {
            return;
        }
        p.status = M::CountIn;
        let Some(seconds) = s.elapsed.seconds() else {
            return;
        };
        p.beat = seconds / s.beat - 4.;
        for event in s.hits.try_iter() {
            match event {
                audio::Event::Attack(t) => p.take.hit(t),
                audio::Event::Pitch(t, verdict) => p.take.pitch(t, verdict),
                audio::Event::Gap { from, to } => {
                    p.take.gap(from, to);
                    self.trace.excluded.store(p.take.excluded() as u32, Relaxed);
                }
            }
        }
        let now = p.beat * s.beat - s.latency - late;
        if !recovering {
            p.take.advance(now);
        }
        let end = p.take.plan.beats().map(|n| n as f64 * s.beat + TAIL);
        if !recovering && end.is_some_and(|end| now >= end) {
            p.session = None;
            p.take.finish();
            p.status = M::Results;
            self.meter = Default::default();
        } else if p.beat >= 0. {
            p.status = M::Playing;
        }
    }
}
