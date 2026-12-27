//! MCUI. All state and presentation is loaded from this native mod.
#![deny(unsafe_code)]
pub mod appearance;
pub mod wardrobe;
pub mod mannequin;
#[cfg(target_os = "macos")]
pub mod panel;
mod ride;
use mod_api::CameraType;

thread_local! {
    // The HUD drops the visibility flags when it builds the text rows.
    // Pass the decision only to the widget in this draw on this thread.
    pub static HIDE_CAMPFIRE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RIDE: std::cell::RefCell<ride::Ride<CameraType>> = Default::default();
}
fn ride_camera(host: &dyn mod_api::ClientHost, mounted: bool) {
    if let Some(view) = RIDE.with_borrow_mut(|r| r.update(mounted, host.camera_type(), CameraType::ThirdPersonBack)) {
        host.set_camera_type(view);
    }
}
pub mod lan;
pub mod layout;
pub mod update;

#[derive(Default)]
struct Mcui;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mcui {
    fn register(&self, r: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        r.register_key_mapping(
            mod_api::KeyRegistration::new("game_mode", "key.keyboard.v")
                .label("mcui.key.game_mode"),
        );
        r.register_setting(mod_api::SettingSpec::toggle("ride_camera", "mcui.setting.ride_camera", true)).expect("ride_camera");
    }

    fn gui_layer_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::GuiLayerPreEvent<'_>) -> mod_api::Flow {
        // The bed controls cover the hotbar and its decorations. Keep chat and the sleep overlay.
        if matches!(event.layer, "minecraft:hotbar" | "minecraft:player_health"
            | "minecraft:contextual_info_bar" | "minecraft:selected_item_name")
            && host.local_player()
                .and_then(|p| host.living(p.entity()))
                .and_then(|p| host.living_is_sleeping(p)) == Some(true)
        {
            return mod_api::Flow::Cancel;
        }
        mod_api::Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn mod_api::ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        let mounted = host.setting_bool("ride_camera").unwrap_or(true)
            && host.local_player().and_then(|p| p.entity().vehicle(host)).is_some();
        ride_camera(host, mounted);
    }

    fn client_disconnecting(&self, host: &dyn mod_api::ClientHost, _: &mut mod_api::ClientDisconnectingEvent) {
        ride_camera(host, false);
    }
}
