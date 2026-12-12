// This expression runs only on Apply, after Horizon has accepted or rejected publication.
// Session teardown, Play with Friends and cancelled edits never use this path.
fn mcui_remember_lan(applied: (), game: &mut Game<'_>) {
    let () = applied;
    use mod_mcui::lan;
    if !game.on("mcui") {
        return;
    }
    let (Some(server), Some(options)) = (&game.integrated, &game.world_options) else {
        return;
    };
    let before = options.initial;
    let wanted = options.snapshot();
    if before.lan == wanted.lan
        && (!wanted.lan || (wanted.port == before.port && wanted.force == before.force))
    {
        return;
    }
    let saved = lan::path(&game.native_data_dir("mcui"), &server.save_folder).and_then(|path| {
        let old = lan::read(&path);
        if before.lan && wanted.lan && old.is_none() {
            return Ok(());
        }
        let choice = if wanted.lan && server.published().is_some() {
            let port = if options.port.value.is_empty() {
                0
            } else if before.lan && wanted.port == before.port {
                old.map_or(wanted.port, |p| p.port)
            } else {
                wanted.port
            };
            Some(lan::Preference {
                port,
                force: wanted.force,
            })
        } else {
            None
        };
        lan::write(&path, choice)
    });
    if let Err(e) = saved {
        log::warn!("MCUI: saving the LAN preference failed: {e}");
        game.native_chat(
            "Could not save the LAN preference. Check LAN before opening this world again.",
        );
    }
}
