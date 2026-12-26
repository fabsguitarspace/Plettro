use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub language: crate::i18n::Language,
    pub links: crate::routing::Links,
    pub bpm: f64,
    pub click_percent: u32,
    pub guide: bool,
    pub show_click: bool,
    pub show_guide: bool,
    pub guide_percent: u32,
    pub pattern: usize,
    pub sense: usize,
    pub gain: bool,
    pub offset: f64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Default::default(),
            links: Default::default(),
            bpm: 90.,
            click_percent: 70,
            guide: false,
            show_click: true,
            show_guide: true,
            guide_percent: 60,
            pattern: 1,
            sense: 1,
            gain: true,
            offset: 0.,
        }
    }
}
impl Preferences {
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
        p.bpm = p.bpm.clamp(40., 200.);
        p.click_percent = p.click_percent.min(100);
        p.guide_percent = p.guide_percent.clamp(1, 100);
        p.offset = p.offset.clamp(-200., 500.);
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
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart() {
        let path =
            std::env::temp_dir().join(format!("plettro-prefs-test-{}.json", std::process::id()));
        let p = Preferences {
            language: crate::i18n::Language::Ja,
            links: [vec!["PC:capture_1".into()], vec![], vec![]],
            bpm: 153.,
            click_percent: 0,
            guide: true,
            show_click: false,
            show_guide: true,
            guide_percent: 71,
            pattern: 4,
            sense: 2,
            gain: false,
            offset: -13.5,
        };
        p.write(&path).unwrap();
        let loaded = Preferences::read(&path);
        assert_eq!(loaded, p);
        fs::write(&path, br#"{"pattern":999,"sense":9,"bpm":135}"#).unwrap();
        assert_eq!(
            Preferences::read(&path),
            Preferences {
                bpm: 135.,
                ..Default::default()
            }
        );
        fs::write(&path, b"{").unwrap();
        assert_eq!(Preferences::read(&path), Preferences::default());
        fs::remove_file(path).unwrap();
    }
}
