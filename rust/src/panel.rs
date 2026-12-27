//! A sheet on the existing game window. Only decoded pixels leave this module.
use crate::wardrobe::Skin;
use block2::RcBlock;
use objc2_app_kit::{NSApplication, NSModalResponseOK, NSOpenPanel};
use objc2_foundation::{MainThreadMarker, NSArray, ns_string};
use objc2_uniform_type_identifiers::UTType;
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::mpsc::Sender,
};

type Reply = Sender<io::Result<Option<Skin>>>;

pub fn open(reply: Reply, decode: fn(&[u8]) -> Option<Skin>, retry: bool) -> io::Result<()> {
    let main = MainThreadMarker::new().ok_or_else(|| io::Error::other("not on the UI thread"))?;
    let app = NSApplication::sharedApplication(main);
    let window = app.keyWindow().or_else(|| app.mainWindow())
        .filter(|w| w.attachedSheet().is_none())
        .ok_or_else(|| io::Error::other("no available game window"))?;
    let png = UTType::typeWithIdentifier(ns_string!("public.png"))
        .ok_or_else(|| io::Error::other("missing PNG content type"))?;
    let panel = NSOpenPanel::openPanel(main);
    panel.setAllowedContentTypes(&NSArray::from_retained_slice(&[png]));
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    if retry {
        panel.setMessage(Some(ns_string!("PNG · 64×64 / 64×32 · ≤ 2 MiB")));
    }
    let selection = panel.clone();
    let complete = RcBlock::new(move |response: isize| {
        if response != NSModalResponseOK {
            let _ = reply.send(Ok(None));
            return;
        }
        let Some(path) = selection.URL().and_then(|url| url.to_file_path()) else {
            let _ = reply.send(Err(io::ErrorKind::InvalidInput.into()));
            return;
        };
        // File providers can download the selected image on first read.
        let tx = reply.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("MCUI skin import".into())
            .spawn(move || {
                let _ = tx.send(read_png(&path).and_then(|png| {
                    decode(&png).map(Some).ok_or(io::ErrorKind::InvalidData.into())
                }));
            })
        {
            let _ = reply.send(Err(error));
        }
    });
    panel.beginSheetModalForWindow_completionHandler(&window, &complete);
    Ok(())
}

fn read_png(path: &Path) -> io::Result<Vec<u8>> {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let info = path.symlink_metadata()?;
    if !info.is_file() || !(33..=LIMIT).contains(&info.len()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut png = Vec::with_capacity(info.len() as usize);
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut png)?;
    if png.len() as u64 != info.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // The game's decoder reads only the first frame. Keep rejecting animations.
    let mut chunks = &png[8..];
    while chunks.len() >= 12 {
        let size = u32::from_be_bytes(chunks[..4].try_into().unwrap()) as usize;
        if size > chunks.len() - 12 || &chunks[4..8] == b"acTL" {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if &chunks[4..8] == b"IEND" {
            return Ok(png);
        }
        chunks = &chunks[12 + size..];
    }
    Err(io::ErrorKind::InvalidData.into())
}
