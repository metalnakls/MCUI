//! Play-only sharing on servers that explicitly offer this channel.
use crate::game::Game;
use horizon_protocol::packets::{
    custom_payload::CustomPayload,
    play::{Clientbound as C, Serverbound as S},
};
use mod_mcui::wardrobe::{SIZE, Skin};
use std::cell::Cell;

const CHANNEL: &str = "mcui:skin_v1";
#[derive(Clone, Copy, Default)]
struct Session {
    ready: bool,
    registered: bool,
    last: Option<u8>,
    local: Option<bool>,
}
thread_local! {static SESSION:Cell<Session>=Cell::new(Session::default());}
pub fn clear() {
    SESSION.set(Session::default())
}
fn send(g: &Game<'_>, channel: &str, data: Vec<u8>) {
    g.send(S::CustomPayload(CustomPayload {
        channel: channel.into(),
        data,
    }));
}
pub fn joined(g: &mut Game<'_>) {
    clear();
    if !g.on("mcui") || g.replay.standalone || g.remote.is_none() {
        return;
    }
    send(g, "minecraft:register", CHANNEL.as_bytes().to_vec());
    SESSION.set(Session {
        registered: true,
        ..Default::default()
    });
    update(g);
}
fn install(g: &mut Game<'_>, id: u128, skin: Option<(&[u8], bool)>) {
    let Some(r) = &mut g.remote else { return };
    let Some((pixels, slim)) = skin else {
        r.peer_skins.remove(&id);
        return;
    };
    if r.peer_skins.len() >= 128 && !r.peer_skins.contains_key(&id) {
        return;
    }
    if r.peer_skins
        .get(&id)
        .is_some_and(|(old, narrow)| *narrow == slim && old == pixels)
    {
        return;
    }
    r.peer_skins.insert(id, (pixels.to_vec(), slim));
    let location = format!("skins/peer_{id:032x}");
    crate::game::skin_models::mcui_skin_slots::invalidate(&mut g.skin_3d.borrow_mut(), &location);
    g.store_skin(location, pixels.to_vec());
}
fn flags(skin: Option<&Skin>, hide: bool) -> u8 {
    u8::from(skin.is_some_and(|s| s.slim)) | (u8::from(hide) << 1)
}
pub fn update(g: &mut Game<'_>) {
    if !g.on("mcui") || g.replay.standalone {
        return;
    }
    let mut state = SESSION.get();
    if !state.registered {
        return;
    }
    let Some(r) = g.remote.as_ref() else { return };
    let id = r.profile;
    let builtin = r.brand.eq_ignore_ascii_case("horizon") || g.integrated.is_some();
    let image = crate::game::mcui_skins::current();
    let mask = flags(image.as_ref(), !g.settings.show_armor);
    if let Some(img) = image.as_ref()
        && state.local != Some(img.slim)
    {
        install(g, id, Some((&img.pixels, img.slim)));
        state.local = Some(img.slim);
    }
    if builtin && !state.ready {
        // Horizon already relays the player image for local worlds. Send
        // the current picker selection before its immutable launcher fallback.
        if let Some(r) = g.remote.as_mut()
            && r.joined
            && !r.peer_skin_sent
            && let Some(img) = image.as_ref()
        {
            r.peer_skin_sent = true;
            r.peer_hide_sent = mask & 2 != 0;
            let mut data = vec![mask];
            data.extend_from_slice(&img.pixels);
            send(g, "horizon:player_skin", data);
        }
    } else if state.ready && state.last != Some(mask) {
        let armor_only = state.last.is_some_and(|last| last & 1 == mask & 1);
        let mut data = vec![u8::from(armor_only), mask];
        if !armor_only && let Some(skin) = image.as_ref() {
            data.extend_from_slice(&skin.pixels)
        }
        if std::env::var_os("MCR_VERIFY_GAMEPLAY").is_some() {
            log::info!("MCUI: sharing state ({} bytes, flags {})", data.len(), mask);
        }
        send(g, CHANNEL, data);
        state.last = Some(mask);
    }
    SESSION.set(state)
}
fn advertised(bytes: &[u8]) -> bool {
    bytes
        .split(|b| *b == 0)
        .any(|name| name == CHANNEL.as_bytes())
}
pub fn packet(g: &mut Game<'_>, packet: &C) {
    let C::CustomPayload(p) = packet else { return };
    if !g.on("mcui") || g.replay.standalone {
        return;
    }
    let mut s = SESSION.get();
    if !s.registered {
        return;
    }
    match p.channel.as_str() {
        "minecraft:register" if advertised(&p.data) => {
            s.ready = true;
            SESSION.set(s);
            update(g);
        }
        "minecraft:unregister" if advertised(&p.data) => {
            s.ready = false;
            s.last = None;
            SESSION.set(s)
        }
        // Fabric can send a late joiner the initial list as soon as the
        // client's channel is registered, before its own register arrives.
        // Outbound pixels still require the server to advertise support.
        CHANNEL => {
            if !matches!(p.data.len(), 17 | 18 | 16402) {
                return;
            }
            let id = u128::from_be_bytes(p.data[1..17].try_into().unwrap());
            let Some(r) = g.remote.as_mut() else { return };
            if id == r.profile {
                return;
            }
            if p.data[0] == 1 && p.data.len() == 17 {
                r.peer_skins.remove(&id);
                r.peer_armor.remove(&id);
                return;
            }
            if p.data[0] != 0
                || p.data.len() < 18
                || p.data[17] > 3
                || !matches!(p.data.len() - 18, 0 | SIZE)
            {
                return;
            }
            if r.peer_armor.len() >= 128 && !r.peer_armor.contains_key(&id) {
                return;
            }
            let flags = p.data[17];
            r.peer_armor.insert(id, flags & 2 != 0);
            if std::env::var_os("MCR_VERIFY_GAMEPLAY").is_some() {
                log::info!(
                    "MCUI: received peer ({} bytes, flags {})",
                    p.data.len(),
                    flags
                );
            }
            install(
                g,
                id,
                (p.data.len() > 18).then_some((&p.data[18..], flags & 1 != 0)),
            );
        }
        _ => {}
    }
}
