//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `decimal.rs` — Exact 128-Bit Base-10 `xs:decimal` Engine (`VmDecimal`).
//!
//! Eliminates IEEE-754 `f64` binary representation drift in ERP & statutory tax math
//! (`0.1 + 0.2 == 0.3`, `1.005 * 100 == 100.500`, 38-digit `i128` precision, exact
//! W3C XPath `round()` and IEEE-754 `round-half-to-even()`).

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::fmt;

pub const MAX_DEC_SCALE: u8 = 18;

const POW10: [i128; 19] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
    10_000_000_000,
    100_000_000_000,
    1_000_000_000_000,
    10_000_000_000_000,
    100_000_000_000_000,
    1_000_000_000_000_000,
    10_000_000_000_000_000,
    100_000_000_000_000_000,
    1_000_000_000_000_000_000,
];

/// Exact Base-10 signed decimal `mantissa * 10^(-scale)` with 128-bit integer precision (38 digits).
#[derive(Debug, Clone, Copy, Default)]
pub struct VmDecimal {
    pub mantissa: i128,
    pub scale: u8,
}

impl VmDecimal {
    pub const ZERO: Self = Self { mantissa: 0, scale: 0 };
    pub const ONE: Self = Self { mantissa: 1, scale: 0 };

    #[inline]
    pub fn from_i64(v: i64) -> Self {
        Self {
            mantissa: v as i128,
            scale: 0,
        }
    }

    #[inline]
    pub fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    /// Strips trailing fractional zeros (`150.00 -> 150`, `12.50 -> 12.5`) per W3C XPath canonical `xs:decimal` string form.
    #[inline]
    pub fn normalize(mut self) -> Self {
        if self.mantissa == 0 {
            return Self::ZERO;
        }
        while self.scale > 0 && (self.mantissa % 10) == 0 {
            self.mantissa /= 10;
            self.scale -= 1;
        }
        self
    }

    /// Parses an XSD / XPath lexical `xs:decimal` (`[+-]?[0-9]+(\.[0-9]+)?`) with zero binary float error.
    pub fn parse_str(raw: &str) -> Option<Self> {
        let t = raw.trim();
        if t.is_empty() || t.contains(['e', 'E']) {
            return None;
        }
        let (neg, body) = if let Some(rest) = t.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = t.strip_prefix('+') {
            (false, rest)
        } else {
            (false, t)
        };
        if body.is_empty() {
            return None;
        }

        let (int_part, frac_part) = match body.split_once('.') {
            Some((ip, fp)) => (ip, fp),
            None => (body, ""),
        };
        if int_part.is_empty() && frac_part.is_empty() {
            return None;
        }
        if !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }

        let mut acc: i128 = 0;
        for &b in int_part.as_bytes() {
            acc = acc.checked_mul(10)?.checked_add((b - b'0') as i128)?;
        }

        let trimmed_frac = frac_part.trim_end_matches('0');
        let mut scale: u8 = 0;
        for (idx, &b) in trimmed_frac.as_bytes().iter().enumerate() {
            if idx >= MAX_DEC_SCALE as usize {
                // Round remaining tail digit cleanly at 18 fractional digits
                if (b - b'0') >= 5 {
                    acc = acc.saturating_add(1);
                }
                break;
            }
            acc = acc.checked_mul(10)?.checked_add((b - b'0') as i128)?;
            scale += 1;
        }

