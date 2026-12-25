//! A library whose documentation test `mkTool` runs.

/// Doubles a number.
///
/// ```
/// assert_eq!(fixture_member::double(2), 4);
/// ```
pub fn double(number: u32) -> u32 {
    number * 2
}
