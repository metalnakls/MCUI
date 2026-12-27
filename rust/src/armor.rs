// Horizon handles integrated worlds and its own peer channel. Other servers
// relay the vanilla appearance byte, including the high bit.
fn mcui_armor(game: &mut Game<'_>) {
    crate::game::remote::mcui_relay::update(game);
    if game.integrated.is_some() || game.replay.standalone || !game.on("mcui") {
        return;
    }
    let Some(remote) = game.remote.as_mut() else { return };
    if !remote.joined || remote.brand.eq_ignore_ascii_case("horizon") {
        return;
    }
    let show = game.settings.show_armor;
    if show && !remote.peer_hide_sent {
        return;
    }
    let mut info = game.settings.client_information(client_view_distance(game.settings.render_distance));
    if remote.sent_info == info && remote.peer_hide_sent == !show {
        return;
    }
    // The following vanilla comparison must see its ordinary seven-bit value,
    // or it would immediately resend the options and clear the armor bit.
    remote.sent_info = info.clone();
    remote.peer_hide_sent = !show;
    info.model_customisation = mod_mcui::appearance::layers(info.model_customisation, show);
    game.send(S::ClientInformation(info));
}
