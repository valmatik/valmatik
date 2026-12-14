// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! A zero mask proves the block has no XML specials. A hit is rechecked
//! by the scalar validator for exact diagnostics, including boundary cases.
#[inline]
pub(crate) fn clean_prefix<const TEXT: bool>(bytes: &[u8]) -> usize {
    #[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
    if bytes.len() >= 32 && std::is_x86_feature_detected!("avx2") {
        // SAFETY: runtime feature detection precedes the target-feature routine.
        return unsafe { avx2::<TEXT>(bytes) };
    }
    let mut i = 0;
    for chunk in bytes.chunks_exact(16) {
        let mut special = false;
        for &b in chunk {
            special |= if TEXT {
                matches!(b, b'&' | b'<' | b']')
            } else {
                (b < 32 && !matches!(b, 9 | 10 | 13)) || b == 0xef
            };
        }
        if special {
            break;
        }
        i += 16;
    }
    i
}
#[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
#[target_feature(enable = "avx2")]
unsafe fn avx2<const TEXT: bool>(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;
    // For low controls only 09, 0A and 0D are valid. UTF-8 EF starts
    // both U+FFFE and U+FFFF, which need the scalar three-byte check.
    let allowed = _mm256_broadcastsi128_si256(_mm_setr_epi8(
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 0, 0, -1, -1, 0, -1, -1,
    ));
    let mut i = 0;
    for chunk in bytes.chunks_exact(32) {
        // SAFETY: chunks_exact yields 32 readable bytes. No alignment required.
        let v = unsafe { _mm256_loadu_si256(chunk.as_ptr().cast()) };
        let eq = |b| _mm256_cmpeq_epi8(v, _mm256_set1_epi8(b));
        let special = if TEXT {
            _mm256_or_si256(eq(38), _mm256_or_si256(eq(60), eq(93)))
        } else {
            let ctrl = _mm256_cmpeq_epi8(_mm256_min_epu8(v, _mm256_set1_epi8(31)), v);
            let high = _mm256_cmpgt_epi8(v, _mm256_set1_epi8(15));
            let bad = _mm256_or_si256(high, _mm256_shuffle_epi8(allowed, v));
            _mm256_or_si256(_mm256_and_si256(ctrl, bad), eq(0xefu8 as i8))
        };
        if _mm256_movemask_epi8(special) != 0 {
            break;
        }
        i += 32;
    }
    i
}
