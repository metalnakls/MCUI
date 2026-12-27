// SDK adapter injected into the client by the MCUI package. It uses Horizon's
// own scaled HUD, saved-server reader, world safety checks and navigation.
use horizon_client::{
    hud::{HudAtlas, HudBatch, rgba},
    lang::get_or as tr,
    multiplayer::{self, Screen},
    title::{self, Action, Button, MainMenu, MenuProvider, Mode, Title, Utility, WorldEntry},
    widgets::{self, Kind},
};
use horizon_protocol::servers::{self, ServerEntry};
use mod_mcui::{
    layout::*,
    update::{self, Phase},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};
use winit::keyboard::KeyCode;

// MainMenu::scroll receives an already-scaled vertical/list delta. For
// precise Mac input use Horizon's hotbar conversion on the original event.
// Keep line wheels, discrete scrolling and other screens on their normal path.
thread_local! {
    static TRACKPAD: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}
pub fn trackpad(
    event: &winit::event::WindowEvent,
    scale: impl FnOnce() -> f64,
    discrete: bool,
    sensitivity: f32,
) {
    use winit::event::{MouseScrollDelta, WindowEvent};
    TRACKPAD.set(None);
    if cfg!(target_os = "macos")
        && !discrete
        && let WindowEvent::MouseWheel {
            delta: MouseScrollDelta::PixelDelta(p),
            ..
        } = event
    {
        let (x, y) = horizon_client::mouse::macos_hotbar_pixel_scroll(p.x, p.y, scale());
        let axis = if x.abs() > y.abs() { x } else { y };
        TRACKPAD.set(Some(axis as f32 * sensitivity));
    }
}

pub fn provider() -> MenuProvider {
    MenuProvider {
        owner: "mcui",
        home: || Arc::new(Home::default()),
        utility,
        draw_utility: arrow,
        activate: update::press,
        finished: update::finish,
    }
}

fn percent_label(percent: u8) -> String {
    if percent == 0 {
        "<1%".into()
    } else {
        format!("{percent}%")
    }
}

fn utility() -> Option<Utility> {
    let phase = update::status();
    let label = match &phase {
        Phase::Hidden => return None,
        Phase::Checking => tr("mcui.check_update", "Checking"),
        Phase::Available => tr("mcui.available", "Update available"),
        Phase::Connecting => tr("mcui.connecting", "Connecting"),
        Phase::Downloading(percent) => format!("{} {}", tr("mcui.download", "Downloading"), percent_label(*percent)),
        Phase::Verifying => tr("mcui.verify", "Verifying update"),
        Phase::Ready(_) => tr("mcui.update", "update"),
        Phase::Failed => tr("mcui.retry", "Retry Update"),
    };
    Some(Utility {
        label,
        enabled: phase.enabled(),
    })
}

fn arrow(atlas: &HudAtlas, batch: &mut HudBatch, x: f32, y: f32) {
    // Pixel runs on a 13 by 14 grid. The tray doubles as a progress bar.
    let phase = update::status();
    let done = match phase {
        Phase::Connecting => 0.0,
        Phase::Downloading(p) => f32::from(p) / 100.0,
        _ => 1.0,
    };
    for shadow in [true, false] {
        let c = if shadow {
            rgba(22, 70, 14, 255)
        } else {
            rgba(112, 255, 80, 255)
        };
        let x = x + 4.0;
        let y = y + if shadow { 4.0 } else { 3.0 };
        batch.fill(atlas, x + 5.0, y, 3.0, 5.0, c);
        for i in 0..6 {
            let i = i as f32;
            batch.fill(atlas, x + 1.0 + i, y + 5.0 + i, 11.0 - 2.0 * i, 1.0, c);
        }
        batch.fill(atlas, x, y + 12.0, 2.0, 2.0, c);
        batch.fill(atlas, x + 11.0, y + 12.0, 2.0, 2.0, c);
        batch.fill(atlas, x, y + 13.0, 13.0, 1.0, rgba(22, 70, 14, 255));
        batch.fill(atlas, x, y + 13.0, (13.0 * done).round(), 1.0, c);
    }
}

#[derive(Default)]
struct Home(Mutex<State>);

#[derive(Default)]
struct Library {
    order: Vec<usize>,
    reports: Vec<ServerReport>,
    status: Option<mpsc::Receiver<(usize, ServerReport)>>,
    worlds: Vec<WorldEntry>,
    servers: Vec<ServerEntry>,
    lan: Option<horizon_client::lan::discovery::Scanner>,
    saved: usize,
    icons: Vec<Option<Arc<Vec<u8>>>>,
}

