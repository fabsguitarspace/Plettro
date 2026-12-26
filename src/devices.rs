//! Linux hardware catalogue. Audio flows exclusively through JACK. Discovery and
//! the lifetime of on-demand Zita clients stay off the UI and audio threads.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::{Child, Command},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Device {
    id: String,
    dev: u32,
    capture: bool,
    title: String,
    channels: u32,
    rate: u32,
    status: std::path::PathBuf,
}
impl Device {
    fn client(&self) -> String {
        let mut name = self.id.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        if self.dev != 0 {
            name += &format!("_{}", self.dev);
        }
        name + if self.capture { "_in" } else { "_out" }
    }
    fn port(&self, ch: u32) -> String {
        let direction = if self.capture { "capture" } else { "playback" };
        format!("{}:{direction}_{ch}", self.client())
    }
    fn start(&self) -> std::io::Result<Bridge> {
        // Do not orphan the bridge if the process exits before the worker.
        Command::new("setpriv")
            .args([
                "--pdeathsig",
                "TERM",
                "--",
                if self.capture { "zita-a2j" } else { "zita-j2a" },
            ])
            .args([
                "-d",
                &format!("hw:CARD={},DEV={}", self.id, self.dev),
                "-r",
                &self.rate.to_string(),
                "-p",
                "256",
                "-n",
                if self.dev == 0 { "2" } else { "4" },
                "-c",
                &self.channels.to_string(),
                "-j",
                &self.client(),
            ])
            .spawn()
            .map(Bridge)
    }
}
struct Bridge(Child);
impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn eld_name(values: &str) -> Option<String> {
    let bytes = values
        .lines()
        .find_map(|l| l.trim().strip_prefix(": values="))?
        .split(',')
        .map(|s| u8::from_str_radix(s.trim().strip_prefix("0x")?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    let len = usize::from(bytes.get(4)? & 31);
    let name = String::from_utf8_lossy(bytes.get(20..20 + len)?)
        .trim()
        .to_owned();
    (!name.is_empty()).then_some(name)
}
fn monitor(card: &str, dev: u32) -> Option<String> {
    // Read the monitor metadata for this exact PCM, never infer it from
    // the order of the connector files (DisplayPort can have several pins).
    let out = Command::new("amixer")
        .args([
            "-c",
            card,
            "cget",
            &format!("iface=PCM,name=ELD,device={dev}"),
        ])
        .output()
        .ok()?;
    eld_name(&String::from_utf8_lossy(&out.stdout))
}
fn usb_format(section: &str, rate: u32) -> Option<(u32, u32)> {
    let mut channels = None;
    let mut first = None;
    for line in section.lines().map(str::trim) {
        if let Some(s) = line.strip_prefix("Channels:") {
            channels = s.trim().parse::<u32>().ok();
        }
        if let Some(s) = line.strip_prefix("Rates:") {
            let n = channels.filter(|n| *n > 0)?;
            for hz in s
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|s| s.parse::<u32>().ok())
            {
                if hz == rate {
                    return Some((n, hz));
                }
                first.get_or_insert((n, hz));
            }
        }
    }
    first
}
fn jack_owner(path: &Path) -> bool {
    let Ok(status) = fs::read_to_string(path) else {
        return false;
    };
    let Some(pid) = status.lines().find_map(|l| {
        let (key, value) = l.split_once(':')?;
        (key.trim() == "owner_pid").then(|| value.trim().parse::<u32>().ok())?
    }) else {
        return false;
    };
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .is_ok_and(|comm| matches!(comm.trim(), "jackdbus" | "jackd"))
}
fn discover(root: &Path, rate: u32) -> (Vec<Device>, [Option<String>; 2]) {
    let mut system = [None, None];
    let mut found = Vec::new();
    for line in fs::read_to_string(root.join("cards"))
        .unwrap_or_default()
        .lines()
    {
        let Some((index, rest)) = line.split_once('[') else {
            continue;
        };
        let Some((id, rest)) = rest.split_once(']') else {
            continue;
        };
        let Some((_, product)) = rest.split_once(" - ") else {
            continue;
        };
        let card = index.trim();
        let dir = root.join(format!("card{card}"));
        let id = id.trim();
        let master = ["pcm0c", "pcm0p"].map(|pcm| {
            std::env::var_os("JACK_DEFAULT_SERVER").is_none()
                && jack_owner(&dir.join(pcm).join("sub0/status"))
        });
        for (i, owned) in master.iter().enumerate() {
            if *owned {
                system[i] = Some(product.trim().to_owned());
            }
        }
        if let Ok(stream) = fs::read_to_string(dir.join("stream0")) {
            for (capture, key, other, pcm) in [
                (true, "Capture:", "Playback:", "pcm0c"),
                (false, "Playback:", "Capture:", "pcm0p"),
            ] {
                if master[usize::from(!capture)] {
                    continue;
                }
                let Some((_, section)) = stream.split_once(key) else {
                    continue;
                };
                let Some((channels, rate)) =
                    usb_format(section.split(other).next().unwrap_or(""), rate)
                else {
                    continue;
                };
                found.push(Device {
                    id: id.into(),
                    dev: 0,
                    capture,
                    title: product.trim().into(),
                    rate,
                    channels,
                    status: dir.join(pcm).join("sub0/status"),
                });
            }
        } else {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let file = entry.file_name();
                let Some(dev) = file
                    .to_str()
                    .and_then(|s| s.strip_prefix("pcm")?.strip_suffix('p')?.parse().ok())
                else {
                    continue;
                };
                let info = fs::read_to_string(entry.path().join("info")).unwrap_or_default();
                if !info.contains("HDMI") {
                    continue;
                }
                let Some(title) = monitor(card, dev) else {
                    continue;
                };
                found.push(Device {
                    id: id.into(),
                    dev,
                    capture: false,
                    title,
                    rate: if rate == 44100 { rate } else { 48000 },
                    channels: 2,
                    status: entry.path().join("sub0/status"),
                });
            }
        }
    }
    found.sort_by_key(|d| (d.id.clone(), d.dev));
    let mut counts = BTreeMap::new();
    for d in &found {
        *counts.entry((d.title.clone(), d.capture)).or_insert(0) += 1;
    }
    let mut seen = BTreeMap::new();
    for d in &mut found {
        let k = (d.title.clone(), d.capture);
        if counts[&k] > 1 {
            let i = seen.entry(k).or_insert(0);
            *i += 1;
            d.title += &format!(" {i}");
        }
    }
    (found, system)
}

