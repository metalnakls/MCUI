fn mcui_home_return(game: &mut Game<'_>) {
    use horizon_client::{multiplayer::Screen, title::Mode};
    if game.on("mcui")
        && let Some(title) = game.title.as_mut()
        && matches!(title.mode, Mode::Select { .. } | Mode::Multiplayer(Screen::List { .. }))
    {
        title.set_mode(Mode::Main);
        title.worlds_changed();
    }
}
