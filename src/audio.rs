use crate::picking::Picking;
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Stream, StreamInstant,
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    mpsc::{sync_channel, Receiver},
    Arc, OnceLock,
};

fn click_gain(percent: u32, peak: f32, accent: bool) -> f32 {
    let level = percent.min(100) as f32 * 0.01;
    level * (if accent { 0.96 } else { 0.78 }) / peak.max(0.001)
}

struct Guide {
    division: usize,
    last: usize,
    level: f32,
    samples: Vec<f32>,
    rate: f64,
    control: Arc<AtomicU32>,
}
impl Guide {
    fn new(division: usize, control: Arc<AtomicU32>, rate: f64, tick: &[f32], peak: f32) -> Self {
        // Shorter, lower click, derived from the same local metronome sample.
        let samples = tick
            .iter()
            .take((rate * 0.026) as usize)
            .enumerate()
            .map(|(i, x)| {
                let fade = ((0.026 - i as f64 / rate) / 0.008).clamp(0., 1.);
                *x * fade as f32 / peak.max(0.001)
            })
            .collect();
        Self {
            division,
            last: usize::MAX,
            level: 0.,
            samples,
            rate,
            control,
        }
    }
    fn sample(&mut self, now: f64, beat: f64) -> f32 {
        // Use the metronome clock directly so triplets never accumulate rounding error.
        let position = now / beat * self.division as f64;
        if !(0. ..68. * self.division as f64).contains(&position) {
            return 0.;
        }
        let slot = position.floor() as usize;
        if self.last != slot {
            self.last = slot;
            self.level = self.control.load(Relaxed).min(100) as f32 * 0.0075;
        }
        let pos = position.fract() * beat * self.rate / self.division as f64;
        let i = pos as usize;
        if i + 1 >= self.samples.len() {
            return 0.;
        }
        self.level
            * (self.samples[i] + (self.samples[i + 1] - self.samples[i]) * pos.fract() as f32)
    }
}
// Keep stream creation, playback and disposal on one thread. CPAL streams
// never cross threads and a slow driver cannot block the Rune event loop.
pub struct Driver {
    _stop: std::sync::mpsc::Sender<()>,
    ready: Arc<AtomicBool>,
    started: std::time::Instant,
}
impl Driver {
    fn spawn<const N: usize>(
        failed: Arc<AtomicBool>,
        build: impl FnOnce() -> Result<[Stream; N], Box<dyn std::error::Error>> + Send + 'static,
    ) -> std::io::Result<Self> {
        let (stop, rx) = std::sync::mpsc::channel();
        let ready = Arc::new(AtomicBool::new(false));
        let flag = ready.clone();
        std::thread::Builder::new()
            .name("Plettro CoreAudio".into())
            .spawn(move || {
                let run = || -> Result<(), Box<dyn std::error::Error>> {
                    let streams = build()?;
                    for stream in &streams {
                        if rx
                            .try_recv()
                            .is_err_and(|e| e == std::sync::mpsc::TryRecvError::Disconnected)
                        {
                            return Ok(());
                        }
                        stream.play()?;
                    }
                    flag.store(true, Relaxed);
                    let _ = rx.recv();
                    drop(streams);
                    Ok(())
                };
                if let Err(e) = run() {
                    eprintln!("CoreAudio: {e}");
                    failed.store(true, Relaxed);
                }
            })?;
        Ok(Self {
            _stop: stop,
            ready,
            started: std::time::Instant::now(),
        })
    }
    pub fn opening(&self) -> bool {
        !self.ready.load(Relaxed)
    }
    pub fn expired(&self) -> bool {
        self.opening() && self.started.elapsed().as_secs() >= 8
    }
}
// Estimate playback between callbacks instead of stepping the visual cursor
// once per audio buffer. The input timestamps and scoring stay on CoreAudio.
pub struct PlaybackClock {
    epoch: std::time::Instant,
    zero: std::sync::atomic::AtomicU64,
}
impl PlaybackClock {
    fn new() -> Self {
        Self {
            epoch: std::time::Instant::now(),
            zero: std::sync::atomic::AtomicU64::new(f64::NAN.to_bits()),
        }
    }
    fn anchor(&self, base: f64, delay: f64) {
        let start = self.epoch.elapsed().as_secs_f64() + delay - base;
        self.zero.store(start.to_bits(), Relaxed);
    }
    pub fn seconds(&self) -> Option<f64> {
        let start = f64::from_bits(self.zero.load(Relaxed));
        start
            .is_finite()
            .then(|| self.epoch.elapsed().as_secs_f64() - start)
    }
}
pub struct Session {
    pub guide_volume: Arc<AtomicU32>,
    pub click_volume: Arc<AtomicU32>,
    pub driver: Driver,
    pub hits: Receiver<f64>,
    pub elapsed: Arc<PlaybackClock>,
    pub peak: Arc<AtomicU32>,
    pub failed: Arc<AtomicBool>,
    pub beat: f64,
    pub offset: f64,
}
fn diff(t: StreamInstant, start: StreamInstant) -> f64 {
    t.duration_since(&start)
        .map(|d| d.as_secs_f64())
        .unwrap_or_else(|| -start.duration_since(&t).unwrap().as_secs_f64())
}
pub type Inputs = Vec<(String, (cpal::Device, usize))>;
// Query the HAL stream format without constructing an AudioUnit for every
// installed driver. Only the selected input needs to be opened for playback.
fn input_channels(id: u32) -> Option<usize> {
    use coreaudio::sys::*;
    let address = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyStreamFormat,
        mScope: kAudioDevicePropertyScopeInput,
        mElement: 0,
    };
    let mut format = std::mem::MaybeUninit::<AudioStreamBasicDescription>::uninit();
    let mut size = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
    // SAFETY: this selector returns exactly one ASBD, validated before access.
    unsafe {
        let status = AudioObjectGetPropertyData(
            id,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            format.as_mut_ptr().cast(),
        );
        if status != 0 || size as usize != std::mem::size_of::<AudioStreamBasicDescription>() {
            return None;
        }
        let count = format.assume_init().mChannelsPerFrame as usize;
        (count > 0).then_some(count)
    }
}
pub fn devices() -> Inputs {
    use coreaudio::audio_unit::macos_helpers::{get_audio_device_ids, get_device_name};
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.name().ok());
    let mut list = Vec::new();
    let ids = get_audio_device_ids().unwrap_or_default();
    if let Ok(devices) = host.devices() {
        for d in devices {
            let Ok(name) = d.name() else { continue };
            let Some(channels) = ids.iter().copied().find_map(|id| {
                if get_device_name(id).ok().as_ref() == Some(&name) {
                    input_channels(id)
                } else {
                    None
                }
            }) else {
                continue;
            };
            list.push((name, (d, channels)));
        }
    }
    list.sort_by_key(|(name, _)| Some(name) != default.as_ref());
    list
}
impl Session {
    pub fn start(
        input: &cpal::Device,
        channel: usize,
        bpm: f64,
        gain: bool,
        sensitivity: usize,
        offset: f64,
        click_percent: u32,
        division: usize,
        guide_percent: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (source_rate, tick) = load_click()?;
        let tick_peak = tick.iter().map(|x| x.abs()).fold(0., f32::max);
        let click_volume = Arc::new(AtomicU32::new(click_percent));
        let control = click_volume.clone();
        let guide_volume = Arc::new(AtomicU32::new(guide_percent));
        let mut guide = Guide::new(
            division,
            guide_volume.clone(),
            source_rate,
            &tick,
            tick_peak,
        );
        let mut last_beat = -1i32;
        let mut volume = 0.;
        let beat = 60. / bpm;
        let origin = Arc::new(OnceLock::new());
        let elapsed = Arc::new(PlaybackClock::new());
        let peak = Arc::new(AtomicU32::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let (tx, hits) = sync_channel(256);
        let input = input.clone();
        let (peak_out, failed_out, position, guide_out) = (
            peak.clone(),
            failed.clone(),
            elapsed.clone(),
            guide_volume.clone(),
        );
        let driver = Driver::spawn(failed.clone(), move || {
            let output = cpal::default_host()
                .default_output_device()
                .ok_or("Uscita audio assente")?;
            let ic = input.default_input_config()?.config();
            let oc = output.default_output_config()?.config();
            if channel >= ic.channels as usize {
                return Err("Canale non disponibile".into());
            }
            let mut detector = Picking::new(ic.sample_rate.0, gain, sensitivity);
            let mut buf = [0.; 128];
            let mut n = 0;
            let mut stamp = 0.;
            let level = peak.clone();
            let clock = origin.clone();
            let err = failed.clone();
            let ir = ic.sample_rate.0 as f64;
            let inch = ic.channels as usize;
            // CPAL 0.15 on macOS exposes CoreAudio's mHostTime as callback on both streams.
            let mic = input.build_input_stream(
                &ic,
                move |data: &[f32], info: &cpal::InputCallbackInfo| {
                    let Some(&start) = clock.get() else { return };
                    let time = diff(info.timestamp().callback, start);
                    let mut max = 0f32;
                    for (i, frame) in data.chunks_exact(inch).enumerate() {
                        if n == 0 {
                            stamp = time + i as f64 / ir
                        }
                        buf[n] = frame[channel];
                        max = max.max(buf[n].abs());
                        n += 1;
                        if n == 128 {
                            if let Some(onset) = detector.detect(&buf, stamp) {
                                if tx.try_send(onset - 4. * beat - offset).is_err() {
                                    err.store(true, Relaxed)
                                }
                            }
                            n = 0;
                        }
                    }
                    level.fetch_max(max.to_bits(), Relaxed);
                },
                {
                    let err = failed.clone();
                    move |_| err.store(true, Relaxed)
                },
                None,
            )?;
            let or = oc.sample_rate.0 as f64;
            let outch = oc.channels as usize;
            let pos = elapsed.clone();
            let err = failed.clone();
            let speaker = output.build_output_stream(
                &oc,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let timestamp = info.timestamp();
                    let t = timestamp.callback;
                    let start = *origin.get_or_init(|| t);
                    let base = diff(t, start);
                    pos.anchor(base, diff(timestamp.playback, t));
                    for (i, frame) in data.chunks_exact_mut(outch).enumerate() {
                        let now = base + i as f64 / or;
                        let k = (now / beat).floor();
                        let speed = if k as usize % 4 == 0 { 1.95 } else { 1.60 };
                        let pos = (now - k * beat) * source_rate * speed;
                        let idx = pos as usize;
                        // Latch the new volume at each onset, never midway through a click.
                        if k as i32 != last_beat {
                            last_beat = k as i32;
                            volume = if (0..68).contains(&last_beat) {
                                click_gain(control.load(Relaxed), tick_peak, last_beat % 4 == 0)
                            } else {
                                0.
                            };
                        }
                        let value = if idx + 1 < tick.len() {
                            tick[idx] + (tick[idx + 1] - tick[idx]) * pos.fract() as f32
                        } else {
                            0.
                        };
                        let combined = value * volume + guide.sample(now, beat);
                        // Soft limit only coincident peaks above 85% of full scale.
                        let excess = combined.abs() - 0.85;
                        frame.fill(if excess > 0. {
                            combined.signum() * (0.85 + 0.15 * excess / (0.15 + excess))
                        } else {
                            combined
                        });
                    }
                },
                move |_| err.store(true, Relaxed),
                None,
            )?;
            Ok([mic, speaker])
        })?;
        Ok(Self {
            driver,
            click_volume,
            guide_volume: guide_out,
            hits,
            elapsed: position,
            peak: peak_out,
            failed: failed_out,
            beat,
            offset,
        })
    }
}

