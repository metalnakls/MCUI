fn mcui_skin_receive(
    game: &mut crate::game::Game<'_>,
    packet: &horizon_protocol::packets::play::Clientbound,
) {
    crate::game::remote::mcui_relay::packet(game, packet);
}
