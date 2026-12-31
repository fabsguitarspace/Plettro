//! Only allowlisted fields leave the audio engine. Never include driver strings or samples.
use crate::{Preferences, PATTERNS};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    OnceLock,
};
use std::time::Instant;

// Device delay declared by the driver, in milliseconds. A session that starts
// with wrong timestamps shows up here even if no block is lost.
#[derive(Default)]
struct Delay {
    first: OnceLock<f32>,
    low: AtomicU32,
    high: AtomicU32,
    last: AtomicU32,
}
impl Delay {
    // Only the audio callback of the stream writes here.
    fn add(&self, ms: f32) {
        let value = ms.to_bits();
        if self.first.set(ms).is_ok() {
            self.low.store(value, Relaxed);
            self.high.store(value, Relaxed);
        }
        if ms < f32::from_bits(self.low.load(Relaxed)) {
            self.low.store(value, Relaxed);
        }
        if ms > f32::from_bits(self.high.load(Relaxed)) {
            self.high.store(value, Relaxed);
        }
        self.last.store(value, Relaxed);
    }
    fn line(&self) -> String {
        let Some(first) = self.first.get() else {
            return "-".into();
        };
        let get = |v: &AtomicU32| f32::from_bits(v.load(Relaxed));
        format!(
            "first={first:.1} min={:.1} max={:.1} last={:.1} ms",
            get(&self.low),
            get(&self.high),
            get(&self.last)
        )
    }
}

