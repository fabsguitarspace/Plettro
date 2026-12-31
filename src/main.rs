#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod i18n;
use i18n::Message as M;
mod preferences;
use preferences::Preferences;
mod audio;
mod calibration;
#[cfg(target_os = "linux")]
mod devices;
mod diagnostics;
mod exercises;
#[cfg(target_os = "linux")]
mod jack_app;
#[cfg(target_os = "linux")]
mod routing;
mod tuner;
mod updates;
use diagnostics::Trace;
mod meter;
#[cfg(target_os = "macos")]
mod permission;
#[cfg(not(target_os = "macos"))]
mod permission {
    #[allow(dead_code)]
    pub enum Access {
        Ready,
        Waiting,
        Denied,
    }
    pub fn microphone() -> Access {
        Access::Ready
    }
}
mod melody;
mod picking;
mod pitch;
mod practice;
use audio::Session;

mod ui;
use plettro::Engine;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{atomic::AtomicBool, Arc};

const PATTERNS: [(M, usize); 5] = [
    (M::Quarter, 1),
    (M::Eighth, 2),
    (M::Sixteenth, 4),
    (M::Triplet, 3),
    (M::Sextuplet, 6),
];
struct App {
    cal: calibration::Dialog,
    #[cfg(target_os = "linux")]
    routing: bool,
    #[cfg(target_os = "linux")]
    route_error: bool,
    #[cfg(target_os = "linux")]
    page: usize,
    #[cfg(target_os = "linux")]
    routing_outputs: bool,
    #[cfg(target_os = "linux")]
    router: Option<routing::Router>,
    #[cfg(target_os = "linux")]
    jack_scan: Option<std::sync::mpsc::Receiver<Option<routing::Router>>>,

