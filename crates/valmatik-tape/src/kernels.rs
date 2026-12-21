//! Exact integer kernels shared by the runtime and the proof extractor.

/// Exact power of ten for decimal scales up to 18 (clamped above 18).
pub fn pow10(scale: u8) -> i128 {
    match scale {
        0 => 1,
        1 => 10,
        2 => 100,
        3 => 1_000,
        4 => 10_000,
        5 => 100_000,
        6 => 1_000_000,
        7 => 10_000_000,
        8 => 100_000_000,
        9 => 1_000_000_000,
        10 => 10_000_000_000,
        11 => 100_000_000_000,
        12 => 1_000_000_000_000,
        13 => 10_000_000_000_000,
        14 => 100_000_000_000_000,
        15 => 1_000_000_000_000_000,
        16 => 10_000_000_000_000_000,
        17 => 100_000_000_000_000_000,
        _ => 1_000_000_000_000_000_000,
    }
}

/// Round a scaled decimal mantissa to the nearest integer, ties toward +inf.
/// Scales above 18 are clamped to 18, matching `pow10`.
pub fn round_scaled(mantissa: i128, scale: u8) -> i128 {
    if scale == 0 {
        return mantissa;
    }
    let div = pow10(scale);
    let half = div / 2;
    let q = mantissa / div;
    let r = mantissa % div;
    if r >= half {
        q + 1
    } else if r < -half {
        q - 1
    } else {
        q
    }
}

/// Add aligned fixed-point units. Overflow must propagate to the caller.
pub fn add_units(a: i128, b: i128) -> Option<i128> {
    a.checked_add(b)
}
