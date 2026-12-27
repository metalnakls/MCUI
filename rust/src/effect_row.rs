fn mcui_effect_row(widget: &mut pvp_hud::Widget<Vec<(&'static str, i32, i32)>>) {
    if mod_mcui::HIDE_CAMPFIRE.replace(false) {
        widget.next.retain(|(id, _, _)| *id != "regeneration");
    }
}
