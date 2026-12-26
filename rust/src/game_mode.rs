// Keep the same permission and server authority as the F3 + F4 picker.
fn mcui_game_mode(
    game: &mut crate::game::Game<'_>,
    key: &str,
    action: mod_api::KeyAction,
    modifiers: u32,
) {
    use horizon_client::command::args::GameMode;
    if action != mod_api::KeyAction::Press
        || !game.playing()
        || !game.on("mcui")
        || game.player.is_none()
        || !game.gamemaster()
        || game.debug_keys.modifier_down
    {
        return;
    }
    let Some((binding, mods)) = game.mod_key("mcui", "game_mode") else {
        return;
    };
    if key != binding || key == "key.keyboard.unknown" || (mods.bits ^ modifiers) & 15 != 0 {
        return;
    }
    let mode = match game.mode {
        GameMode::Survival => GameMode::Creative,
        GameMode::Creative => GameMode::Survival,
        _ => return,
    };
    game.change_game_mode(mode);
}