// Keep successful joins local to this player. The append-only records use
// a stable address fingerprint and never rewrite servers.dat.
pub(super) fn server_key(address: &str) -> u64 {
    address.trim().bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b.to_ascii_lowercase())).wrapping_mul(0x100000001b3)
    })
}
pub fn joined(address: &str) {
    use std::io::Write;
    if address.is_empty() {
        return;
    }
    let Ok(cwd) = std::env::current_dir() else {
        return;
    };
    let path = multiplayer::servers_file(&cwd.join("saves")).with_file_name("mcui-joins.txt");
    if path.is_symlink() {
        return;
    }
    let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{} {}", server_key(address), now.as_millis());
    }
}

#[derive(Clone, Default)]
struct ServerReport {
    message: String,
    population: String,
    sprite: String,
}
impl ServerReport {
    fn fetch(address: &str) -> Self {
        match horizon_client::net::ping(address, std::time::Duration::from_secs(5)) {
            Ok((json, ms)) => Self::reply(&json, ms),
            Err(_) => Self {
                sprite: "gui/sprites/server_list/unreachable".into(),
                ..Self::default()
            },
        }
    }
    fn reply(json: &serde_json::Value, ms: u128) -> Self {
        let text = horizon_client::component::to_text(&json["description"], &mut |s| {
            horizon_client::text::Text::literal(s)
        })
        .resolve_legacy()
        .plain();
        let count = &json["players"];
        let population = match (count["online"].as_u64(), count["max"].as_u64()) {
            (Some(n), Some(max)) => format!("{n}/{max}"),
            (Some(n), None) => n.to_string(),
            _ => String::new(),
        };
        let bars = match ms {
            0..150 => 5,
            150..300 => 4,
            300..600 => 3,
            600..1000 => 2,
            _ => 1,
        };
        Self {
            message: text.split_whitespace().collect::<Vec<_>>().join(" "),
            population,
            sprite: format!("gui/sprites/server_list/ping_{bars}"),
        }
    }
    fn badge(&self, atlas: &HudAtlas, batch: &mut HudBatch, right: f32, y: f32, width: f32) {
        if self.sprite.is_empty() {
            return;
        }
        let count = fit(atlas, &self.population, width - 20.);
        let span = if count.is_empty() {
            0.
        } else {
            HudBatch::text_width(atlas, &count) + 4.
        };
        batch.fill(
            atlas,
            right - span - 16.,
            y,
            span + 16.,
            12.,
            rgba(0, 0, 0, 156),
        );
        if !count.is_empty() {
            batch.text(atlas, &count, right - span - 13., y + 2., u32::MAX, false);
        }
        batch.sprite_scaled(atlas, &self.sprite, right - 13., y + 2., 10., 8., u32::MAX);
    }
}
impl Library {
    fn read(saves: PathBuf, file: PathBuf, online: bool) -> Self {
        let servers = servers::load(&file);
        let icons = servers
            .iter()
            .map(|s| {
                s.icon
                    .as_deref()
                    .and_then(horizon_client::skins::base64_decode)
                    .and_then(|png| multiplayer::icon_pixels(&png))
            })
            .collect();
        let worlds = title::list_worlds(&saves);
        let history =
            std::fs::read_to_string(file.with_file_name("mcui-joins.txt")).unwrap_or_default();
        let times: std::collections::HashMap<u64, u128> = history
            .lines()
            .filter_map(|l| {
                let (key, time) = l.split_once(' ')?;
                Some((key.parse().ok()?, time.parse().ok()?))
            })
            .collect();
        let mut order: Vec<_> = (0..worlds.len() + servers.len()).collect();
        order.sort_by_cached_key(|&i| {
            std::cmp::Reverse(if let Some(w) = worlds.get(i) {
                w.modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis()
            } else {
                *times
                    .get(&server_key(&servers[i - worlds.len()].ip))
                    .unwrap_or(&0)
            })
        });
        let reports = vec![ServerReport::default(); servers.len()];
        let status = if online && !servers.is_empty() {
            let (tx, rx) = mpsc::channel();
            let pending = Arc::new(Mutex::new(
                servers
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| servers::is_valid_address(&s.ip))
                    .map(|(i, s)| (i, s.ip.clone()))
                    .collect::<std::collections::VecDeque<_>>(),
            ));
            for _ in 0..servers.len().min(4) {
                let jobs = pending.clone();
                let tx = tx.clone();
                let _ = std::thread::Builder::new()
                    .name("MCUI status".into())
                    .spawn(move || {
                        loop {
                            let Some((i, ip)) =
                                jobs.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
                            else {
                                break;
                            };
                            if tx.send((i, ServerReport::fetch(&ip))).is_err() {
                                break;
                            }
                        }
                    });
            }
            Some(rx)
        } else {
            None
        };
        Self {
            order,
            reports,
            status,
            worlds,
            saved: servers.len(),
            lan: None,
            servers,
            icons,
        }
    }
}