pub struct Preview {
    pub driver: Driver,
    pub count: Arc<AtomicU32>,
    pub peak: Arc<AtomicU32>,
    pub failed: Arc<AtomicBool>,
}
fn channel_peak(data: &[f32], channels: usize, channel: usize) -> f32 {
    data.chunks_exact(channels)
        .map(|frame| frame[channel].abs())
        .fold(0., f32::max)
}
impl Preview {
    pub fn start(
        device: &cpal::Device,
        channel: usize,
        gain: bool,
        sensitivity: usize,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let peak = Arc::new(AtomicU32::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let level = peak.clone();
        let err = failed.clone();
        let count = Arc::new(AtomicU32::new(0));
        let counter = count.clone();
        let device = device.clone();
        let driver = Driver::spawn(failed.clone(), move || {
            let config = device.default_input_config()?.config();
            let channels = config.channels as usize;
            if channel >= channels {
                return Err("Canale non disponibile".into());
            }
            let mut detector = Picking::new(config.sample_rate.0, gain, sensitivity);
            let rate = config.sample_rate.0 as f64;
            let mut samples = [0.; 128];
            let mut index = 0;
            let mut frames = 0u64;
            let mic = device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    level.fetch_max(channel_peak(data, channels, channel).to_bits(), Relaxed);
                    for frame in data.chunks_exact(channels) {
                        samples[index] = frame[channel];
                        index += 1;
                        if index == 128 {
                            if detector.detect(&samples, frames as f64 / rate).is_some() {
                                counter.fetch_add(1, Relaxed);
                            }
                            frames += 128;
                            index = 0;
                        }
                    }
                },
                move |_| err.store(true, Relaxed),
                None,
            )?;
            Ok([mic])
        })?;
        Ok(Self {
            driver,
            count,
            peak,
            failed,
        })
    }
}
#[test]
fn separate_input_channels() {
    let frames = [0.1, -0.5, -0.25, 0.2];
    assert_eq!(channel_peak(&frames, 2, 0), 0.25);
    assert_eq!(channel_peak(&frames, 2, 1), 0.5);
    assert_eq!(channel_peak(&[0.; 12], 2, 1), 0.);
}

