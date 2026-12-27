//! Only allowlisted fields leave the audio engine. Never include driver strings or samples.
use crate::{Preferences, PATTERNS};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    OnceLock,
};
use std::time::Instant;

#[derive(Default)]
pub struct Flow {
    format: OnceLock<String>,
    blocks: AtomicU32,
    frames: AtomicU32,
    last_ms: AtomicU32,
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
    pub fn block(&self, frames: usize, ms: u32) {
        self.frames.store(frames as u32, Relaxed);
        self.blocks.fetch_add(1, Relaxed);
        self.last_ms.store(ms, Relaxed);
    }
    fn line(&self, label: &str) -> String {
        format!(
            "{}: {} | blocks={} last={} frames @ {} ms",
            label,
            self.format.get().map(String::as_str).unwrap_or("-"),
            self.blocks.load(Relaxed),
            self.frames.load(Relaxed),
            self.last_ms.load(Relaxed)
        )
    }
}
pub struct Trace {
    start: Instant,
    settings: String,
    pub input: Flow,
    pub output: Flow,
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
            "{mode} | {backend} | channel={} | {} BPM | notes/beat={}\noffset={} ms | gain={} sensitivity={} | click={}% guide={}%",
            if p.use_jack(){1}else{p.channel},p.bpm,PATTERNS[p.pattern].1,p.offset,p.gain,p.sense,p.click_percent,
            if p.guide { p.guide_percent } else { 0 }
        );
        Self {
            start: Instant::now(),
            settings,
            input: Flow::default(),
            output: Flow::default(),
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
    pub fn failed(&self) -> bool {
        self.error.get().is_some()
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
            "Plettro {} | {} {}\n{}\n{}\n{}\nCount-in rendered: {}/4 | beats: {}/64\nFirst error: {}",
            env!("CARGO_PKG_VERSION"),std::env::consts::OS,std::env::consts::ARCH,
            self.settings,self.input.line("IN"),self.output.line("OUT"),
            clicks.min(4),clicks.saturating_sub(4),err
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