#[derive(Default)]
struct State {
    library: Library,
    started: bool,
    loading: Option<mpsc::Receiver<Library>>,
    grid: Grid,
}
impl State {
    fn count(&self) -> usize {
        FIRST_ENTRY + self.library.order.len()
    }
    fn refresh(&mut self, title: &Title, layout: Layout) {
        self.grid.split.server_locked = !title.allows_multiplayer;
        self.grid.align(layout, self.count());
        if !self.started {
            let saves = title.saves.clone();
            let file = multiplayer::servers_file(&saves);
            let online = title.allows_multiplayer && title.skip_multiplayer_warning;
            let (send, receive) = mpsc::channel();
            self.started = true;
            self.loading = Some(receive);
            if std::thread::Builder::new()
                .name("MCUI worlds".into())
                .spawn(move || {
                    let _ = send.send(Library::read(saves, file, online));
                })
                .is_err()
            {
                self.loading = None;
                self.started = false;
            }
        }
        if let Some(rx) = &self.library.status {
            for (i, report) in rx.try_iter() {
                self.library.reports[i] = report;
            }
        }
        if self.loading.is_none() && self.started && title.allows_multiplayer && title.skip_multiplayer_warning {
            let library = &mut self.library;
            let scanner = library.lan.get_or_insert_with(horizon_client::lan::discovery::Scanner::start);
            for (_, game) in scanner.take_found() {
                let Some(endpoint) = game.join else { continue };
                let address = endpoint.to_string();
                if library.servers.iter().any(|entry| entry.ip == address) { continue; }
                let name: String = game.motd.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(64).collect();
                let label = if name.trim().is_empty() { "LAN" } else { name.trim() };
                let slot = lan_slot(library.order.len(), library.servers.len() - library.saved);
                library.order.insert(slot, library.worlds.len() + library.servers.len());
                if let Some(selected) = &mut self.grid.selected
                    && *selected >= FIRST_ENTRY + slot {
                    *selected += 1;
                }
                library.servers.push(ServerEntry::new(label, &address));
                library.icons.push(None);
                library.reports.push(ServerReport { message: "LAN".into(), ..Default::default() });
            }
        }
        let Some(receiver) = self.loading.as_ref() else {
            return;
        };
        let library = match receiver.try_recv() {
            Ok(data) => data,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.loading = None;
                return;
            }
        };
        let current = self
            .grid
            .selected
            .and_then(|slot| {
                let i = *self.library.order.get(slot.checked_sub(FIRST_ENTRY)?)?;
                if let Some(w) = self.library.worlds.get(i) {
                    library.worlds.iter().position(|new| new.folder == w.folder)
                } else {
                    let s = self.library.servers.get(i - self.library.worlds.len())?;
                    library
                        .servers
                        .iter()
                        .position(|new| new.ip == s.ip)
                        .map(|j| library.worlds.len() + j)
                }
            })
            .and_then(|index| library.order.iter().position(|&i| i == index))
            .map(|index| FIRST_ENTRY + index);
        self.loading = None;
        self.library = library;
        self.grid.open_home(current, self.count(), layout);
    }

    fn choice(&self) -> Option<Choice> {
        if self.loading.is_some() {
            return None;
        }
        let slot = self.grid.selected?;
        if slot == NEW_CARD {
            return match self.grid.split.choice {
                Creation::World => Some(Choice::Create),
                Creation::Server if !self.grid.split.server_locked => Some(Choice::Add),
                _ => None,
            };
        }
        let i = *self.library.order.get(slot - FIRST_ENTRY)?;
        if let Some(w) = self.library.worlds.get(i) {
            return w.can_play().then(|| Choice::World(w.clone()));
        }
        self.library
            .servers
            .get(i - self.library.worlds.len())
            .map(|s| if i - self.library.worlds.len() >= self.library.saved { Choice::Lan(s.ip.clone(),s.name.clone()) } else { Choice::Server(s.ip.clone()) })
    }

    fn select(&mut self, cursor: (f32, f32), layout: Layout) -> Option<Choice> {
        if self.loading.is_some() {
            return None;
        }
        let (slot, action) = self.grid.click(cursor, layout, self.count())?;
        let Some(action) = action else {
            return self.choice();
        };
        let index = self.library.order[slot - FIRST_ENTRY];
        if let Some(w) = self.library.worlds.get(index) {
            return Some(Choice::ManageWorld(w.clone(), action));
        }
        let i = index - self.library.worlds.len();
        if i >= self.library.saved { return self.choice(); }
        Some(Choice::ManageServer(i, self.library.servers[i].clone(), action))
    }
}

enum Choice {
    Create,
    Add,
    World(WorldEntry),
    Server(String),
    Lan(String, String),
    ManageWorld(WorldEntry, RowAction),
    ManageServer(usize, ServerEntry, RowAction),
}