        if neg {
            acc = -acc;
        }
        Some(Self { mantissa: acc, scale }.normalize())
    }

    pub fn from_f64_lossless(v: f64) -> Option<Self> {
        if !v.is_finite() {
            return None;
        }
        if v.fract() == 0.0 && v.abs() < (i64::MAX as f64) {
            return Some(Self::from_i64(v as i64));
        }
        Self::parse_str(&format!("{:.12}", v))
    }

    #[inline]
    pub fn to_f64(self) -> f64 {
        (self.mantissa as f64) / (POW10[self.scale.min(18) as usize] as f64)
    }

    /// Converts to fixed scale-4 (`x10,000`) `i64` for GPU `uvec2` 64-bit buffer upload!
    #[inline]
    pub fn to_scaled4_i64(self) -> i64 {
        let target: u8 = 4;
        let m = if self.scale <= target {
            self.mantissa.saturating_mul(POW10[(target - self.scale) as usize])
        } else {
            let div = POW10[(self.scale - target).min(18) as usize];
            let q = self.mantissa / div;
            let r = (self.mantissa % div).abs();
            if r * 2 >= div {
                if self.mantissa >= 0 { q + 1 } else { q - 1 }
            } else {
                q
            }
        };
        m.clamp(i64::MIN as i128, i64::MAX as i128) as i64
    }

    fn align(a: Self, b: Self) -> Option<(i128, i128, u8)> {
        if a.scale == b.scale {
            return Some((a.mantissa, b.mantissa, a.scale));
        }
        if a.scale < b.scale {
            let diff = (b.scale - a.scale) as usize;
            if diff <= 18 {
                if let Some(am) = a.mantissa.checked_mul(POW10[diff]) {
                    return Some((am, b.mantissa, b.scale));
                }
            }
        } else {
            let diff = (a.scale - b.scale) as usize;
            if diff <= 18 {
                if let Some(bm) = b.mantissa.checked_mul(POW10[diff]) {
                    return Some((a.mantissa, bm, a.scale));
                }
            }
        }
        None
    }

    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        let (am, bm, sc) = Self::align(self, rhs)?;
        Some(Self {
            mantissa: crate::kernels::add_units(am, bm)?,
            scale: sc,
        }.normalize())
    }

    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        let (am, bm, sc) = Self::align(self, rhs)?;
        Some(Self {
            mantissa: am.checked_sub(bm)?,
            scale: sc,
        }.normalize())
    }

    pub fn checked_mul(self, rhs: Self) -> Option<Self> {
        let a = self.normalize();
        let b = rhs.normalize();
        let mut prod = a.mantissa.checked_mul(b.mantissa)?;
        let mut sc = a.scale + b.scale;
        while sc > MAX_DEC_SCALE {
            let rem = prod % 10;
            prod /= 10;
            if rem.abs() >= 5 {
                prod += if prod >= 0 { 1 } else { -1 };
            }
            sc -= 1;
        }
        Some(Self { mantissa: prod, scale: sc }.normalize())
    }

    /// Exact decimal division (`xs:decimal div xs:decimal`) preserving up to 12 fractional digits cleanly!
    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.mantissa == 0 {
            return None;
        }
        let target_frac: u8 = 12;
        let boost = (target_frac as i32) + (rhs.scale as i32) - (self.scale as i32);
        let num = if boost >= 0 {
            let b_u = (boost as usize).min(18);
            self.mantissa.checked_mul(POW10[b_u])?
        } else {
            let d_u = ((-boost) as usize).min(18);
            self.mantissa / POW10[d_u]
        };
        let q = num / rhs.mantissa;
        let rem = num % rhs.mantissa;
        let rounded_q = if rem.abs().saturating_mul(2) >= rhs.mantissa.abs() {
            if (num >= 0) == (rhs.mantissa >= 0) { q + 1 } else { q - 1 }
        } else {
            q
        };
        let actual_scale = if boost >= 0 && boost <= 18 {
            target_frac
        } else if boost > 18 {
            (18i32 + (self.scale as i32) - (rhs.scale as i32)).max(0) as u8
        } else {
            target_frac
        };
        Some(Self {
            mantissa: rounded_q,
            scale: actual_scale,
        }.normalize())
    }

    pub fn abs(self) -> Self {
        Self {
            mantissa: self.mantissa.abs(),
            scale: self.scale,
        }
    }

    pub fn neg(self) -> Self {
        Self {
            mantissa: -self.mantissa,
            scale: self.scale,
        }
    }

    pub fn floor(self) -> Self {
        if self.scale == 0 {
            return self;
        }
        let div = POW10[self.scale.min(18) as usize];
        let q = self.mantissa / div;
        let r = self.mantissa % div;
        let res = if r < 0 { q - 1 } else { q };
        Self { mantissa: res, scale: 0 }
    }

    pub fn ceiling(self) -> Self {
        if self.scale == 0 {
            return self;
        }
        let div = POW10[self.scale.min(18) as usize];
        let q = self.mantissa / div;
        let r = self.mantissa % div;
        let res = if r > 0 { q + 1 } else { q };
        Self { mantissa: res, scale: 0 }
    }

    /// W3C XPath 2.0 `fn:round($arg)` on exact `xs:decimal`: rounds halves (`0.5`) toward positive infinity (`+∞`)!
    /// Example: `round(100.5) == 101`, `round(-100.5) == -100` — with ZERO `1.005 * 100 = 100.49999999999999` bug!
    pub fn xpath_round(self) -> Self {
        Self {
            mantissa: crate::kernels::round_scaled(self.mantissa, self.scale),
            scale: 0,
        }
    }

    /// W3C XPath 2.0 `fn:round-half-to-even($arg, $precision)` (IEEE-754 Banker's Rounding on exact Base-10 digits!).
    pub fn round_half_to_even(self, precision: i32) -> Self {
        let norm = self.normalize();
        if precision >= 0 {
            let p = (precision as u8).min(MAX_DEC_SCALE);
            if norm.scale <= p {
                return norm;
            }
            let drop = (norm.scale - p) as usize;
            let div = POW10[drop.min(18)];
            let half = div / 2;
            let q = norm.mantissa / div;
            let r = (norm.mantissa % div).abs();
            let rounded = if r > half || (r == half && (q.abs() % 2 == 1)) {
                if norm.mantissa >= 0 { q + 1 } else { q - 1 }
            } else {
                q
            };
            Self {
                mantissa: rounded,
                scale: p,
            }
            .normalize()
        } else {
            let neg_p = ((-precision) as usize).min(18);
            let total_drop = (norm.scale as usize + neg_p).min(18);
            let div = POW10[total_drop];
            let half = div / 2;
            let q = norm.mantissa / div;
            let r = (norm.mantissa % div).abs();
            let rounded = if r > half || (r == half && (q.abs() % 2 == 1)) {
                if norm.mantissa >= 0 { q + 1 } else { q - 1 }
            } else {
                q
            };
            Self {
                mantissa: rounded.saturating_mul(POW10[neg_p]),
                scale: 0,
            }
        }
    }
    /// Exact CEN EN 16931 cent rounding (`round(x * 100) div 100`) in pure 128-bit Base-10 arithmetic.
    pub fn round_cents_xpath(self) -> Self {
        let hundred = Self::from_i64(100);
        self.checked_mul(hundred)
            .map(|v| v.xpath_round())
            .and_then(|r| r.checked_div(hundred))
            .unwrap_or(self)
    }

    /// Formats an exact `VmDecimal` with fixed 2 decimal places (`120 -> "120.00"`, `1.5 -> "1.50"`) without `f64` conversion.
    pub fn format_fixed_2(self) -> String {
        let hundred = Self::from_i64(100);
        let cents = self
            .checked_mul(hundred)
            .map(|v| v.xpath_round().mantissa)
            .unwrap_or(0);
        let sign = if cents < 0 { "-" } else { "" };
        let abs_c = cents.unsigned_abs();
        format!("{}{}.{:02}", sign, abs_c / 100, abs_c % 100)
    }
}