#[test]
fn metronome_volume() {
    for peak in [0.1, 0.4466858, 1.] {
        for accent in [true, false] {
            let amplitude = |value| click_gain(value, peak, accent) * peak;
            assert_eq!(amplitude(0), 0.);
            assert!(amplitude(70) > 0.45);
            assert!(amplitude(100) > amplitude(70));
            assert!(amplitude(100) < 1.);
            assert_eq!(amplitude(150), amplitude(100));
        }
        assert!(click_gain(70, peak, true) > click_gain(70, peak, false));
    }
}

fn load_click() -> Result<(f64, Vec<f32>), hound::Error> {
    let mut wav = hound::WavReader::new(std::io::Cursor::new(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/ping.wav"
    ))))?;
    let rate = wav.spec().sample_rate as usize;
    let channels = wav.spec().channels as usize;
    // Keep only the first strike, before the second pulse of macOS Ping.
    let mut tick: Vec<_> = wav
        .samples::<i16>()
        .step_by(channels)
        .take(rate / 10)
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|x| x as f32 / 32768.)
        .skip_while(|x| x.abs() < 0.015)
        .take(rate * 60 / 1000)
        .collect();
    if tick.is_empty() {
        return Err(hound::Error::FormatError("Campione del clic vuoto"));
    }
    let fade = rate / 100;
    for (i, x) in tick.iter_mut().rev().take(fade).enumerate() {
        *x *= i as f32 / fade as f32;
    }
    Ok((rate as f64, tick))
}
#[test]
fn click_has_immediate_attack_and_silent_tail() {
    let (rate, tick) = load_click().unwrap();
    assert!(tick[0].abs() >= 0.015);
    assert_eq!(tick.last(), Some(&0.));
    assert!((tick.len() as f64 / rate - 0.060).abs() < 0.001);
    assert!(tick[..rate as usize / 100].iter().any(|v| v.abs() > 0.1));
}

#[test]
fn guide_matches_grid_and_switches_at_onsets() {
    let (rate, tick) = load_click().unwrap();
    let peak = tick.iter().map(|x| x.abs()).fold(0., f32::max);
    for division in [1, 2, 3, 4, 6] {
        let control = Arc::new(AtomicU32::new(80));
        let mut g = Guide::new(division, control.clone(), rate, &tick, peak);
        let beat = 60. / 173.;
        assert_ne!(g.sample(0., beat), 0.);
        for i in 0..68 * division {
            let onset = (i as f64 / division as f64) * beat;
            assert_eq!(g.sample(onset - 0.001, beat), 0.);
            let enabled = i % 5 != 1;
            control.store(if enabled { 80 } else { 0 }, Relaxed);
            assert_eq!(g.sample(onset + 1e-9, beat) != 0., enabled);
            assert_eq!(g.sample(onset + 0.03, beat), 0.);
        }
        assert_eq!(g.sample(68. * beat + 1e-9, beat), 0.);
    }
}
