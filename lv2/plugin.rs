//! LV2 core ABI. All storage belongs to one instance, allocated before activation.
#[path = "../src/lib.rs"]
mod engine;
pub use engine::*;
#[path = "../src/meter.rs"]
mod meter;
use std::ffi::{c_char, c_void};
use std::ptr::null_mut;
use std::sync::atomic::Ordering::Relaxed;

type Handle = *mut c_void;
#[repr(C)]
pub struct Descriptor {
    uri: *const c_char,
    instantiate:
        unsafe extern "C" fn(*const Descriptor, f64, *const c_char, *const Handle) -> Handle,
    connect: unsafe extern "C" fn(Handle, u32, *mut f32),
    activate: unsafe extern "C" fn(Handle),
    run: unsafe extern "C" fn(Handle, u32),
    deactivate: Option<unsafe extern "C" fn(Handle)>,
    cleanup: unsafe extern "C" fn(Handle),
    extension: unsafe extern "C" fn(*const c_char) -> Handle,
}
// Immutable table, URI is a static string.
unsafe impl Sync for Descriptor {}
static DESCRIPTOR: Descriptor = Descriptor {
    uri: c"urn:guido-rizzi:plettro".as_ptr(),
    instantiate,
    connect,
    activate,
    run,
    deactivate: None,
    cleanup,
    extension,
};
#[no_mangle]
pub extern "C" fn lv2_descriptor(index: u32) -> *const Descriptor {
    if index == 0 {
        &DESCRIPTOR
    } else {
        std::ptr::null()
    }
}
unsafe extern "C" fn extension(_: *const c_char) -> Handle {
    null_mut()
}
unsafe extern "C" fn instantiate(
    _: *const Descriptor,
    rate: f64,
    _: *const c_char,
    _: *const Handle,
) -> Handle {
    if !(8000.0..=384000.).contains(&rate) || rate.fract() != 0. {
        return null_mut();
    }
    Box::into_raw(Box::new(Plugin::new(rate))).cast()
}
unsafe extern "C" fn cleanup(h: Handle) {
    drop(Box::from_raw(h.cast::<Plugin>()));
}
unsafe extern "C" fn connect(h: Handle, index: u32, p: *mut f32) {
    if let Some(port) = (&mut *h.cast::<Plugin>()).ports.get_mut(index as usize) {
        *port = p;
    }
}
unsafe extern "C" fn activate(h: Handle) {
    let p = &mut *h.cast::<Plugin>();
    p.started = false;
    p.results.fill(0.);
    p.meter = Default::default();
    p.source = Default::default();
    p.heard = 0.;
}
unsafe extern "C" fn run(h: Handle, n: u32) {
    let p = &mut *h.cast::<Plugin>();
    if p.ports[..21].iter().any(|x| x.is_null()) {
        return;
    }
    let param = |i: usize, lo: i32, hi: i32| ((*p.ports[i]).round() as i32).clamp(lo, hi);
    let start = param(4, 0, 1) != 0;
    let settings = [
        param(5, 40, 200),
        param(6, 0, 4),
        param(7, 0, 1),
        param(8, 0, 1),
        param(9, 0, 2),
        param(12, -200, 500),
    ];
    p.metro.click.store(param(10, 0, 100) as u32, Relaxed);
    p.metro
        .guide_volume
        .store(param(11, 0, 100) as u32, Relaxed);
    // What Plettro hears, never what it plays: the output keeps the original signal.
    let db = if p.ports[INPUT_GAIN].is_null() {
        0
    } else {
        param(INPUT_GAIN, -30, 30)
    };
    if start && (!p.started || settings != p.settings) {
        p.start(settings);
    }
    if !start && p.started && !p.finished {
        p.results[0] = 4.;
    }
    p.started = start;
    let target = 10f32.powf(db as f32 / 20.);
    let glide = 1. - (-1. / (0.02 * p.rate as f32)).exp();
    let (mut amp, mut source) = (0f32, 0f32);
    for i in 0..n as usize {
        // Hosts can alias input and output buffers. Read both before writing.
        let l = *p.ports[0].add(i);
        let r = *p.ports[1].add(i);
        // The louder channel, before click and guide. max() ignores NaN.
        // A short glide keeps a turn of the knob from sounding like an attack.
        p.gain = if (target - p.gain).abs() < 1e-4 * target {
            target
        } else {
            p.gain + (target - p.gain) * glide
        };
        let loud = l.abs().max(r.abs());
        source = source.max(loud);
        amp = amp.max(loud * p.gain);
        let cue = if start && !p.finished {
            p.sample((l + r) * 0.5 * p.gain)
        } else {
            0.
        };
        *p.ports[2].add(i) = l + cue;
        *p.ports[3].add(i) = r + cue;
    }
    if !p.started && p.results[0] == 0. {
        p.engine.step = 60000. / settings[0] as f64 / DIVISIONS[settings[1] as usize] as f64;
    }
    p.results[13] = p.engine.display_range() as f32;
    p.results[14] = p.engine.limit() as f32;
    p.results[15] = p.engine.notes.len() as f32;
    // The meter also runs with the exercise stopped.
    if n > 0 {
        p.heard += n as f64 / p.rate;
        p.meter.update(amp, p.heard);
        p.source.update(source, p.heard);
    }
    let (level, peak, _) = p.meter.values();
    // Clipping belongs to the signal received: the gain cannot cause or cure it.
    let clip = p.source.values().2;
    let input = [
        level.clamp(-60., 12.),
        peak.clamp(-60., 12.),
        clip as u8 as f32,
    ];
    for (out, value) in p.ports[13..].iter().zip(p.results.into_iter().chain(input)) {
        if !out.is_null() {
            **out = value;
        }
    }
}

