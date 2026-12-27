fn mcui_skin_channel(channels: &mut Vec<String>) {
    if !horizon_client::mod_list::ModList::load(std::path::Path::new("."))
        .is_native_disabled("mcui")
    {
        channels.push("mcui:skin_v1".to_string());
    }
}
