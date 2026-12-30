use semver::Version;
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const PAGE: &str = "https://github.com/fabsguitarspace/Plettro/releases/latest";

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

fn compare(current: &str, data: &[u8]) -> Option<Option<Version>> {
    let r: Release = serde_json::from_slice(data).ok()?;
    let latest = Version::parse(r.tag_name.strip_prefix('v').unwrap_or(&r.tag_name)).ok()?;
    if r.draft || r.prerelease || !latest.pre.is_empty() {
        return None;
    }
    Some(
        latest
            .cmp_precedence(&Version::parse(current).ok()?)
            .is_gt()
            .then_some(latest),
    )
}

fn fetch() -> Option<Option<Version>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .max_redirects(0)
        .build()
        .into();
    let mut res = agent
        .get("https://api.github.com/repos/fabsguitarspace/Plettro/releases/latest")
        .header("User-Agent", "Plettro")
        .call()
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    compare(
        CURRENT,
        &res.body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_vec()
            .ok()?,
    )
}

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking(Receiver<Option<Option<Version>>>),
    Available(Version),
    Current,
    Failed,
}
impl State {
    pub fn checking(&self) -> bool {
        matches!(self, Self::Checking(_))
    }
    pub fn start(&mut self) {
        if self.checking() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        *self = Self::Checking(rx);
        let _ = std::thread::Builder::new()
            .name("updates".into())
            .spawn(move || {
                let _ = tx.send(fetch());
            });
    }
    pub fn poll(&mut self) {
        if let Self::Checking(rx) = self {
            *self = match rx.try_recv() {
                Ok(Some(Some(v))) => Self::Available(v),
                Ok(Some(None)) => Self::Current,
                Err(TryRecvError::Empty) => return,
                _ => Self::Failed,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_precedence() {
        let check = |current, tag| {
            compare(
                current,
                format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":false}}"#).as_bytes(),
            )
        };
        assert_eq!(
            check("0.2.9", "v0.2.10"),
            Some(Some(Version::new(0, 2, 10)))
        );
        assert_eq!(
            check("0.2.1-rc.2", "0.2.1"),
            Some(Some(Version::new(0, 2, 1)))
        );
        for tag in ["v0.2.1", "0.2.1+build", "v0.2.0"] {
            assert_eq!(check("0.2.1", tag), Some(None))
        }
        for tag in ["v1.0.0-beta", "nightly", "v1.2"] {
            assert_eq!(check("0.2.1", tag), None)
        }
        assert_eq!(compare(CURRENT, b"{}"), None);
    }
    #[test]
    #[ignore = "requires GitHub access"]
    fn github() {
        assert!(fetch().is_some());
    }
}
