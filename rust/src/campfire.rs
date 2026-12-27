// Healing Campfire applies one minute of ambient regeneration with both
// particles and the icon hidden. The text HUD normally ignores those flags.
// Filter only its rows. The inventory reads the original effect list.
fn mcui_campfire(game: &Game<'_>) {
    let hide = game.settings.extras.pvp.hud.effects && game.on("mcui")
        && game.potions.effects.list.iter().any(|e| {
            e.id == "regeneration"
                && e.ambient && !e.visible && !e.show_icon
                && e.amplifier == 0 && (0..=1200).contains(&e.duration)
        });
    mod_mcui::HIDE_CAMPFIRE.set(hide);
}
