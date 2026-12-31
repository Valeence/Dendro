//! Text, the way Windows writes it.

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// What comes before the first zero.
pub fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&wide[..end.unwrap_or(wide.len())])
}

/// # Safety
/// `wide` must be null or end with a zero.
pub unsafe fn text_at(wide: *const u16) -> String {
    if wide.is_null() {
        return String::new();
    }
    let length = (0..).take_while(|&i| *wide.add(i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(wide, length))
}
