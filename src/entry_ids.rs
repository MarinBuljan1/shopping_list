//! Random 52-bit identifiers avoid counter collisions between shared devices
//! while remaining exact in JavaScript. The Sheet stores IDs as decimal text.
#[cfg(target_arch = "wasm32")]
pub fn random_entry_id() -> Option<u64> {
    let crypto = web_sys::window()?.crypto().ok()?;
    let mut bytes = [0; 8];
    crypto.get_random_values_with_u8_array(&mut bytes).ok()?;
    let id = u64::from_le_bytes(bytes) >> 12;
    (id != 0).then_some(id)
}
