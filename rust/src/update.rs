//! File protocol with Minecraft's update worker. The game has no signing keys,
//! URLs, downloads or installers. A clean quit is acknowledged only after saving.
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Hidden,
    Checking,
    Available,
    Connecting,
    Downloading(u8),
    Verifying,
    Ready(String),
    Failed,
}

impl Phase {
    pub fn enabled(&self) -> bool {
        matches!(self, Self::Ready(_) | Self::Failed)
    }

    fn from_session(dir: &Path) -> Option<Self> {
        let path = dir.join("state.json");
        if !fs::symlink_metadata(&path).ok()?.is_file() {
            return None;
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(8193)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 8192 {
            return None;
        }
        Self::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let state: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        match state.get("phase")?.as_str()? {
            "checking" => Some(Self::Checking),
            "available" => Some(Self::Available),
            "current" => Some(Self::Hidden),
            "failed" => Some(Self::Failed),
            "downloading" => {
                let fraction = state.get("progress")?.as_f64()?;
                if !(0.0..=1.0).contains(&fraction) {
                    return None;
                }
                if fraction == 0.0 {
                    return Some(Self::Connecting);
                }
                Some(Self::Downloading((fraction * 100.0).floor() as u8))
            }
            "verifying" => Some(Self::Verifying),
            "ready" => {
                let version = state.get("version")?.as_str()?;
                let (major, minor) = version.split_once('.')?;
                let digits = |s: &str| {
                    !s.is_empty()
                        && s.len() <= 10
                        && s.bytes().all(|c| c.is_ascii_digit())
                        && (!s.starts_with('0') || s == "0")
                };
                (digits(major) && digits(minor)).then(|| Self::Ready(version.into()))
            }
            _ => None,
        }
    }
}

struct Session {
    dir: PathBuf,
    seen: Phase,
    read_at: Option<Instant>,
    pending: Option<String>,
}

impl Session {
    fn new(dir: PathBuf) -> Option<Self> {
        if !dir.is_absolute() || !fs::symlink_metadata(&dir).ok()?.is_dir() {
            return None;
        }
        Some(Self {
            dir,
            seen: Phase::Hidden,
            read_at: None,
            pending: None,
        })
    }

    fn current(&self) -> Phase {
        let phase = Phase::from_session(&self.dir).unwrap_or_default();
        // The worker still reports the old failure until it consumes the request.
        if phase == Phase::Failed && self.dir.join("retry").is_file() {
            Phase::Checking
        } else {
            phase
        }
    }

    fn status(&mut self, now: Instant) -> Phase {
        if self
            .read_at
            .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(250))
        {
            self.seen = self.current();
            self.read_at = Some(now);
        }
        self.seen.clone()
    }

    fn press(&mut self) -> bool {
        // Never reinterpret a click on "Retry" as permission to quit.
        let current = self.current();
        if self.seen != current {
            self.seen = current;
            return false;
        }
        match current {
            Phase::Ready(version) => {
                self.pending = Some(version);
                true
            }
            Phase::Failed => {
                if OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(self.dir.join("retry"))
                    .is_ok()
                {
                    self.seen = Phase::Checking;
                }
                false
            }
            _ => false,
        }
    }

    fn finish(&mut self, success: bool) -> std::io::Result<()> {
        let Some(version) = self.pending.take() else {
            return Ok(());
        };
        if !success || Phase::from_session(&self.dir) != Some(Phase::Ready(version.clone())) {
            return Ok(());
        }
        let tmp = self.dir.join("applying");
        let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        file.write_all(version.as_bytes())?;
        drop(file);
        fs::rename(tmp, self.dir.join("apply"))
    }
}

fn session<T: Default>(f: impl FnOnce(&mut Session) -> T) -> T {
    static SESSION: OnceLock<Option<Mutex<Session>>> = OnceLock::new();
    SESSION
        .get_or_init(|| Session::new(std::env::var_os("MCR_UPDATE_DIR")?.into()).map(Mutex::new))
        .as_ref()
        .and_then(|s| s.lock().ok())
        .map(|mut s| f(&mut s))
        .unwrap_or_default()
}

pub fn status() -> Phase {
    session(|s| s.status(Instant::now()))
}
pub fn press() -> bool {
    session(Session::press)
}
pub fn finish(success: bool) {
    session(|s| {
        if let Err(error) = s.finish(success) {
            eprintln!("MCUI could not acknowledge the update: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_state_distinguishes_waiting_from_data() {
        for (fraction, expected) in [
            ("0", Some(Phase::Connecting)),
            ("0.00001", Some(Phase::Downloading(0))),
            ("0.01", Some(Phase::Downloading(1))),
            ("0.255", Some(Phase::Downloading(25))),
            ("1", Some(Phase::Downloading(100))),
            ("-1", None),
            ("1.5", None),
            ("null", None),
        ] {
            let bytes = format!(r#"{{"phase":"downloading","progress":{fraction}}}"#);
            let phase = Phase::parse(bytes.as_bytes());
            assert_eq!(phase, expected);
            assert!(!phase.is_some_and(|p| p.enabled()));
        }
    }

    #[test]
    fn only_a_matching_click_and_successful_exit_acknowledge() {
        let dir = std::env::temp_dir().join(format!("mcui-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let write = |data: &str| fs::write(dir.join("state.json"), data).unwrap();
        let mut s = Session::new(dir.clone()).unwrap();
        let mut now = Instant::now();
        let mut tick = |s: &mut Session| {
            now += Duration::from_secs(1);
            s.status(now)
        };
        let apply = dir.join("apply");
        let ready = r#"{"phase":"ready","version":"3.1","progress":1}"#;
        for bad in [
            "{",
            r#"{"phase":"ready","version":"3.1.1"}"#,
            r#"{"phase":"ready","version":"../3.1"}"#,
        ] {
            write(bad);
            assert_eq!(tick(&mut s), Phase::Hidden);
            assert!(!s.press());
        }
        for (name, expected) in [
            ("checking", Phase::Checking),
            ("available", Phase::Available),
            ("verifying", Phase::Verifying),
            ("current", Phase::Hidden),
        ] {
            write(&format!(r#"{{"phase":"{name}"}}"#));
            assert_eq!(tick(&mut s), expected);
            assert!(!expected.enabled());
            assert!(!s.press());
            assert!(!apply.exists());
        }
        write(r#"{"phase":"downloading","progress":0.255}"#);
        assert_eq!(tick(&mut s), Phase::Downloading(25));
        assert!(!s.press());
        write(r#"{"phase":"failed"}"#);
        assert_eq!(tick(&mut s), Phase::Failed);
        assert!(!s.press());
        assert!(dir.join("retry").exists());
        assert_eq!(tick(&mut s), Phase::Checking);
        assert!(!s.press());
        fs::remove_file(dir.join("retry")).unwrap();
        write(r#"{"phase":"downloading","progress":0}"#);
        assert_eq!(tick(&mut s), Phase::Connecting);
        write(ready);
        assert!(!s.press());
        s.finish(true).unwrap();
        assert!(!apply.exists());
        assert!(s.press());
        s.finish(false).unwrap();
        s.finish(true).unwrap();
        assert!(!apply.exists());
        assert!(s.press());
        write(r#"{"phase":"ready","version":"3.2"}"#);
        s.finish(true).unwrap();
        assert!(!apply.exists());
        write(ready);
        assert!(s.press());
        s.finish(true).unwrap();
        assert_eq!(fs::read_to_string(apply).unwrap(), "3.1");
        fs::remove_dir_all(dir).unwrap();
    }
}
