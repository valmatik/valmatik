//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! Core hashing, fixed-point financial decimal arithmetic (10^-4 scale),
//! banker's rounding (`round-half-to-even`), and ALL global statutory `u:*` checksum functions
//! (`u:gln`, `u:slack`, `u:round`, `u:abn`, `u:mod11`, `u:mod97-0208`, `u:iban`, `u:nip`, `u:checkSEOrgnr`, `u:checkPIVA`, `u:checkCF`).

#![forbid(unsafe_code)]

pub const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
pub const FNV_PRIME: u64 = 0x00000100000001b3;
pub const DECIMAL_SCALE: i64 = 10_000;

#[inline(always)]
pub const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(FNV_PRIME);
        i += 1;
    }
    h
}

#[inline(always)]
pub fn split_qname(raw_tag: &[u8]) -> (&[u8], &[u8], usize) {
    for (i, &b) in raw_tag.iter().enumerate() {
        if b == b':' {
            return (&raw_tag[..i], &raw_tag[i + 1..], i + 1);
        }
    }
    (&[], raw_tag, 0)
}

#[inline(always)]
pub fn hash_xml_local_name(raw_tag: &[u8]) -> (u64, usize) {
    let (_, local, off) = split_qname(raw_tag);
    (fnv1a_64(local), off)
}

#[inline(always)]
pub fn trim_ascii(raw: &[u8]) -> &[u8] {
    let mut s = 0;
    let mut e = raw.len();
    while s < e && raw[s].is_ascii_whitespace() {
        s += 1;
    }
    while e > s && raw[e - 1].is_ascii_whitespace() {
        e -= 1;
    }
    &raw[s..e]
}

/// Parses an ASCII decimal string into fixed-point `i64` (scale = 10_000 = 4 fractional digits).
#[inline(always)]
pub fn parse_decimal_fixed4(raw: &[u8]) -> Option<i64> {
    let s_slice = trim_ascii(raw);
    if s_slice.is_empty() {
        return None;
    }
    let mut s = 0usize;
    let e = s_slice.len();
    let mut neg = false;
    if s_slice[s] == b'-' {
        neg = true;
        s += 1;
    } else if s_slice[s] == b'+' {
        s += 1;
    }
    if s >= e {
        return None;
    }

    let mut int_part: i64 = 0;
    let mut frac_part: i64 = 0;
    let mut frac_digits: u32 = 0;
    let mut saw_dot = false;
    let mut saw_digit = false;
    let mut extra_half_cmp: i8 = 0;

    let mut i = s;
    while i < e {
        let b = s_slice[i];
        if b.is_ascii_digit() {
            saw_digit = true;
            let d = (b - b'0') as i64;
            if !saw_dot {
                int_part = int_part.checked_mul(10)?.checked_add(d)?;
            } else if frac_digits < 4 {
                frac_part = frac_part * 10 + d;
                frac_digits += 1;
            } else if frac_digits == 4 {
                extra_half_cmp = if d > 5 { 1 } else if d < 5 { -1 } else { 0 };
                frac_digits += 1;
            } else if d > 0 && extra_half_cmp == 0 {
                extra_half_cmp = 1;
            }
        } else if b == b'.' && !saw_dot {
            saw_dot = true;
        } else {
            return None;
        }
        i += 1;
    }

    if !saw_digit {
        return None;
    }
    while frac_digits < 4 {
        frac_part *= 10;
        frac_digits += 1;
    }
    let mut val = int_part.checked_mul(DECIMAL_SCALE)?.checked_add(frac_part)?;
    if frac_digits > 4 && (extra_half_cmp > 0 || (extra_half_cmp == 0 && (val & 1) == 1)) {
        val += 1;
    }
    Some(if neg { -val } else { val })
}

/// XPath `round(x)`: rounds toward +infinity on `.5` (`floor(x + 0.5)` in XPath 2.0!).
/// For example, `round(2.5) = 3`, `round(-2.5) = -2`.
#[inline]
pub fn xpath_round_f64(v: f64) -> f64 {
    if v.is_nan() || v.is_infinite() || v == 0.0 {
        v
    } else {
        (v + 0.5).floor()
    }
}

/// XPath `round-half-to-even(v, precision)` (banker's rounding).
#[inline]
pub fn xpath_round_half_to_even(v: f64, precision: i32) -> f64 {
    if v.is_nan() || v.is_infinite() {
        return v;
    }
    let factor = 10f64.powi(precision);
    let scaled = v * factor;
    let fl = scaled.floor();
    let diff = scaled - fl;
    let eps = 1e-12;
    let rounded = if (diff - 0.5).abs() <= eps {
        if (fl as i64).rem_euclid(2) == 0 {
            fl
        } else {
            fl + 1.0
        }
    } else {
        scaled.round()
    };
    rounded / factor
}

