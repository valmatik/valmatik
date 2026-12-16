//! ============================================================================
//! ValMatik v4.0.0 — Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================

#![cfg_attr(feature = "safe-only", forbid(unsafe_code))]

mod kernels;
pub mod decimal;
pub mod flate;
pub mod hash;
pub mod json_indexer;
pub mod pdf_extractor;
pub mod simd_indexer;
pub mod tape;
pub mod vmt_wire;

pub fn active_simd_tier() -> &'static str {
    #[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
    {
        if std::is_x86_feature_detected!("avx512bw")
            && std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("pclmulqdq")
        {
            return "x86_64 AVX-512BW (64B/cycle) + CLMUL + 128b-Bloom";
        }
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("pclmulqdq") {
            return "x86_64 AVX2 (32B/cycle) + PCLMULQDQ + 128b-Bloom";
        }
        return "x86_64 Scalar + 128b-Bloom";
    }
    #[cfg(all(target_arch = "aarch64", not(feature = "safe-only")))]
    {
        return "ARM64 NEON (16B/cycle) + 128b-Bloom";
    }
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128", not(feature = "safe-only")))]
    {
        return "WASM32 SIMD128 (16B/cycle) + 128b-Bloom";
    }
    #[allow(unreachable_code)]
    "Portable Safe Scalar + 128b-Bloom"
}
mod xml_scan;
pub mod direct;