fn launch(title: &mut Title, choice: Option<Choice>) -> Action {
    match choice {
        Some(Choice::Create) => title.open_new_world(),
        Some(Choice::Add) if title.allows_multiplayer => {
            title.set_mode(Mode::Multiplayer(Screen::add_server()));
        }

        Some(Choice::World(previous)) => {
            // Revalidate the exact selection before opening, even if a save was
            // replaced or locked after it was listed. Never create a missing save.
            let now = title::list_worlds(&title.saves)
                .into_iter()
                .find(|w| w.folder == previous.folder && w.is_same_save(&previous));
            if let Some(world) = now.filter(|w| w.can_play()) {
                #[cfg(mcr_mod = "show_my_world")]
                mod_show_my_world::join(mod_show_my_world::key(false, &world.folder));
                return title.play(world);
            }
            title.worlds_changed();
        }
        Some(Choice::ManageWorld(previous, action)) => {
            let Some(world) = title::list_worlds(&title.saves)
                .into_iter()
                .find(|w| w.is_same_save(&previous) && !w.locked)
            else {
                title.worlds_changed();
                return Action::None;
            };
            match action {
                RowAction::Edit if world.can_edit() => title.edit_world(world.name.clone(), world),
                RowAction::Delete => title.set_mode(Mode::Delete { world }),
                _ => {}
            }
        }
        Some(Choice::ManageServer(index, previous, action)) if title.allows_multiplayer => {
            let saved = servers::load(&multiplayer::servers_file(&title.saves));
            let Some(entry) = saved
                .get(index)
                .filter(|s| s.ip == previous.ip && s.name == previous.name)
            else {
                title.worlds_changed();
                return Action::None;
            };
            if action == RowAction::Edit {
                title.set_mode(Mode::Multiplayer(Screen::Edit {
                    index: Some(index),
                    name: entry.name.clone(),
                    address: entry.ip.clone(),
                    focus: 0,
                    packs: entry.accept_textures,
                    save_error: false,
                }));
                return Action::None;
            }
            let mut list = Screen::list(&title.saves);
            if let Screen::List {
                servers, selected, ..
            } = &mut list
            {
                if !servers
                    .get(index)
                    .is_some_and(|s| s.ip == previous.ip && s.name == previous.name)
                {
                    title.worlds_changed();
                    return Action::None;
                }
                *selected = Some(index);
            }
            // Horizon retains the selected record behind its delete confirmation.
            let button = 44;
            if let multiplayer::Outcome::Open(next) =
                list.click(Some(button), 0., 0., (0., 0.), &title.saves)
            {
                title.set_mode(Mode::Multiplayer(*next));
            }
        }
        Some(Choice::Lan(address, name)) if title.allows_multiplayer && title.skip_multiplayer_warning => {
            return Action::Connect { address, server_name: Some(name), lan: true, realm: false };
        }
        Some(Choice::Server(address)) if title.allows_multiplayer => {
            if !title.skip_multiplayer_warning {
                title.open_server_list();
            } else if servers::is_valid_address(&address)
                && servers::load(&multiplayer::servers_file(&title.saves))
                    .iter()
                    .any(|s| s.ip == address)
            {
                #[cfg(mcr_mod = "show_my_world")]
                mod_show_my_world::join(mod_show_my_world::key(true, &address));
                return Action::Connect {
                    server_name: None,
                    address,
                    lan: false,
                    realm: false,
                };
            }
        }
        _ => {}
    }
    Action::None
}

fn summary(w: &WorldEntry) -> String {
    if w.locked {
        return tr("mcui.world.locked", "Already open");
    }
    if w.corrupted {
        return tr("mcui.world.corrupt", "Recovery required");
    }
    if w.incompatible.is_some() {
        return tr("mcui.world.incompatible", "Incompatible world");
    }
    if w.hardcore {
        return tr("gameMode.hardcore", "Hardcore");
    }
    match w.game_mode {
        1 => tr("gameMode.creative", "Creative"),
        2 => tr("gameMode.adventure", "Adventure"),
        3 => tr("gameMode.spectator", "Spectator"),
        _ => tr("gameMode.survival", "Survival"),
    }
}

fn fit(atlas: &HudAtlas, s: &str, width: f32) -> String {
    if HudBatch::text_width(atlas, s) <= width {
        return s.to_owned();
    }
    let mut result = String::new();
    let room = width - HudBatch::text_width(atlas, "...");
    for c in s.chars() {
        result.push(c);
        if HudBatch::text_width(atlas, &result) > room {
            result.pop();
            break;
        }
    }
    result.push_str("...");
    result
}

fn card_frame(atlas: &HudAtlas, batch: &mut HudBatch, r: Rect, selected: bool, hovered: bool) {
    let Rect { x, y, w, h } = r;
    batch.fill(atlas, x + 1., y + 3., w, h, rgba(0, 0, 0, 92));
    if selected || hovered {
        batch.fill(
            atlas,
            x - 2.,
            y - 2.,
            w + 4.,
            h + 4.,
            if hovered {
                u32::MAX
            } else {
                rgba(207, 215, 206, 220)
            },
        );
    }
    batch.fill(atlas, x - 1., y - 1., w + 2., h + 2., rgba(26, 26, 24, 235));
    batch.fill(
        atlas,
        x,
        y,
        w,
        h,
        if hovered {
            rgba(184, 184, 184, 255)
        } else {
            rgba(162, 162, 162, 255)
        },
    );
    batch.fill(atlas, x, y + h - 1., w, 1., rgba(92, 92, 92, 255));
}

