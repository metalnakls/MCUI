fn mcui_joined(game: &mut Game<'_>) {
    use mod_mcui::lan;
    if let Some(address) = game.server_address() {
        crate::game::mcui_home::joined(address);
    }
    if !game.on("mcui") || game.options.developer_single_player {
        return;
    }
    let Some(server) = &game.integrated else {
        return;
    };
    if server.published().is_some() {
        return;
    }
    let Ok(path) = lan::path(&game.native_data_dir("mcui"), &server.save_folder) else {
        return;
    };
    let Some(choice) = lan::read(&path) else {
        return;
    };
    if let Err(e) = game.lan_open(crate::game::lan::LanSettings {
        port: choice.port,
        guest_commands: false,
        force_game_mode: choice.force,
    }) {
        log::warn!("MCUI: LAN could not reopen: {e}");
        game.native_chat("LAN could not reopen. Check the port in World Options.");
    }
}
