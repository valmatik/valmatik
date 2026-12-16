//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! Namespace-URI-Aware Zero-Copy Bitstream & SIMD Structural XML Indexer v2 (`simd_indexer.rs`).
//! 3-Tier Runtime CPUID Cascade: AVX-512BW (64B/cycle) -> AVX2+PCLMULQDQ (32B/cycle) -> Scalar/ARM64.
//! Builds `first_child`, `next_sibling`, `subtree_end`, `AttrEntry` table, `ns_hashes`,
//! and an O(1) `TagBucketIndex` in a single pass.

use std::collections::HashMap;

use crate::hash::{fnv1a_64, split_qname, trim_ascii};
use crate::tape::{AttrEntry, DocumentTape, NO_NODE, SpanMeta, SyntaxKind};

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: &'static str,
    pub byte_pos: u32,
}

impl ParseError {
    /// Stable diagnostic categories. Only the parser's own diagnosis and
    /// position are used. Unclassified errors keep their native generic code.
    pub fn code(&self) -> &'static str {
        match self.message {
            "Empty XML document" => "ERR_DOCUMENT_EMPTY",
            "Non-whitespace character data outside root XML element" if self.byte_pos <= 3 => {
                "ERR_DOCUMENT_EMPTY"
            }
            "Multiple root elements in XML document"
            | "Trailing non-whitespace data after root XML element"
            | "Non-whitespace character data outside root XML element" => "ERR_DOCUMENT_END",
            "Unclosed XML element at EOF"
            | "Unexpected EOF in nested markup"
            | "Unclosed CDATA section" => "ERR_TAG_NOT_FINISHED",
            "Unclosed opening tag"
            | "Expected '=' after XML attribute name"
            | "Expected quote around XML attribute value"
            | "Missing whitespace between XML attributes"
            | "Invalid delimiter after XML element name"
            | "Unclosed closing tag"
            | "Unexpected tokens inside closing tag" => "ERR_GT_REQUIRED",
            "Invalid UTF-8 byte sequence in XML"
            | "Invalid UTF-8 in XML QName"
            | "Illegal XML 1.0 control/non-character"
            | "Invalid or out-of-range numeric character reference" => "ERR_INVALID_CHAR",
            "Empty XML QName"
            | "Missing entity name"
            | "Unescaped '<' inside XML text/attribute"
            | "Invalid start character in XML QName"
            | "Unexpected EOF after '<'" => "ERR_NAME_REQUIRED",
            "Undeclared XML entity reference" => "ERR_UNDECLARED_ENTITY",
            "Unbound XML namespace prefix on element"
            | "Empty prefix or local name around ':' in QName"
            | "Multiple colons in XML QName"
            | "Unbound XML namespace prefix on attribute" => "NS_ERR_UNDEFINED_NAMESPACE",
            "XML declaration must appear at start of document"
            | "Reserved PI target 'xml' must be lowercase" => "ERR_RESERVED_XML_NAME",
            "Illegal '--' inside XML comment" => "ERR_HYPHEN_IN_COMMENT",
            "Duplicate attribute on XML element" | "Duplicate xmlns attribute" => {
                "ERR_ATTRIBUTE_REDEFINED"
            }
            "Reserved prefix 'xml' bound to wrong URI"
            | "Reserved prefix 'xmlns' cannot be declared"
            | "Reserved XML/XMLNS URI cannot be bound as default namespace" => {
                "NS_ERR_XML_NAMESPACE"
            }
            "Misplaced ']]>' in XML text outside CDATA" => "ERR_MISPLACED_CDATA_END",
            "Mismatched XML closing tag QName" => "ERR_TAG_NAME_MISMATCH",
            "Missing ';' after '&' entity reference" => "ERR_ENTITYREF_SEMICOL_MISSING",
            "Unsupported XML version (expected 1.0 or 1.1)" => "ERR_UNKNOWN_VERSION",
            "Unsupported or mislabeled XML encoding declaration" => "ERR_UNSUPPORTED_ENCODING",
            "UTF-16 declaration on byte-oriented XML"
            | "Damaged UTF-8 BOM"
            | "UTF-16 BOM without UTF-16 decoder / mislabeled encoding" => "ERR_INVALID_ENCODING",
            "Unclosed processing instruction" => "ERR_PI_NOT_FINISHED",
            "Unclosed XML comment" => "ERR_COMMENT_NOT_FINISHED",
            _ => "XML_SYNTAX",
        }
    }
}

/// Tag-Inverted Columnar Index: maps `local_hash -> dense Vec<u32>` of node indices in document order.
/// Enables O(1) rule dispatch and columnar aggregations without walking the tree!
pub const MAX_XML_DEPTH: usize = 512;

#[derive(Debug, Clone)]
pub struct TagBucketIndex {
    pub bloom128: u128,
    pub buckets: HashMap<u64, Vec<u32>>,
}

impl Default for TagBucketIndex {
    fn default() -> Self {
        Self {
            bloom128: 0,
            buckets: HashMap::new(),
        }
    }
}

impl TagBucketIndex {
    #[inline(always)]
    pub const fn hash_bloom_mask(local_hash: u64) -> u128 {
        let b1 = 1u128 << (local_hash & 127);
        let b2 = 1u128 << ((local_hash >> 17) & 127);
        b1 | b2
    }

    pub fn build(tape: &DocumentTape) -> Self {
        let mut buckets: HashMap<u64, Vec<u32>> = HashMap::with_capacity(64);
        let mut bloom128: u128 = 0;
        for (idx, &lh) in tape.local_hashes.iter().enumerate() {
            bloom128 |= Self::hash_bloom_mask(lh);
            buckets.entry(lh).or_default().push(idx as u32);
        }
        Self { bloom128, buckets }
    }

