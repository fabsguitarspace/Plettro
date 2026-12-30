use super::*;
use audio::jack_stream::Mode;
impl App {
    pub(super) fn refresh_jack(&mut self) {
        self.route_error = false;
        if let Some(r) = &mut self.router {
            r.restore(&self.prefs.links);
            return;
        }
        if self.jack_scan.is_some() {
            return;
        }
        let (send, recv) = std::sync::mpsc::channel();
        self.trace = Arc::new(Trace::new(&self.prefs, "routing"));
        self.jack_scan = Some(recv);
        let saved = self.prefs.links.clone();
        std::thread::spawn(move || {
            let router = routing::Router::open(saved)
                .map_err(|e| eprintln!("JACK: {e}"))
                .ok();
            let _ = send.send(router);
        });
        self.sync_clock();
    }
    pub(super) fn connect(&mut self, routes: &[(usize, String)], on: bool) {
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
    pub(super) fn poll_jack(&mut self) {
        if let Some(rx) = &self.jack_scan {
            match rx.try_recv() {
                Ok(router) => {
                    self.router = router;
                    if self.router.is_none() {
                        self.trace.fail("jack.open", None);
                    }
                    self.jack_scan = None;
                    self.status = if self.router.is_none() {
                        M::JackOffline
                    } else if self.done {
                        M::Results
                    } else {
                        M::Ready
                    };
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.jack_scan = None;
                    self.status = M::JackOffline
                }
                _ => {}
            }
        }
        if let Some(r) = &mut self.router {
            if r.lost() {
                self.trace.fail("jack.shutdown", None);
                self.preview = None;
                self.session = None;
                self.practice.session = None;
                self.router = None;
                self.status = M::JackOffline;
            } else if r.changed() {
                let format = (r.rate, r.buffer);
                r.restore(&self.prefs.links);
                let changed = format != (r.rate, r.buffer);
                // A measurement is only valid for the connections it started with.
                if self.cal.stream.is_some()
                    && self
                        .trace
                        .timing
                        .route
                        .get()
                        .is_some_and(|x| *x != r.route())
                {
                    self.trace.fail("jack.route_changed", None);
                }
                // Latencies and profiles depend on both the rate and the buffer.
                if changed
                    && (self.session.is_some()
                        || self.preview.is_some()
                        || self.practice.session.is_some())
                {
                    self.session = None;
                    self.practice.session = None;
                    self.preview = None;
                    self.trace.fail("jack.format_changed", None);
                    self.status = M::Stopped;
                }
            }
        }
    }
    pub(super) fn start_jack(&mut self, mode: Mode) {
        let Some(r) = &self.router else {
            self.trace.fail("jack.offline", None);
            self.status = M::JackOffline;
            return;
        };
        let preview = matches!(mode, Mode::Preview { .. });
        if r.links[0].is_empty() || (!preview && r.links[1].is_empty() && r.links[2].is_empty()) {
            self.status = M::Unlinked;
            self.trace.fail("jack.unlinked", None);
            self.tuning = false;
            self.cal = Default::default();
            self.routing = true;
            return;
        }
        let practice = matches!(mode, Mode::Practice(_));
        let prefs = if practice {
            self.practice_prefs()
        } else {
            self.prefs.clone()
        };
        let calibration = matches!(mode, Mode::Calibration(_));
        match r.start(self.trace.clone(), &prefs, mode) {
            Ok((session, count, pitch)) if preview => {
                self.preview = Some(audio::Preview {
                    driver: session.driver,
                    peak: session.peak,
                    count,
                    pitch,
                });
                self.status = M::Test;
            }
            Ok((session, ..)) if calibration => self.cal.stream = Some(session),
            Ok((session, ..)) if practice => self.practice.session = Some(session),
            Ok((session, ..)) => {
                self.session = Some(session);
                self.status = M::Opening;
            }
            Err(e) => {
                self.trace.fail("driver.start", None);
                eprintln!("JACK: {e}");
                self.status = M::AudioError;
            }
        }
    }
    pub(super) fn select_driver(&mut self, jack: bool) {
        if self.prefs.jack == jack || self.session.is_some() {
            return;
        }
        self.preview = None;
        self.menu = false;
        self.router = None;
        self.routing = false;
        self.prefs.jack = jack;
        self.status = M::Scanning;
        self.refresh();
    }
}