#[derive(Default, PartialEq, Clone)]
pub struct Catalogue {
    pub ports: [BTreeMap<String, String>; 2],
    system: [Option<String>; 2],
    pub failed: bool,
    pub pending: bool,
}
impl Catalogue {
    pub fn label(&self, port: &str) -> String {
        if let Some(name) = self.ports.iter().find_map(|p| p.get(port)) {
            return name.clone();
        }
        let Some((client, terminal)) = port.rsplit_once(':') else {
            return port.into();
        };
        let title = match client {
            "PC" | "PC_rec" => "Audio PC".to_owned(),
            "system" => self.system[usize::from(terminal.starts_with("playback"))]
                .clone()
                .unwrap_or_else(|| "JACK".to_owned()),
            name => name
                .trim_end_matches("_in")
                .trim_end_matches("_out")
                .replace('_', " "),
        };
        let detail = ["capture_", "playback_", "in_", "out_", "input_", "output_"]
            .iter()
            .find_map(|prefix| terminal.strip_prefix(prefix))
            .unwrap_or(terminal);
        format!("{title} · {detail}")
    }
}
#[derive(Default)]
struct Request {
    live: BTreeSet<String>,
    wanted: BTreeSet<String>,
    rate: u32,
}
pub struct Devices {
    tx: mpsc::Sender<Request>,
    rx: mpsc::Receiver<Catalogue>,
    updated: Arc<AtomicBool>,
    pub catalogue: Catalogue,
}
impl Devices {
    pub fn new() -> Self {
        let (tx, requests) = mpsc::channel::<Request>();
        let (results, rx) = mpsc::channel();
        let updated = Arc::new(AtomicBool::new(false));
        let flag = updated.clone();
        if !cfg!(test) {
            std::thread::spawn(move || {
                let mut owned = BTreeMap::<String, Bridge>::new();
                let mut retry = BTreeMap::<String, Instant>::new();
                let mut devices = Vec::new();
                let mut system = [None, None];
                let mut previous = Catalogue::default();
                let mut req = Request::default();
                let mut next = Instant::now();
                loop {
                    match requests.recv_timeout(Duration::from_secs(2)) {
                        Ok(r) => {
                            if r.rate != req.rate {
                                next = Instant::now();
                            }
                            req = r;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    if req.rate == 0 {
                        continue;
                    }
                    if Instant::now() >= next {
                        (devices, system) = discover(Path::new("/proc/asound"), req.rate);
                        next = Instant::now() + Duration::from_secs(4);
                    }
                    let mut state = Catalogue {
                        system: system.clone(),
                        ..Default::default()
                    };
                    let mut keep = BTreeSet::new();
                    for d in &devices {
                        let client = d.client();
                        let mut wanted = false;
                        for ch in 1..=d.channels {
                            let peer = d.port(ch);
                            wanted |= req.wanted.contains(&peer);
                            state.ports[usize::from(!d.capture)]
                                .insert(peer, format!("{} · {ch}", d.title));
                        }
                        if !wanted {
                            retry.remove(&client);
                            continue;
                        }
                        keep.insert(client.clone());
                        if owned
                            .get_mut(&client)
                            .is_some_and(|b| !matches!(b.0.try_wait(), Ok(None)))
                        {
                            owned.remove(&client);
                        }
                        if req.live.contains(&client) {
                            continue;
                        }
                        if owned.contains_key(&client) {
                            state.pending = true;
                            continue;
                        }
                        if retry.get(&client).is_some_and(|at| *at > Instant::now())
                            || !fs::read_to_string(&d.status).is_ok_and(|s| s.trim() == "closed")
                        {
                            state.failed = true;
                            continue;
                        }
                        retry.insert(client.clone(), Instant::now() + Duration::from_secs(15));
                        match d.start() {
                            Ok(child) => {
                                owned.insert(client, child);
                                state.pending = true;
                            }
                            Err(e) => {
                                eprintln!("Zita {client}: {e}");
                                state.failed = true;
                            }
                        }
                    }
                    owned.retain(|name, _| keep.contains(name));
                    if state != previous {
                        previous = state.clone();
                        if results.send(state).is_err() {
                            break;
                        }
                        flag.store(true, Relaxed);
                    }
                }
            });
        }
        Self {
            tx,
            rx,
            updated,
            catalogue: Default::default(),
        }
    }
    pub fn update(&self, live: &[Vec<String>; 2], wanted: &crate::routing::Links, rate: u32) {
        let live = live
            .iter()
            .flatten()
            .filter_map(|p| p.split_once(':').map(|(client, _)| client.to_string()))
            .collect();
        let _ = self.tx.send(Request {
            live,
            wanted: wanted.iter().flatten().cloned().collect(),
            rate,
        });
    }
    pub fn changed(&self) -> bool {
        self.updated.load(Relaxed)
    }
    pub fn poll(&mut self) {
        self.updated.store(false, Relaxed);
        for state in self.rx.try_iter() {
            self.catalogue = state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_and_labels() {
        assert_eq!(
            usb_format(
                "Channels: 1\nRates: 8000\nChannels: 2\nRates: 44100, 48000",
                48000
            ),
            Some((2, 48000))
        );
        assert_eq!(
            usb_format("Channels: 4\nRates: 44100", 48000),
            Some((4, 44100))
        );
        assert_eq!(
            Catalogue::default().label("PC_rec:playback_2"),
            "Audio PC · 2"
        );
        assert_eq!(eld_name(": values=0x00"), None);
    }
    #[test]
    #[ignore = "local hardware inventory"]
    fn list_devices() {
        let (devices, system) = discover(Path::new("/proc/asound"), 48000);
        println!("{system:?}");
        for d in devices {
            println!(
                "{} {} · {} ch @ {}",
                d.client(),
                d.title,
                d.channels,
                d.rate
            );
        }
    }
}
