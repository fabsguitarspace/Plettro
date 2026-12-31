use crate::diagnostics::Trace;
use crate::exercises::Plan;
use crate::melody::Melody;
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Sample, SampleFormat, Stream, StreamInstant,
};
use plettro::picking::Picking;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    mpsc::{sync_channel, Receiver},
    Arc, OnceLock,
};

use plettro::metronome::Metronome;

/// The shared metronome. A guided exercise sets how long it plays, silences the
/// guide in the pauses and adds the melody.
fn metronome(
    division: usize,
    continuous: bool,
    plan: Option<&Arc<Plan>>,
    melody: &Arc<AtomicU32>,
) -> Metronome {
    let mut m = Metronome::new(division, continuous);
    if let Some(plan) = plan {
        if let Some(beats) = plan.beats() {
            m.beats = beats + 4;
        }
        let mut melody = Melody::new(plan.clone(), melody.clone());
        m.extra = Some(Box::new(move |now, beat| melody.sample(now, beat)));
        let plan = plan.clone();
        m.rest = Some(Box::new(move |slot| {
            slot.checked_sub(4 * plan.division)
                .is_some_and(|i| plan.note(i).is_none())
        }));
    }
    m
}

// Keep stream creation, playback and disposal on one thread. CPAL streams
// never cross threads and a slow driver cannot block the Rune event loop.
// Do not open the next ASIO stream until the previous driver has released its buffers.
#[cfg(not(target_os = "macos"))]
static AUDIO_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(target_os = "linux")]
pub mod jack_stream;
pub struct Driver {
    _stop: Option<std::sync::mpsc::Sender<()>>,
    #[cfg(target_os = "linux")]
    _jack: Option<jack_stream::Guard>,
    ready: Arc<AtomicBool>,
    started: std::time::Instant,
}
impl Driver {
    fn spawn<const N: usize>(
        trace: Arc<Trace>,
        build: impl FnOnce() -> Result<[Stream; N], Box<dyn std::error::Error>> + Send + 'static,
    ) -> std::io::Result<Self> {
        let (stop, rx) = std::sync::mpsc::channel();
        let ready = Arc::new(AtomicBool::new(false));
        let flag = ready.clone();
        std::thread::Builder::new()
            .name("Plettro Audio".into())
            .spawn(move || {
                let run = || -> Result<(), Box<dyn std::error::Error>> {
                    #[cfg(not(target_os = "macos"))]
                    let _guard = AUDIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if rx
                        .try_recv()
                        .is_err_and(|e| e == std::sync::mpsc::TryRecvError::Disconnected)
                    {
                        return Ok(());
                    }
                    let streams = build()?;
                    for (i, stream) in streams.iter().enumerate() {
                        if rx
                            .try_recv()
                            .is_err_and(|e| e == std::sync::mpsc::TryRecvError::Disconnected)
                        {
                            return Ok(());
                        }
                        trace.check(
                            if i == 0 { "input.play" } else { "output.play" },
                            stream.play(),
                        )?;
                    }
                    flag.store(true, Relaxed);
                    let _ = rx.recv();
                    drop(streams);
                    Ok(())
                };
                if let Err(e) = run() {
                    eprintln!("Audio: {e}");
                    trace.fail(
                        "driver.open",
                        e.downcast_ref::<cpal::Error>().map(|e| e.kind()),
                    );
                }
            })?;
        Ok(Self {
            _stop: Some(stop),
            #[cfg(target_os = "linux")]
            _jack: None,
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
// once per audio buffer. Use the device timestamps for scoring.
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
#[derive(Debug)]
pub enum Event {
    Attack(f64),
    Gap {
        from: f64,
        to: f64,
    },
    /// The note heard after the attack at the same time, in guided exercises.
    Pitch(f64, crate::pitch::Verdict),
}
#[derive(Default)]
struct Timeline {
    end: Option<f64>,
}
impl Timeline {
    // Times are in seconds on the exercise grid, after the count-in and
    // (only for capture) latency compensation. The flagged block is suspect.
    fn block(
        &mut self,
        start: f64,
        duration: f64,
        input: bool,
        flow: &crate::diagnostics::Flow,
        trace: &Trace,
        tx: &std::sync::mpsc::SyncSender<Event>,
    ) -> bool {
        let prev = self
            .end
            .replace(start + duration)
            .unwrap_or(start - duration);
        if !flow.pending() {
            return false;
        }
        let generation = flow.generation();
        // A pick needs 12 ms of confirmation and up to 40 ms of waveform history.
        let from = prev.min(start) - if input { 0.016 } else { 0. };
        let to = prev.max(start + duration) + if input { 0.040 } else { 0. };
        if tx.try_send(Event::Gap { from, to }).is_err() {
            trace.fail("gap.queue", None);
        }
        flow.resume(generation);
        true
    }
}
pub struct Session {
    pub guide_volume: Arc<AtomicU32>,
    pub melody_volume: Arc<AtomicU32>,
    pub click_volume: Arc<AtomicU32>,
    pub driver: Driver,
    pub hits: Receiver<Event>,
    pub elapsed: Arc<PlaybackClock>,
    pub peak: Arc<AtomicU32>,
    pub beat: f64,
    /// Seconds between an attack and the callback that reports it, when the
    /// driver declares it (JACK).
    pub latency: f64,
}
fn diff(t: StreamInstant, start: StreamInstant) -> f64 {
    (t.as_nanos() as i128 - start.as_nanos() as i128) as f64 / 1e9
}

// Negotiate once at stream creation. No resampling or scratch allocation in callbacks.
macro_rules! native_stream {
    ($format:expr, $ty:ident, $build:expr) => {
        match $format {
            SampleFormat::F32 => {
                type $ty = f32;
                $build
            }
            SampleFormat::F64 => {
                type $ty = f64;
                $build
            }
            SampleFormat::I16 => {
                type $ty = i16;
                $build
            }
            SampleFormat::I24 => {
                type $ty = cpal::I24;
                $build
            }
            SampleFormat::I32 => {
                type $ty = i32;
                $build
            }
            _ => return Err("Unsupported audio sample format".into()),
        }
    };
}

#[cfg(not(target_os = "macos"))]
pub fn devices(asio: bool) -> Inputs {
    let _guard = AUDIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(all(windows, feature = "asio"))]
    let host = if asio {
        let Ok(host) = cpal::host_from_id(cpal::HostId::Asio) else {
            return Vec::new();
        };
        host
    } else {
        cpal::default_host()
    };
    #[cfg(not(all(windows, feature = "asio")))]
    let host = cpal::default_host();
    let default = if asio {
        None
    } else {
        host.default_input_device().and_then(|d| d.id().ok())
    };
    let mut list = Vec::new();
    if let Ok(devices) = host.input_devices() {
        for d in devices {
            let (Ok(desc), Ok(config)) = (d.description(), d.default_input_config()) else {
                continue;
            };
            if asio && d.default_output_config().is_err() {
                continue;
            }
            let channels = config.channels() as usize;
            list.push((desc.name().to_owned(), (d, channels)));
        }
    }
    if let Some(id) = default {
        list.sort_by_key(|(_, (d, _))| d.id().ok().as_ref() != Some(&id));
    }
    list
}

pub type Outputs = Vec<(String, String)>;
pub fn outputs(asio: bool) -> Outputs {
    if asio {
        return vec![];
    }
    #[cfg(not(target_os = "macos"))]
    let _guard = AUDIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    cpal::default_host()
        .output_devices()
        .into_iter()
        .flatten()
        .filter_map(|dev| {
            Some((
                dev.id().ok()?.to_string(),
                dev.description().ok()?.name().to_owned(),
            ))
        })
        .collect()
}
fn output_for(input: &cpal::Device, id: Option<&str>) -> Option<cpal::Device> {
    #[cfg(all(windows, feature = "asio"))]
    if matches!(input.as_inner(), cpal::platform::DeviceInner::Asio(_)) {
        return Some(input.clone());
    }
    let _ = input;
    let host = cpal::default_host();
    match id {
        Some(key) => host.device_by_id(&key.parse().ok()?),
        None => host.default_output_device(),
    }
}

pub type Inputs = Vec<(String, (cpal::Device, usize))>;
// Query the HAL stream format without constructing an AudioUnit for every
// installed driver. Only the selected input needs to be opened for playback.
#[cfg(target_os = "macos")]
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
#[cfg(target_os = "macos")]
pub fn devices(_asio: bool) -> Inputs {
    use coreaudio::audio_unit::macos_helpers::{get_audio_device_ids, get_device_name};
    let host = cpal::default_host();
    let default = host
        .default_input_device()
        .and_then(|d| d.description().ok().map(|x| x.name().to_owned()));
    let mut list = Vec::new();
    let ids = get_audio_device_ids().unwrap_or_default();
    if let Ok(devices) = host.devices() {
        for d in devices {
            let Ok(name) = d.description().map(|x| x.name().to_owned()) else {
                continue;
            };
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
#[cfg(test)]
impl Session {
    /// Without a device, for the interface tests.
    pub fn idle(beat: f64) -> Self {
        Self {
            driver: Driver {
                _stop: None,
                #[cfg(target_os = "linux")]
                _jack: None,
                ready: Arc::new(AtomicBool::new(true)),
                started: std::time::Instant::now(),
            },
            hits: sync_channel(1).1,
            elapsed: Arc::new(PlaybackClock::new()),
            peak: Default::default(),
            guide_volume: Default::default(),
            melody_volume: Default::default(),
            click_volume: Default::default(),
            latency: 0.,
            beat,
        }
    }
}
impl Session {
    pub fn start(
        trace: Arc<Trace>,
        input: &cpal::Device,
        output_id: Option<String>,
        channel: usize,
        bpm: f64,
        gain: bool,
        sensitivity: usize,
        prefs: crate::Preferences,
        probe: Option<Arc<crate::calibration::Probe>>,
        click_percent: u32,
        division: usize,
        guide_percent: u32,
        plan: Option<Arc<Plan>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let continuous = prefs.continuous;
        let melody_volume = Arc::new(AtomicU32::new(prefs.melody_level()));
        let mut metronome = metronome(division, continuous, plan.as_ref(), &melody_volume);
        let click_volume = metronome.click.clone();
        let guide_volume = metronome.guide_volume.clone();
        click_volume.store(click_percent, Relaxed);
        guide_volume.store(guide_percent, Relaxed);
        let beat = 60. / bpm;
        let origin = Arc::new(OnceLock::new());
        let elapsed = Arc::new(PlaybackClock::new());
        let peak = Arc::new(AtomicU32::new(0));
        let (tx, hits) = sync_channel(256);
        let out_tx = tx.clone();
        let mut capture = Timeline::default();
        let mut playback = Timeline::default();
        let input = input.clone();
        let (peak_out, position, guide_out) = (peak.clone(), elapsed.clone(), guide_volume.clone());
        let driver = Driver::spawn(trace.clone(), move || {
            let output = output_for(&input, output_id.as_deref()).ok_or_else(|| {
                trace.fail("output.missing", None);
                "Uscita audio assente"
            })?;
            let ic = trace.check("input.config", input.default_input_config())?;
            trace.input.configure(&ic);
            let oc = trace.check("output.config", output.default_output_config())?;
            trace.output.configure(&oc);
            if channel >= ic.channels() as usize {
                trace.fail("channel.invalid", None);
                return Err("Canale non disponibile".into());
            }
            let id = |d: &cpal::Device| {
                d.id()
                    .map(|s| s.to_string())
                    .or_else(|_| d.description().map(|s| s.name().to_owned()))
                    .unwrap_or_default()
            };
            let mut route = crate::calibration::Route {
                devices: [id(&input), id(&output)],
                asio: prefs.use_asio(),
                channel: channel + 1,
                rates: [ic.sample_rate(), oc.sample_rate()],
                buffers: [0; 2],
            };

            let recording = probe
                .as_ref()
                .map(|p| p.capture(ic.sample_rate()))
                .transpose()?;
            let _ = trace.timing.route.set(route.clone());
            let mut detector = Picking::new(ic.sample_rate(), gain, sensitivity);
            let pitch = plan
                .map(|p| crate::pitch::start(ic.sample_rate(), p, tx.clone()))
                .transpose()?;
            let mut buf = [0.; 128];
            let mut n = 0;
            let mut stamp = 0.;
            let level = peak.clone();
            let clock = origin.clone();
            let err = trace.clone();
            let ir = ic.sample_rate() as f64;
            let inch = ic.channels() as usize;
            // ALSA timestamps are relative to each PCM stream's creation time.
            #[cfg(target_os = "linux")]
            let skew = Arc::new(OnceLock::<f64>::new());
            #[cfg(target_os = "linux")]
            let input_skew = skew.clone();
            let stats = trace.clone();
            let mic = trace.check(
                "input.build",
                native_stream!(
                    ic.sample_format(),
                    T,
                    input.build_input_stream(
                        ic.config(),
                        move |data: &[T], info: &cpal::InputCallbackInfo| {
                            stats.input.block(data.len() / inch, stats.ms());
                            let stamp_in = info.timestamp();
                            stats.input.delay(diff(stamp_in.callback, stamp_in.capture));
                            let Some(&start) = clock.get() else { return };
                            let time = diff(info.timestamp().capture, start);
                            #[cfg(target_os = "linux")]
                            let time = time + input_skew.get().copied().unwrap_or_default();
                            if time < 0.35 {
                                stats.timing.buffers[0]
                                    .fetch_max((data.len() / inch) as u32, Relaxed);
                            }
                            if let Some(rec) = &recording {
                                rec.push(
                                    time,
                                    ir,
                                    data.chunks_exact(inch)
                                        .map(|f| f[channel].to_sample::<f32>()),
                                );
                                return;
                            }
                            let offset = if time >= 0.35 {
                                *stats.timing.applied.get_or_init(|| {
                                    route.buffers = std::array::from_fn(|i| {
                                        stats.timing.buffers[i].load(Relaxed)
                                    });
                                    stats.timing.matched.store(
                                        prefs.automatic && prefs.profile(&route).is_some(),
                                        Relaxed,
                                    );
                                    prefs.correction(&route)
                                }) / 1000.
                            } else {
                                prefs.offset / 1000.
                            };
                            if capture.block(
                                time - 4. * beat - offset,
                                (data.len() / inch) as f64 / ir,
                                true,
                                &stats.input,
                                &stats,
                                &tx,
                            ) {
                                n = 0;
                                detector.reset_gap();
                                if let Some(pitch) = &pitch {
                                    pitch.reset();
                                }
                            }
                            let mut max = 0f32;
                            for (i, frame) in data.chunks_exact(inch).enumerate() {
                                if n == 0 {
                                    stamp = time + i as f64 / ir
                                }
                                buf[n] = frame[channel].to_sample::<f32>();
                                max = max.max(buf[n].abs());
                                n += 1;
                                if n == 128 {
                                    if let Some(pitch) = &pitch {
                                        pitch.block(stamp, buf);
                                    }
                                    if let Some(onset) = detector.detect(&buf, stamp) {
                                        let grid = onset - 4. * beat - offset;
                                        if tx.try_send(Event::Attack(grid)).is_err() {
                                            err.fail("attack.queue", None)
                                        }
                                        if let Some(pitch) = &pitch {
                                            pitch.attack(onset, grid);
                                        }
                                    }
                                    n = 0;
                                }
                            }
                            check_channels(&stats, data, inch, channel, max);
                            level.fetch_max(max.to_bits(), Relaxed);
                        },
                        {
                            let err = trace.clone();
                            move |e| err.stream_error(&err.input, "input.stream", e.kind())
                        },
                        None,
                    )
                ),
            )?;
            let or = oc.sample_rate() as f64;
            let outch = oc.channels() as usize;
            let pos = elapsed.clone();
            let err = trace.clone();
            let stats = trace.clone();
            let speaker = trace.check(
                "output.build",
                native_stream!(
                    oc.sample_format(),
                    T,
                    output.build_output_stream(
                        oc.config(),
                        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                            stats.output.block(data.len() / outch, stats.ms());
                            let timestamp = info.timestamp();
                            let t = timestamp.playback;
                            stats.output.delay(diff(t, timestamp.callback));
                            let start = *origin.get_or_init(|| t);
                            let base = diff(t, start);
                            if base < 0.35 {
                                stats.timing.buffers[1]
                                    .fetch_max((data.len() / outch) as u32, Relaxed);
                            }
                            if let Some(probe) = &probe {
                                if probe.result.get().is_some()
                                    || stats.failed()
                                    || stats.input.pending()
                                    || stats.output.pending()
                                {
                                    data.fill(0f32.to_sample::<T>());
                                    return;
                                }
                                for (i, frame) in data.chunks_exact_mut(outch).enumerate() {
                                    let v = crate::calibration::signal(base + i as f64 / or);
                                    let (main, other) = frame.split_at_mut(outch.min(2));
                                    main.fill(v.to_sample::<T>());
                                    other.fill(0f32.to_sample::<T>());
                                }
                                return;
                            }
                            playback.block(
                                base - 4. * beat,
                                (data.len() / outch) as f64 / or,
                                false,
                                &stats.output,
                                &stats,
                                &out_tx,
                            );
                            pos.anchor(base, diff(t, timestamp.callback));
                            for (i, frame) in data.chunks_exact_mut(outch).enumerate() {
                                let now = base + i as f64 / or;
                                let value = metronome.sample(now, beat, |k| {
                                    stats.clicks.store(k, Relaxed);
                                });
                                // Do not send clicks to unused outputs on multichannel interfaces.
                                let (main, other) = frame.split_at_mut(outch.min(2));
                                main.fill(value.to_sample::<T>());
                                other.fill(0f32.to_sample::<T>());
                            }
                        },
                        move |e| err.stream_error(&err.output, "output.stream", e.kind()),
                        None,
                    )
                ),
            )?;
            #[cfg(target_os = "linux")]
            {
                let before = mic.now();
                let output = speaker.now();
                let after = mic.now();
                let _ = skew.set((diff(output, before) + diff(output, after)) * 0.5);
            }
            Ok([mic, speaker])
        })?;
        Ok(Self {
            driver,
            click_volume,
            guide_volume: guide_out,
            melody_volume,
            hits,
            elapsed: position,
            peak: peak_out,
            beat,
            latency: 0.,
        })
    }
}

pub struct Preview {
    pub pitch: Arc<AtomicU32>,
    pub driver: Driver,
    pub count: Arc<AtomicU32>,
    pub peak: Arc<AtomicU32>,
}
fn channel_peak<T: Sample>(data: &[T], channels: usize, channel: usize) -> f32
where
    f32: cpal::FromSample<T>,
{
    data.chunks_exact(channels)
        .map(|frame| frame[channel].to_sample::<f32>().abs())
        .fold(0., f32::max)
}
fn check_channels<T: Sample>(trace: &Trace, data: &[T], channels: usize, selected: usize, peak: f32)
where
    f32: cpal::FromSample<T>,
{
    let mut best = (0, 0.);
    if peak < 0.003 && channels > 1 {
        for (i, sample) in data.iter().enumerate() {
            let v = sample.to_sample::<f32>().abs();
            if v > best.1 && i % channels != selected {
                best = (i % channels + 1, v);
            }
        }
    }
    trace.levels(peak, best.0, best.1);
}
impl Preview {
    pub fn start(
        trace: Arc<Trace>,
        device: &cpal::Device,
        channel: usize,
        gain: bool,
        sensitivity: usize,
        tuning: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let peak = Arc::new(AtomicU32::new(0));
        let level = peak.clone();
        let err = trace.clone();
        let count = Arc::new(AtomicU32::new(0));
        let counter = count.clone();
        let pitch = Arc::new(AtomicU32::new(0));
        let reading = pitch.clone();
        let device = device.clone();
        let driver = Driver::spawn(trace.clone(), move || {
            let config = trace.check("preview.config", device.default_input_config())?;
            trace.input.configure(&config);
            let channels = config.channels() as usize;
            if channel >= channels {
                trace.fail("channel.invalid", None);
                return Err("Canale non disponibile".into());
            }
            let mut detector = Picking::new(config.sample_rate(), gain, sensitivity);
            let feed = if tuning {
                Some(crate::tuner::start(config.sample_rate(), reading)?)
            } else {
                None
            };
            let rate = config.sample_rate() as f64;
            let mut samples = [0.; 128];
            let mut index = 0;
            let mut frames = 0u64;
            let stats = trace.clone();
            let mic = trace.check(
                "input.build",
                native_stream!(
                    config.sample_format(),
                    T,
                    device.build_input_stream(
                        config.config(),
                        move |data: &[T], _| {
                            stats.input.block(data.len() / channels, stats.ms());
                            if stats.input.pending() {
                                let generation = stats.input.generation();
                                index = 0;
                                detector.reset_gap();
                                stats.input.resume(generation);
                            }
                            let peak = channel_peak(data, channels, channel);
                            check_channels(&stats, data, channels, channel, peak);
                            level.fetch_max(peak.to_bits(), Relaxed);
                            for frame in data.chunks_exact(channels) {
                                samples[index] = frame[channel].to_sample::<f32>();
                                index += 1;
                                if index == 128 {
                                    if let Some(tuner) = &feed {
                                        tuner.send(samples);
                                    } else if detector
                                        .detect(&samples, frames as f64 / rate)
                                        .is_some()
                                    {
                                        counter.fetch_add(1, Relaxed);
                                    }
                                    frames += 128;
                                    index = 0;
                                }
                            }
                        },
                        move |e| err.stream_error(&err.input, "preview.stream", e.kind()),
                        None,
                    )
                ),
            )?;
            Ok([mic])
        })?;
        Ok(Self {
            driver,
            count,
            pitch,
            peak,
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
fn guide_rests_in_the_pauses_and_stops_with_the_last_loop() {
    // Two bars of triplets twice, with a bar of rest in between.
    let plan = Arc::new(Plan::new(0, 100., Some(2), 1));
    let beat = 60. / plan.bpm;
    let off = Arc::default();
    let mut guide = metronome(plan.division, false, Some(&plan), &off);
    guide.guide_volume.store(80, Relaxed);
    let mut click = metronome(plan.division, false, Some(&plan), &off);
    click.click.store(80, Relaxed);
    let mut clicks = 0;
    for i in 0..30 * 3 {
        let now = i as f64 / 3. * beat + 1e-4;
        // Count-in, loop, pause, loop, then nothing.
        let expected = i < 36 || (48..72).contains(&i);
        assert_eq!(guide.sample(now, beat, |_| {}) != 0., expected, "{i}");
        // The click goes on in the pause and stops with the last loop.
        let sound = click.sample(now, beat, |k| clicks = k) != 0.;
        assert_eq!(sound, i % 3 == 0 && i < 72, "{i}");
    }
    assert_eq!(clicks, 24);
}

#[test]
fn melody_joins_the_click_and_guide_below_full_scale() {
    let plan = Arc::new(Plan::new(0, 100., Some(2), 1));
    let beat = 60. / plan.bpm;
    let volume = Arc::new(AtomicU32::new(100));
    let peaks = |level: u32| {
        let mut m = metronome(plan.division, false, Some(&plan), &volume);
        m.click.store(level, Relaxed);
        m.guide_volume.store(level, Relaxed);
        let mut slots = [0f32; 90];
        for n in 0..(30. * beat * 48000.) as usize {
            let now = n as f64 / 48000.;
            let slot = (now / beat * 3.) as usize;
            slots[slot] = slots[slot].max(m.sample(now, beat, |_| {}).abs());
        }
        slots
    };
    // Alone it plays the two loops, silent in the count-in, pause and end.
    for (i, top) in peaks(0).into_iter().enumerate() {
        let expected = (12..36).contains(&i) || (48..72).contains(&i);
        assert_eq!(top > 0.2, expected, "{i} {top}");
        assert!(expected || top == 0., "{i} {top}");
    }
    // With everything at full volume the limiter also covers the melody.
    let top = peaks(100).into_iter().fold(0., f32::max);
    assert!(top > 0.85 && top < 1., "{top}");
}

#[test]
fn integer_input_levels() {
    assert_eq!(channel_peak(&[0i16, -16384, 0, 0], 2, 1), 0.5);
    assert_eq!(channel_peak(&[i32::MIN, 0], 2, 0), 1.);
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use crate::{App, Preferences, M};
    #[test]
    fn continuous_survives_bar_16_and_freezes_score_on_stop() {
        let mut app = App::default();
        app.prefs = Preferences {
            continuous: true,
            bpm: 50.,
            pattern: 1,
            ..Default::default()
        };
        app.reset();
        let trace = Arc::new(Trace::new(&app.prefs, "exercise"));
        app.trace = trace.clone();
        let (tx, hits) = sync_channel(256);
        let clock = Arc::new(PlaybackClock::new());
        clock.anchor(38.867, 0.);
        app.session = Some(Session {
            driver: Driver {
                _stop: Some(std::sync::mpsc::channel().0),
                #[cfg(target_os = "linux")]
                _jack: None,
                ready: Arc::new(AtomicBool::new(true)),
                started: std::time::Instant::now(),
            },
            hits,
            elapsed: clock.clone(),
            peak: Default::default(),
            guide_volume: Default::default(),
            melody_volume: Default::default(),
            click_volume: Default::default(),
            latency: 0.,
            beat: 1.2,
        });

        clock.anchor(85., 0.);
        for i in 0..140 {
            tx.send(Event::Attack(i as f64 * 0.6)).unwrap();
        }
        app.poll();
        assert!(app.session.is_some() && app.rolling.first > 0);
        assert_eq!(app.engine.result()[0], 100.);
        app.toggle();
        assert!(app.done && app.session.is_none());
        assert_eq!(app.scored_notes(), 128);
        assert_eq!(app.engine.result()[0], 100.);
    }
    #[test]
    fn wasapi_50_bpm_resumes_and_scores_only_valid_eighths() {
        let mut app = App::default();
        app.prefs = Preferences {
            bpm: 50.,
            pattern: 1,
            ..Default::default()
        };
        app.reset();
        let trace = Arc::new(Trace::new(&app.prefs, "exercise"));
        app.trace = trace.clone();
        let (tx, hits) = sync_channel(256);
        let clock = Arc::new(PlaybackClock::new());
        clock.anchor(38.867, 0.);
        app.session = Some(Session {
            driver: Driver {
                _stop: Some(std::sync::mpsc::channel().0),
                #[cfg(target_os = "linux")]
                _jack: None,
                ready: Arc::new(AtomicBool::new(true)),
                started: std::time::Instant::now(),
            },
            hits,
            elapsed: clock.clone(),
            peak: Default::default(),
            guide_volume: Default::default(),
            melody_volume: Default::default(),
            click_volume: Default::default(),
            latency: 0.,
            beat: 1.2,
        });
        let mut timeline = Timeline::default();
        let flow = &trace.input;
        let signal = || trace.stream_error(flow, "input.stream", cpal::ErrorKind::Xrun);
        let mut block = |t| timeline.block(t, 0.010, true, flow, &trace, &tx);
        signal();
        assert!(block(-2.));
        app.poll();
        assert_eq!(app.engine.eligible(), 128);
        assert!(!block(34.05));
        signal();
        signal();
        app.poll();
        assert!(app.session.is_some() && trace.recovering());
        assert!(block(34.21));
        assert!(!block(34.22));
        app.poll();
        assert!(!trace.recovering() && !trace.failed());
        assert_eq!(app.engine.eligible(), 127);
        for i in 0..128 {
            tx.send(Event::Attack(i as f64 * 0.6)).unwrap();
        }
        app.poll();
        assert_eq!(app.engine.count(), 127);
        trace.stream_error(&trace.output, "output.stream", cpal::ErrorKind::Xrun);
        clock.anchor(82., 0.);
        app.poll();
        assert!(!app.done);
        let mut output = Timeline::default();
        output.block(60., 0.010, false, &trace.output, &trace, &tx);
        app.poll();
        assert!(app.done && app.session.is_none());
        assert_eq!(app.engine.result()[0], 100.);
        assert_eq!(app.engine.count(), 126);
        assert!(trace.report().contains("Excluded notes: 2"));
        assert_eq!(app.status, M::Results);
    }
    #[test]
    fn guided_exercise_scores_through_a_pause_and_ends() {
        let mut app = App::default();
        app.prefs = Preferences::default();
        app.prefs.practice.exercise = "cm7-single-note".into();
        app.prefs.practice.bpm = 120.;
        app.prefs.practice.loops = 2;
        app.prefs.practice.pause = 1;
        app.reset_practice();
        let p = app.practice_prefs();
        assert_eq!(
            (p.bpm, p.continuous, crate::PATTERNS[p.pattern].1),
            (120., false, 4)
        );
        let trace = Arc::new(Trace::new(&p, "guided"));
        app.trace = trace.clone();
        let (tx, hits) = sync_channel(256);
        let clock = Arc::new(PlaybackClock::new());
        app.practice.session = Some(Session {
            driver: Driver {
                _stop: Some(std::sync::mpsc::channel().0),
                #[cfg(target_os = "linux")]
                _jack: None,
                ready: Arc::new(AtomicBool::new(true)),
                started: std::time::Instant::now(),
            },
            hits,
            elapsed: clock.clone(),
            peak: Default::default(),
            guide_volume: Default::default(),
            melody_volume: Default::default(),
            click_volume: Default::default(),
            latency: 0.,
            beat: 0.5,
        });
        // The free exercise cannot start or change this one.
        assert!(app.practice.active() && !app.practice_blocked());
        app.choose_exercise(0);
        assert_eq!(app.practice.take.plan.exercise, 9);
        clock.anchor(1., 0.);
        app.poll();
        app.poll_practice();
        assert_eq!(app.practice.status, M::CountIn);
        // The first loop, the pause and half of the second loop.
        clock.anchor(2. + 4. + 2. + 2., 0.);
        for i in 0..64 {
            let t = i as f64 * 0.125;
            tx.send(Event::Attack(t)).unwrap();
            let verdict = if i == 5 {
                crate::pitch::Verdict::Wrong(62)
            } else {
                crate::pitch::Verdict::Right
            };
            tx.send(Event::Pitch(t, verdict)).unwrap();
        }
        app.poll_practice();
        assert_eq!(app.practice.status, M::Playing);
        let s = app.practice.take.total();
        assert_eq!((s.expected, s.on_time, s.missed, s.extra), (48, 48, 0, 0));
        assert_eq!((s.right, s.wrong), (47, 1));
        clock.anchor(2. + 10. + 0.3, 0.);
        app.poll_practice();
        assert!(app.practice.session.is_none() && !app.practice.active());
        assert_eq!(app.practice.status, M::Results);
        assert_eq!(app.practice.take.total().missed, 16);
        assert_eq!(app.practice.take.last_loop().unwrap().on_time, 16);
        // The free exercise is untouched.
        assert!(app.status == M::Ready && app.engine.count() == 0);
    }
    #[test]
    fn persistent_and_non_xrun_errors_are_fatal() {
        let t = Trace::new(&Preferences::default(), "exercise");
        t.stream_error(&t.input, "input.stream", cpal::ErrorKind::Xrun);

        assert!(t.recovering_at(t.ms() + 2001) && t.failed());
        let t = Trace::new(&Preferences::default(), "exercise");
        t.stream_error(
            &t.output,
            "output.stream",
            cpal::ErrorKind::DeviceNotAvailable,
        );
        assert!(t.failed());
    }
}

#[test]
fn silent_first_channel_suggests_second_without_switching() {
    let t = Trace::new(&crate::Preferences::default(), "preview");
    let data = [0i32, i32::MAX / 4, 0, 0];
    check_channels(&t, &data, 2, 0, channel_peak(&data, 2, 0));
    assert_eq!(t.alternate(), 2);
    check_channels(&t, &data, 2, 1, channel_peak(&data, 2, 1));
    assert_eq!(t.alternate(), 0);
    assert!(outputs(true).is_empty());
}