const PORTS: usize = 33;
const INPUT_GAIN: usize = 32;
struct Plugin {
    ports: [*mut f32; PORTS],
    rate: f64,
    detectors: [picking::Picking; 2],
    engine: Engine,
    window: Rolling,
    metro: metronome::Metronome,
    frame: u64,
    block: [f32; 128],
    beat: f64,
    started: bool,
    finished: bool,
    settings: [i32; 6],
    results: [f32; 16],
    meter: meter::Meter,
    source: meter::Meter,
    gain: f32,
    /// Seconds of audio received, the clock of the meter.
    heard: f64,
}
// At 40 BPM a window spans 96 s. Picking guarantees >=28 ms between hits.
// Include room for lookahead, offset and a partial analysis block.
const MAX_ATTACKS: usize = 4096;
impl Plugin {
    fn new(rate: f64) -> Self {
        let mut engine = Engine::new(90., 6, 0.);
        let mut window = Rolling::default();
        window.prepare(&mut engine, MAX_ATTACKS);
        Self {
            ports: [null_mut(); PORTS],
            rate,
            detectors: [false, true].map(|gain| picking::Picking::new(rate as u32, gain, 1)),
            engine,
            window,
            metro: metronome::Metronome::new(2, false),
            frame: 0,
            block: [0.; 128],
            beat: 0.,
            started: false,
            finished: false,
            settings: [0; 6],
            results: [0.; 16],
            meter: Default::default(),
            source: Default::default(),
            gain: 1.,
            heard: 0.,
        }
    }
    fn start(&mut self, settings: [i32; 6]) {
        self.settings = settings;
        let [bpm, pattern, continuous, gain, sense, _] = settings;
        let div = DIVISIONS[pattern as usize];
        self.beat = 60. / bpm as f64;
        self.frame = 0;
        self.results.fill(0.);
        self.results[0] = 1.;
        self.finished = false;
        self.detectors[gain as usize].reset_sensitivity(sense as usize);
        self.engine.reset_grid(bpm as f64, div);
        self.window.prepare(&mut self.engine, MAX_ATTACKS);
        self.metro.reset(div, continuous != 0);
    }
    fn sample(&mut self, x: f32) -> f32 {
        let now = self.frame as f64 / self.rate;
        let index = self.frame as usize % 128;
        self.frame += 1;
        self.block[index] = if x.is_finite() { x } else { 0. };
        if index == 127 {
            let [_, _, continuous, gain, _, offset] = self.settings;
            let elapsed = now - 4. * self.beat;
            let ms = elapsed * 1000. - offset.max(0) as f64;
            let looping = continuous != 0;
            let end = !looping && ms >= 64000. * self.beat + 120.;
            self.results[0] = if end {
                3.
            } else if elapsed >= 0. {
                2.
            } else {
                1.
            };
            self.results[1] = if elapsed < 0. {
                0.
            } else {
                1. + (elapsed / (4. * self.beat))
                    .floor()
                    .min(if looping { 99998. } else { 15. }) as f32
            };
            if looping {
                self.window.advance(&mut self.engine, ms);
            }
            if let Some(t) =
                self.detectors[gain as usize].detect(&self.block, now - 127. / self.rate)
            {
                let d = self.window.record(
                    &mut self.engine,
                    (t - 4. * self.beat) * 1000. - offset as f64,
                    looping,
                );
                if d.is_finite() {
                    self.results[3] = d as f32;
                    self.results[7] += 1.;
                }
            }
            let closed = if end {
                self.engine.notes.len()
            } else if looping {
                self.window.closed - self.window.first
            } else {
                Rolling::closed_targets(ms, self.engine.step).min(self.engine.notes.len())
            };
            if closed > 0 {
                let [score, good, miss, extra, mean] = self.engine.result_until(closed);
                self.results[2] = score as f32;
                self.results[11] = self.engine.eligible_until(closed) as f32;
                self.results[12] = if mean.is_finite() { mean as f32 } else { 0. };
                self.results[4..7].copy_from_slice(&[good as f32, miss as f32, extra as f32]);
            }
            // Drive both visual cursors from the audio clock, including count-in.
            let beat = elapsed / self.beat;
            self.results[8] = if looping {
                beat.min(399996.)
            } else {
                beat.min(64.)
            } as f32;
            for (i, n) in [1, DIVISIONS[self.settings[1] as usize]]
                .into_iter()
                .enumerate()
            {
                let reach = (self.beat / n as f64 / 0.55).clamp(0.18, 1.).sqrt();
                self.results[9 + i] = swing(beat, n) * reach as f32;
            }
            self.finished = end;
        }
        self.metro.sample(now, self.beat, |_| {})
    }
}
