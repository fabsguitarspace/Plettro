//! One shared JACK client for routing, preview and exercises.
use crate::{
    audio::{
        jack_stream::{Mode, Slot},
        Session,
    },
    diagnostics::Trace,
    Preferences,
};
use jack::{
    AudioIn, AudioOut, Client, ClientOptions, Control, LatencyType, Port, PortFlags, ProcessScope,
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    Arc,
};

pub type Links = [Vec<String>; 3];
pub const LOCAL: [&str; 3] = ["in", "out_L", "out_R"];

#[derive(Default)]
struct Events {
    dirty: AtomicBool,
    lost: AtomicBool,
}
struct Notifications(Arc<Events>, Arc<AtomicBool>);
impl jack::NotificationHandler for Notifications {
    unsafe fn shutdown(&mut self, _: jack::ClientStatus, _: &str) {
        self.0.lost.store(true, Relaxed);
    }
    fn xrun(&mut self, _: &Client) -> Control {
        self.1.store(true, Relaxed);
        Control::Continue
    }
    fn graph_reorder(&mut self, _: &Client) -> Control {
        self.0.dirty.store(true, Relaxed);
        Control::Continue
    }
    fn port_registration(&mut self, _: &Client, _: jack::PortId, _: bool) {
        self.0.dirty.store(true, Relaxed);
    }
}
struct Processor {
    input: Port<AudioIn>,
    left: Port<AudioOut>,
    right: Port<AudioOut>,
    slot: Slot,
}
impl jack::ProcessHandler for Processor {
    fn process(&mut self, _: &Client, scope: &ProcessScope) -> Control {
        let out = self.left.as_mut_slice(scope);
        self.slot
            .render(scope.last_frame_time(), self.input.as_slice(scope), out);
        self.right.as_mut_slice(scope).copy_from_slice(out);
        Control::Continue
    }
}

