fn remember_chat_warning(
    toast: Option<horizon_client::toasts::SystemToast>,
    game: &crate::game::Game<'_>,
) -> Option<horizon_client::toasts::SystemToast> {
    let toast = toast?;
    if game.on("mcui") && let Some(remote) = game.remote.as_ref() {
        let address = remote.session.address.trim();
        if !address.is_empty() && address != "local" {
            let key = crate::game::mcui_home::server_key(address);
            let dir = game.native_data_dir("mcui");
            let path = dir.join(format!("chat-warning-v1-{key:x}"));
            if std::fs::read(&path).is_ok_and(|data|data == b"seen\n") {
                return None;
            }
            if std::fs::create_dir_all(&dir).is_ok()
                && let Ok(mut file) = std::fs::File::create_new(path) {
                use std::io::Write;
                let _ = file.write_all(b"seen\n");
            }
        }
    }
    Some(toast)
}
