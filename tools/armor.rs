// Exercise the actual MCUI hook before Horizon's ordinary resend comparison.
extern crate self as mod_mcui;
#[path = "../rust/src/appearance.rs"]
pub mod appearance;
include!("../rust/src/armor.rs");

#[derive(Clone, PartialEq)]
struct Info { model_customisation: u8 }
struct Settings { show_armor: bool, render_distance: i32, bits: u8 }
impl Settings {
    fn client_information(&self, _: i8) -> Info {
        Info { model_customisation: self.bits }
    }
}

struct Remote {
    sent_info: Info,
    joined: bool,
    brand: String,
    peer_hide_sent: bool,
}
struct Replay { standalone: bool }
struct Game<'a> {
    remote: Option<Remote>,
    settings: Settings,
    integrated: Option<()>,
    replay: Replay,
    sent: &'a mut Vec<u8>,
}
enum S { ClientInformation(Info) }
fn client_view_distance(d: i32) -> i8 { d as i8 }

impl Game<'_> {
    fn on(&self, _: &str) -> bool { true }
    fn send(&mut self, S::ClientInformation(info): S) {
        self.sent.push(info.model_customisation);
    }
    fn tick(&mut self) {
        mcui_armor(self);
        let info = self.settings.client_information(10);
        let remote = self.remote.as_mut().unwrap();
        if remote.joined && remote.sent_info != info {
            remote.sent_info = info.clone();
            self.send(S::ClientInformation(info));
        }
    }
}

#[test]
fn join_change_rejoin() {
    let mut game = Game {
        settings: Settings { show_armor: false, render_distance: 10, bits: 127 },
        remote: None,
        integrated: None,
        replay: Replay { standalone: false },
        sent: &mut Vec::new(),
    };
    for brand in ["vanilla", "fabric", "Paper"] {
        game.remote = Some(Remote {
            sent_info: Info { model_customisation: 127 },
            joined: false,
            brand: brand.into(),
            peer_hide_sent: false,
        });
        game.tick();
        assert!(game.sent.is_empty());
        game.remote.as_mut().unwrap().joined = true;
        for _ in 0..100 { game.tick() }
        game.settings.bits = 5;
        game.tick();
        game.tick();
        game.settings.show_armor = true;
        game.tick();
        game.tick();
        game.settings.bits = 127;
        game.tick();
        assert_eq!(*game.sent, [255, 133, 5, 127]);
        game.sent.clear();
        game.settings.show_armor = false;
    }
    game.remote.as_mut().unwrap().brand = "Horizon".into();
    game.tick();
    assert!(game.sent.is_empty());
}
