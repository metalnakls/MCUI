//! One bounded, atomic file per offline profile. No filenames or imported metadata.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub const LIMIT: usize = 22;
pub const SIZE: usize = 64 * 64 * 4;
const MAGIC: &[u8; 8] = b"MCUISKN1";
const MAX_LEN: usize = 11 + LIMIT * (SIZE + 1);

#[derive(Clone, Debug)]
pub struct Skin {
    pub pixels: Arc<[u8]>,
    pub slim: bool,
}
impl Skin {
    pub fn new(mut rgba: Vec<u8>, slim: bool) -> Option<Self> {
        if rgba.len() != SIZE {
            return None;
        }
        // Hidden RGB is not part of a skin's visible identity.
        for p in rgba.chunks_exact_mut(4) {
            if p[3] == 0 {
                p[..3].fill(0)
            }
        }
        Some(Self {
            pixels: rgba.into(),
            slim,
        })
    }
}
pub fn detect_slim(width: u32, height: u32, rgba: &[u8]) -> bool {
    // Classic arms fill the two extra columns in each arm's unfolded side.
    width == 64
        && height == 64
        && rgba.len() == SIZE
        && [(54, 20), (46, 52)].into_iter().all(|(x, y)| {
            (y..y + 12).all(|row| (x..x + 2).all(|col| rgba[4 * (64 * row + col) + 3] == 0))
        })
}

#[derive(Default, Clone)]
pub struct History {
    pub model: u8,
    recent: Vec<Skin>,
    // A gesture promotes the picked skin without reordering the ongoing cycle.
    ring: Vec<Skin>,
    cursor: Option<usize>,
}
impl History {
    pub fn selected(&self) -> Option<&Skin> {
        self.cursor.map(|i| &self.ring[i])
    }
    pub fn len(&self) -> usize {
        self.recent.len()
    }
    pub fn is_empty(&self) -> bool {
        self.recent.is_empty()
    }
    pub fn select(&mut self, skin: Skin) {
        self.promote(skin);
        self.ring.clone_from(&self.recent);
        self.cursor = Some(0);
    }
    fn promote(&mut self, mut skin: Skin) {
        if let Some(i) = self.recent.iter().position(|s| s.pixels == skin.pixels) {
            skin.pixels = self.recent.remove(i).pixels;
        }
        self.recent.insert(0, skin);
        self.recent.truncate(LIMIT);
    }
    pub fn step(&mut self, dir: isize) -> bool {
        let n = self.ring.len();
        if n == 0 {
            return false;
        }
        let next = match self.cursor {
            Some(i) => (i as isize + dir).rem_euclid(n as isize) as usize,
            None => {
                if dir < 0 {
                    n - 1
                } else {
                    0
                }
            }
        };
        if self.cursor == Some(next) {
            return false;
        }
        self.cursor = Some(next);
        self.promote(self.ring[next].clone());
        true
    }
    pub fn reset(&mut self) {
        self.ring.clone_from(&self.recent);
        self.cursor = None;
    }
    pub fn read(path: &Path) -> io::Result<Self> {
        let info = fs::symlink_metadata(path)?;
        if !info.is_file() || info.len() > MAX_LEN as u64 {
            return Err(invalid());
        }
        let bytes = fs::read(path)?;
        Self::decode(&bytes)
    }
    fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() < 11
            || &bytes[..8] != MAGIC
            || bytes[8] as usize > LIMIT
            || bytes[9] > 1
            || (bytes[9] == 1 && bytes[8] == 0)
            || bytes[10] > 2
            || bytes.len() != 11 + bytes[8] as usize * (SIZE + 1)
        {
            return Err(invalid());
        }
        let mut result = Self {
            model: bytes[10],
            ..Self::default()
        };
        for item in bytes[11..].chunks_exact(1 + SIZE).rev() {
            if item[0] > 1 {
                return Err(invalid());
            }
            let skin = Skin::new(item[1..].to_vec(), item[0] == 1).ok_or_else(invalid)?;
            result.promote(skin);
        }
        result.ring.clone_from(&result.recent);
        result.cursor = (bytes[9] == 1).then_some(0);
        Ok(result)
    }
    fn write_to(&self, mut file: impl Write) -> io::Result<()> {
        file.write_all(MAGIC)?;
        file.write_all(&[
            self.recent.len() as u8,
            self.cursor.is_some() as u8,
            self.model,
        ])?;
        for skin in &self.recent {
            file.write_all(&[skin.slim as u8])?;
            file.write_all(&skin.pixels)?;
        }
        Ok(())
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().ok_or_else(invalid)?;
        fs::create_dir_all(dir)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        let res = self
            .write_to(&mut file)
            .and_then(|_| file.flush())
            .and_then(|_| fs::rename(&tmp, path));
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        res
    }
}
pub fn profile(name: &str) -> Option<PathBuf> {
    if !(1..=16).contains(&name.len())
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return None;
    }
    Some(Path::new("appearance/skins").join(format!("{}.bin", name.to_ascii_lowercase())))
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid MCUI skin history")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn make(i: u8) -> Skin {
        let mut buf = vec![255; SIZE];
        buf[0] = i;
        Skin::new(buf, false).unwrap()
    }
    #[test]
    fn renamed_png_reuses_pixels_and_changes_model() {
        let mut h = History::default();
        let prior = make(3);
        h.select(prior.clone());
        h.select(make(4));
        h.select(Skin::new(prior.pixels.to_vec(), true).unwrap());
        assert_eq!(h.len(), 2);
        let pick = h.selected().unwrap();
        assert!(pick.slim && Arc::ptr_eq(&pick.pixels, &prior.pixels));
        h.model = 2;
        let mut bytes = Vec::new();
        h.write_to(&mut bytes).unwrap();
        let loaded = History::decode(&bytes).unwrap();
        assert!(loaded.selected().unwrap().slim);
        assert_eq!(loaded.selected().unwrap().pixels[0], 3);
    }
    #[test]
    fn mru_retains_22_and_cycle_does_not_bounce() {
        let mut h = History::default();
        for i in 0..22 {
            h.select(make(i))
        }
        h.select(make(0));
        h.select(make(22));
        assert_eq!(h.len(), 22);
        assert!(!h.recent.iter().any(|s| s.pixels[0] == 1));
        for id in [0, 21, 20, 19] {
            assert!(h.step(1));
            assert_eq!(h.selected().unwrap().pixels[0], id)
        }
        h.step(-1);
        assert_eq!(h.selected().unwrap().pixels[0], 20);
        h.model = 2;
        let mut bytes = Vec::new();
        h.write_to(&mut bytes).unwrap();
        assert_eq!(bytes.len(), MAX_LEN);
        let mut loaded = History::decode(&bytes).unwrap();
        assert_eq!(loaded.selected().unwrap().pixels[0], 20);
        assert_eq!(loaded.model, 2);
        assert_eq!(loaded.recent[1].pixels[0], 19);
        loaded.reset();
        assert!(loaded.selected().is_none());
        assert!(loaded.step(1));
        assert_eq!(loaded.selected().unwrap().pixels[0], 20);
        assert!(History::decode(&bytes[..bytes.len() - 1]).is_err());
        assert!(profile("../user").is_none());
    }
    #[test]
    fn slim_probe_and_legacy() {
        let mut buf = vec![0; SIZE];
        assert!(detect_slim(64, 64, &buf));
        buf[(20 * 64 + 54) * 4 + 3] = 255;
        assert!(!detect_slim(64, 64, &buf));
        assert!(!detect_slim(64, 32, &buf));
    }
}