fn shared_client() -> Result<Client, String> {
    let open = || Client::new("Plettro", ClientOptions::NO_START_SERVER).map(|p| p.0);
    match open() {
        Ok(c) => return Ok(c),
        Err(jack::Error::LibraryError(e)) => return Err(e),
        Err(_) => {}
    }
    // Same desktop policy as FX-Kit: keep the user's JACK settings and
    // leave the shared server running when the application closes.
    let result = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.jackaudio.service",
            "--object-path",
            "/org/jackaudio/Controller",
            "--method",
            "org.jackaudio.JackControl.StartServer",
            "--timeout",
            "10",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    for _ in 0..50 {
        if let Ok(c) = open() {
            return Ok(c);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Err("JACK timeout".into())
}

// Match channels only within one JACK client and port family. A missing
// channel must never shift the following stereo pairs.
fn partner(name: &str) -> Option<(String, bool)> {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &name[stem.len()..];
    if !digits.is_empty() {
        let n = digits.parse::<u32>().ok()?;
        if n == 0 {
            return None;
        }
        let left = n % 2 == 1;
        let other = if left { n.checked_add(1)? } else { n - 1 };
        let width = if digits.starts_with('0') {
            digits.len()
        } else {
            0
        };
        return Some((format!("{stem}{other:0width$}"), left));
    }
    let boundary = name.rfind([':', '/', '_', ' ', '-'])? + 1;
    let (prefix, channel) = name.split_at(boundary);
    let (mate, left) = match channel {
        "FL" => ("FR", true),
        "FR" => ("FL", false),
        "L" => ("R", true),
        "R" => ("L", false),
        "left" => ("right", true),
        "right" => ("left", false),
        _ => return None,
    };
    Some((format!("{prefix}{mate}"), left))
}

fn group_ports(names: &[String], outputs: bool) -> Vec<Vec<String>> {
    let available = names.iter().collect::<std::collections::BTreeSet<_>>();
    names
        .iter()
        .filter_map(|name| {
            if outputs {
                if let Some((mate, left)) =
                    partner(name).filter(|(other, _)| available.contains(other))
                {
                    return left.then(|| vec![name.clone(), mate]);
                }
            }
            Some(vec![name.clone()])
        })
        .collect()
}

#[test]
fn stereo_pairs_preserve_channel_order_and_gaps() {
    let names = [
        "A:playback_1",
        "A:playback_3",
        "A:playback_4",
        "B:playback_2",
        "C:playback_FR",
        "C:playback_FL",
        "A:playback_10",
        "A:playback_9",
    ]
    .map(str::to_string);
    assert_eq!(
        group_ports(&names, true),
        vec![
            vec!["A:playback_1"],
            vec!["A:playback_3", "A:playback_4"],
            vec!["B:playback_2"],
            vec!["C:playback_FL", "C:playback_FR"],
            vec!["A:playback_9", "A:playback_10"]
        ]
    );
    assert_eq!(group_ports(&names, false).len(), names.len());
}

pub struct Router {
    active: jack::AsyncClient<Notifications, Processor>,
    events: Arc<Events>,
    slot: Slot,
    local: [String; 3],
    pub devices: crate::devices::Devices,
    live: [Vec<String>; 2],
    pub ports: [Vec<Vec<String>>; 2],
    pub links: Links,
    pub rate: u32,
    pub buffer: u32,
}
impl Router {
    pub fn open(saved: Links) -> Result<Self, Box<dyn std::error::Error>> {
        let client = shared_client()?;
        let local = LOCAL.map(|name| format!("{}:{name}", client.name()));
        let slot = Slot::default();
        let process = Processor {
            input: client.register_port(LOCAL[0], AudioIn::default())?,
            left: client.register_port(LOCAL[1], AudioOut::default())?,
            right: client.register_port(LOCAL[2], AudioOut::default())?,
            slot: slot.clone(),
        };
        let events = Arc::new(Events::default());
        let rate = client.sample_rate();
        let buffer = client.buffer_size();
        let active =
            client.activate_async(Notifications(events.clone(), slot.xrun.clone()), process)?;
        let mut router = Self {
            active,
            events,
            slot,
            local,
            rate,
            buffer,
            devices: crate::devices::Devices::new(),
            live: Default::default(),
            ports: Default::default(),
            links: Default::default(),
        };
        router.restore(&saved);
        Ok(router)
    }
    // Only restore ports that have just appeared. Never undo an external
    // disconnection while the peer is still present in the JACK graph.
    pub fn restore(&mut self, saved: &Links) {
        let old = std::mem::take(&mut self.live);
        self.read();
        let mut connected = false;
        for (i, names) in saved.iter().enumerate() {
            for name in names {
                let side = usize::from(i != 0);
                if !old[side].contains(name)
                    && self.live[side].contains(name)
                    && !self.links[i].contains(name)
                {
                    if let Err(e) = self.set(i, name, true) {
                        eprintln!("JACK {name}: {e}");
                    } else {
                        connected = true;
                    }
                }
            }
        }
        if connected {
            self.read();
        }
        self.update_devices(saved);
    }
    pub fn update_devices(&self, saved: &Links) {
        self.devices.update(&self.live, saved, self.rate);
    }
    pub fn available(&self, i: usize, peer: &str) -> bool {
        self.live[usize::from(i != 0)]
            .iter()
            .any(|name| name == peer)
    }
    pub fn summary(&self, i: usize) -> String {
        self.links[i]
            .iter()
            .map(|name| self.devices.catalogue.label(name))
            .collect::<Vec<_>>()
            .join(" + ")
    }
    pub fn lost(&self) -> bool {
        self.events.lost.load(Relaxed)
    }
    pub fn changed(&self) -> bool {
        self.devices.changed()
            || self.events.dirty.load(Relaxed)
            || self.rate != self.active.as_client().sample_rate()
            || self.buffer != self.active.as_client().buffer_size()
    }
    pub fn read(&mut self) {
        self.events.dirty.store(false, Relaxed);
        let c = self.active.as_client();
        self.rate = c.sample_rate();
        self.buffer = c.buffer_size();
        self.devices.poll();
        self.live = [PortFlags::IS_OUTPUT, PortFlags::IS_INPUT].map(|flags| {
            let mut ports = c.ports(None, Some("32 bit float mono audio"), flags);
            ports.retain(|p| !self.local.contains(p));
            ports.sort();
            ports
        });
        self.links = std::array::from_fn(|i| {
            c.port_by_name(&self.local[i])
                .map(|p| p.get_connections())
                .unwrap_or_default()
        });
        self.ports = std::array::from_fn(|side| {
            let hardware = &self.devices.catalogue.ports[side];
            let mut names = self.live[side].clone();
            names.extend(hardware.keys().cloned());
            names.sort();
            names.dedup();
            names.sort_by_cached_key(|name| {
                (
                    !hardware.contains_key(name),
                    self.devices.catalogue.label(name),
                )
            });
            group_ports(&names, side == 1)
        });
    }
    pub fn set(&self, i: usize, peer: &str, on: bool) -> Result<(), jack::Error> {
        let c = self.active.as_client();
        let local = self.local[i].as_str();
        let (src, dst) = if i == 0 { (peer, local) } else { (local, peer) };
        if on {
            c.connect_ports_by_name(src, dst)
        } else {
            c.disconnect_ports_by_name(src, dst)
        }
    }
    /// Identifies the connections, rate and buffer a calibration is valid for.
    pub fn route(&self) -> crate::calibration::Route {
        let name = |i: usize| {
            let mut ports = self.links[i].clone();
            ports.sort();
            ports.join(" + ")
        };
        crate::calibration::Route {
            devices: [
                format!("jack:{}", name(0)),
                format!("jack:{} | {}", name(1), name(2)),
            ],
            asio: false,
            channel: 1,
            rates: [self.rate; 2],
            buffers: [self.buffer; 2],
        }
    }
    pub fn start(
        &self,
        trace: Arc<Trace>,
        p: &Preferences,
        mode: Mode,
    ) -> std::io::Result<(Session, Arc<AtomicU32>, Arc<AtomicU32>)> {
        let c = self.active.as_client();
        let delay = |i: usize, mode| {
            c.port_by_name(&self.local[i])
                .map_or(0, |p| p.get_latency_range(mode).1)
        };
        let playback = delay(1, LatencyType::Playback).max(delay(2, LatencyType::Playback));
        Session::start_jack(
            trace,
            self.slot.clone(),
            p,
            mode,
            self.route(),
            delay(0, LatencyType::Capture),
            playback,
        )
    }
}
