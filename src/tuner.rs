//! Monophonic YIN estimate on a worker thread. Drop blocks on overload.
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    mpsc::{sync_channel, SyncSender},
    Arc,
};
pub struct Feed(SyncSender<[f32; 128]>);
impl Feed {
    pub fn send(&self, data: [f32; 128]) {
        let _ = self.0.try_send(data);
    }
}
pub fn start(rate: u32, reading: Arc<AtomicU32>) -> std::io::Result<Feed> {
    let (tx, rx) = sync_channel::<[f32; 128]>(96);
    std::thread::Builder::new()
        .name("tuner".into())
        .spawn(move || {
            let stride = (rate / 12000).max(1) as usize;
            let r = rate as f64 / stride as f64;
            let mut window = Vec::with_capacity((r * 0.1) as usize);
            let mut sum = 0.;
            let mut count = 0;
            let mut last = 0.;
            while let Ok(block) = rx.recv() {
                for x in block {
                    sum += x;
                    count += 1;
                    if count == stride {
                        window.push(sum / stride as f32);
                        sum = 0.;
                        count = 0;
                    }
                }
                if window.len() >= (r * 0.085) as usize {
                    let hz = pitch(&window, r).unwrap_or(0.);
                    last = if hz > 0. && (last / hz - 1.0_f64).abs() < 0.02 {
                        last * 0.55 + hz * 0.45
                    } else {
                        hz
                    };
                    reading.store((last as f32).to_bits(), Relaxed);
                    window.drain(..(r * 0.035) as usize);
                }
            }
        })?;
    Ok(Feed(tx))
}
/// YIN: how much the signal differs from itself at each lag, relative to the
/// mean of the shorter lags. None in silence.
pub fn normalized(x: &[f32], max: usize) -> Option<Vec<f32>> {
    let n = x.len().checked_sub(max + 1)?;
    if n == 0 || x[n / 2..].iter().map(|v| v * v).sum::<f32>() < 0.000001 * n as f32 {
        return None;
    }
    let mut diff = vec![1.; max + 2];
    let mut total = 0.;
    for lag in 1..=max + 1 {
        let d = x[..n]
            .iter()
            .zip(&x[lag..])
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>();
        total += d;
        if total > 0. {
            diff[lag] = d * lag as f32 / total;
        }
    }
    Some(diff)
}
/// The first period that repeats well, in samples, and what is left there.
pub fn period(diff: &[f32], min: usize) -> Option<(f64, f32)> {
    let max = diff.len() - 2;
    let mut k = min.max(2);
    while k <= max && diff[k] > 0.15 {
        k += 1
    }
    if k > max {
        return None;
    }
    while k < max && diff[k + 1] < diff[k] {
        k += 1
    }
    Some(minimum(diff, k))
}
/// The bottom of the curve around a lag usually falls between two samples.
pub fn minimum(diff: &[f32], k: usize) -> (f64, f32) {
    let (a, b, c) = (diff[k - 1], diff[k], diff[k + 1]);
    let offset = (0.5 * (a - c) / (a + c - 2. * b).max(1e-10)).clamp(-0.5, 0.5);
    let depth = (b - 0.25 * (a - c) * offset).max(0.);
    (k as f64 + offset as f64, depth)
}
fn pitch(x: &[f32], rate: f64) -> Option<f64> {
    let diff = normalized(x, (rate / 50.) as usize)?;
    let hz = rate / period(&diff, (rate / 1100.) as usize)?.0;
    (49.9..=1100.).contains(&hz).then_some(hz)
}
pub fn name(midi: i32) -> String {
    let name = [
        "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
    ][midi.rem_euclid(12) as usize];
    format!("{name}{}", midi.div_euclid(12) - 1)
}
pub fn note(hz: f64) -> (String, f64) {
    let midi = 69. + 12. * (hz / 440.).log2();
    let n = midi.round() as i32;
    (name(n), (midi - n as f64) * 100.)
}
#[test]
fn guitar_strings_and_cents() {
    for hz in [
        61.735, 82.407, 110., 146.832, 195.998, 246.942, 329.628, 440.,
    ] {
        for cents in [-23., 0., 18.] {
            let f = hz * 2f64.powf(cents / 1200.);
            let samples = (0..1024)
                .map(|i| {
                    let p = i as f64 * std::f64::consts::TAU * f / 12000.;
                    (0.25 * p.sin() + 0.13 * (p * 2.).sin() + 0.07 * (p * 3.).sin()) as f32
                })
                .collect::<Vec<_>>();
            let found = pitch(&samples, 12000.).unwrap();
            assert!((note(found).1 - cents).abs() < 2., "{hz}: {found}");
        }
    }
    assert_eq!(note(82.407).0, "E2");
    assert_eq!(note(440.).0, "A4");
    assert!(pitch(&[0.; 1024], 12000.).is_none());
}