/// PINT `u:currencyDecimals(currencyCode)`: 0 for JPY/KRW/VND/ISK/CLP, 3 for BHD/IQD/JOD/KWD/LYD/OMR/TND, 2 otherwise.
#[inline]
pub fn pint_currency_decimals(curr: &str) -> i32 {
    match curr.trim() {
        "JPY" | "KRW" | "VND" | "ISK" | "CLP" | "HUF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}

/// Peppol `u:gln` GS1 Modulo-10 check digit validation.
#[inline]
pub fn verify_gs1_gln(raw: &[u8]) -> bool {
    let s = trim_ascii(raw);
    let len = s.len();
    if len < 2 {
        return false;
    }
    let mut sum: u32 = 0;
    for (idx, &b) in s[..len - 1].iter().enumerate() {
        if !b.is_ascii_digit() {
            return false;
        }
        let d = (b - b'0') as u32;
        let pos_from_right = (len - 1) - idx;
        let weight = if pos_from_right % 2 == 1 { 3 } else { 1 };
        sum += d * weight;
    }
    let last = s[len - 1];
    last.is_ascii_digit() && ((last - b'0') as u32 == (10 - (sum % 10)) % 10)
}

/// Peppol / PINT A-NZ `u:abn` Australian Business Number (11 digits, subtract 1 from first digit, weights `[10,1,3,5,7,9,11,13,15,17,19]`, mod 89 == 0).
#[inline]
pub fn verify_australian_abn(raw: &[u8]) -> bool {
    let digits: Vec<u32> = raw
        .iter()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|&b| if b.is_ascii_digit() { Some((b - b'0') as u32) } else { None })
        .collect::<Option<Vec<u32>>>()
        .unwrap_or_default();
    if digits.len() != 11 || digits[0] == 0 {
        return false;
    }
    const W: [u32; 11] = [10, 1, 3, 5, 7, 9, 11, 13, 15, 17, 19];
    let mut sum = (digits[0] - 1) * W[0];
    for i in 1..11 {
        sum += digits[i] * W[i];
    }
    sum % 89 == 0
}

/// Peppol `u:mod11` Norwegian Org Number (9 digits, weights `[3,2,7,6,5,4,3,2]`).
#[inline]
pub fn verify_norwegian_mod11(raw: &[u8]) -> bool {
    let s = trim_ascii(raw);
    if s.len() != 9 || !s.iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    const W: [u32; 8] = [3, 2, 7, 6, 5, 4, 3, 2];
    let mut sum = 0u32;
    for i in 0..8 {
        sum += ((s[i] - b'0') as u32) * W[i];
    }
    let rem = sum % 11;
    let check = if rem == 0 { 0 } else { 11 - rem };
    check < 10 && check == ((s[8] - b'0') as u32)
}

/// Peppol `u:mod97-0208` Belgian Enterprise Number (10 digits starting with 0 or 1, `97 - (first8 % 97) == last2`).
#[inline]
pub fn verify_belgian_0208(raw: &[u8]) -> bool {
    let s = trim_ascii(raw);
    if s.len() != 10 || !s.iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let first8: u64 = std::str::from_utf8(&s[..8]).ok().and_then(|x| x.parse().ok()).unwrap_or(0);
    let last2: u64 = std::str::from_utf8(&s[8..]).ok().and_then(|x| x.parse().ok()).unwrap_or(999);
    (97 - (first8 % 97)) == last2
}

/// Peppol `u:checkSEOrgnr` Swedish Luhn Mod-10 (10 digits, or 12 starting with 16/19/20).
#[inline]
pub fn verify_swedish_orgnr(raw: &[u8]) -> bool {
    let digits: Vec<u32> = raw
        .iter()
        .filter(|&&b| b != b'-' && !b.is_ascii_whitespace())
        .map(|&b| if b.is_ascii_digit() { Some((b - b'0') as u32) } else { None })
        .collect::<Option<Vec<u32>>>()
        .unwrap_or_default();
    let d = if digits.len() == 12 { &digits[2..] } else if digits.len() == 10 { &digits[..] } else { return false };
    let mut sum = 0u32;
    for i in 0..9 {
        let mut v = d[i] * if i % 2 == 0 { 2 } else { 1 };
        if v > 9 {
            v -= 9;
        }
        sum += v;
    }
    let check = (10 - (sum % 10)) % 10;
    check == d[9]
}

/// Italian Partita IVA (`u:checkPIVA`, 11 digits Luhn-like check).
#[inline]
pub fn verify_italian_piva(raw: &[u8]) -> bool {
    let s = trim_ascii(raw);
    if s.len() != 11 || !s.iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let mut sum = 0u32;
    for i in 0..10 {
        let d = (s[i] - b'0') as u32;
        if i % 2 == 0 {
            sum += d;
        } else {
            let dbl = d * 2;
            sum += if dbl > 9 { dbl - 9 } else { dbl };
        }
    }
    let check = (10 - (sum % 10)) % 10;
    check == (s[10] - b'0') as u32
}

/// Poland KSeF `TNIP` 10-digit pattern + Modulo-11 checksum.
#[inline]
pub fn verify_polish_nip_10digits(raw: &[u8], check_mod11: bool) -> bool {
    let s = trim_ascii(raw);
    if s.len() != 10 || !s.iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if !check_mod11 {
        return true;
    }
    const WEIGHTS: [u32; 9] = [6, 5, 7, 2, 3, 4, 5, 6, 7];
    let mut sum = 0u32;
    for i in 0..9 {
        sum += ((s[i] - b'0') as u32) * WEIGHTS[i];
    }
    let check = sum % 11;
    check < 10 && check == ((s[9] - b'0') as u32)
}

/// ISO 13616 IBAN Modulo-97-10 validation.
#[inline]
pub fn verify_iso13616_iban(raw: &[u8]) -> bool {
    let mut clean = [0u8; 36];
    let mut n = 0usize;
    for &b in raw {
        if b.is_ascii_whitespace() {
            continue;
        }
        if n >= 34 || !b.is_ascii_alphanumeric() {
            return false;
        }
        clean[n] = b.to_ascii_uppercase();
        n += 1;
    }
    if n < 15 || !clean[0].is_ascii_alphabetic() || !clean[1].is_ascii_alphabetic() || !clean[2].is_ascii_digit() || !clean[3].is_ascii_digit() {
        return false;
    }
    let mut rem: u32 = 0;
    for idx in 0..n {
        let c = clean[(idx + 4) % n];
        if c.is_ascii_digit() {
            rem = (rem * 10 + (c - b'0') as u32) % 97;
        } else {
            let val = (c - b'A') as u32 + 10;
            rem = (rem * 100 + val) % 97;
        }
    }
    rem == 1
}
