fn mcui_wheel(event: &winit::event::WindowEvent, menu: &Loading) {
    crate::game::mcui_home::wheel(
        event,
        menu.settings.discrete_scroll,
        menu.settings.mouse_wheel_sensitivity,
    );
}