// Both symbols are visible at rest. The smaller corner stays live during the slide.
fn creation_card(
    atlas: &HudAtlas,
    batch: &mut HudBatch,
    split: &Split,
    r: Rect,
    cursor: (f32, f32),
) -> Option<(String, Rect)> {
    let Rect { x, y, w, h } = r;
    let shade = |v: f32| rgba(v as u8, v as u8, v as u8, 255);
    let amount = split.reveal;
    let world = shade(174. + 20. * amount);
    let server = shade(150. - 36. * amount);
    let line = shade(53.);
    batch.fill(atlas, x, y, w, h - 1., server);
    let mut last = w;
    for top in (0..h as usize - 1).step_by(Split::STEP) {
        let dy = top as f32;
        let height = (h - 1. - dy).min(Split::STEP as f32);
        let edge = split.edge(w, dy);
        if edge > 0. {
            batch.fill(atlas, x, y + dy, edge, height, world);
        }
        if edge > 0. && edge < w {
            batch.fill(atlas, x + edge - 1., y + dy, 2., height, line);
        }
        if dy > 0. && edge < last {
            batch.fill(atlas, x + edge, y + dy, last - edge, height.min(2.), line);
        }
        last = edge;
    }

    // A lit rim and inset keyline keep the two actions in one frame.
    // Draw over the split so the visible staircase still matches hit testing.
    let hover = r.contains(cursor).then(|| split.at(r, cursor));
    let light = if hover.is_some() { shade(252.) } else { shade(219.) };
    for (inset, thickness, lit, shadow) in [
        (0., 2., light, shade(84.)),
        (2., 1., shade(61.), shade(61.)),
        (3., 1., shade(126.), shade(197.)),
    ] {
        let (l, top) = (x + inset, y + inset);
        let (rw, rh) = (w - 2. * inset, h - 2. * inset);
        batch.fill(atlas, l, top, rw, thickness, lit);
        batch.fill(atlas, l, top + thickness, thickness, rh - thickness, lit);
        batch.fill(atlas, l, top + rh - thickness, rw, thickness, shadow);
        batch.fill(atlas, l + rw - thickness, top + thickness, thickness, rh - thickness, shadow);
    }
    let mut tip = None;
    for side in [Creation::World, Creation::Server] {
        let create = side == Creation::World;
        let enabled = create || !split.server_locked;
        let (label, glyph) = if create {
            (tr("mcui.new", "New World"), [
                "...##...", "...##...", "...##...", "########",
                "########", "...##...", "...##...", "...##...",
            ])
        } else {
            (tr("mcui.add", "Add Server"), [
                "....###.", "...#...#", "..#....#", "..#.#.#.",
                ".#.#.#..", "#....#..", "#...#...", ".###....",
            ])
        };
        let t = if create { amount } else { -amount };
        let open = t.max(0.);
        let close = (-t).max(0.);
        let (cx, cy) = if create {
            (0.275 + 0.16 * open - 0.115 * close, 0.275 + 0.09 * open - 0.115 * close)
        } else {
            (0.725 - 0.165 * open + 0.115 * close, 0.725 - 0.23 * open + 0.115 * close)
        };
        let size = (w * (0.215 + 0.075 * t)).round().max(8.);
        let left = x + (w * cx - size * 0.5).round();
        let top = y + (h * cy - size * 0.5).round();
        widgets::record_as(&label, [left, top, size, size], enabled, Kind::Row);
        widgets::widget_cursor(hover == Some(side), enabled);
        let px = |v: usize| (size * v as f32 / 8.).round();
        let face = if enabled { shade(243. + 12. * open) } else { shade(157.) };
        let rim = if enabled { shade(31.) } else { shade(102.) };
        // Outline the whole glyph before the face to avoid seams between pixels.
        let depth = (size / 13.).floor().max(1.);
        for (pad, drop, color) in [(1., depth, rim), (1., 0., rim), (0., 0., face)] {
            for (iy, row) in glyph.iter().enumerate() {
                for (ix, c) in row.bytes().enumerate() {
                    if c == b'#' {
                        batch.fill(atlas, left + px(ix) - pad, top + px(iy) - pad + drop,
                            px(ix + 1) - px(ix) + 2. * pad, px(iy + 1) - px(iy) + 2. * pad, color);
                    }
                }
            }
        }
        if open > 0.70 {
            let dy = (h * if create { 0.61 } else { 0.75 }).floor();
            let right = if create { split.edge(w, dy + 8.) - 4. } else { w - 6. };
            let text = fit(atlas, &label, right - 6.);
            let width = HudBatch::text_width(atlas, &text);
            let label_x = (w * cx - width * 0.5).min(right - width).max(6.).floor();
            batch.text(atlas, &text, x + label_x, y + dy,
                rgba(22, 22, 22, ((open - 0.70) * 850.).min(255.) as u8), false);
            if text != label && hover == Some(side) {
                tip = Some((label, r));
            }
        }
    }
    tip
}

