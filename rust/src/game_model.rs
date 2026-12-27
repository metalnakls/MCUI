fn mcui_game_model(
    drawn: (),
    owner: &crate::game::Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
) {
    let () = drawn;
    if owner.ui.options.page() == horizon_client::options_ui::Page::Skin && owner.on("mcui") {
        crate::game::mcui_skins::draw_model(batch, &owner.gui.atlas, owner.cursor.pixel());
    }
}
