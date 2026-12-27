//! The cached selection is available from the first title frame through world joins.
use horizon_client::{
    hud::{HudAtlas, HudBatch, rgba},
    title::{Mode, Title},
    widgets,
};
use mod_mcui::{
    layout::Layout,
    mannequin,
    wardrobe::{History, Skin},
};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock, mpsc},
    time::{Duration, Instant},
};
use winit::event::{ElementState, MouseButton, WindowEvent};

struct Wardrobe {
    file: Option<PathBuf>,
    history: History,
    picker: Option<mpsc::Receiver<std::io::Result<Option<Skin>>>>,
    last: Instant,
    lift: f32,
    swipe: f32,
    scroll_time: Option<Instant>,
    latched: bool,
}
fn decode(png: &[u8]) -> Option<Skin> {
    if png.len() < 33
        || png.len() > 2 * 1024 * 1024
        || !png.starts_with(b"\x89PNG\r\n\x1a\n")
        || png[16..20] != 64u32.to_be_bytes()
        || !matches!(&png[20..24], [0, 0, 0, 32 | 64])
    {
        return None;
    }
    let (w, h, buf) = horizon_client::hud::decode_bytes(png).ok()?;
    let slim = mod_mcui::wardrobe::detect_slim(w, h, &buf);
    Skin::new(
        horizon_client::skins::process_legacy_skin(w, h, &buf)?,
        slim,
    )
}
fn legacy(path: &Path, slim: bool) -> Option<Skin> {
    let info = std::fs::symlink_metadata(path).ok()?;
    if !info.is_file() || info.len() > 2 * 1024 * 1024 {
        return None;
    }
    let mut skin = decode(&std::fs::read(path).ok()?)?;
    skin.slim = slim;
    Some(skin)
}
fn state() -> std::sync::MutexGuard<'static, Wardrobe> {
    static STORE: OnceLock<Mutex<Wardrobe>> = OnceLock::new();
    STORE
        .get_or_init(|| {
            let name = std::env::var("MCR_SKIN_PROFILE").unwrap_or_default();
            let file = mod_mcui::wardrobe::profile(&name);
            let mut history = History::default();
            if let Some(ref path) = file {
                match History::read(path) {
                    Ok(bank) => history = bank,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        let model = std::fs::read_to_string("skin-model.txt").unwrap_or_default();
                        let cached = Path::new("cache/player-skins").join(&name);
                        if let Some(skin) = legacy(Path::new("skin.png"), model.trim() == "slim")
                            .or_else(|| {
                                legacy(
                                    &cached.with_extension("png"),
                                    cached.with_extension("slim").is_file(),
                                )
                            })
                        {
                            history.select(skin);
                            if let Err(e) = history.save(path) {
                                log::warn!("MCUI import: {e}")
                            }
                        }
                    }
                    Err(e) => log::warn!("MCUI skin history: {e}"),
                }
            }
            Mutex::new(Wardrobe {
                file,
                history,
                picker: None,
                last: Instant::now(),
                lift: 0.,
                swipe: 0.,
                scroll_time: None,
                latched: false,
            })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
impl Wardrobe {
    fn commit(&mut self, edit: impl FnOnce(&mut History) -> bool) {
        let Some(ref path) = self.file else { return };
        let mut next = self.history.clone();
        if !edit(&mut next) {
            return;
        }
        match next.save(path) {
            Ok(()) => self.history = next,
            Err(e) => log::warn!("MCUI cannot save the skin selection: {e}"),
        }
    }
    fn poll(&mut self) {
        let Some(rx) = self.picker.as_ref() else {
            return;
        };
        let reply = rx.try_recv();
        if matches!(reply, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        self.picker = None;
        match reply {
            Ok(Ok(Some(skin))) => self.commit(|h| {
                h.select(skin);
                true
            }),
            Ok(Ok(None)) => {}
            _ => log::warn!("MCUI could not open the selected skin"),
        }
    }
    fn pick(&mut self) {
        if self.picker.is_some() || self.file.is_none() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let result = std::thread::Builder::new()
            .name("MCUI skin picker".into())
            .spawn(move || {
                let _ = tx.send(pick_png());
            });
        if result.is_ok() {
            self.picker = Some(rx)
        }
    }
}
fn pick_png() -> std::io::Result<Option<Skin>> {
    let bin = std::env::current_exe()?.with_file_name("Minecraft");
    if !bin.parent().is_some_and(|p| p.ends_with("Contents/MacOS")) {
        return Err(std::io::Error::other("missing launcher"));
    }
    let output = Command::new(bin)
        .arg("--pick-skin")
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other("picker failed"));
    }
    if output.stdout.is_empty() {
        return Ok(None);
    }
    decode(&output.stdout)
        .map(Some)
        .ok_or_else(|| std::io::Error::other("invalid PNG"))
}

