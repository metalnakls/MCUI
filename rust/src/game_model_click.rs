fn mcui_game_model_click(owner: &crate::game::Game<'_>, pressed: bool, right: bool) {
    if pressed
        && owner.ui.options.page() == horizon_client::options_ui::Page::Skin
        && owner.on("mcui")
    {
        crate::game::mcui_skins::click_model(owner.cursor.input(), owner.gui_size(), right);
    }
}