#[derive(Default)]
pub struct Flow {
    format: OnceLock<String>,
    since: AtomicU32,
    xruns: AtomicU32,
    recovered: AtomicU32,
    blocks: AtomicU32,
    frames: AtomicU32,
    last_ms: AtomicU32,
    delay: Delay,
}
impl Flow {
    #[cfg(target_os = "linux")]
    pub fn jack(&self, rate: u32, channels: u8) {
        let _ = self.format.set(format!("{rate} Hz / F32 / {channels} ch"));
    }
    pub fn configure(&self, c: &cpal::SupportedStreamConfig) {
        let _ = self.format.set(format!(
            "{} Hz / {:?} / {} ch",
            c.sample_rate(),
            c.sample_format(),
            c.channels()
        ));
    }
    pub fn delay(&self, seconds: f64) {
        self.delay.add((seconds * 1000.) as f32);
    }
    pub fn generation(&self) -> u32 {
        self.xruns.load(std::sync::atomic::Ordering::Acquire)
    }
    pub fn pending(&self) -> bool {
        self.generation() != self.recovered.load(std::sync::atomic::Ordering::Acquire)
    }
    pub fn resume(&self, generation: u32) {
        self.recovered
            .store(generation, std::sync::atomic::Ordering::Release)
    }
    pub fn xrun(&self) {
        self.xruns
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }
    pub fn block(&self, frames: usize, ms: u32) {
        self.frames.store(frames as u32, Relaxed);
        self.blocks.fetch_add(1, Relaxed);
        self.last_ms.store(ms, Relaxed);
    }
    fn line(&self, label: &str) -> String {
        format!(
            "{}: {} | blocks={} last={} frames @ {} ms | xruns={} | delay {}",
            label,
            self.format.get().map(String::as_str).unwrap_or("-"),
            self.blocks.load(Relaxed),
            self.frames.load(Relaxed),
            self.last_ms.load(Relaxed),
            self.generation(),
            self.delay.line()
        )
    }
}
pub struct Trace {
    continuous: bool,
    pub timing: crate::calibration::Timing,
    stop: OnceLock<String>,
    start: Instant,
    settings: String,
    pub input: Flow,
    pub output: Flow,
    selected_peak: AtomicU32,
    alternate: AtomicU32,
    pub excluded: AtomicU32,
    pub clicks: AtomicU32,
    error: OnceLock<(&'static str, Option<cpal::ErrorKind>, u32)>,
}
impl Trace {
    pub fn new(p: &Preferences, mode: &str) -> Self {
        let backend = if p.use_jack() {
            "JACK"
        } else if cfg!(windows) {
            if p.use_asio() {
                "ASIO"
            } else {
                "WASAPI"
            }
        } else if cfg!(target_os = "macos") {
            "CoreAudio"
        } else {
            "ALSA"
        };
        let settings = format!(
            "{mode} | {backend} | channel={} | {} BPM | notes/beat={}\nmanual_offset={} ms | gain={} sensitivity={} | click={}% guide={}% melody={}%",
            if p.use_jack(){1}else{p.channel},p.bpm,PATTERNS[p.pattern].1,p.offset,p.gain,p.sense,p.click_percent,
            if p.guide { p.guide_percent } else { 0 },
            p.melody_level()
        );
        Self {
            continuous: p.continuous,
            timing: Default::default(),
            stop: OnceLock::new(),
            start: Instant::now(),
            settings,
            input: Flow::default(),
            output: Flow::default(),
            selected_peak: AtomicU32::new(0),
            alternate: AtomicU32::new(0),
            excluded: AtomicU32::new(0),
            clicks: AtomicU32::new(0),
            error: OnceLock::new(),
        }
    }
    pub fn ms(&self) -> u32 {
        self.start.elapsed().as_millis() as u32
    }
    pub fn fail(&self, stage: &'static str, kind: Option<cpal::ErrorKind>) {
        let _ = self.error.set((stage, kind, self.ms()));
    }
    pub fn check<T>(
        &self,
        stage: &'static str,
        r: Result<T, cpal::Error>,
    ) -> Result<T, cpal::Error> {
        r.inspect_err(|e| self.fail(stage, Some(e.kind())))
    }
    pub fn stream_error(&self, flow: &Flow, stage: &'static str, kind: cpal::ErrorKind) {
        if matches!(kind, cpal::ErrorKind::Xrun) {
            if !flow.pending() {
                flow.since.store(self.ms(), Relaxed);
            }
            flow.xrun()
        } else {
            self.fail(stage, Some(kind))
        }
    }
    pub fn recovering(&self) -> bool {
        self.recovering_at(self.ms())
    }
    pub(crate) fn recovering_at(&self, now: u32) -> bool {
        for (flow, stage) in [
            (&self.input, "input.xrun_timeout"),
            (&self.output, "output.xrun_timeout"),
        ] {
            if flow.pending()
                && now.saturating_sub(flow.last_ms.load(Relaxed).max(flow.since.load(Relaxed)))
                    >= 2000
            {
                self.fail(stage, Some(cpal::ErrorKind::Xrun));
            }
        }
        self.input.pending() || self.output.pending()
    }
    pub fn failed(&self) -> bool {
        self.error.get().is_some()
    }
    pub fn levels(&self, selected: f32, other: usize, level: f32) {
        self.selected_peak.fetch_max(selected.to_bits(), Relaxed);
        if level > 0.01 {
            self.alternate.store(other as u32, Relaxed);
        }
    }
    pub fn alternate(&self) -> u32 {
        if f32::from_bits(self.selected_peak.load(Relaxed)) < 0.003 {
            self.alternate.load(Relaxed)
        } else {
            0
        }
    }
    pub fn stopped(&self) {
        let now = self.ms();
        let age = |f: &Flow| {
            if f.blocks.load(Relaxed) == 0 {
                "-".to_owned()
            } else {
                format!("{} ms", now.saturating_sub(f.last_ms.load(Relaxed)))
            }
        };
        let _ = self.stop.set(format!(
            "\nStop command @ {now} ms | last block age IN {} OUT {}",
            age(&self.input),
            age(&self.output)
        ));
    }
    pub fn report(&self) -> String {
        let clicks = self.clicks.load(Relaxed);
        let err = self
            .error
            .get()
            .map(|(stage, kind, ms)| {
                format!(
                    "{stage} {} @ {ms} ms",
                    kind.map(|k| format!("{k:?}")).unwrap_or_default()
                )
            })
            .unwrap_or_else(|| "none".into());
        format!(
            "Plettro {} | {} {}\n{}\n{}\n{}\nCount-in rendered: {}/4 | beats: {}/{}\nApplied offset: {} ms\nInput peak: {:.4} | alternate channel: {}\nExcluded notes: {}\nFirst error: {}{}",
            env!("CARGO_PKG_VERSION"),std::env::consts::OS,std::env::consts::ARCH,
            self.settings,self.input.line("IN"),self.output.line("OUT"),
            clicks.min(4),clicks.saturating_sub(4),if self.continuous{"continuous"}else{"64"},self.timing.applied.get().map(|m|format!("{m:.2}")).unwrap_or_else(||"-".into()),f32::from_bits(self.selected_peak.load(Relaxed)),self.alternate(),self.excluded.load(Relaxed),err,self.stop.get().map(String::as_str).unwrap_or_default()
        )
    }
}
#[test]
fn report_preserves_first_fault_and_omits_personal_data() {
    let p = Preferences {
        input: Some("Private name".into()),
        ..Default::default()
    };
    let t = Trace::new(&p, "exercise");
    t.output.block(256, 123);
    t.clicks.store(2, Relaxed);
    let _ = t.check::<()>(
        "output",
        Err(cpal::Error::with_message(
            cpal::ErrorKind::Xrun,
            "private device path",
        )),
    );
    t.fail("timeout", None);
    let report = t.report();
    assert!(
        report.contains("output Xrun")
            && report.contains("2/4")
            && report.contains("256 frames @ 123 ms")
    );
    assert!(!report.to_lowercase().contains("private"));
    assert!(!report.contains("timeout"));
}

#[test]
fn report_shows_declared_delays() {
    let trace = Trace::new(&Preferences::default(), "test");
    assert!(trace.report().contains("delay -"));
    for seconds in [0.020, 0.063, 0.0105] {
        trace.input.delay(seconds);
    }
    assert!(trace
        .report()
        .contains("delay first=20.0 min=10.5 max=63.0 last=10.5 ms"));
}
