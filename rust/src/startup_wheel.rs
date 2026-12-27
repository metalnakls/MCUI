fn mcui_startup_wheel(event: &winit::event::WindowEvent, owner: &Loading) {
    if !owner.menu.options_open
        && owner.menu.win.is_none()
        && !owner.settings.mods.is_native_disabled("mcui")
    {
        if matches!(event, winit::event::WindowEvent::MouseInput { .. }) {
            let b = horizon_client::hud::HudBatch::new(
                owner.menu_size(),
                owner.settings.gui_scale_inputs(),
            );
            crate::game::mcui_skins::right(
                event,
                owner.menu.title.as_ref(),
                owner.menu.cursor.input(),
                (b.width, b.height),
            );
        }
    }
    crate::game::mcui_home::trackpad(
        event,
        || {
            owner
                .window
                .as_ref()
                .map_or(1.0, |window| window.scale_factor())
        },
        owner.settings.discrete_scroll,
        owner.settings.mouse_wheel_sensitivity,
    );
}
