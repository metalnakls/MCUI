fn mcui_startup_wheel(event: &winit::event::WindowEvent, owner: &Loading) {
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
