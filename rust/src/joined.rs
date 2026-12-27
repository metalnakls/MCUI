fn mcui_joined(game: &mut Game<'_>) {
    use mod_mcui::lan;
    crate::game::remote::mcui_relay::joined(game);
    if !game.on("mcui") || game.options.developer_single_player {
        return;
    }
    // Horizon keeps the last external connection while a local world runs.
    if game.integrated.is_none()
        && let Some(address) = game.last_server.address()
    {
        crate::game::mcui_home::joined(address);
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
