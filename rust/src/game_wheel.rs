fn mcui_game_wheel(
    id: winit::window::WindowId,
    event: &winit::event::WindowEvent,
    owner: &Game<'_>,
) {
    #[cfg(target_os = "macos")]
    if owner.keyboard_mouse
        && owner.lan_acting.is_none()
        && let Some(window) = owner.window.as_ref()
        && window.id() == id
    {
        use winit::event::WindowEvent;
        thread_local! {
            static HIDDEN: std::cell::RefCell<std::collections::HashSet<winit::window::WindowId>> = Default::default();
        }
        match event {
            // Spaces can uncover the window without changing the key window.
            WindowEvent::Focused(_)
            | WindowEvent::Occluded(false)
            | WindowEvent::CursorEntered { .. }
            | WindowEvent::Destroyed => {
                HIDDEN.with_borrow_mut(|ids| ids.remove(&id));
            }
            WindowEvent::RedrawRequested => {
                let active = owner.focused
                    && owner.captured
                    && owner.capture_mode.is_some()
                    && owner.playing()
                    && !owner.internal_grab()
                    && !owner.agent_pointer
                    && owner.on("mcui");
                if !active {
                    HIDDEN.with_borrow_mut(|ids| ids.remove(&id));
                } else if HIDDEN.with_borrow_mut(|ids| !ids.contains(&id)) && window.has_focus() {
                    // AppKit can restore its arrow while winit still caches hidden.
                    // Invalidate the cursor rectangles once after capture settles.
                    window.set_cursor_visible(true);
                    window.set_cursor_visible(false);
                    HIDDEN.with_borrow_mut(|ids| ids.insert(id));
                }
            }
            _ => {}
        }
    }

    if owner.title.is_some() && owner.screen != crate::game::Screen::Options && owner.on("mcui") {
        if matches!(event, winit::event::WindowEvent::MouseInput { .. }) {
            crate::game::mcui_skins::right(
                event,
                owner.title.as_ref(),
                owner.cursor.input(),
                owner.gui_size(),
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
