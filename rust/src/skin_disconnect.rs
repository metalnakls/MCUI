fn mcui_skin_disconnect(game: &crate::game::Game<'_>) {
    if game.on("mcui") {
        crate::game::remote::mcui_relay::clear();
    }
}
