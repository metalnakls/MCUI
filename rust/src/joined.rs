fn mcui_joined(game: &Game<'_>) {
    if let Some(address) = game.server_address() {
        crate::game::mcui_home::joined(address);
    }
}