pub fn current() -> Option<Skin> {
    let mut s = state();
    s.poll();
    let mut img = s.history.selected()?.clone();
    img.slim = match s.history.model {
        1 => false,
        2 => true,
        _ => img.slim,
    };
    Some(img)
}
fn inside(cursor: (f32, f32), size: (f32, f32)) -> bool {
    mannequin::bounds(Layout::new(size.0.ceil(), size.1.ceil()), size.1.ceil()).contains(cursor)
}
pub fn left(cursor: (f32, f32), size: (f32, f32)) -> bool {
    if !inside(cursor, size) {
        return false;
    }
    state().pick();
    true
}
pub fn right(event: &WindowEvent, title: Option<&Title>, cursor: (f32, f32), size: (f32, f32)) {
    if matches!(
        event,
        WindowEvent::MouseInput {
            state: ElementState::Pressed,
            button: MouseButton::Right,
            ..
        }
    ) && title.is_some_and(|t| matches!(t.mode, Mode::Main))
        && inside(cursor, size)
    {
        let mut s = state();
        if s.picker.is_none() {
            s.commit(|h| h.step(1))
        }
    }
}
pub fn scroll(cursor: (f32, f32), size: (f32, f32), delta: f32, precise: bool) -> bool {
    if !inside(cursor, size) {
        return false;
    }
    if !delta.is_finite() || delta == 0. {
        return true;
    }
    let mut s = state();
    if s.picker.is_some() {
        return true;
    }
    if precise {
        let now = Instant::now();
        if s.scroll_time
            .is_none_or(|t| now.duration_since(t) > Duration::from_millis(210))
        {
            s.swipe = 0.;
            s.latched = false;
        }
        s.scroll_time = Some(now);
        if s.latched {
            return true;
        }
        s.swipe += delta;
        if s.swipe.abs() < 0.52 {
            return true;
        }
        s.latched = true;
    }
    let amount = if precise { s.swipe } else { delta };
    s.commit(|h| h.step(if amount < 0. { 1 } else { -1 }));
    true
}
pub fn draw(atlas: &HudAtlas, batch: &mut HudBatch, cursor: (f32, f32), layout: Layout) {
    use horizon_client::font::Patch;
    let mut rect = mannequin::bounds(layout, batch.height.ceil());
    let hover = rect.contains(cursor);
    let image = current();
    let now = Instant::now();
    let mut s = state();
    let dt = now.duration_since(s.last).as_secs_f32().min(0.08);
    s.last = now;
    let target = if hover || s.picker.is_some() { 1. } else { 0. };
    s.lift += (target - s.lift) * (1. - (-17. * dt).exp());
    let lift = s.lift;
    drop(s);
    widgets::widget_cursor(hover, true);
    let (base, unit, slim) = if let Some(img) = image {
        // Use a 64px square in the top-right of the shared mod page.
        // The panorama occupies the bottom half. No game HUD is active.
        let Some(r) = atlas.sprites.get("horizon/modimage") else {
            return;
        };
        let width = atlas.width as f32;
        let height = atlas.height as f32;
        let x = (r.u1 * width).round() as u32 - 64;
        let y = (r.v0 * height).round() as u32;
        batch.patches.push(Patch {
            x,
            y,
            width: 64,
            height: 64,
            rgba: img.pixels.to_vec(),
        });
        (
            [x as f32 / width, y as f32 / height],
            [1. / width, 1. / height],
            img.slim,
        )
    } else {
        static DEFAULT: OnceLock<&'static str> = OnceLock::new();
        let key = *DEFAULT.get_or_init(|| {
            let name = std::fs::read_to_string("horizon-player.txt").unwrap_or_default();
            let player = name
                .lines()
                .find_map(|l| l.strip_prefix("name:"))
                .unwrap_or("Player");
            horizon_client::tab_list::default_skin(horizon_protocol::crypto::offline_uuid(player))
        });
        let Some(r) = atlas
            .sprites
            .get(key)
            .or_else(|| atlas.sprites.get("entity/player/wide/steve"))
        else {
            return;
        };
        (
            [r.u0, r.v0],
            [(r.u1 - r.u0) / 64., (r.v1 - r.v0) / 64.],
            key.contains("/slim/"),
        )
    };
    let cx = rect.x + rect.w * 0.5;
    let floor = rect.y + rect.h * 0.968;
    for i in 0..5 {
        let t = (i as f32 - 2.) / 2.5;
        let r = rect.h * (0.235 - 0.035 * lift) * (1. - t * t).sqrt();
        batch.fill(
            atlas,
            cx - r,
            floor + t * rect.h * 0.041,
            r * 2.,
            rect.h * 0.017,
            rgba(0, 0, 0, (75. - 32. * lift) as u8),
        );
    }
    rect.y -= rect.h * 0.058 * lift;
    let grow = 1. + 0.058 * lift;
    rect.y -= rect.h * (grow - 1.);
    rect.h *= grow;
    static START: OnceLock<Instant> = OnceLock::new();
    let seconds = START.get_or_init(Instant::now).elapsed().as_secs_f32();
    for f in mannequin::faces(rect, cursor, slim, seconds) {
        let uv =
            f.uv.map(|[u, v]| [base[0] + u * unit[0], base[1] + v * unit[1]]);
        batch.quad(f.xy, uv, rgba(f.light, f.light, f.light, 255));
    }
}

