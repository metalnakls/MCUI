//! Reusing the same atlas location should not reuse the old outer-layer mesh.
pub fn invalidate(cache: &mut super::SkinModels, location: &str) {
    let key = location.to_string();
    cache.entries.remove(&(key.clone(), false));
    cache.entries.remove(&(key, true));
}