    #[inline(always)]
    pub fn may_contain(&self, local_hash: u64) -> bool {
        let m = Self::hash_bloom_mask(local_hash);
        (self.bloom128 & m) == m
    }

    #[inline]
    pub fn get(&self, local_hash: u64) -> &[u32] {
        if !self.may_contain(local_hash) {
            return &[];
        }
        self.buckets
            .get(&local_hash)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

pub fn index_xml_into_tape(buf: &[u8], tape: &mut DocumentTape) -> Result<(), ParseError> {
    let est_nodes = (buf.len() / 48).max(32);
    tape.clear(SyntaxKind::Xml);
    if tape.local_hashes.capacity() < est_nodes {
        tape.local_hashes
            .reserve(est_nodes - tape.local_hashes.capacity());
        tape.ns_hashes
            .reserve(est_nodes - tape.ns_hashes.capacity());
        tape.parents.reserve(est_nodes - tape.parents.capacity());
        tape.spans.reserve(est_nodes - tape.spans.capacity());
    }

    #[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
    {
        if std::is_x86_feature_detected!("avx512bw")
            && std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("pclmulqdq")
        {
            return unsafe { index_xml_avx512bw_pclmul(buf, tape) };
        }
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("pclmulqdq") {
            return unsafe { index_xml_avx2_pclmul(buf, tape) };
        }
    }
    #[cfg(all(target_arch = "aarch64", not(feature = "safe-only")))]
    {
        return unsafe { index_xml_neon(buf, tape) };
    }
    #[cfg(all(
        target_arch = "wasm32",
        target_feature = "simd128",
        not(feature = "safe-only")
    ))]
    {
        return unsafe { index_xml_wasm128(buf, tape) };
    }
    #[allow(unreachable_code)]
    index_xml_core(buf, tape, find_next_lt_scalar, find_tag_gt_scalar)
}

#[cfg(all(target_arch = "aarch64", not(feature = "safe-only")))]
#[target_feature(enable = "neon")]
unsafe fn find_next_lt_neon_fn(buf: &[u8], mut pos: usize) -> Option<usize> {
    use std::arch::aarch64::*;
    let lt_vec = vdupq_n_u8(b'<');
    let len = buf.len();
    while pos + 16 <= len {
        let chunk = unsafe { vld1q_u8(buf.as_ptr().add(pos)) };
        let eq = vceqq_u8(chunk, lt_vec);
        if vmaxvq_u8(eq) != 0 {
            for k in 0..16 {
                if buf[pos + k] == b'<' {
                    return Some(pos + k);
                }
            }
        }
        pos += 16;
    }
    find_next_lt_scalar(buf, pos)
}

#[cfg(all(target_arch = "aarch64", not(feature = "safe-only")))]
#[target_feature(enable = "neon")]
unsafe fn index_xml_neon(buf: &[u8], tape: &mut DocumentTape) -> Result<(), ParseError> {
    index_xml_core(
        buf,
        tape,
        |b, p| unsafe { find_next_lt_neon_fn(b, p) },
        find_tag_gt_scalar,
    )
}

#[cfg(all(
    target_arch = "wasm32",
    target_feature = "simd128",
    not(feature = "safe-only")
))]
unsafe fn find_next_lt_wasm128_fn(buf: &[u8], mut pos: usize) -> Option<usize> {
    use std::arch::wasm32::*;
    let lt_vec = u8x16_splat(b'<');
    let len = buf.len();
    while pos + 16 <= len {
        let chunk = unsafe { v128_load(buf.as_ptr().add(pos) as *const v128) };
        let mask = u8x16_bitmask(u8x16_eq(chunk, lt_vec));
        if mask != 0 {
            return Some(pos + mask.trailing_zeros() as usize);
        }
        pos += 16;
    }
    find_next_lt_scalar(buf, pos)
}

#[cfg(all(
    target_arch = "wasm32",
    target_feature = "simd128",
    not(feature = "safe-only")
))]
unsafe fn index_xml_wasm128(buf: &[u8], tape: &mut DocumentTape) -> Result<(), ParseError> {
    index_xml_core(
        buf,
        tape,
        |b, p| unsafe { find_next_lt_wasm128_fn(b, p) },
        find_tag_gt_scalar,
    )
}

