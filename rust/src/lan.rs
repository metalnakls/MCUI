//! LAN consent is local to this profile and this save directory.
//! A copied, downloaded or recreated world must never inherit an opt-in.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preference {
    /// Zero asks Horizon to choose a free port on each launch.
    pub port: u16,
    pub force: bool,
}

impl Preference {
    fn parse(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace();
        if fields.next() != Some("lan-v1") {
            return None;
        }
        let port = fields.next()?.parse::<u16>().ok()?;
        let force = fields.next()?.parse::<bool>().ok()?;
        if fields.next().is_some() || (port != 0 && port < 1024) {
            return None;
        }
        Some(Self { port, force })
    }
}

pub fn path(data: &Path, folder: &str) -> io::Result<PathBuf> {
    if !matches!(
        Path::new(folder)
            .components()
            .collect::<Vec<_>>()
            .as_slice(),
        [std::path::Component::Normal(_)]
    ) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let meta = fs::metadata(Path::new("saves").join(folder))?;
    if !meta.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let created = meta
        .created()?
        .duration_since(UNIX_EPOCH)
        .map_err(|_| io::ErrorKind::InvalidData)?
        .as_nanos();
    #[cfg(unix)]
    let id = {
        use std::os::unix::fs::MetadataExt;
        meta.ino()
    };
    #[cfg(not(unix))]
    let id = 0_u64;
    Ok(data.join(format!("lan-{created:x}-{id:x}")))
}
pub fn read(path: &Path) -> Option<Preference> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 64 {
        return None;
    }
    Preference::parse(&fs::read_to_string(path).ok()?)
}
pub fn write(path: &Path, choice: Option<Preference>) -> io::Result<()> {
    let Some(value) = choice else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
    };
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = fs::File::create_new(&tmp)?;
    let result = writeln!(out, "lan-v1 {} {}", value.port, value.force)
        .and_then(|_| out.sync_all())
        .and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_valid_explicit_preferences_open() {
        assert_eq!(
            Preference::parse("lan-v1 0 true\n"),
            Some(Preference {
                port: 0,
                force: true
            })
        );
        assert_eq!(
            Preference::parse("lan-v1 25565 false"),
            Some(Preference {
                port: 25565,
                force: false
            })
        );
        for s in [
            "",
            "true",
            "lan-v1 80 true",
            "lan-v1 65536 true",
            "lan-v1 25565",
            "lan-v1 0 true extra",
            "lan-v2 0 true",
        ] {
            assert_eq!(Preference::parse(s), None);
        }
    }
}
