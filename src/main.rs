mod devices;
mod i18n;
use i18n::Message as M;
mod preferences;
use preferences::Preferences;
mod audio;
mod meter;
mod picking;
mod routing;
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
    running: Arc<AtomicBool>,
    routing: bool,
    outputs: bool,
    page: usize,
    route_error: bool,
    languages: bool,
    credits: bool,
    logo: rune::Pixels,
    router: Option<routing::Router>,
    scan: Option<std::sync::mpsc::Receiver<Option<routing::Router>>>,
    prefs: Preferences,
    save_error: bool,
    session: Option<Session>,
    engine: Engine,
    last: f64,
    count: usize,
    status: M,
    beat: f64,
    done: bool,
    meter: meter::Meter,
    preview: Option<Session>,
}
impl Default for App {
    fn default() -> Self {
        let mut app = Self {
            running: Default::default(),
            routing: false,
            outputs: false,
            page: 0,
            route_error: false,
            languages: false,
            credits: false,
            logo: {
                let (w, h, bytes) =
                    rune::image::png_rgba_bytes(include_bytes!("../assets/mark.png"))
                        .expect("Plettro icon");
                rune::Pixels::from_rgba(w, h, bytes)
            },
            router: None,
            scan: None,
            prefs: Preferences::load(),
            save_error: false,
            session: None,
            engine: Engine::new(90., 2, 0.002),
            last: f64::NAN,
            count: 0,
            status: M::Ready,
            beat: -5.,
            done: false,
            meter: Default::default(),
            preview: None,
        };
        app.reset();
        app
    }
}
impl App {
    fn reset(&mut self) {
        self.engine = Engine::new(
            self.prefs.bpm,
            PATTERNS[self.prefs.pattern].1,
            [0.0006, 0.002, 0.007][self.prefs.sense],
        );
        self.last = f64::NAN;
        self.count = 0;
        self.beat = -5.;
        self.done = false;
        self.meter = Default::default();
        self.status = M::Ready;
    }
    fn preview_input(&mut self) {
        self.preview = None;
        self.meter = Default::default();
        if let Some(router) = &self.router {
            self.preview = Some(router.start(&self.prefs, true));
            self.status = M::Test;
        } else {
            self.status = M::JackOffline;
        }
    }
    fn toggle(&mut self) {
        self.preview = None;
        if self.session.take().is_some() {
            self.status = M::Stopped;
            self.meter = Default::default();
            return;
        }
        self.reset();
        if let Some(router) = &self.router {
            self.session = Some(router.start(&self.prefs, false));
            self.status = M::CountIn;
        } else {
            self.status = M::JackOffline;
        }
    }
    fn poll(&mut self) {
        let Some(s) = &self.session else { return };

        if s.failed.load(Relaxed) {
            self.status = M::AudioError;
            self.session = None;
            return;
        }
        self.status = M::CountIn;
        let Some(seconds) = s.elapsed.seconds() else {
            return;
        };
        self.beat = seconds / s.beat - 4.;
        for t in s.hits.try_iter() {
            if t < (-0.15f64).max(-self.engine.step / 2000.) || t >= 64. * s.beat {
                continue;
            }
            self.count += 1;
            let d = self.engine.hit(t * 1000.);
            if d.is_finite() {
                self.last = d
            }
        }
        if seconds >= 68. * s.beat + s.offset.max(0.) + 0.12 {
            self.session = None;
            self.done = true;
            self.status = M::Results;
            self.meter = Default::default();
        } else if self.beat >= 0. {
            self.status = M::Playing
        }
    }
    fn tick(&mut self, time: f64) {
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Ok(router) => {
                    self.router = router;
                    self.scan = None;
                    self.status = if self.router.is_none() {
                        M::JackOffline
                    } else if self.done {
                        M::Results
                    } else {
                        M::Ready
                    };
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.status = M::JackOffline
                }
                _ => {}
            }
        }
        if let Some(r) = &mut self.router {
            if r.lost() {
                self.preview = None;
                self.session = None;
                self.router = None;
                self.status = M::JackOffline;
            } else if r.changed() {
                let rate = r.rate;
                r.restore(&self.prefs.links);
                if rate != r.rate && (self.session.is_some() || self.preview.is_some()) {
                    self.session = None;
                    self.preview = None;
                    self.status = M::Stopped;
                }
            }
        }
        if let Some(peak) = self
            .preview
            .as_ref()
            .map(|p| &p.peak)
            .or_else(|| self.session.as_ref().map(|s| &s.peak))
        {
            self.meter
                .update(f32::from_bits(peak.swap(0, Relaxed)), time);
        }
        self.poll();
    }
}
impl App {
    fn refresh(&mut self) {
        self.route_error = false;
        if let Some(r) = &mut self.router {
            r.restore(&self.prefs.links);
            return;
        }
        if self.scan.is_some() {
            return;
        }
        let (send, recv) = std::sync::mpsc::channel();
        self.scan = Some(recv);
        let saved = self.prefs.links.clone();
        std::thread::spawn(move || {
            let router = routing::Router::open(saved)
                .map_err(|e| eprintln!("JACK: {e}"))
                .ok();
            let _ = send.send(router);
        });
        self.sync_clock();
    }
    fn connect(&mut self, routes: &[(usize, String)], on: bool) {
        let Some(router) = &mut self.router else {
            return;
        };
        self.route_error = false;
        let mut applied = Vec::new();
        for (i, peer) in routes {
            if !router.available(*i, peer) || router.links[*i].contains(peer) == on {
                continue;
            }
            if let Err(e) = router.set(*i, peer, on) {
                eprintln!("Routing: {e}");
                self.route_error = true;
                break;
            }
            applied.push((*i, peer));
        }
        if !applied.is_empty() {
            router.read();
            self.route_error |= applied
                .iter()
                .any(|(i, name)| router.links[*i].contains(name) != on);
        }
        if self.route_error {
            for (i, peer) in applied {
                if let Err(e) = router.set(i, peer, !on) {
                    eprintln!("Routing rollback: {e}");
                }
            }
            router.read();
            return;
        }
        for (i, peer) in routes {
            let links = &mut self.prefs.links[*i];
            links.retain(|name| name != peer);
            if on {
                links.push(peer.clone());
            }
        }
        router.update_devices(&self.prefs.links);
    }
    fn sync_clock(&self) {
        self.running.store(
            self.scan.is_some() || self.session.is_some() || self.preview.is_some(),
            Relaxed,
        );
    }
    fn change(&mut self, apply: impl FnOnce(&mut App)) {
        let old = self.prefs.clone();
        apply(self);
        if self.prefs != old {
            if old.pattern != self.prefs.pattern || old.bpm != self.prefs.bpm {
                self.reset()
            }
            if let Some(s) = &self.session {
                s.click_volume.store(self.prefs.click_percent, Relaxed);
                s.guide_volume.store(
                    if self.prefs.guide {
                        self.prefs.guide_percent
                    } else {
                        0
                    },
                    Relaxed,
                );
            }
            if !cfg!(test) {
                self.save_error = self.prefs.save().is_err();
            }
        }
        if self.preview.is_some() && (old.gain != self.prefs.gain || old.sense != self.prefs.sense)
        {
            self.preview_input();
        }
        self.sync_clock();
    }
}
fn setup(app: &mut App, wake: rune::Waker) {
    app.routing = std::env::args_os().any(|arg| arg == "--routing");
    app.refresh();
    let weak = Arc::downgrade(&app.running);
    std::thread::spawn(move || {
        while let Some(flag) = weak.upgrade() {
            let active = flag.load(Relaxed);
            drop(flag);
            std::thread::sleep(std::time::Duration::from_millis(if active {
                8
            } else {
                300
            }));
            wake();
        }
    });
}
fn main() {
    rune::run(rune::AppSpec {
        min_size: Some((800., 570.)),
        setup: Some(setup),
        poll: Some(|s: &mut App, time, tx| {
            if !s.running.load(Relaxed)
                && !s.router.as_ref().is_some_and(|r| r.lost() || r.changed())
            {
                return false;
            }
            let previous = s.status;
            let redraw = !s.routing
                || s.scan.is_some()
                || s.router.as_ref().is_some_and(|r| r.lost() || r.changed());
            s.tick(time);
            s.sync_clock();
            tx.instant();
            redraw || s.status != previous
        }),
        ..rune::AppSpec::new("Plettro", (902., 862.), App::default, ui::view)
    });
}