fn control(id: u8, rect: Rect, label: String, key: &'static str, enabled: bool) -> Button {
    Button {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        id,
        label,
        label_key: None,
        enabled,
        agent_id: Some(key),
        icon: None,
        trailing: None,
        action: None,
    }
}

fn draw_row_actions(
    atlas: &HudAtlas,
    batch: &mut HudBatch,
    rect: Rect,
    cursor: (f32, f32),
    can_edit: bool,
    can_delete: bool,
    server: bool,
) -> Option<(String, Rect)> {
    let mut tip = None;
    for (action, r) in actions(rect) {
        let edit = action == RowAction::Edit;
        let label = if edit {
            tr("selectWorld.edit", "Edit")
        } else if server {
            tr("mcui.remove", "Remove server")
        } else {
            tr("selectWorld.delete", "Delete")
        };
        let enabled = if edit { can_edit } else { can_delete };
        let over = r.contains(cursor);
        if over {
            tip = Some((label.clone(), r));
        }
        let sprite = if !enabled {
            "gui/sprites/widget/button_disabled"
        } else if over {
            "gui/sprites/widget/button_highlighted"
        } else {
            "gui/sprites/widget/button"
        };
        widgets::record_as(&label, [r.x, r.y, r.w, r.h], enabled, Kind::Button);
        widgets::widget_cursor(over, enabled);
        horizon_client::ui::nine_slice(batch, atlas, sprite, r.x, r.y, r.w, r.h, u32::MAX);
        let pen = [
            "........##",
            ".......###",
            "......###.",
            ".....###..",
            "....###...",
            "...###....",
            "..###.....",
            ".###......",
            "###.......",
            "##........",
        ];
        let bin = [
            "...####...",
            "##########",
            "..........",
            ".########.",
            ".##.##.##.",
            ".##.##.##.",
            ".##.##.##.",
            ".##.##.##.",
            ".##.##.##.",
            ".########.",
        ];
        let cross = [
            "##......##",
            "###....###",
            ".###..###.",
            "..######..",
            "...####...",
            "...####...",
            "..######..",
            ".###..###.",
            "###....###",
            "##......##",
        ];
        let ink = if !enabled {
            rgba(145, 145, 145, 255)
        } else if edit {
            u32::MAX
        } else {
            rgba(255, 132, 126, 255)
        };
        for shadow in [true, false] {
            for (j, line) in (if edit {
                pen
            } else if server {
                cross
            } else {
                bin
            })
            .iter()
            .enumerate()
            {
                for (i, _) in line.bytes().enumerate().filter(|(_, c)| *c == b'#') {
                    batch.fill(
                        atlas,
                        r.x + 5.0 + i as f32,
                        r.y + 5.0 + j as f32 + if shadow { 1.0 } else { 0.0 },
                        1.0,
                        1.0,
                        if shadow { rgba(45, 34, 32, 220) } else { ink },
                    );
                }
            }
        }
    }
    tip
}

impl MainMenu for Home {
    fn buttons(&self, _title: &Title, width: f32, height: f32) -> Vec<Button> {
        let status = utility();
        Layout::new(width, height)
            .buttons(status.is_some())
            .into_iter()
            .map(|(id, r)| match id {
                UPDATE => {
                    let update = status.as_ref().expect("visible utility");
                    let rect = if update.enabled {
                        Rect { w: 60., ..r }
                    } else {
                        r
                    };
                    control(id, rect, update.label.clone(), "update", update.enabled)
                }
                _ => unreachable!(),
            })
            .collect()
    }

    fn tooltip(&self, id: u8) -> Option<String> {
        Some(match id {
            UPDATE if !matches!(update::status(), Phase::Ready(_)) => utility()?.label,
            _ => return None,
        })
    }

