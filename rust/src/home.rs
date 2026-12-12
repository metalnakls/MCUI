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

fn utility() -> Option<Utility> {
    let phase = update::status();
    let label = match &phase {
        Phase::Hidden => return None,
        Phase::Downloading(percent) => format!("{} {percent}%", tr("mcui.download", "Downloading")),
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
    worlds: Vec<WorldEntry>,
    servers: Vec<ServerEntry>,
    icons: Vec<Option<Arc<Vec<u8>>>>,
}

impl Library {
    fn read(saves: PathBuf, file: PathBuf) -> Self {
        // Only read saved rows. Opening the normal multiplayer manager starts
        // LAN discovery and server pings, subject to the normal warning.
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
        Self {
            worlds: title::list_worlds(&saves),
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
    focus: Pane,
    worlds: List,
    servers: List,
}

impl State {
    fn refresh(&mut self, title: &Title, rows: usize) {
        if !self.started {
            let saves = title.saves.clone();
            let file = multiplayer::servers_file(&saves);
            let (send, receive) = mpsc::channel();
            self.started = true;
            self.loading = Some(receive);
            if std::thread::Builder::new()
                .name("MCUI worlds".into())
                .spawn(move || {
                    let _ = send.send(Library::read(saves, file));
                })
                .is_err()
            {
                self.loading = None;
                self.started = false;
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
        let world = self
            .worlds
            .selected
            .and_then(|i| self.library.worlds.get(i))
            .and_then(|previous| {
                library
                    .worlds
                    .iter()
                    .position(|w| w.folder == previous.folder)
            });
        let server = self
            .servers
            .selected
            .and_then(|i| self.library.servers.get(i))
            .and_then(|previous| library.servers.iter().position(|s| s.ip == previous.ip));
        self.worlds.restore(world, library.worlds.len(), rows);
        self.servers.restore(server, library.servers.len(), rows);
        self.loading = None;
        self.library = library;
        if self.library.worlds.is_empty() {
            self.focus = Pane::Servers;
        }
    }

    fn count(&self, pane: Pane) -> usize {
        match pane {
            Pane::Worlds => self.library.worlds.len(),
            Pane::Servers => self.library.servers.len(),
        }
    }

    fn list(&mut self, pane: Pane) -> &mut List {
        match pane {
            Pane::Worlds => &mut self.worlds,
            Pane::Servers => &mut self.servers,
        }
    }

    fn choice(&self) -> Option<Choice> {
        if self.loading.is_some() {
            return None;
        }
        match self.focus {
            Pane::Worlds => self
                .library
                .worlds
                .get(self.worlds.selected?)
                .filter(|w| w.can_play())
                .cloned()
                .map(Choice::World),
            Pane::Servers => self
                .library
                .servers
                .get(self.servers.selected?)
                .map(|s| Choice::Server(s.ip.clone())),
        }
    }

    fn select(&mut self, cursor: (f32, f32), layout: Layout) -> Option<Choice> {
        for pane in [Pane::Worlds, Pane::Servers] {
            let total = self.count(pane);
            for row in 0..layout.rows {
                let index = row + self.list(pane).first;
                let rect = layout.row(pane, row, total);
                if index >= total || !rect.contains(cursor) {
                    continue;
                }
                self.focus = pane;
                let other = if pane == Pane::Worlds {
                    Pane::Servers
                } else {
                    Pane::Worlds
                };
                self.list(other).cancel_press();
                if let Some((action, _)) =
                    actions(rect).into_iter().find(|(_, r)| r.contains(cursor))
                {
                    self.list(pane).cancel_press();
                    self.list(pane).selected = Some(index);
                    if self.loading.is_some() {
                        return None;
                    }
                    return if pane == Pane::Worlds {
                        self.library
                            .worlds
                            .get(index)
                            .cloned()
                            .map(|w| Choice::ManageWorld(w, action))
                    } else {
                        self.library
                            .servers
                            .get(index)
                            .cloned()
                            .map(|s| Choice::ManageServer(index, s, action))
                    };
                }
                let open = self
                    .list(pane)
                    .press(index, cursor.0 < rect.x + 35.0, Instant::now());
                return if open { self.choice() } else { None };
            }
        }
        self.worlds.cancel_press();
        self.servers.cancel_press();
        None
    }
}

enum Choice {
    World(WorldEntry),
    Server(String),
    ManageWorld(WorldEntry, RowAction),
    ManageServer(usize, ServerEntry, RowAction),
}

fn launch(title: &mut Title, choice: Option<Choice>) -> Action {
    match choice {
        Some(Choice::World(previous)) => {
            // Revalidate the exact selection before opening, even if a save was
            // replaced or locked after it was listed. Never create a missing save.
            let now = title::list_worlds(&title.saves)
                .into_iter()
                .find(|w| w.folder == previous.folder && w.is_same_save(&previous));
            if let Some(world) = now.filter(|w| w.can_play()) {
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
            if !title.skip_multiplayer_warning {
                title.open_server_list();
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
            // Use the real Edit and ConfirmDelete screens. No server or world
            // data is ever written by the mod, including on double-click.
            let button = if action == RowAction::Edit { 43 } else { 44 };
            if let multiplayer::Outcome::Open(next) =
                list.click(Some(button), 0., 0., (0., 0.), &title.saves)
            {
                title.set_mode(Mode::Multiplayer(*next));
            }
        }
        Some(Choice::Server(address)) if title.allows_multiplayer => {
            if !title.skip_multiplayer_warning {
                title.open_server_list();
            } else if servers::is_valid_address(&address)
                && servers::load(&multiplayer::servers_file(&title.saves))
                    .iter()
                    .any(|s| s.ip == address)
            {
                return Action::Connect {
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

fn row_frame(atlas: &HudAtlas, batch: &mut HudBatch, rect: Rect, active: bool) {
    let Rect { x, y, w, h } = rect;
    batch.fill(
        atlas,
        x,
        y,
        w,
        h,
        if active {
            u32::MAX
        } else {
            rgba(152, 152, 152, 255)
        },
    );
    batch.fill(
        atlas,
        x + 1.0,
        y + 1.0,
        w - 2.0,
        h - 2.0,
        rgba(6, 6, 6, 255),
    );
}

fn control(id: u8, rect: Rect, label: String, key: &'static str, enabled: bool) -> Button {
    Button {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        id,
        label,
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
) -> Option<(String, Rect)> {
    let mut tip = None;
    for (action, r) in actions(rect) {
        let edit = action == RowAction::Edit;
        let label = if edit {
            tr("selectWorld.edit", "Edit")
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
        let ink = if !enabled {
            rgba(145, 145, 145, 255)
        } else if edit {
            u32::MAX
        } else {
            rgba(255, 132, 126, 255)
        };
        for shadow in [true, false] {
            for (j, line) in (if edit { pen } else { bin }).iter().enumerate() {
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
    fn buttons(&self, title: &Title, width: f32, height: f32) -> Vec<Button> {
        let status = utility();
        let mp = title.allows_multiplayer;
        Layout::new(width, height)
            .buttons(status.is_some())
            .into_iter()
            .map(|(id, r)| match id {
                NEW => control(id, r, tr("mcui.new", "New World"), "create-world", true),
                ADD => control(id, r, tr("mcui.add", "Add Server"), "add-server", mp),
                WORLDS => control(
                    id,
                    r,
                    tr("mcui.worlds.manage", "Manage Worlds"),
                    "manage-worlds",
                    true,
                ),
                SERVERS => control(
                    id,
                    r,
                    tr("mcui.servers.manage", "Manage Servers"),
                    "manage-servers",
                    mp,
                ),
                UPDATE => {
                    let update = status.as_ref().expect("visible utility");
                    control(id, r, update.label.clone(), "update", update.enabled)
                }
                _ => unreachable!(),
            })
            .collect()
    }

    fn tooltip(&self, id: u8) -> Option<String> {
        Some(match id {
            WORLDS => tr("mcui.worlds.manage", "Manage Worlds"),
            SERVERS => tr("mcui.servers.manage", "Manage Servers"),
            ADD => tr("mcui.add", "Add Server"),
            NEW => tr("mcui.new", "New World"),
            UPDATE => utility()?.label,
            _ => return None,
        })
    }

    fn contents(&self, atlas: &HudAtlas, batch: &mut HudBatch, button: &Button) -> bool {
        let icon = match button.id {
            NEW | ADD => "+",
            WORLDS | SERVERS => "...",
            UPDATE => {
                arrow(atlas, batch, button.x + 2.0, button.y);
                let caption = match update::status() {
                    Phase::Downloading(percent) => format!("{percent}%"),
                    Phase::Verifying => "...".to_string(),
                    Phase::Failed => tr("mcui.retry.short", "retry"),
                    _ => tr("mcui.update", "update"),
                };
                let room = button.w - 22.0;
                let caption = fit(atlas, &caption, room);
                let x =
                    button.x + 20.0 + ((room - HudBatch::text_width(atlas, &caption)) / 2.0).ceil();
                batch.text(atlas, &caption, x, button.y + 6.0, u32::MAX, true);
                return true;
            }
            _ => return false,
        };
        let x = button.x + ((button.w - HudBatch::text_width(atlas, icon)) * 0.5).ceil();
        batch.text(
            atlas,
            icon,
            x,
            button.y + 6.0,
            if button.enabled {
                u32::MAX
            } else {
                rgba(160, 160, 160, 255)
            },
            true,
        );
        true
    }

    fn draw(&self, title: &Title, atlas: &HudAtlas, batch: &mut HudBatch, cursor: (f32, f32)) {
        let layout = Layout::new(batch.width.ceil(), batch.height.ceil());
        let w = layout.logo_width;
        batch.texture_blit(
            atlas,
            "gui/title/minecraft",
            [layout.logo_x(), layout.logo_y, w, w * 44.0 / 256.0],
            [0.0; 2],
            [w, w / 4.0],
        );
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.refresh(title, layout.rows);
        let mut row_tip = None;
        for pane in [Pane::Worlds, Pane::Servers] {
            let worlds = pane == Pane::Worlds;
            let name = if worlds {
                tr("mcui.worlds", "Worlds")
            } else {
                tr("mcui.servers", "Servers")
            };
            let area = layout.list(pane);
            let Rect { x, y, w, h } = area;
            batch.text(
                atlas,
                &fit(atlas, &name, w - 50.0),
                x + 3.0,
                y - 19.0,
                u32::MAX,
                true,
            );
            batch.fill(atlas, x, y, w, h, rgba(0, 0, 0, 148));
            batch.fill(atlas, x, y, w, 1.0, rgba(0, 0, 0, 135));
            batch.fill(atlas, x, y + h - 1.0, w, 1.0, rgba(0, 0, 0, 135));
            let total = state.count(pane);
            if total == 0 {
                let empty = if state.loading.is_some() {
                    tr("mcui.checking", "Loading...")
                } else if worlds {
                    tr("mcui.empty.worlds", "No worlds yet")
                } else {
                    tr("mcui.empty.servers", "No saved servers")
                };
                let empty = fit(atlas, &empty, w - 12.0);
                batch.text(
                    atlas,
                    &empty,
                    x + ((w - HudBatch::text_width(atlas, &empty)) / 2.0).floor(),
                    y + h / 2.0 - 4.0,
                    rgba(188, 188, 188, 255),
                    true,
                );
                continue;
            }
            let list = state.list(pane);
            list.first = list.first.min(total.saturating_sub(layout.rows));
            let (first, selected) = (list.first, list.selected);
            if total > layout.rows {
                let track = h - 6.0;
                let size = (track * layout.rows as f32 / total as f32).round().max(8.0);
                let top = (first as f32 * (track - size) / (total - layout.rows) as f32).round();
                batch.fill(atlas, x + w - 7.0, y + 3.0, 5.0, track, rgba(0, 0, 0, 210));
                batch.fill(
                    atlas,
                    x + w - 7.0,
                    y + 3.0 + top,
                    5.0,
                    size,
                    rgba(130, 130, 130, 255),
                );
                batch.fill(
                    atlas,
                    x + w - 7.0,
                    y + 3.0 + top,
                    4.0,
                    size - 1.0,
                    rgba(196, 196, 196, 255),
                );
            }
            for row in 0..layout.rows.min(total - first) {
                let i = first + row;
                let rect = layout.row(pane, row, total);
                let Rect { x, y, w, h } = rect;
                let hovered = rect.contains(cursor);
                if selected == Some(i) {
                    row_frame(atlas, batch, rect, state.focus == pane);
                } else if hovered {
                    batch.fill(atlas, x, y, w, h, rgba(255, 255, 255, 28));
                }
                let (name, description, date, enabled) = if worlds {
                    let world = &state.library.worlds[i];
                    title.icon(atlas, batch, world, row, x + 3.0, y + 3.0);
                    let date: chrono::DateTime<chrono::Local> = world.modified.into();
                    (
                        &world.name,
                        summary(world),
                        date.format("%b %-d").to_string(),
                        world.can_play(),
                    )
                } else {
                    let server = &state.library.servers[i];
                    let pixels = state.library.icons[i].as_deref().map(Vec::as_slice);
                    multiplayer::draw_server_icon(
                        atlas,
                        batch,
                        pixels,
                        layout.rows + row,
                        x + 3.0,
                        y + 3.0,
                    );
                    (
                        &server.name,
                        tr("mcui.saved", "Saved server"),
                        String::new(),
                        title.allows_multiplayer,
                    )
                };
                widgets::record_as(name, [x, y, w, h], enabled, Kind::Row);
                widgets::widget_cursor(hovered, enabled);
                let line = w - 46.0 - if hovered { 46.0 } else { 0.0 };
                if hovered {
                    let (edit, delete) = if worlds {
                        let world = &state.library.worlds[i];
                        (world.can_edit(), !world.locked)
                    } else {
                        (title.allows_multiplayer, title.allows_multiplayer)
                    };
                    row_tip = draw_row_actions(atlas, batch, rect, cursor, edit, delete);
                }
                let detail = rgba(188, 188, 188, 255);
                let name_color = if enabled { u32::MAX } else { detail };
                batch.text(
                    atlas,
                    &fit(atlas, name, line),
                    x + 40.0,
                    y + 8.0,
                    name_color,
                    true,
                );
                let dw = HudBatch::text_width(atlas, &date);
                if !hovered
                    && !date.is_empty()
                    && HudBatch::text_width(atlas, &description) + dw + 6.0 <= line
                {
                    batch.text(
                        atlas,
                        &date,
                        x + w - 7.0 - dw,
                        y + 21.0,
                        rgba(170, 170, 170, 255),
                        true,
                    );
                }
                batch.text(
                    atlas,
                    &fit(atlas, &description, line),
                    x + 40.0,
                    y + 21.0,
                    detail,
                    true,
                );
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
        match button {
            Some(NEW) => title.open_new_world(),
            Some(WORLDS) => title.enter_singleplayer(),
            Some(SERVERS) if title.allows_multiplayer => title.open_server_list(),
            Some(ADD) if title.allows_multiplayer => {
                if title.skip_multiplayer_warning {
                    title.set_mode(Mode::Multiplayer(Screen::Edit {
                        index: None,
                        name: tr("selectServer.defaultName", "Minecraft Server"),
                        address: String::new(),
                        focus: 1,
                        packs: None,
                    }));
                } else {
                    title.open_server_list();
                }
            }
            Some(UPDATE) if update::press() => return Action::Quit,
            None => {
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
        let layout = Layout::new(size.0, size.1);
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for pane in [Pane::Worlds, Pane::Servers] {
            if layout.list(pane).contains(cursor) {
                let total = s.count(pane);
                s.list(pane).scroll(delta, total, layout.rows);
                break;
            }
        }
    }

    fn arrow(&self, key: KeyCode, size: (f32, f32)) -> bool {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match key {
            KeyCode::ArrowLeft => s.focus = Pane::Worlds,
            KeyCode::ArrowRight => s.focus = Pane::Servers,
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let pane = s.focus;
                let total = s.count(pane);
                s.list(pane).arrow(
                    if key == KeyCode::ArrowUp { -1 } else { 1 },
                    total,
                    Layout::new(size.0, size.1).rows,
                );
            }
            _ => return false,
        }
        true
    }

    fn confirm(&self, title: &mut Title) -> Action {
        let choice = self.0.lock().unwrap_or_else(|e| e.into_inner()).choice();
        launch(title, choice)
    }

    fn shortcut(&self, key: KeyCode, modifiers: winit::keyboard::ModifiersState) -> Option<Action> {
        let options = key == KeyCode::Escape
            || (key == KeyCode::Comma && modifiers == winit::keyboard::ModifiersState::SUPER);
        options.then_some(Action::Options)
    }

    fn show_experimental_prompt(&self) -> bool {
        false
    }

    fn invalidate(&self) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.started = false;
        s.loading = None;
    }
}