    running: Arc<AtomicBool>,
    monitor_jack: Arc<AtomicBool>,
    menu: bool,
    languages: bool,
    updates: updates::State,
    credits: bool,
    trace: Arc<Trace>,
    report: Option<String>,
    copy_ok: Option<bool>,
    logo: rune::Pixels,
    channels: usize,
    waiting: bool,
    outputs: audio::Outputs,
    output_menu: bool,
    devices: audio::Inputs,
    scan: Option<std::sync::mpsc::Receiver<(audio::Inputs, audio::Outputs)>>,
    device: usize,
    prefs: Preferences,
    save_error: bool,
    session: Option<Session>,
    rolling: plettro::Rolling,
    engine: Engine,
    last: f64,
    status: M,
    beat: f64,
    done: bool,
    meter: meter::Meter,
    preview: Option<audio::Preview>,
    tuning: bool,
    preview_wait: bool,
    practice: practice::Practice,
    /// One time base for the meter, whichever window polls.
    clock: std::time::Instant,
}
impl Default for App {
    fn default() -> Self {
        let devices = Vec::new();
        let mut prefs = Preferences::load();
        let device = prefs.select(&devices);
        let mut app = Self {
            cal: Default::default(),
            running: Default::default(),
            monitor_jack: Default::default(),
            menu: false,
            languages: false,
            updates: Default::default(),
            #[cfg(target_os = "linux")]
            routing: Default::default(),
            #[cfg(target_os = "linux")]
            route_error: Default::default(),
            #[cfg(target_os = "linux")]
            page: Default::default(),
            #[cfg(target_os = "linux")]
            routing_outputs: Default::default(),
            #[cfg(target_os = "linux")]
            router: Default::default(),
            #[cfg(target_os = "linux")]
            jack_scan: Default::default(),
            credits: false,
            trace: Arc::new(Trace::new(&prefs, "idle")),
            report: None,
            copy_ok: None,
            logo: {
                let (w, h, bytes) =
                    rune::image::png_rgba_bytes(include_bytes!("../assets/mark.png"))
                        .expect("Plettro icon");
                rune::Pixels::from_rgba(w, h, bytes)
            },
            channels: 1,
            waiting: false,
            outputs: vec![],
            output_menu: false,
            devices,
            scan: None,
            device,
            prefs,
            save_error: false,
            session: None,
            rolling: Default::default(),
            engine: Engine::new(90., 2, 0.002),
            last: f64::NAN,
            status: M::Ready,
            beat: -5.,
            done: false,
            meter: Default::default(),
            preview: None,
            tuning: false,
            preview_wait: false,
            practice: Default::default(),
            clock: std::time::Instant::now(),
        };
        app.check_channel();
        app.reset();
        app.reset_practice();
        app
    }
}
impl App {
    fn reset(&mut self) {
        self.rolling = Default::default();
        self.engine = Engine::new(
            self.prefs.bpm,
            PATTERNS[self.prefs.pattern].1,
            [0.0006, 0.002, 0.007][self.prefs.sense],
        );
        self.last = f64::NAN;
        self.beat = -5.;
        self.done = false;
        self.meter = Default::default();
        self.status = M::Ready;
    }
    fn preview_input(&mut self) {
        self.preview = None;
        self.preview_wait = false;
        self.meter = Default::default();
        self.trace = Arc::new(Trace::new(&self.prefs, "preview"));
        #[cfg(target_os = "linux")]
        if self.prefs.jack {
            self.start_jack(audio::jack_stream::Mode::Preview {
                tuning: self.tuning,
            });
            return;
        }
        let Some((_, (dev, _))) = self.devices.get(self.device) else {
            self.trace.fail("input.missing", None);
            self.status = M::NoInputs;
            return;
        };
        match permission::microphone() {
            permission::Access::Waiting => {
                self.preview_wait = true;
                self.status = M::PreviewPermission;
            }
            permission::Access::Denied => {
                self.trace.fail("permission", None);
                self.status = M::Privacy
            }
            permission::Access::Ready => {
                match audio::Preview::start(
                    self.trace.clone(),
                    dev,
                    self.prefs.channel - 1,
                    self.prefs.gain,
                    self.prefs.sense,
                    self.tuning,
                ) {
                    Ok(stream) => {
                        self.preview = Some(stream);
                        self.status = M::OpeningInput;
                    }
                    Err(e) => {
                        self.trace.fail("driver.start", None);
                        eprintln!("Audio: {e}");
                        self.status = M::AudioError
                    }
                }
            }
        }
    }
    fn toggle(&mut self) {
        self.output_menu = false;
        self.preview = None;
        self.preview_wait = false;
        if self.session.take().is_some() {
            self.done = self.prefs.continuous && self.rolling.closed > 0;
            self.trace.stopped();
            self.status = M::Stopped;
            self.meter = Default::default();
            return;
        }
        self.reset();
        self.trace = Arc::new(Trace::new(&self.prefs, "exercise"));
        #[cfg(target_os = "linux")]
        if self.prefs.jack {
            self.start_jack(audio::jack_stream::Mode::Exercise);
            return;
        }
        let Some((_, (dev, _))) = self.devices.get(self.device) else {
            self.trace.fail("input.missing", None);
            self.status = M::NoInputs;
            return;
        };
        self.waiting = false;
        match permission::microphone() {
            permission::Access::Waiting => {
                self.waiting = true;
                self.status = M::Permission;
                return;
            }
            permission::Access::Denied => {
                self.trace.fail("permission", None);
                self.status = M::Privacy;
                return;
            }
            permission::Access::Ready => {}
        }
        match self.open_audio(dev, None) {
            Ok(s) => {
                self.session = Some(s);
                self.status = M::Opening
            }
            Err(e) => {
                self.trace.fail("driver.start", None);
                eprintln!("Audio: {e}");
                self.status = M::AudioError
            }
        }
    }
    fn open_audio(
        &self,
        dev: &cpal::Device,
        probe: Option<Arc<calibration::Probe>>,
    ) -> Result<Session, Box<dyn std::error::Error>> {
        Session::start(
            self.trace.clone(),
            dev,
            self.prefs.output.clone(),
            self.prefs.channel - 1,
            self.prefs.bpm,
            self.prefs.gain,
            self.prefs.sense,
            self.prefs.clone(),
            probe,
            self.prefs.click_percent,
            PATTERNS[self.prefs.pattern].1,
            if self.prefs.guide {
                self.prefs.guide_percent
            } else {
                0
            },
            None,
        )
    }
    fn scored_notes(&self) -> usize {
        if self.prefs.continuous {
            self.rolling.closed.min(self.engine.notes.len())
        } else if self.done {
            self.engine.notes.len()
        } else if let Some(s) = &self.session {
            (((self.beat * 60000. / self.prefs.bpm
                - self.effective_ms().max(0.)
                - s.latency * 1000.
                - 40.)
                / self.engine.step
                + 0.5)
                .floor() as usize)
                .min(self.engine.notes.len())
        } else {
            0
        }
    }
    fn effective_ms(&self) -> f64 {
        self.trace
            .timing
            .applied
            .get()
            .copied()
            .unwrap_or(self.prefs.offset)
    }
    fn poll(&mut self) {
        let Some(s) = &self.session else { return };

        if s.driver.expired() {
            self.trace.fail("driver.timeout", None);
        }
        let recovering = self.trace.recovering();
        if self.trace.failed() {
            self.status = M::AudioError;
            self.session = None;
            return;
        }
        if s.driver.opening() {
            return;
        }
        self.status = M::CountIn;
        let Some(seconds) = s.elapsed.seconds() else {
            return;
        };
        self.beat = seconds / s.beat - 4.;
        let continuous = self.prefs.continuous;
        if continuous && !recovering {
            let elapsed_ms = (self.beat * s.beat - s.latency) * 1000. - self.effective_ms().max(0.);
            self.rolling.advance(&mut self.engine, elapsed_ms);
        }
        for event in s.hits.try_iter() {
            let t = match event {
                audio::Event::Attack(t) => t,
                audio::Event::Gap { from, to } => {
                    self.last = if continuous {
                        self.rolling.gap(&mut self.engine, from * 1000., to * 1000.)
                    } else {
                        self.engine.exclude(from * 1000., to * 1000.)
                    };
                    self.trace.excluded.store(
                        (self.engine.notes.len() - self.engine.eligible()) as u32,
                        Relaxed,
                    );
                    continue;
                }
                audio::Event::Pitch(..) => continue,
            };
            if t < (-0.15f64).max(-self.engine.step / 2000.) || (!continuous && t >= 64. * s.beat) {
                continue;
            }

            let d = if continuous {
                self.rolling.hit(&mut self.engine, t * 1000.)
            } else {
                self.engine.hit(t * 1000.)
            };
            if d.is_finite() {
                self.last = d
            }
        }
        if continuous {
            self.trace.excluded.store(
                (self.engine.notes.len() - self.engine.eligible()) as u32,
                Relaxed,
            );
        }
        if !continuous
            && !recovering
            && seconds >= 68. * s.beat + (self.effective_ms() / 1000.).max(0.) + s.latency + 0.12
        {
            self.session = None;
            self.done = true;
            self.status = M::Results;
            self.meter = Default::default();
        } else if self.beat >= 0. {
            self.status = M::Playing
        }
    }
    fn tick(&mut self, time: f64) {
        self.updates.poll();
        #[cfg(target_os = "linux")]
        if self.prefs.jack {
            self.poll_jack();
        }
        self.poll_calibration();
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Ok((inputs, outputs)) => {
                    self.outputs = outputs;
                    self.devices = inputs;
                    self.device = self.prefs.select(&self.devices);
                    self.check_channel();
                    self.scan = None;
                    if !self.done {
                        self.status = M::Ready
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.status = M::ScanError
                }
                _ => {}
            }
        }
        if self.waiting {
            self.toggle();
        }
        if self.preview.is_some() {
            self.trace.recovering();
        }
        if self.preview_wait {
            self.preview_input();
        }
        if self
            .preview
            .as_ref()
            .is_some_and(|p| self.trace.failed() || p.driver.expired())
        {
            self.trace.fail("preview.timeout", None);
            self.preview = None;
            self.status = M::InputError;
        } else if self.preview.as_ref().is_some_and(|p| !p.driver.opening()) {
            self.status = M::Test;
        }
        if let Some(peak) = self
            .preview
            .as_ref()
            .map(|p| &p.peak)
            .or_else(|| self.session.as_ref().map(|s| &s.peak))
            .or_else(|| self.practice.session.as_ref().map(|s| &s.peak))
        {
            self.meter
                .update(f32::from_bits(peak.swap(0, Relaxed)), time);
        }
        self.poll();
        self.poll_practice();
    }
}
impl App {
    fn refresh(&mut self) {
        #[cfg(target_os = "linux")]
        if self.prefs.jack {
            self.refresh_jack();
            return;
        }
        if self.scan.is_some() {
            return;
        }
        let (send, recv) = std::sync::mpsc::channel();
        self.scan = Some(recv);
        self.output_menu = false;
        self.menu = false;
        self.preview = None;
        let asio = self.prefs.use_asio();
        std::thread::spawn(move || {
            let _ = send.send((audio::devices(asio), audio::outputs(asio)));
        });
        self.sync_clock();
    }
    fn check_channel(&mut self) {
        if let Some((_, (_, channels))) = self.devices.get(self.device) {
            self.channels = *channels;
            if self.prefs.channel > self.channels {
                self.prefs.channel = 1;
            }
        }
    }
    fn sync_clock(&self) {
        self.monitor_jack.store(self.prefs.use_jack(), Relaxed);
        self.running.store(
            self.cal.busy()
                || self.updates.checking()
                || self.scan.is_some()
                || self.session.is_some()
                || self.preview.is_some()
                || self.waiting
                || self.preview_wait
                || self.practice.active(),
            Relaxed,
        );
    }
    fn change(&mut self, apply: impl FnOnce(&mut App)) {
        let old = self.prefs.clone();
        let device = self.device;
        apply(self);
        if self.prefs != old {
            if old.continuous != self.prefs.continuous
                || old.pattern != self.prefs.pattern
                || old.bpm != self.prefs.bpm
            {
                self.reset()
            }
            if old.practice != self.prefs.practice && !self.practice.active() {
                self.reset_practice();
            }
            for s in self.session.iter().chain(&self.practice.session) {
                s.click_volume.store(self.prefs.click_percent, Relaxed);
                s.guide_volume.store(
                    if self.prefs.guide {
                        self.prefs.guide_percent
                    } else {
                        0
                    },
                    Relaxed,
                );
                s.melody_volume.store(self.prefs.melody_level(), Relaxed);
            }
            if !cfg!(test) {
                self.save_error = self.prefs.save().is_err();
            }
        }
        if self.preview.is_some()
            && (device != self.device
                || old.input != self.prefs.input
                || old.channel != self.prefs.channel
                || old.gain != self.prefs.gain
                || old.sense != self.prefs.sense)
        {
            self.preview_input();
        }
        self.sync_clock();
    }
}
fn setup(app: &mut App, wake: rune::Waker) {
    #[cfg(target_os = "linux")]
    if std::env::args_os().any(|a| a == "--routing") {
        app.prefs.jack = true;
        app.routing = true;
    }
    app.updates.start();
    app.refresh();
    let monitor = app.monitor_jack.clone();
    let weak = Arc::downgrade(&app.running);
    std::thread::spawn(move || {
        while let Some(flag) = weak.upgrade() {
            let active = flag.load(Relaxed);
            drop(flag);
            std::thread::sleep(std::time::Duration::from_millis(if active {
                8
            } else {
                80
            }));
            if active || monitor.load(Relaxed) {
                wake();
            }
        }
    });
}
fn poll(s: &mut App, _: f64, tx: &mut rune::Tx) -> bool {
    if !s.running.load(Relaxed) && !s.monitor_jack.load(Relaxed) {
        return false;
    }
    s.tick(s.clock.elapsed().as_secs_f64());
    s.sync_clock();
    tx.instant();
    true
}
fn main() {
    rune::run(rune::AppSpec {
        min_size: Some((800., 570.)),
        setup: Some(setup),
        poll: Some(poll),
        ..rune::AppSpec::new("Plettro", (902., 900.), App::default, ui::view)
    });
}
