use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub continuous: bool,
    pub hide_input: bool,
    pub hide_controls: bool,
    pub hide_history: bool,
    pub language: crate::i18n::Language,
    #[cfg(windows)]
    pub asio: bool,
    #[cfg(windows)]
    pub other_input: Option<String>,
    #[cfg(windows)]
    pub other_channel: usize,
    #[cfg(target_os = "linux")]
    pub jack: bool,
    #[cfg(target_os = "linux")]
    pub links: crate::routing::Links,
    pub output: Option<String>,
    pub input: Option<String>,
    pub channel: usize,
    pub bpm: f64,
    pub click_percent: u32,
    pub guide: bool,
    pub show_click: bool,
    pub show_guide: bool,
    pub guide_percent: u32,
    /// Play the notes of the guided exercises.
    pub melody: bool,
    pub melody_percent: u32,
    pub pattern: usize,
    pub sense: usize,
    pub gain: bool,
    pub profiles: Vec<crate::calibration::Profile>,
    pub automatic: bool,
    pub offset: f64,
    pub practice: Practice,
}
/// Settings of the guided exercises, apart from those of the free one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Practice {
    pub exercise: String,
    pub bpm: f64,
    pub loops: usize,
    pub endless: bool,
    /// One bar of rest after this many loops, 0 to go straight on.
    pub pause: usize,
}
impl Practice {
    pub const LOOPS: usize = 32;
    pub const PAUSE: usize = 16;
}
impl Default for Practice {
    fn default() -> Self {
        Self {
            exercise: crate::exercises::CATALOGUE[0].id.into(),
            bpm: 60.,
            loops: 4,
            endless: false,
            pause: 0,
        }
    }
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            continuous: false,
            hide_input: false,
            hide_controls: false,
            hide_history: false,
            language: Default::default(),
            #[cfg(windows)]
            asio: false,
            #[cfg(windows)]
            other_input: None,
            #[cfg(windows)]
            other_channel: 1,
            #[cfg(target_os = "linux")]
            jack: false,
            #[cfg(target_os = "linux")]
            links: Default::default(),
            output: None,
            input: None,
            channel: 1,
            bpm: 90.,
            click_percent: 70,
            guide: false,
            show_click: true,
            show_guide: true,
            guide_percent: 60,
            melody: true,
            melody_percent: 60,
            pattern: 1,
            sense: 1,
            gain: true,
            profiles: vec![],
            automatic: false,
            offset: 0.,
            practice: Default::default(),
        }
    }
}
impl Preferences {
    /// Volume of the notes of the guided exercises, 0 when they are off.
    pub fn melody_level(&self) -> u32 {
        if self.melody {
            self.melody_percent
        } else {
            0
        }
    }
    pub fn use_jack(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            return self.jack;
        }
        #[cfg(not(target_os = "linux"))]
        false
    }
    pub fn use_asio(&self) -> bool {
        #[cfg(all(windows, feature = "asio"))]
        return self.asio;
        #[cfg(not(all(windows, feature = "asio")))]
        false
    }
    #[cfg(windows)]
    pub fn set_asio(&mut self, asio: bool) {
        if self.asio != asio {
            self.asio = asio;
            std::mem::swap(&mut self.input, &mut self.other_input);
            std::mem::swap(&mut self.channel, &mut self.other_channel);
        }
    }
    #[cfg(windows)]
    fn path() -> io::Result<PathBuf> {
        let home = std::env::var_os("APPDATA").ok_or_else(|| io::Error::other("APPDATA"))?;
        Ok(PathBuf::from(home).join("Plettro/preferences.json"))
    }
    #[cfg(target_os = "macos")]
    fn path() -> io::Result<PathBuf> {
        let home = std::env::var_os("HOME").ok_or_else(|| io::Error::other("HOME assente"))?;
        Ok(PathBuf::from(home).join("Library/Application Support/Plettro/preferences.json"))
    }
    #[cfg(target_os = "linux")]
    fn path() -> io::Result<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or_else(|| io::Error::other("XDG_CONFIG_HOME / HOME"))?;
        Ok(base.join("plettro/preferences.json"))
    }
    pub fn load() -> Self {
        Self::path().map(|p| Self::read(&p)).unwrap_or_default()
    }
    fn read(path: &Path) -> Self {
        let mut p: Self = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        #[cfg(windows)]
        {
            p.other_channel = p.other_channel.max(1);
            if !cfg!(feature = "asio") {
                p.set_asio(false);
            }
        }
        p.channel = p.channel.max(1);
        p.bpm = p.bpm.clamp(40., 200.);
        p.click_percent = p.click_percent.min(100);
        p.guide_percent = p.guide_percent.clamp(1, 100);
        p.melody_percent = p.melody_percent.clamp(1, 100);
        p.offset = p.offset.clamp(-200., 500.);
        let q = &mut p.practice;
        q.bpm = q.bpm.clamp(40., 200.);
        q.loops = q.loops.clamp(1, Practice::LOOPS);
        q.pause = q.pause.min(Practice::PAUSE);
        if p.pattern >= super::PATTERNS.len() {
            p.pattern = Self::default().pattern;
        }
        if p.sense > 2 {
            p.sense = Self::default().sense;
        }
        p
    }
    pub fn save(&self) -> io::Result<()> {
        self.write(&Self::path()?)
    }
    fn write(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp, path)
    }
    pub fn select<T>(&mut self, devices: &[(String, T)]) -> usize {
        if self.input.is_none() {
            self.input = devices.first().map(|d| d.0.clone());
        }
        devices
            .iter()
            .position(|(name, _)| Some(name) == self.input.as_ref())
            .unwrap_or(usize::MAX)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart() {
        let path =
            std::env::temp_dir().join(format!("plettro-prefs-test-{}.json", std::process::id()));
        let p = Preferences {
            continuous: true,
            hide_input: true,
            hide_controls: true,
            hide_history: true,
            language: crate::i18n::Language::Ja,
            output: Some("usb:out".into()),
            input: Some("Scarlett 2i2 USB".into()),
            channel: 2,
            bpm: 153.,
            click_percent: 0,
            guide: true,
            show_click: false,
            show_guide: true,
            guide_percent: 71,
            melody: false,
            melody_percent: 37,
            pattern: 4,
            sense: 2,
            gain: false,
            profiles: vec![crate::calibration::Profile {
                route: crate::calibration::Route {
                    devices: ["in".into(), "out".into()],
                    asio: false,
                    channel: 2,
                    rates: [48000; 2],
                    buffers: [512; 2],
                },
                ms: 12.34,
                acoustic: false,
            }],
            automatic: true,
            offset: -13.5,
            practice: Practice {
                exercise: "cm7-single-note".into(),
                bpm: 72.,
                loops: 7,
                endless: true,
                pause: 3,
            },
            ..Default::default()
        };
        p.write(&path).unwrap();
        let mut loaded = Preferences::read(&path);
        assert_eq!(loaded, p);
        let mut devices = vec![("Live".into(), ())];
        assert_eq!(loaded.select(&devices), usize::MAX);
        devices.push(("Scarlett 2i2 USB".into(), ()));
        assert_eq!(loaded.select(&devices), 1);
        assert_eq!(loaded.channel, 2);
        fs::write(
            &path,
            br#"{"pattern":999,"sense":9,"bpm":135,"practice":{"bpm":999,"loops":0,"pause":99}}"#,
        )
        .unwrap();
        assert_eq!(
            Preferences::read(&path),
            Preferences {
                bpm: 135.,
                practice: Practice {
                    bpm: 200.,
                    loops: 1,
                    pause: 16,
                    ..Default::default()
                },
                ..Default::default()
            }
        );
        fs::write(&path, b"{").unwrap();
        assert_eq!(Preferences::read(&path), Preferences::default());
        fs::remove_file(path).unwrap();
    }
}

#[cfg(all(test, windows, feature = "asio"))]
#[test]
fn remember_driver_channels() {
    let mut p = Preferences {
        input: Some("Mic".into()),
        channel: 2,
        ..Default::default()
    };
    p.set_asio(true);
    assert_eq!(p.channel, 1);
    assert!(p.input.is_none());
    p.input = Some("Guitar".into());
    p.channel = 4;
    let mut p: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert!(p.use_asio());
    p.set_asio(false);
    assert_eq!((p.input.as_deref(), p.channel), (Some("Mic"), 2));
    p.set_asio(true);
    assert_eq!((p.input.as_deref(), p.channel), (Some("Guitar"), 4));
}
