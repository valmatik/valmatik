//! Exact integer kernels shared by the runtime and the proof extractor.
//! Preconditions for rounding: q and r come from division by a positive
//! power of ten >= 10. Thus q always has room for an adjustment of one.
pub fn round_parts(q: i128, r: i128, half: i128) -> i128 {
    if r >= half { q + 1 } else if r < -half { q - 1 } else { q }
}

/// Add aligned fixed-point units. Overflow must propagate to the caller.
pub fn add_units(a: i128, b: i128) -> Option<i128> {
    a.checked_add(b)
}
