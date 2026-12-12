fn menu(
    other: Option<horizon_client::title::MenuProvider>,
) -> Option<horizon_client::title::MenuProvider> {
    other.or_else(|| Some(crate::game::mcui_home::provider()))
}