    fn contents(&self, atlas: &HudAtlas, batch: &mut HudBatch, button: &Button) -> bool {
        match button.id {
            UPDATE => {
                let (x, y, w) = (button.x, button.y, button.w);
                let green = if button.enabled {
                    rgba(42, 124, 49, 255)
                } else {
                    rgba(47, 80, 56, 255)
                };
                batch.fill(atlas, x + 1., y + 1., w - 2., 18., green);
                batch.fill(atlas, x + 1., y + 1., w - 2., 2., rgba(255, 255, 255, 54));
                batch.fill(atlas, x + 1., y + 16., w - 2., 3., rgba(0, 0, 0, 66));
                let ink = rgba(238, 255, 228, 255);
                batch.fill(atlas, x + 9., y + 4., 2., 6., ink);
                for i in 0..4 {
                    let k = i as f32;
                    batch.fill(atlas, x + 6. + k, y + 8. + k, 8. - 2. * k, 1., ink);
                }
                batch.fill(atlas, x + 6., y + 13., 8., 1., ink);
                let phase = update::status();
                let caption = match &phase {
                    Phase::Checking => tr("mcui.check_update", "Checking"),
                    Phase::Available => tr("mcui.available", "Update available"),
                    Phase::Connecting => tr("mcui.connecting", "Connecting"),
                    Phase::Downloading(percent) => {
                        format!("{} {}", tr("mcui.download", "Downloading"), percent_label(*percent))
                    }
                    Phase::Verifying => tr("mcui.verifying", "Verifying"),
                    Phase::Failed => tr("mcui.retry.short", "retry"),
                    _ => tr("mcui.update", "update"),
                };
                let room = button.w - 20.0;
                let caption = if HudBatch::text_width(atlas, &caption) > room {
                    match phase {
                        Phase::Connecting => tr("mcui.wait.short", "wait"),
                        Phase::Downloading(percent) => percent_label(percent),
                        Phase::Available => tr("mcui.found", "found"),
                        Phase::Checking => tr("mcui.check.short", "check"),
                        Phase::Verifying => tr("mcui.verify.short", "verify"),
                        _ => caption,
                    }
                } else {
                    caption
                };
                let caption = fit(atlas, &caption, room);
                let x =
                    button.x + 16.0 + ((room - HudBatch::text_width(atlas, &caption)) / 2.0).ceil();
                batch.text(atlas, &caption, x, button.y + 6.0, u32::MAX, true);
                return true;
            }
            _ => false,
        }
    }

    #[cfg(mcr_mod = "show_my_world")]
    fn prepare_backdrop(&self, title: &Title, batch: &HudBatch) {
        use mod_show_my_world as smw;
        let layout = Layout::new(batch.width.ceil(), batch.height.ceil());
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.refresh(title, layout);
        if state.loading.is_some() {
            return;
        }
        let id = state
            .grid
            .selected
            .and_then(|i| i.checked_sub(FIRST_ENTRY))
            .and_then(|i| state.library.order.get(i))
            .and_then(|&i| {
                if let Some(w) = state.library.worlds.get(i) {
                    Some(smw::key(false, &w.folder))
                } else {
                    state
                        .library
                        .servers
                        .get(i - state.library.worlds.len())
                        .map(|s| smw::key(true, &s.ip))
                }
            });
        smw::select(id);
    }

