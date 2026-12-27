// Healing Campfire applies one minute of ambient regeneration with both
// particles and the icon hidden. The text HUD normally ignores those flags.
// Filter only its rows. The inventory reads the original effect list.
fn mcui_campfire(
    effects: std::slice::Iter<'_, horizon_client::effects::EffectInstance>,
    enabled: bool,
) -> impl Iterator<Item = &horizon_client::effects::EffectInstance> {
    effects.filter(move |e| {
        !(enabled
            && e.id == "regeneration"
            && e.ambient && !e.visible && !e.show_icon
            && e.amplifier == 0 && (0..=1200).contains(&e.duration))
    })
}