#[inline(always)]
fn find_next_lt_scalar(buf: &[u8], mut pos: usize) -> Option<usize> {
    while pos < buf.len() {
        if buf[pos] == b'<' {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

#[inline(always)]
fn find_tag_gt_scalar(buf: &[u8], mut pos: usize) -> Option<usize> {
    let mut in_dq = false;
    let mut in_sq = false;
    while pos < buf.len() {
        let b = buf[pos];
        if b == b'"' && !in_sq {
            in_dq = !in_dq;
        } else if b == b'\'' && !in_dq {
            in_sq = !in_sq;
        } else if b == b'>' && !in_dq && !in_sq {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

#[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
#[target_feature(enable = "avx512f,avx512bw")]
unsafe fn find_next_lt_avx512bw_fn(buf: &[u8], mut pos: usize) -> Option<usize> {
    use std::arch::x86_64::*;
    let lt_vec = _mm512_set1_epi8(b'<' as i8);
    let len = buf.len();
    while pos + 64 <= len {
        let chunk = unsafe { _mm512_loadu_si512(buf.as_ptr().add(pos) as *const _) };
        let mask: u64 = _mm512_cmpeq_epi8_mask(chunk, lt_vec);
        if mask != 0 {
            return Some(pos + mask.trailing_zeros() as usize);
        }
        pos += 64;
    }
    unsafe { find_next_lt_avx2_fn(buf, pos) }
}

#[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
#[target_feature(enable = "avx2")]
unsafe fn find_next_lt_avx2_fn(buf: &[u8], mut pos: usize) -> Option<usize> {
    use std::arch::x86_64::*;
    let lt_vec = _mm256_set1_epi8(b'<' as i8);
    let len = buf.len();
    while pos + 32 <= len {
        let chunk = unsafe { _mm256_loadu_si256(buf.as_ptr().add(pos) as *const __m256i) };
        let mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(chunk, lt_vec)) as u32;
        if mask != 0 {
            return Some(pos + mask.trailing_zeros() as usize);
        }
        pos += 32;
    }
    find_next_lt_scalar(buf, pos)
}

#[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
#[target_feature(enable = "avx2,pclmulqdq")]
unsafe fn find_tag_gt_avx2_pclmul(buf: &[u8], mut pos: usize) -> Option<usize> {
    use std::arch::x86_64::*;
    let gt_vec = _mm256_set1_epi8(b'>' as i8);
    let dq_vec = _mm256_set1_epi8(b'"' as i8);
    let sq_vec = _mm256_set1_epi8(b'\'' as i8);
    let all_ones = _mm_set1_epi64x(-1i64);
    let len = buf.len();
    let mut in_dq_carry: u32 = 0;

    while pos + 32 <= len {
        let chunk = unsafe { _mm256_loadu_si256(buf.as_ptr().add(pos) as *const __m256i) };
        let m_sq = _mm256_movemask_epi8(_mm256_cmpeq_epi8(chunk, sq_vec)) as u32;
        if m_sq != 0 {
            break;
        }
        let m_gt = _mm256_movemask_epi8(_mm256_cmpeq_epi8(chunk, gt_vec)) as u32;
        let m_dq = _mm256_movemask_epi8(_mm256_cmpeq_epi8(chunk, dq_vec)) as u32;

        if m_dq == 0 && in_dq_carry == 0 {
            if m_gt != 0 {
                return Some(pos + m_gt.trailing_zeros() as usize);
            }
        } else {
            let cl = _mm_clmulepi64_si128(_mm_cvtsi32_si128(m_dq as i32), all_ones, 0);
            let quote_mask = (_mm_cvtsi128_si32(cl) as u32) ^ in_dq_carry;
            in_dq_carry = ((quote_mask as i32) >> 31) as u32;
            let valid_gt = m_gt & !quote_mask;
            if valid_gt != 0 {
                return Some(pos + valid_gt.trailing_zeros() as usize);
            }
        }
        pos += 32;
    }

    let mut in_dq = in_dq_carry != 0;
    let mut in_sq = false;
    while pos < len {
        let b = buf[pos];
        if b == b'"' && !in_sq {
            in_dq = !in_dq;
        } else if b == b'\'' && !in_dq {
            in_sq = !in_sq;
        } else if b == b'>' && !in_dq && !in_sq {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

#[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
#[target_feature(enable = "avx512f,avx512bw,avx2,pclmulqdq")]
unsafe fn index_xml_avx512bw_pclmul(buf: &[u8], tape: &mut DocumentTape) -> Result<(), ParseError> {
    index_xml_core(
        buf,
        tape,
        |b, p| unsafe { find_next_lt_avx512bw_fn(b, p) },
        |b, p| unsafe { find_tag_gt_avx2_pclmul(b, p) },
    )
}

#[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
#[target_feature(enable = "avx2,pclmulqdq")]
unsafe fn index_xml_avx2_pclmul(buf: &[u8], tape: &mut DocumentTape) -> Result<(), ParseError> {
    index_xml_core(
        buf,
        tape,
        |b, p| unsafe { find_next_lt_avx2_fn(b, p) },
        |b, p| unsafe { find_tag_gt_avx2_pclmul(b, p) },
    )
}

#[inline(always)]
fn is_name_delim(b: u8) -> bool {
    b <= b' ' || b == b'>' || b == b'/'
}

struct OpenFrame {
    node_idx: u32,
    content_start: usize,
    last_child: u32,
    ns_mark: usize,
}

const XML_NS_URI: &[u8] = b"http://www.w3.org/XML/1998/namespace";
const XMLNS_NS_URI: &[u8] = b"http://www.w3.org/2000/xmlns/";

#[inline]
fn is_valid_xml_char(cp: u32) -> bool {
    matches!(
        cp,
        0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

fn validate_utf8_and_xml_chars(buf: &[u8], start_pos: usize) -> Result<(), ParseError> {
    // Reject UTF-16 BOMs or damaged UTF-8 BOMs immediately
    if buf.starts_with(&[0xFF, 0xFE]) || buf.starts_with(&[0xFE, 0xFF]) {
        return Err(ParseError {
            message: "UTF-16 BOM without UTF-16 decoder / mislabeled encoding",
            byte_pos: 0,
        });
    }
    if start_pos == 0
        && buf.len() >= 2
        && buf[0] == 0xEF
        && buf[1] == 0xBB
        && (buf.len() == 2 || buf[2] != 0xBF)
    {
        return Err(ParseError {
            message: "Damaged UTF-8 BOM",
            byte_pos: 0,
        });
    }
    let s = std::str::from_utf8(&buf[start_pos..]).map_err(|e| ParseError {
        message: "Invalid UTF-8 byte sequence in XML",
        byte_pos: (start_pos + e.valid_up_to()) as u32,
    })?;
    // UTF-8 has already excluded surrogate encodings and non-scalars.
    let bytes = s.as_bytes();
    let mut byte_idx = crate::xml_scan::clean_prefix::<false>(bytes);
    while byte_idx < bytes.len() {
        let b = bytes[byte_idx];
        if (b < 32 && !matches!(b, 9 | 10 | 13))
            || (b == 0xef
                && bytes.get(byte_idx + 1) == Some(&0xbf)
                && matches!(bytes.get(byte_idx + 2), Some(0xbe | 0xbf)))
        {
            return Err(ParseError {
                message: "Illegal XML 1.0 control/non-character",
                byte_pos: (start_pos + byte_idx) as u32,
            });
        }
        byte_idx += 1;
    }
    Ok(())
}

#[inline]
fn is_xml_name_start_char(ch: char) -> bool {
    let u = ch as u32;
    ch.is_ascii_alphabetic()
        || ch == '_'
        || ch == ':'
        || matches!(
            u,
            0xC0..=0xD6
                | 0xD8..=0xF6
                | 0xF8..=0x2FF
                | 0x370..=0x37D
                | 0x37F..=0x1FFF
                | 0x200C..=0x200D
                | 0x2070..=0x218F
                | 0x2C00..=0x2FEF
                | 0x3001..=0xD7FF
                | 0xF900..=0xFDCF
                | 0xFDF0..=0xFFFD
                | 0x10000..=0xEFFFF
        )
}

#[inline]
fn is_xml_name_char(ch: char) -> bool {
    let u = ch as u32;
    is_xml_name_start_char(ch)
        || ch.is_ascii_digit()
        || ch == '-'
        || ch == '.'
        || u == 0xB7
        || matches!(u, 0x0300..=0x036F | 0x203F..=0x2040)
}

/// XML NCName, shared with XSD ID lexical validation.
pub fn valid_ncname(name: &str) -> bool {
    !name.contains(':') && validate_qname(name.as_bytes(), 0).is_ok()
}
fn validate_qname(raw: &[u8], byte_pos: usize) -> Result<(), ParseError> {
    if raw.is_empty() {
        return Err(ParseError {
            message: "Empty XML QName",
            byte_pos: byte_pos as u32,
        });
    }
    let s = std::str::from_utf8(raw).map_err(|_| ParseError {
        message: "Invalid UTF-8 in XML QName",
        byte_pos: byte_pos as u32,
    })?;
    let mut colon_count = 0usize;
    for part in s.split(':') {
        if part.is_empty() {
            return Err(ParseError {
                message: "Empty prefix or local name around ':' in QName",
                byte_pos: byte_pos as u32,
            });
        }
        let mut chars = part.chars();
        let first = chars.next().unwrap();
        if first == ':' || !is_xml_name_start_char(first) {
            return Err(ParseError {
                message: "Invalid start character in XML QName",
                byte_pos: byte_pos as u32,
            });
        }
        for c in chars {
            if c == ':' || !is_xml_name_char(c) {
                return Err(ParseError {
                    message: "Invalid character in XML QName",
                    byte_pos: byte_pos as u32,
                });
            }
        }
        colon_count += 1;
    }
    if colon_count > 2 {
        return Err(ParseError {
            message: "Multiple colons in XML QName",
            byte_pos: byte_pos as u32,
        });
    }
    Ok(())
}

fn validate_xml_text_or_attr(
    slice: &[u8],
    base_pos: usize,
    is_attr: bool,
) -> Result<(), ParseError> {
    let mut i = if slice.len() >= 32 {
        crate::xml_scan::clean_prefix::<true>(slice)
    } else {
        0
    };
    let n = slice.len();
    while i < n {
        let b = slice[i];
        if b == b'<' {
            return Err(ParseError {
                message: "Unescaped '<' inside XML text/attribute",
                byte_pos: (base_pos + i) as u32,
            });
        }
        if !is_attr && b == b']' && i + 2 < n && slice[i + 1] == b']' && slice[i + 2] == b'>' {
            return Err(ParseError {
                message: "Misplaced ']]>' in XML text outside CDATA",
                byte_pos: (base_pos + i) as u32,
            });
        }
        if b == b'&' {
            if slice
                .get(i + 1)
                .is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'&' | b'<'))
            {
                return Err(ParseError {
                    message: "Missing entity name",
                    byte_pos: (base_pos + i) as u32,
                });
            }
            let rel_semi = slice[i + 1..]
                .iter()
                .position(|&c| c == b';')
                .ok_or(ParseError {
                    message: "Missing ';' after '&' entity reference",
                    byte_pos: (base_pos + i) as u32,
                })?;
            let ent = &slice[i + 1..i + 1 + rel_semi];
            if ent.is_empty() {
                return Err(ParseError {
                    message: "Empty '&;' entity reference",
                    byte_pos: (base_pos + i) as u32,
                });
            }
            if ent[0] == b'#' {
                let cp_opt = if ent.len() > 2 && (ent[1] == b'x' || ent[1] == b'X') {
                    let hex_str = std::str::from_utf8(&ent[2..])
                        .ok()
                        .filter(|h| !h.is_empty() && h.bytes().all(|c| c.is_ascii_hexdigit()));
                    hex_str.and_then(|h| u32::from_str_radix(h, 16).ok())
                } else if ent.len() > 1 {
                    let dec_str = std::str::from_utf8(&ent[1..])
                        .ok()
                        .filter(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()));
                    dec_str.and_then(|d| d.parse::<u32>().ok())
                } else {
                    None
                };
                match cp_opt {
                    Some(cp) if is_valid_xml_char(cp) => {}
                    _ => {
                        return Err(ParseError {
                            message: "Invalid or out-of-range numeric character reference",
                            byte_pos: (base_pos + i) as u32,
                        });
                    }
                }
            } else if !matches!(ent, b"amp" | b"lt" | b"gt" | b"quot" | b"apos") {
                return Err(ParseError {
                    message: "Undeclared XML entity reference",
                    byte_pos: (base_pos + i) as u32,
                });
            }
            i += 1 + rel_semi + 1;
            continue;
        }
        i += 1;
    }
    Ok(())
}

fn validate_xml_pi_or_decl(
    pi_content: &[u8],
    lt_pos: usize,
    bom_end: usize,
) -> Result<(), ParseError> {
    if pi_content.is_empty() || pi_content[0].is_ascii_whitespace() {
        return Err(ParseError {
            message: "Whitespace immediately after '<?' in PI",
            byte_pos: lt_pos as u32,
        });
    }
    let mut t_end = 0usize;
    while t_end < pi_content.len() && !pi_content[t_end].is_ascii_whitespace() {
        t_end += 1;
    }
    let target = &pi_content[..t_end];
    validate_qname(target, lt_pos + 2)?;
    if target.contains(&b':') {
        return Err(ParseError {
            message: "Colon not allowed in PI target name",
            byte_pos: lt_pos as u32,
        });
    }
    if target.eq_ignore_ascii_case(b"xml") {
        if target != b"xml" {
            return Err(ParseError {
                message: "Reserved PI target 'xml' must be lowercase",
                byte_pos: lt_pos as u32,
            });
        }
        if lt_pos != bom_end {
            return Err(ParseError {
                message: "XML declaration must appear at start of document",
                byte_pos: lt_pos as u32,
            });
        }
        let rest = String::from_utf8_lossy(&pi_content[t_end..]);
        // Verify version="1.0" or "1.1"
        if let Some(v_idx) = rest.find("version") {
            let after_v = rest[v_idx + 7..].trim_start();
            let after_eq = after_v
                .strip_prefix('=')
                .ok_or(ParseError {
                    message: "Malformed version attribute in XML declaration",
                    byte_pos: lt_pos as u32,
                })?
                .trim_start();
            let q = after_eq.chars().next().unwrap_or(' ');
            if q != '"' && q != '\'' {
                return Err(ParseError {
                    message: "Unquoted version in XML declaration",
                    byte_pos: lt_pos as u32,
                });
            }
            let val_end = after_eq[1..].find(q).ok_or(ParseError {
                message: "Unclosed version quote in XML declaration",
                byte_pos: lt_pos as u32,
            })?;
            let ver = &after_eq[1..1 + val_end];
            if ver != "1.0" && ver != "1.1" {
                return Err(ParseError {
                    message: "Unsupported XML version (expected 1.0 or 1.1)",
                    byte_pos: lt_pos as u32,
                });
            }
        } else {
            return Err(ParseError {
                message: "Missing version in XML declaration",
                byte_pos: lt_pos as u32,
            });
        }
        if let Some(e_idx) = rest.find("encoding") {
            let after_e = rest[e_idx + 8..].trim_start();
            if let Some(after_eq) = after_e.strip_prefix('=') {
                let after_eq = after_eq.trim_start();
                let q = after_eq.chars().next().unwrap_or(' ');
                if (q == '"' || q == '\'') && after_eq[1..].find(q).is_some() {
                    let end_q = after_eq[1..].find(q).unwrap();
                    let enc = after_eq[1..1 + end_q].to_ascii_uppercase();
                    if !matches!(
                        enc.as_str(),
                        "UTF-8"
                            | "UTF8"
                            | "US-ASCII"
                            | "ASCII"
                            | "ISO-8859-1"
                            | "ISO-8859-9"
                            | "ISO-8859-15"
                            | "WINDOWS-1252"
                            | "WINDOWS-1254"
                    ) {
                        return Err(ParseError {
                            message: if enc.starts_with("UTF-16") {
                                "UTF-16 declaration on byte-oriented XML"
                            } else {
                                "Unsupported or mislabeled XML encoding declaration"
                            },
                            byte_pos: lt_pos as u32,
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

fn index_xml_core<FLt, FGt>(
    buf: &[u8],
    tape: &mut DocumentTape,
    find_lt: FLt,
    find_gt: FGt,
) -> Result<(), ParseError>
where
    FLt: Fn(&[u8], usize) -> Option<usize>,
    FGt: Fn(&[u8], usize) -> Option<usize>,
{
    let len = buf.len();
    let mut pos = 0usize;
    if len >= 3 && buf[0] == 0xEF && buf[1] == 0xBB && buf[2] == 0xBF {
        pos = 3;
    }
    let bom_end = pos;
    validate_utf8_and_xml_chars(buf, pos)?;

    let mut stack: Vec<OpenFrame> = Vec::with_capacity(32);
    let mut ns_stack: Vec<(u64, u64)> = Vec::with_capacity(16);
    // Pre-bind `xml` namespace per W3C Namespaces in XML 1.0
    let xml_pfx_h = fnv1a_64(b"xml");
    let xml_uri_h = fnv1a_64(XML_NS_URI);
    tape.intern_ns_uri(xml_uri_h, XML_NS_URI);
    ns_stack.push((xml_pfx_h, xml_uri_h));

    let mut pending_attrs: Vec<(u64, u64, u32, u16, u16, u32, u32)> = Vec::with_capacity(8);
    let mut seen_root_completed = false;

    while let Some(lt) = find_lt(buf, pos) {
        // Validate inter-tag text segment `buf[pos..lt]`
        if stack.is_empty() {
            if !trim_ascii(&buf[pos..lt]).is_empty() {
                return Err(ParseError {
                    message: "Non-whitespace character data outside root XML element",
                    byte_pos: pos as u32,
                });
            }
        } else if pos < lt {
            validate_xml_text_or_attr(&buf[pos..lt], pos, false)?;
        }

        if lt + 1 >= len {
            return Err(ParseError {
                message: if !stack.is_empty() {
                    "Unexpected EOF in nested markup"
                } else {
                    "Unexpected EOF after '<'"
                },
                byte_pos: lt as u32,
            });
        }
        let next = buf[lt + 1];

        if next == b'/' {
            let gt = find_gt(buf, lt + 2).ok_or(ParseError {
                message: if !stack.is_empty() {
                    "Unexpected EOF in nested markup"
                } else {
                    "Unclosed closing tag"
                },
                byte_pos: lt as u32,
            })?;
            let frame = stack.pop().ok_or(ParseError {
                message: "Closing tag without matching open tag",
                byte_pos: lt as u32,
            })?;
            ns_stack.truncate(frame.ns_mark);

            let mut end_name = lt + 2;
            while end_name < gt && !buf[end_name].is_ascii_whitespace() {
                end_name += 1;
            }
            if !trim_ascii(&buf[end_name..gt]).is_empty() {
                return Err(ParseError {
                    message: "Unexpected tokens inside closing tag",
                    byte_pos: end_name as u32,
                });
            }
            let close_qname = &buf[lt + 2..end_name];
            if close_qname != tape.qname_slice(buf, frame.node_idx as usize) {
                return Err(ParseError {
                    message: "Mismatched XML closing tag QName",
                    byte_pos: lt as u32,
                });
            }
            let current_len = tape.len() as u32;
            let sp = &mut tape.spans[frame.node_idx as usize];
            sp.subtree_end = current_len;
            sp.close_end_pos = gt as u32;
            if frame.node_idx + 1 == current_len && lt >= frame.content_start {
                sp.text_start = frame.content_start as u32;
                sp.text_len = (lt - frame.content_start) as u32;
            }
            if stack.is_empty() {
                seen_root_completed = true;
            }
            pos = gt + 1;
        } else if next == b'?' {
            let mut p = lt + 2;
            let mut found = None;
            while p + 1 < len {
                if buf[p] == b'?' && buf[p + 1] == b'>' {
                    found = Some(p);
                    break;
                }
                p += 1;
            }
            let end_q = found.ok_or(ParseError {
                message: "Unclosed processing instruction",
                byte_pos: lt as u32,
            })?;
            validate_xml_pi_or_decl(&buf[lt + 2..end_q], lt, bom_end)?;
            pos = end_q + 2;
        } else if next == b'!' {
            if lt + 4 <= len && &buf[lt + 2..lt + 4] == b"--" {
                let mut p = lt + 4;
                let mut found = false;
                while p + 1 < len {
                    if buf[p] == b'-' && buf[p + 1] == b'-' {
                        if p + 2 < len && buf[p + 2] == b'>' {
                            pos = p + 3;
                            found = true;
                            break;
                        } else {
                            return Err(ParseError {
                                message: "Illegal '--' inside XML comment",
                                byte_pos: p as u32,
                            });
                        }
                    }
                    p += 1;
                }
                if !found {
                    return Err(ParseError {
                        message: "Unclosed XML comment",
                        byte_pos: lt as u32,
                    });
                }
            } else if lt + 9 <= len && &buf[lt + 2..lt + 9] == b"[CDATA[" {
                if stack.is_empty() {
                    return Err(ParseError {
                        message: "CDATA section outside root element",
                        byte_pos: lt as u32,
                    });
                }
                let mut p = lt + 9;
                let mut found = false;
                while p + 2 < len {
                    if buf[p] == b']' && buf[p + 1] == b']' && buf[p + 2] == b'>' {
                        if let Some(top) = stack.last_mut() {
                            if trim_ascii(&buf[top.content_start..lt]).is_empty() {
                                top.content_start = lt + 9;
                            }
                        }
                        pos = p + 3;
                        found = true;
                        break;
                    }
                    p += 1;
                }
                if !found {
                    return Err(ParseError {
                        message: "Unclosed CDATA section",
                        byte_pos: lt as u32,
                    });
                }
            } else if lt + 9 <= len && buf[lt + 2..lt + 9].eq_ignore_ascii_case(b"DOCTYPE") {
                if !tape.is_empty() {
                    return Err(ParseError {
                        message: "Misplaced DOCTYPE after root element",
                        byte_pos: lt as u32,
                    });
                }
                if &buf[lt + 2..lt + 9] != b"DOCTYPE" {
                    return Err(ParseError {
                        message: "DOCTYPE keyword must be uppercase",
                        byte_pos: lt as u32,
                    });
                }
                let mut p = lt + 9;
                let mut bracket_depth = 0usize;
                let mut found_gt = None;
                while p < len {
                    if buf[p] == b'[' {
                        bracket_depth += 1;
                    } else if buf[p] == b']' {
                        if bracket_depth == 0 {
                            return Err(ParseError {
                                message: "Unmatched ']' in DOCTYPE",
                                byte_pos: p as u32,
                            });
                        }
                        bracket_depth -= 1;
                    } else if buf[p] == b'>' && bracket_depth == 0 {
                        found_gt = Some(p);
                        break;
                    }
                    p += 1;
                }
                let gt = found_gt.ok_or(ParseError {
                    message: "Unclosed DOCTYPE declaration",
                    byte_pos: lt as u32,
                })?;
                let doctype_body = &buf[lt + 9..gt];
                if doctype_body.windows(7).any(|w| w == b"<!ENTITY") {
                    return Err(ParseError {
                        message: "DTD ENTITY expansion forbidden (XXE/Billion-Laughs guard)",
                        byte_pos: lt as u32,
                    });
                }
                pos = gt + 1;
            } else {
                return Err(ParseError {
                    message: "Invalid '<!' XML markup declaration",
                    byte_pos: lt as u32,
                });
            }
        } else {
            if seen_root_completed {
                return Err(ParseError {
                    message: "Multiple root elements in XML document",
                    byte_pos: lt as u32,
                });
            }
            let gt = find_gt(buf, lt + 1).ok_or(ParseError {
                message: if !stack.is_empty() {
                    "Unexpected EOF in nested markup"
                } else {
                    "Unclosed opening tag"
                },
                byte_pos: lt as u32,
            })?;
            let mut name_end = lt + 1;
            while name_end < gt && !is_name_delim(buf[name_end]) {
                name_end += 1;
            }
            let raw_qname = &buf[lt + 1..name_end];
            validate_qname(raw_qname, lt + 1)?;
            let (prefix, local, local_off) = split_qname(raw_qname);
            if prefix == b"xmlns" {
                return Err(ParseError {
                    message: "Element cannot use reserved 'xmlns' prefix",
                    byte_pos: (lt + 1) as u32,
                });
            }
            let local_hash = fnv1a_64(local);
            let self_closing = buf[gt - 1] == b'/';
            if self_closing && gt - 1 > name_end && buf[gt - 1] == b'/' {
                // Ensure no trailing characters after '/' before '>' (guaranteed by gt - 1)
            }
            let attr_end = if self_closing { gt - 1 } else { gt };
            if !self_closing && name_end < attr_end && !buf[name_end].is_ascii_whitespace() {
                return Err(ParseError {
                    message: "Invalid delimiter after XML element name",
                    byte_pos: name_end as u32,
                });
            }
            if self_closing && name_end < attr_end && !buf[name_end].is_ascii_whitespace() {
                return Err(ParseError {
                    message: "Invalid delimiter before '/>'",
                    byte_pos: name_end as u32,
                });
            }

            let ns_mark = ns_stack.len();
            pending_attrs.clear();

            if name_end < attr_end {
                parse_tag_attributes(
                    buf,
                    name_end,
                    attr_end,
                    &mut ns_stack,
                    tape,
                    &mut pending_attrs,
                )?;
            }

            let prefix_hash = if prefix.is_empty() {
                0
            } else {
                fnv1a_64(prefix)
            };
            let elem_ns_hash = if prefix.is_empty() {
                resolve_ns(&ns_stack, 0).unwrap_or(0)
            } else {
                match resolve_ns(&ns_stack, prefix_hash) {
                    Some(uh) if uh != 0 => uh,
                    _ => {
                        return Err(ParseError {
                            message: "Unbound XML namespace prefix on element",
                            byte_pos: (lt + 1) as u32,
                        });
                    }
                }
            };

            let attr_first = tape.attrs.len() as u32;
            let mut resolved_attrs: Vec<(u64, u64)> = Vec::with_capacity(pending_attrs.len());
            for &(a_pfx_h, a_loc_h, ns_start, n_len, l_off, v_start, v_len) in &pending_attrs {
                let a_ns_h = if a_pfx_h == 0 {
                    0
                } else {
                    match resolve_ns(&ns_stack, a_pfx_h) {
                        Some(uh) if uh != 0 => uh,
                        _ => {
                            return Err(ParseError {
                                message: "Unbound XML namespace prefix on attribute",
                                byte_pos: ns_start,
                            });
                        }
                    }
                };
                if resolved_attrs.contains(&(a_ns_h, a_loc_h)) {
                    return Err(ParseError {
                        message: "Duplicate attribute on XML element",
                        byte_pos: ns_start,
                    });
                }
                resolved_attrs.push((a_ns_h, a_loc_h));
                tape.attrs.push(AttrEntry {
                    local_hash: a_loc_h,
                    ns_hash: a_ns_h,
                    name_start: ns_start,
                    name_len: n_len,
                    local_off: l_off,
                    val_start: v_start,
                    val_len: v_len,
                });
            }
            let attr_count = pending_attrs.len() as u16;

            let parent = stack.last().map(|f| f.node_idx).unwrap_or(NO_NODE);
            if stack.len() >= MAX_XML_DEPTH {
                return Err(ParseError {
                    message: "Maximum XML nesting depth (512) exceeded",
                    byte_pos: lt as u32,
                });
            }
            let depth = stack.len() as u16;
            let idx = tape.push_node(
                local_hash,
                elem_ns_hash,
                parent,
                SpanMeta {
                    byte_pos: lt as u32,
                    close_end_pos: gt as u32,
                    subtree_end: 0,
                    first_child: NO_NODE,
                    next_sibling: NO_NODE,
                    qname_start: (lt + 1) as u32,
                    qname_len: raw_qname.len() as u16,
                    local_off: local_off as u16,
                    depth,
                    attr_count,
                    attr_first,
                    text_start: 0,
                    text_len: 0,
                },
            );

            if let Some(parent_frame) = stack.last_mut() {
                if parent_frame.last_child == NO_NODE {
                    tape.spans[parent_frame.node_idx as usize].first_child = idx;
                } else {
                    tape.spans[parent_frame.last_child as usize].next_sibling = idx;
                }
                parent_frame.last_child = idx;
            }

            if self_closing {
                tape.spans[idx as usize].subtree_end = idx + 1;
                ns_stack.truncate(ns_mark);
                if stack.is_empty() {
                    seen_root_completed = true;
                }
            } else {
                stack.push(OpenFrame {
                    node_idx: idx,
                    content_start: gt + 1,
                    last_child: NO_NODE,
                    ns_mark,
                });
            }
            pos = gt + 1;
        }
    }

    if let Some(unclosed) = stack.last() {
        return Err(ParseError {
            message: "Unclosed XML element at EOF",
            byte_pos: tape.spans[unclosed.node_idx as usize].byte_pos,
        });
    }
    if tape.is_empty() {
        return Err(ParseError {
            message: "Empty XML document",
            byte_pos: 0,
        });
    }
    if pos < len && !trim_ascii(&buf[pos..len]).is_empty() {
        return Err(ParseError {
            message: "Trailing non-whitespace data after root XML element",
            byte_pos: pos as u32,
        });
    }
    Ok(())
}

#[inline]
fn resolve_ns(ns_stack: &[(u64, u64)], prefix_hash: u64) -> Option<u64> {
    for &(ph, uh) in ns_stack.iter().rev() {
        if ph == prefix_hash {
            return Some(uh);
        }
    }
    None
}

fn parse_tag_attributes(
    buf: &[u8],
    start: usize,
    end: usize,
    ns_stack: &mut Vec<(u64, u64)>,
    tape: &mut DocumentTape,
    pending_attrs: &mut Vec<(u64, u64, u32, u16, u16, u32, u32)>,
) -> Result<(), ParseError> {
    let mut i = start;
    let mut seen_xmlns: Vec<u64> = Vec::new();
    while i < end {
        let ws_start = i;
        while i < end && buf[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end {
            break;
        }
        if i == ws_start {
            return Err(ParseError {
                message: "Missing whitespace between XML attributes",
                byte_pos: i as u32,
            });
        }
        let k_start = i;
        while i < end && buf[i] != b'=' && !buf[i].is_ascii_whitespace() {
            i += 1;
        }
        let k_end = i;
        let key = &buf[k_start..k_end];
        validate_qname(key, k_start)?;

        while i < end && buf[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end || buf[i] != b'=' {
            return Err(ParseError {
                message: "Expected '=' after XML attribute name",
                byte_pos: k_start as u32,
            });
        }
        i += 1;
        while i < end && buf[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end || (buf[i] != b'"' && buf[i] != b'\'') {
            return Err(ParseError {
                message: "Expected quote around XML attribute value",
                byte_pos: i as u32,
            });
        }
        let quote = buf[i];
        i += 1;
        let v_start = i;
        while i < end && buf[i] != quote {
            i += 1;
        }
        if i >= end {
            return Err(ParseError {
                message: "Unclosed quote in XML attribute value",
                byte_pos: v_start as u32,
            });
        }
        let v_end = i;
        i += 1;

        let val = &buf[v_start..v_end];
        validate_xml_text_or_attr(val, v_start, true)?;

        if key == b"xmlns" {
            if seen_xmlns.contains(&0) {
                return Err(ParseError {
                    message: "Duplicate xmlns attribute",
                    byte_pos: k_start as u32,
                });
            }
            seen_xmlns.push(0);
            if val == XML_NS_URI || val == XMLNS_NS_URI {
                return Err(ParseError {
                    message: "Reserved XML/XMLNS URI cannot be bound as default namespace",
                    byte_pos: k_start as u32,
                });
            }
            let uh = if val.is_empty() { 0 } else { fnv1a_64(val) };
            tape.intern_ns_uri(uh, val);
            ns_stack.push((0, uh));
        } else if let Some(pfx) = key.strip_prefix(b"xmlns:") {
            if pfx == b"xmlns" {
                return Err(ParseError {
                    message: "Reserved prefix 'xmlns' cannot be declared",
                    byte_pos: k_start as u32,
                });
            }
            if pfx == b"xml" && val != XML_NS_URI {
                return Err(ParseError {
                    message: "Reserved prefix 'xml' bound to wrong URI",
                    byte_pos: k_start as u32,
                });
            }
            if pfx != b"xml" && (val == XML_NS_URI || val == XMLNS_NS_URI || val.is_empty()) {
                return Err(ParseError {
                    message: "Invalid or empty namespace URI binding on xmlns:prefix",
                    byte_pos: k_start as u32,
                });
            }
            let ph = fnv1a_64(pfx);
            if seen_xmlns.contains(&ph) {
                return Err(ParseError {
                    message: "Duplicate xmlns:prefix attribute",
                    byte_pos: k_start as u32,
                });
            }
            seen_xmlns.push(ph);
            let uh = fnv1a_64(val);
            tape.intern_ns_uri(uh, val);
            ns_stack.push((ph, uh));
        } else {
            let (apfx, aloc, l_off) = split_qname(key);
            let apfx_h = if apfx.is_empty() { 0 } else { fnv1a_64(apfx) };
            let aloc_h = fnv1a_64(aloc);
            pending_attrs.push((
                apfx_h,
                aloc_h,
                k_start as u32,
                (k_end - k_start) as u16,
                l_off as u16,
                v_start as u32,
                (v_end - v_start) as u32,
            ));
        }
    }
    Ok(())
}

#[cfg(kani)]
#[kani::proof]
fn xml_name_boundary() {
    let b = kani::any::<u8>();
    assert_eq!(is_name_delim(b), matches!(b, 0..=32 | 47 | 62));
}