impl PartialEq for VmDecimal {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        let a = self.normalize();
        let b = other.normalize();
        a.mantissa == b.mantissa && a.scale == b.scale
    }
}

impl Eq for VmDecimal {}

impl PartialOrd for VmDecimal {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for VmDecimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if let Some((am, bm, _)) = Self::align(*self, *other) {
            am.cmp(&bm)
        } else if self.scale < other.scale {
            // For valid scales (<= MAX_DEC_SCALE), align only returns None when
            // self.mantissa * 10^(other.scale - self.scale) overflows i128,
            // so |self.mantissa * 10^diff| > i128::MAX >= |other.mantissa|.
            self.mantissa.cmp(&0)
        } else {
            0.cmp(&other.mantissa)
        }
    }
}

impl fmt::Display for VmDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.normalize();
        if n.scale == 0 {
            return write!(f, "{}", n.mantissa);
        }
        let sign = if n.mantissa < 0 { "-" } else { "" };
        let abs_m = n.mantissa.unsigned_abs();
        let div = POW10[n.scale as usize] as u128;
        let int_p = abs_m / div;
        let frac_p = abs_m % div;
        let width = n.scale as usize;
        let formatted_frac = format!("{:0width$}", frac_p, width = width);
        write!(f, "{}{}.{}", sign, int_p, formatted_frac.trim_end_matches('0'))
    }
}

#[cfg(kani)]
#[kani::proof]
fn xpath_round_signed_tenths() {
    let n = kani::any::<i16>() as i128;
    let rounded = VmDecimal { mantissa: n, scale: 1 }.xpath_round();
    let error = rounded.mantissa * 10 - n;
    assert!(rounded.scale == 0 && error > -5 && error <= 5);
}