// Use the same geometry as the Skin Customization list. The five existing rows
// end with Show Armor and Main Hand. This button sits directly below Show Armor.
fn model_rect(size: (f32, f32)) -> [f32; 4] {
    let center = (size.0 / 2.).floor();
    if size.1 >= 215. {
        [center - 155., 37. + 5. * 25., 150., 20.]
    } else {
        // A short window scrolls the native list. Keep the model in the footer
        // outside the list and left of the centered Done button.
        [center - 155., size.1 - 28., 50., 20.]
    }
}
fn hit([x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> bool {
    (x..x + w).contains(&px) && (y..y + h).contains(&py)
}
pub fn draw_model(batch: &mut HudBatch, atlas: &HudAtlas, cursor: (f32, f32)) {
    use horizon_client::text::Text;
    let model = state().history.model;
    let key = ["mcui.model.auto", "mcui.model.classic", "mcui.model.slim"][usize::from(model)];
    let [x, y, w, h] = model_rect((batch.width, batch.height));
    let value = Text::translate(key, &[]);
    let label = if w < 100. {
        value
    } else {
        Text::option_name_value(Text::translate("mcui.setting.arm_model", &[]), value)
    };
    horizon_client::ui::button(
        batch,
        atlas,
        x,
        y,
        w,
        h,
        &label,
        true,
        hit([x, y, w, h], cursor),
    );
}
pub fn click_model(cursor: (f32, f32), size: (f32, f32), back: bool) {
    if hit(model_rect(size), cursor) {
        state().commit(|h| {
            h.model = (h.model + if back { 2 } else { 1 }) % 3;
            true
        })
    }
}
