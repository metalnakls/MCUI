// Horizon reads bit 7 as hidden armor. Vanilla uses bits 0–6 for skin layers.
pub fn layers(skin: u8, show_armor: bool) -> u8 {
    (skin & 0x7f) | (u8::from(!show_armor) << 7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_round_trips_without_changing_skin_layers() {
        for skin in 0..=u8::MAX {
            let hidden = layers(skin, false);
            let visible = layers(hidden, true);
            assert_eq!(visible, skin & 0x7f);
            assert_eq!(layers(hidden, false), hidden);
            assert_eq!(layers(visible, false), hidden);
            // The receiver in apply_packet inverts only the seven vanilla bits.
            assert_eq!(hidden ^ 0x7f, (!skin & 0x7f) | 0x80);
            assert_eq!(visible ^ 0x7f, !skin & 0x7f);
        }
    }
}