    fn draw(&self, title: &Title, atlas: &HudAtlas, batch: &mut HudBatch, cursor: (f32, f32)) {
        let layout = Layout::new(batch.width.ceil(), batch.height.ceil());
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.refresh(title, layout);
        // Only the decorative title stays in framebuffer space. Buttons and
        // their hit targets continue to share the safe-area transform.
        let start = batch.vertices.len();
        let w = layout.logo_width;
        let logo = layout.logo_bounds(batch.physical_size, batch.scale);
        batch.texture_blit(atlas, "gui/title/minecraft", logo, [0.0; 2], [w, w / 4.0]);
        batch.keep_window_space(start);
        crate::game::mcui_skins::draw(atlas, batch, cursor, layout);
        let area = layout.area;
        let mut row_tip = None;
        let total = state.count();
        if state.loading.is_some() {
            let text = tr("mcui.checking", "Loading...");
            batch.text(
                atlas,
                &text,
                area.x + ((area.w - HudBatch::text_width(atlas, &text)) * 0.5).floor(),
                area.y + 18.,
                u32::MAX,
                true,
            );
            return;
        }
        state.grid.advance(Instant::now(), layout, total, cursor);
        for (slot, (i, rect)) in state.grid.cards(layout, total).enumerate() {
            let Rect { x, y, w, h } = rect;
            let hovered = rect.contains(cursor);
            card_frame(atlas, batch, rect, state.grid.selected == Some(i), hovered);
            let px = x + 4.;
            let py = y + 4.;
            let pw = w - 8.;
            let ph = h - 32.;
            if i == NEW_CARD {
                row_tip = creation_card(atlas, batch, &state.grid.split, rect, cursor);
                continue;
            }
            let i = state.library.order[i - FIRST_ENTRY];
            let world = state.library.worlds.get(i);
            let (name, description, date, enabled, edit, delete) = if let Some(entry) = world {
                let time: chrono::DateTime<chrono::Local> = entry.modified.into();
                (
                    &entry.name,
                    summary(entry),
                    time.format("%b %-d").to_string(),
                    entry.can_play(),
                    entry.can_edit(),
                    !entry.locked,
                )
            } else {
                let j = i - state.library.worlds.len();
                let mp = title.allows_multiplayer;
                (
                    &state.library.servers[j].name,
                    if state.library.reports[j].message.is_empty() {
                        tr("mcui.saved", "Saved server")
                    } else {
                        state.library.reports[j].message.clone()
                    },
                    String::new(),
                    mp,
                    mp && j < state.library.saved,
                    mp && j < state.library.saved,
                )
            };
            widgets::record_as(name, [x, y, w, h], enabled, Kind::Row);
            widgets::widget_cursor(hovered, enabled);
            let start = batch.vertices.len();
            if let Some(entry) = world {
                let origin = py - ((pw - ph) / 2.).floor();
                title.icon(atlas, batch, entry, slot, px, origin);
                batch.scale_since(start, px, origin, pw / 32., pw / 32.);
                batch.clip_since(start, px, py, px + pw, py + ph);
            } else {
                let pixels = state.library.icons[i - state.library.worlds.len()]
                    .as_deref()
                    .map(Vec::as_slice);
                let icon = Rect { x: px, y: py, w: pw, h: ph }.square_fit();
                multiplayer::draw_server_icon(atlas, batch, pixels, slot, icon.x, icon.y);
                batch.scale_since(start, icon.x, icon.y, icon.w / 32., icon.h / 32.);
                if !hovered && i - state.library.worlds.len() < state.library.saved {
                    state.library.reports[i - state.library.worlds.len()].badge(
                        atlas,
                        batch,
                        px + pw,
                        py,
                        pw,
                    );
                }
            }
            if !hovered && !date.is_empty() {
                let dw = HudBatch::text_width(atlas, &date);
                batch.fill(
                    atlas,
                    px + pw - dw - 6.,
                    py,
                    dw + 6.,
                    12.,
                    rgba(0, 0, 0, 156),
                );
                batch.text(atlas, &date, px + pw - dw - 3., py + 2., u32::MAX, false);
            }
            let label = fit(atlas, name, pw);
            let detail = fit(atlas, &description, pw);
            batch.text(
                atlas,
                &label,
                px,
                y + h - 23.,
                if enabled {
                    rgba(17, 17, 17, 255)
                } else {
                    rgba(76, 30, 20, 255)
                },
                false,
            );
            batch.text(
                atlas,
                &detail,
                px,
                y + h - 12.,
                rgba(44, 44, 44, 255),
                false,
            );
            if hovered {
                if edit || delete || world.is_some() {
                    row_tip = draw_row_actions(atlas, batch, rect, cursor, edit, delete, world.is_none());
                }
                if row_tip.is_none() && (label != *name || detail != description) {
                    row_tip = Some((format!("{name} · {description}"), rect));
                }
            }
        }
        if let Some((tip, r)) = row_tip {
            let lines = atlas
                .font
                .split(&horizon_client::text::Text::literal(&tip), 170.0);
            horizon_client::ui::tooltip_menu(batch, atlas, &lines, cursor, [r.x, r.y, r.w, r.h]);
        }
    }

    fn press(
        &self,
        title: &mut Title,
        cursor: (f32, f32),
        size: (f32, f32),
        button: Option<u8>,
    ) -> Action {
        title.focused_button = None;
        match button {
            Some(UPDATE) if update::press() => return Action::Quit,
            None => {
                if crate::game::mcui_skins::left(cursor, size) {
                    return Action::None;
                }
                let choice = self
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .select(cursor, Layout::new(size.0, size.1));
                return launch(title, choice);
            }
            _ => {}
        }
        Action::None
    }

    fn scroll(&self, delta: f32, cursor: (f32, f32), size: (f32, f32)) {
        let precise = TRACKPAD.take();
        let delta = precise.unwrap_or(delta);
        if crate::game::mcui_skins::scroll(cursor, size, delta, precise.is_some()) {
            return;
        }
        let layout = Layout::new(size.0, size.1);
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let total = s.count();
        s.grid.scroll(delta, total, layout);
    }

    fn arrow(&self, key: KeyCode, size: (f32, f32)) -> bool {
        let layout = Layout::new(size.0, size.1);
        let delta = match key {
            KeyCode::ArrowLeft => -1,
            KeyCode::ArrowRight => 1,
            KeyCode::ArrowUp => -(layout.cols as isize),
            KeyCode::ArrowDown => layout.cols as isize,
            _ => return false,
        };
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let total = s.count();
        s.grid.arrow(delta, total, layout);
        true
    }

    fn confirm(&self, title: &mut Title) -> Action {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let choice = s.choice();
        drop(s);
        launch(title, choice)
    }

    fn shortcut(
        &self,
        key: KeyCode,
        _modifiers: winit::keyboard::ModifiersState,
    ) -> Option<Action> {
        (key == KeyCode::Escape).then_some(Action::Options)
    }

    fn show_experimental_prompt(&self) -> bool {
        false
    }

    fn manages_library(&self) -> bool {
        true
    }

    fn invalidate(&self) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.started = false;
        s.library.lan = None;
        s.loading = None;
    }
}
