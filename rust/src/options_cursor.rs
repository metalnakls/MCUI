// Command-comma can enter Options without opening the pause menu.
fn mcui_options_cursor(game: &mut crate::game::Game<'_>) {
    #[cfg(target_os = "macos")]
    if game.on("mcui") && game.title.is_none() && game.screen == crate::game::Screen::Playing {
        game.left = false;
        game.right = false;
        game.capture(false);
    }
}
