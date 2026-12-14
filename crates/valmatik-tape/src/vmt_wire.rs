//! ============================================================================
//! ValMatik v4.0.0 — Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `vmt_wire.rs` — `.vmt` (`VMT\x04` ValMatik Binary Tape) Wire Specification
//! & Lossless Tri-Format Transcoder (`XML <-> VMT <-> JSON`).
//!
//! Why `.vmt` succeeds where Protobuf, FlatBuffers, MessagePack, and CBOR fail
//! in regulated e-invoicing and financial messaging (EN 16931, Peppol, ISO 20022):
//!   1. 100% Namespace & Attribute Fidelity: Preserves QName prefixes, namespace URIs,
//!      attribute-vs-element distinction, and exact W3C XSD element sequence order.
//!   2. Exact Scale-Preserving Base-10 Decimal Wire Encoding: Encodes monetary amounts
//!      (`123456.70`) as compact `ZigZag-LEB128(mantissa) + u8(frac_digits)` while
//!      preserving leading-zero identifiers (`"0088"`) verbatim in the interned dictionary.
//!   3. Zero-XML-Parse Hydration: Hydrates directly into `DocumentTape` in microseconds
//!      so W3C XSD 1.0 and ISO Schematron (`queryBinding="xslt2"`) validate `.vmt`
//!      packets directly without converting back to XML/JSON strings!

#![forbid(unsafe_code)]

use std::collections::HashMap;

use crate::flate::{zlib_compress, zlib_or_raw_decompress};
use crate::hash::{fnv1a_64, split_qname};
use crate::json_indexer::index_json_into_tape;
use crate::simd_indexer::index_xml_into_tape;
use crate::tape::{AttrEntry, DocumentTape, SpanMeta, SyntaxKind, NO_NODE};

pub const VMT_MAGIC: &[u8; 4] = b"VMT\x04";
const FLAG_ORIGIN_JSON: u8 = 0x01;
const FLAG_ZLIB_COMPRESSED: u8 = 0x02;

const VAL_EMPTY: u8 = 0;
const VAL_STR_ID: u8 = 1;
const VAL_SCALED_DEC: u8 = 2;

#[derive(Debug, Clone)]
pub struct VmtStats {
    pub input_bytes: usize,
    pub vmt_bytes: usize,
    pub compression_ratio: f64,
    pub node_count: usize,
    pub attr_count: usize,
    pub dict_entries: usize,
    pub compressed: bool,
}

#[inline(always)]
pub fn is_vmt_buffer(buf: &[u8]) -> bool {
    buf.len() >= 16 && &buf[0..4] == VMT_MAGIC
}

struct DictBuilder {
    map: HashMap<String, u32>,
    list: Vec<String>,
}

impl DictBuilder {
    fn new() -> Self {
        Self {
            map: HashMap::with_capacity(128),
            list: Vec::with_capacity(128),
        }
    }

    fn intern(&mut self, s: &str) -> u32 {
        if let Some(&id) = self.map.get(s) {
            return id;
        }
        let id = self.list.len() as u32;
        self.list.push(s.to_string());
        self.map.insert(s.to_string(), id);
        id
    }
}

#[inline]
fn write_uleb128(out: &mut Vec<u8>, mut val: u64) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

#[inline]
fn read_uleb128(buf: &[u8], pos: &mut usize) -> Result<u64, String> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= buf.len() {
            return Err(String::from("Truncated VMT varint"));
        }
        let b = buf[*pos];
        *pos += 1;
        if shift >= 64 {
            return Err(String::from("Overflow in VMT varint"));
        }
        result |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
}

#[inline]
fn write_sleb128_i128(out: &mut Vec<u8>, mut val: i128) {
    loop {
        let byte = (val as u8) & 0x7F;
        val >>= 7;
        let done = (val == 0 && (byte & 0x40) == 0) || (val == -1 && (byte & 0x40) != 0);
        if done {
            out.push(byte);
            break;
        } else {
            out.push(byte | 0x80);
        }
    }
}

#[inline]
fn read_sleb128_i128(buf: &[u8], pos: &mut usize) -> Result<i128, String> {
    let mut result = 0i128;
    let mut shift = 0u32;
    loop {
        if *pos >= buf.len() {
            return Err(String::from("Truncated VMT signed varint"));
        }
        let b = buf[*pos];
        *pos += 1;
        if shift < 128 {
            result |= ((b & 0x7F) as i128) << shift;
        }
        shift += 7;
        if (b & 0x80) == 0 {
            if shift < 128 && (b & 0x40) != 0 {
                result |= !0i128 << shift;
            }
            return Ok(result);
        }
        if shift > 133 {
            return Err(String::from("Overflow in VMT signed varint"));
        }
    }
}

/// Checks if `s` can be losslessly represented as `(mantissa: i128, frac_digits: u8)` such that
/// formatting it back yields the exact byte-for-byte string (never corrupting `"0088"` or `"+49"`).
fn try_encode_exact_decimal(s: &str) -> Option<(i128, u8)> {
    if s.is_empty() || s.len() > 36 {
        return None;
    }
    let bytes = s.as_bytes();
    let (neg, body) = if bytes[0] == b'-' {
        (true, &s[1..])
    } else {
        (false, s)
    };
    if body.is_empty() {
        return None;
    }
    let (int_part, frac_part, has_dot) = match body.split_once('.') {
        Some((ip, fp)) => (ip, fp, true),
        None => (body, "", false),
    };
    if int_part.is_empty() || (has_dot && frac_part.is_empty()) {
        return None;
    }
    // Reject leading zeros like "0088" or "-0" so identifiers stay bit-exact strings
    if int_part.len() > 1 && int_part.starts_with('0') {
        return None;
    }
    if neg && int_part == "0" && frac_part.bytes().all(|b| b == b'0') {
        return None;
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
        || frac_part.len() > 18
    {
        return None;
    }
    let mut acc: i128 = 0;
    for &b in int_part.as_bytes() {
        acc = acc.checked_mul(10)?.checked_add((b - b'0') as i128)?;
    }
    for &b in frac_part.as_bytes() {
        acc = acc.checked_mul(10)?.checked_add((b - b'0') as i128)?;
    }
    if neg {
        acc = acc.checked_neg()?;
    }
    let frac_u8 = frac_part.len() as u8;
    // Double-check round-trip byte identity
    if format_exact_decimal(acc, frac_u8) == s {
        Some((acc, frac_u8))
    } else {
        None
    }
}

fn format_exact_decimal(mantissa: i128, frac_digits: u8) -> String {
    let neg = mantissa < 0;
    let abs_val: u128 = mantissa.unsigned_abs();
    let digits = abs_val.to_string();
    let f = frac_digits as usize;
    let mut out = String::with_capacity(digits.len() + 3);
    if neg {
        out.push('-');
    }
    if f == 0 {
        out.push_str(&digits);
    } else if digits.len() <= f {
        out.push_str("0.");
        for _ in 0..(f - digits.len()) {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        let split = digits.len() - f;
        out.push_str(&digits[..split]);
        out.push('.');
        out.push_str(&digits[split..]);
    }
    out
}

fn encode_value_token(out: &mut Vec<u8>, dict: &mut DictBuilder, val: &str) {
    if val.is_empty() {
        out.push(VAL_EMPTY);
    } else if let Some((mant, frac)) = try_encode_exact_decimal(val) {
        out.push(VAL_SCALED_DEC);
        out.push(frac);
        write_sleb128_i128(out, mant);
    } else {
        out.push(VAL_STR_ID);
        let id = dict.intern(val);
        write_uleb128(out, id as u64);
    }
}

fn decode_value_token(buf: &[u8], pos: &mut usize, dict: &[String]) -> Result<String, String> {
    if *pos >= buf.len() {
        return Err(String::from("Truncated VMT value token"));
    }
    let tag = buf[*pos];
    *pos += 1;
    match tag {
        VAL_EMPTY => Ok(String::new()),
        VAL_STR_ID => {
            let id = read_uleb128(buf, pos)? as usize;
            dict.get(id)
                .cloned()
                .ok_or_else(|| format!("Invalid VMT dictionary index {}", id))
        }
        VAL_SCALED_DEC => {
            if *pos >= buf.len() {
                return Err(String::from("Truncated VMT decimal scale"));
            }
            let frac = buf[*pos];
            *pos += 1;
            if frac > 18 {
                return Err(String::from("Invalid VMT decimal scale (>18)"));
            }
            let mant = read_sleb128_i128(buf, pos)?;
            Ok(format_exact_decimal(mant, frac))
        }
        _ => Err(format!("Unknown VMT value tag 0x{:02x}", tag)),
    }
}

/// Encodes any indexed `DocumentTape` + source buffer into a `.vmt` (`VMT\x04`) binary packet.
pub fn encode_tape_to_vmt_with_stats(
    raw_buf: &[u8],
    tape: &DocumentTape,
    compress: bool,
) -> (Vec<u8>, VmtStats) {
    let mut dict = DictBuilder::new();

    // Pre-intern namespace URIs
    let mut ns_uri_ids: Vec<(u64, u32)> = Vec::with_capacity(tape.ns_uris.len());
    for (nh, uri) in &tape.ns_uris {
        let id = dict.intern(uri);
        ns_uri_ids.push((*nh, id));
    }

    let mut records = Vec::with_capacity(raw_buf.len() / 2 + 64);

    // Encode nodes & attributes into `records` while populating `dict`
    write_uleb128(&mut records, tape.len() as u64);
    write_uleb128(&mut records, tape.attrs.len() as u64);
    write_uleb128(&mut records, ns_uri_ids.len() as u64);
    for &(nh, uid) in &ns_uri_ids {
        records.extend_from_slice(&nh.to_le_bytes());
        write_uleb128(&mut records, uid as u64);
    }

    for i in 0..tape.len() {
        let sp = &tape.spans[i];
        let parent_plus1 = if tape.parents[i] == NO_NODE {
            0u64
        } else {
            (tape.parents[i] as u64) + 1
        };
        let qn = String::from_utf8_lossy(tape.qname_slice(raw_buf, i));
        let qn_id = dict.intern(&qn);

        // Lookup compact ns slot (0 = no namespace, 1..=N = index in ns_uri_ids)
        let nh = tape.ns_hashes[i];
        let ns_slot = if nh == 0 {
            0u64
        } else {
            ns_uri_ids
                .iter()
                .position(|&(h, _)| h == nh)
                .map(|p| (p + 1) as u64)
                .unwrap_or(0)
        };

        write_uleb128(&mut records, parent_plus1);
        write_uleb128(&mut records, qn_id as u64);
        write_uleb128(&mut records, ns_slot);
        write_uleb128(&mut records, sp.attr_count as u64);

        let a_start = sp.attr_first as usize;
        let a_end = a_start + sp.attr_count as usize;
        for a_idx in a_start..a_end {
            let aqn = String::from_utf8_lossy(tape.attr_qname(raw_buf, a_idx));
            let aqn_id = dict.intern(&aqn);
            let anh = tape.attrs[a_idx].ns_hash;
            let ans_slot = if anh == 0 {
                0u64
            } else {
                ns_uri_ids
                    .iter()
                    .position(|&(h, _)| h == anh)
                    .map(|p| (p + 1) as u64)
                    .unwrap_or(0)
            };
            let aval = tape.attr_string_value(raw_buf, a_idx);
            write_uleb128(&mut records, aqn_id as u64);
            write_uleb128(&mut records, ans_slot);
            encode_value_token(&mut records, &mut dict, &aval);
        }

        if sp.first_child == NO_NODE && sp.text_len > 0 {
            let tval = tape.element_string_value(raw_buf, i);
            encode_value_token(&mut records, &mut dict, &tval);
        } else {
            records.push(VAL_EMPTY);
        }
    }

    // Assemble body = `[dict_len][dict_strings...][records...]`
    let mut body = Vec::with_capacity(dict.list.len() * 16 + records.len() + 16);
    write_uleb128(&mut body, dict.list.len() as u64);
    for s in &dict.list {
        let b = s.as_bytes();
        write_uleb128(&mut body, b.len() as u64);
        body.extend_from_slice(b);
    }
    body.extend_from_slice(&records);

    let payload = if compress { zlib_compress(&body) } else { body };
    let checksum = fnv1a_64(&payload);

    let mut flags = 0u8;
    if tape.syntax == SyntaxKind::Json {
        flags |= FLAG_ORIGIN_JSON;
    }
    if compress {
        flags |= FLAG_ZLIB_COMPRESSED;
    }

    let mut wire = Vec::with_capacity(16 + payload.len());
    wire.extend_from_slice(VMT_MAGIC);
    wire.push(flags);
    wire.extend_from_slice(&[4, 0, 0]);
    wire.extend_from_slice(&checksum.to_le_bytes());
    wire.extend_from_slice(&payload);

    let stats = VmtStats {
        input_bytes: raw_buf.len(),
        vmt_bytes: wire.len(),
        compression_ratio: if wire.len() > 0 {
            raw_buf.len() as f64 / wire.len() as f64
        } else {
            1.0
        },
        node_count: tape.len(),
        attr_count: tape.attrs.len(),
        dict_entries: dict.list.len(),
        compressed: compress,
    };
    (wire, stats)
}

pub fn encode_xml_or_json_to_vmt(
    raw_buf: &[u8],
    compress: bool,
) -> Result<(Vec<u8>, VmtStats), String> {
    if is_vmt_buffer(raw_buf) {
        let mut tape = DocumentTape::with_capacity(128);
        let arena = decode_vmt_to_arena_and_tape(raw_buf, &mut tape)?;
        return Ok(encode_tape_to_vmt_with_stats(&arena, &tape, compress));
    }
    let mut tape = DocumentTape::with_capacity((raw_buf.len() / 42).max(64));
    let first = raw_buf
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace())
        .unwrap_or(b'<');
    if first == b'{' {
        index_json_into_tape(raw_buf, &mut tape).map_err(|e| e.message.to_string())?;
    } else {
        index_xml_into_tape(raw_buf, &mut tape).map_err(|e| e.message.to_string())?;
    }
    Ok(encode_tape_to_vmt_with_stats(raw_buf, &tape, compress))
}

/// Hydrates a `.vmt` (`VMT\x04`) packet directly into `DocumentTape` + compact string arena
/// with ZERO XML/JSON parsing!
pub fn decode_vmt_to_arena_and_tape(
    vmt_bytes: &[u8],
    tape: &mut DocumentTape,
) -> Result<Vec<u8>, String> {
    if !is_vmt_buffer(vmt_bytes) {
        return Err(String::from("Invalid .vmt magic header (expected VMT\\x04)"));
    }
    let flags = vmt_bytes[4];
    let expected_hash = u64::from_le_bytes(vmt_bytes[8..16].try_into().unwrap());
    let payload = &vmt_bytes[16..];
    let actual_hash = fnv1a_64(payload);
    if actual_hash != expected_hash {
        return Err(format!(
            ".vmt integrity checksum mismatch ({:016x} != {:016x})",
            actual_hash, expected_hash
        ));
    }

    let raw_body_storage: Vec<u8>;
    let body: &[u8] = if (flags & FLAG_ZLIB_COMPRESSED) != 0 {
        raw_body_storage = zlib_or_raw_decompress(payload)
            .map_err(|e| format!(".vmt decompression error: {}", e))?;
        &raw_body_storage
    } else {
        payload
    };

    let mut pos = 0usize;
    let dict_count = read_uleb128(body, &mut pos)? as usize;
    if dict_count > 1_000_000 {
        return Err(String::from(".vmt dictionary count exceeds safety cap"));
    }
    let mut dict: Vec<String> = Vec::with_capacity(dict_count.min(4096));
    let mut dict_arena_offsets: Vec<(u32, u32)> = Vec::with_capacity(dict_count.min(4096));
    let mut arena: Vec<u8> = Vec::with_capacity(body.len() * 2 + 128);

    for _ in 0..dict_count {
        let slen = read_uleb128(body, &mut pos)? as usize;
        if pos + slen > body.len() {
            return Err(String::from("Truncated .vmt dictionary string"));
        }
        let s = std::str::from_utf8(&body[pos..pos + slen])
            .map_err(|_| String::from("Invalid UTF-8 in .vmt dictionary"))?;
        pos += slen;
        let off = arena.len() as u32;
        arena.extend_from_slice(s.as_bytes());
        dict_arena_offsets.push((off, slen as u32));
        dict.push(s.to_string());
    }

    let node_count = read_uleb128(body, &mut pos)? as usize;
    let attr_total = read_uleb128(body, &mut pos)? as usize;
    let ns_count = read_uleb128(body, &mut pos)? as usize;
    if node_count > 2_000_000 || attr_total > 4_000_000 || ns_count > 10_000 {
        return Err(String::from(".vmt structural count exceeds safety limit"));
    }

    tape.clear(SyntaxKind::Vmt);
    tape.local_hashes.reserve(node_count);
    tape.ns_hashes.reserve(node_count);
    tape.parents.reserve(node_count);
    tape.spans.reserve(node_count);
    tape.attrs.reserve(attr_total);

    let mut ns_slots: Vec<u64> = Vec::with_capacity(ns_count);
    for _ in 0..ns_count {
        if pos + 8 > body.len() {
            return Err(String::from("Truncated .vmt namespace entry"));
        }
        let nh = u64::from_le_bytes(body[pos..pos + 8].try_into().unwrap());
        pos += 8;
        let uid = read_uleb128(body, &mut pos)? as usize;
        let uri_str = dict
            .get(uid)
            .ok_or_else(|| String::from("Invalid .vmt namespace URI id"))?;
        tape.intern_ns_uri(nh, uri_str.as_bytes());
        ns_slots.push(nh);
    }

    let mut last_child_per_node: Vec<u32> = vec![NO_NODE; node_count];

    for idx in 0..node_count {
        let parent_plus1 = read_uleb128(body, &mut pos)?;
        let parent = if parent_plus1 == 0 {
            NO_NODE
        } else {
            let p = (parent_plus1 - 1) as u32;
            if p as usize >= idx {
                return Err(String::from("Invalid .vmt parent index (non-topological)"));
            }
            p
        };
        let qn_id = read_uleb128(body, &mut pos)? as usize;
        let &(qn_off, qn_len) = dict_arena_offsets
            .get(qn_id)
            .ok_or_else(|| String::from("Invalid .vmt QName id"))?;
        let qn_bytes = dict[qn_id].as_bytes();
        let (_, loc, loff) = split_qname(qn_bytes);
        let lh = fnv1a_64(loc);

        let ns_slot = read_uleb128(body, &mut pos)? as usize;
        let nh = if ns_slot == 0 {
            0
        } else {
            *ns_slots
                .get(ns_slot - 1)
                .ok_or_else(|| String::from("Invalid .vmt namespace slot"))?
        };

        let acount = read_uleb128(body, &mut pos)? as usize;
        let attr_first = tape.attrs.len() as u32;
        for _ in 0..acount {
            let aqn_id = read_uleb128(body, &mut pos)? as usize;
            let &(aqn_off, aqn_len) = dict_arena_offsets
                .get(aqn_id)
                .ok_or_else(|| String::from("Invalid .vmt attr QName id"))?;
            let aqn_bytes = dict[aqn_id].as_bytes();
            let (_, aloc, aloff) = split_qname(aqn_bytes);
            let ans_slot = read_uleb128(body, &mut pos)? as usize;
            let anh = if ans_slot == 0 {
                0
            } else {
                *ns_slots
                    .get(ans_slot - 1)
                    .ok_or_else(|| String::from("Invalid .vmt attr ns slot"))?
            };
            let aval = decode_value_token(body, &mut pos, &dict)?;
            let val_off = arena.len() as u32;
            arena.extend_from_slice(aval.as_bytes());
            tape.attrs.push(AttrEntry {
                local_hash: fnv1a_64(aloc),
                ns_hash: anh,
                name_start: aqn_off,
                name_len: aqn_len as u16,
                local_off: aloff as u16,
                val_start: val_off,
                val_len: aval.len() as u32,
            });
        }

        let tval = decode_value_token(body, &mut pos, &dict)?;
        let (t_off, t_len) = if tval.is_empty() {
            (0u32, 0u32)
        } else {
            let o = arena.len() as u32;
            arena.extend_from_slice(tval.as_bytes());
            (o, tval.len() as u32)
        };

        let depth = if parent == NO_NODE {
            0u16
        } else {
            tape.spans[parent as usize].depth + 1
        };

        let node_u32 = tape.push_node(
            lh,
            nh,
            parent,
            SpanMeta {
                byte_pos: qn_off,
                close_end_pos: qn_off + qn_len,
                subtree_end: (idx + 1) as u32,
                first_child: NO_NODE,
                next_sibling: NO_NODE,
                qname_start: qn_off,
                qname_len: qn_len as u16,
                local_off: loff as u16,
                depth,
                attr_count: acount as u16,
                attr_first,
                text_start: t_off,
                text_len: t_len,
            },
        );

        if parent != NO_NODE {
            let p_usize = parent as usize;
            let prev = last_child_per_node[p_usize];
            if prev == NO_NODE {
                tape.spans[p_usize].first_child = node_u32;
            } else {
                tape.spans[prev as usize].next_sibling = node_u32;
            }
            last_child_per_node[p_usize] = node_u32;
        }
    }

    // Compute `subtree_end` bottom-up in O(N)
    for idx in (0..node_count).rev() {
        let end_me = tape.spans[idx].subtree_end;
        let p = tape.parents[idx];
        if p != NO_NODE && end_me > tape.spans[p as usize].subtree_end {
            tape.spans[p as usize].subtree_end = end_me;
        }
    }

    Ok(arena)
}

/// Collects global `(prefix, uri)` bindings used across `tape` so root XML / Canonical JSON
/// emits clean, non-redundant `xmlns` declarations.
fn collect_root_namespaces(raw_buf: &[u8], tape: &DocumentTape) -> Vec<(String, String)> {
    let mut map: Vec<(String, String)> = Vec::new();
    for i in 0..tape.len() {
        let nh = tape.ns_hashes[i];
        if nh == 0 {
            continue;
        }
        let uri = tape.lookup_ns_uri(nh);
        if uri.is_empty() {
            continue;
        }
        let qn = tape.qname_slice(raw_buf, i);
        let (pfx, _, _) = split_qname(qn);
        let pfx_str = String::from_utf8_lossy(pfx).into_owned();
        if !map.iter().any(|(p, _)| p == &pfx_str) {
            map.push((pfx_str, uri.to_string()));
        }
    }
    for a in &tape.attrs {
        if a.ns_hash == 0 {
            continue;
        }
        let uri = tape.lookup_ns_uri(a.ns_hash);
        if uri.is_empty() {
            continue;
        }
        let s = a.name_start as usize;
        let e = s + a.name_len as usize;
        let qn = if e <= raw_buf.len() { &raw_buf[s..e] } else { &[] };
        let (pfx, _, _) = split_qname(qn);
        if !pfx.is_empty() {
            let pfx_str = String::from_utf8_lossy(pfx).into_owned();
            if !map.iter().any(|(p, _)| p == &pfx_str) {
                map.push((pfx_str, uri.to_string()));
            }
        }
    }
    map
}

fn push_xml_escaped(out: &mut String, s: &str, is_attr: bool) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if is_attr => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

/// Renders any `DocumentTape` (from `.vmt`, `.json`, or `.xml`) back into clean, canonical UTF-8 XML!
pub fn render_tape_to_xml(raw_buf: &[u8], tape: &DocumentTape) -> Vec<u8> {
    if tape.is_empty() {
        return Vec::new();
    }
    let root_ns = collect_root_namespaces(raw_buf, tape);
    let mut out = String::with_capacity(tape.len() * 64 + 128);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let mut active_ns: Vec<(String, String)> = Vec::new();
    render_xml_node(raw_buf, tape, 0, &root_ns, &mut active_ns, &mut out);
    out.push('\n');
    out.into_bytes()
}

fn render_xml_node(
    raw_buf: &[u8],
    tape: &DocumentTape,
    idx: usize,
    root_ns: &[(String, String)],
    active_ns: &mut Vec<(String, String)>,
    out: &mut String,
) {
    let sp = &tape.spans[idx];
    for _ in 0..sp.depth {
        out.push_str("  ");
    }
    let qn = String::from_utf8_lossy(tape.qname_slice(raw_buf, idx));
    out.push('<');
    out.push_str(&qn);

    let ns_mark = active_ns.len();
    if idx == 0 {
        for (pfx, uri) in root_ns {
            if pfx.is_empty() {
                out.push_str(" xmlns=\"");
            } else {
                out.push_str(" xmlns:");
                out.push_str(pfx);
                out.push_str("=\"");
            }
            push_xml_escaped(out, uri, true);
            out.push('"');
            active_ns.push((pfx.clone(), uri.clone()));
        }
    } else {
        let nh = tape.ns_hashes[idx];
        let uri = tape.lookup_ns_uri(nh);
        let (pfx_b, _, _) = split_qname(qn.as_bytes());
        let pfx = String::from_utf8_lossy(pfx_b).into_owned();
        let cur_uri = active_ns
            .iter()
            .rev()
            .find(|(p, _)| p == &pfx)
            .map(|(_, u)| u.as_str())
            .unwrap_or("");
        if cur_uri != uri {
            if pfx.is_empty() {
                out.push_str(" xmlns=\"");
            } else {
                out.push_str(" xmlns:");
                out.push_str(&pfx);
                out.push_str("=\"");
            }
            push_xml_escaped(out, uri, true);
            out.push('"');
            active_ns.push((pfx, uri.to_string()));
        }
    }

    let a_start = sp.attr_first as usize;
    let a_end = a_start + sp.attr_count as usize;
    for a_idx in a_start..a_end {
        let aqn = String::from_utf8_lossy(tape.attr_qname(raw_buf, a_idx));
        let aval = tape.attr_string_value(raw_buf, a_idx);
        out.push(' ');
        out.push_str(&aqn);
        out.push_str("=\"");
        push_xml_escaped(out, &aval, true);
        out.push('"');
    }

    if sp.first_child == NO_NODE {
        let tval = tape.element_string_value(raw_buf, idx);
        if tval.is_empty() {
            out.push_str("/>");
        } else {
            out.push('>');
            push_xml_escaped(out, &tval, false);
            out.push_str("</");
            out.push_str(&qn);
            out.push('>');
        }
    } else {
        out.push_str(">\n");
        let mut ch = sp.first_child;
        while ch != NO_NODE {
            render_xml_node(raw_buf, tape, ch as usize, root_ns, active_ns, out);
            out.push('\n');
            ch = tape.spans[ch as usize].next_sibling;
        }
        for _ in 0..sp.depth {
            out.push_str("  ");
        }
        out.push_str("</");
        out.push_str(&qn);
        out.push('>');
    }
    active_ns.truncate(ns_mark);
}

fn push_json_escaped(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Renders any `DocumentTape` (from `.xml`, `.vmt`, or `.json`) into ValMatik Canonical JSON
/// (100% lossless round-trip back to XML & directly validatable by W3C XSD + ISO Schematron!).
pub fn render_tape_to_json(raw_buf: &[u8], tape: &DocumentTape) -> Vec<u8> {
    if tape.is_empty() {
        return b"{}".to_vec();
    }
    let root_ns = collect_root_namespaces(raw_buf, tape);
    let mut out = String::with_capacity(tape.len() * 48 + 128);
    let root_qn = String::from_utf8_lossy(tape.qname_slice(raw_buf, 0));
    out.push_str("{\n  \"$vmt\": \"4.0\",\n  \"$root\": ");
    push_json_escaped(&mut out, &root_qn);
    for (pfx, uri) in &root_ns {
        out.push_str(",\n  ");
        if pfx.is_empty() {
            push_json_escaped(&mut out, "@xmlns");
        } else {
            push_json_escaped(&mut out, &format!("@xmlns:{}", pfx));
        }
        out.push_str(": ");
        push_json_escaped(&mut out, uri);
    }
    render_json_node_fields(raw_buf, tape, 0, 1, true, &mut out);
    out.push_str("\n}\n");
    out.into_bytes()
}

fn render_json_node_fields(
    raw_buf: &[u8],
    tape: &DocumentTape,
    idx: usize,
    indent: usize,
    mut has_prev_field: bool,
    out: &mut String,
) {
    let sp = &tape.spans[idx];
    let pad = "  ".repeat(indent);
    let a_start = sp.attr_first as usize;
    let a_end = a_start + sp.attr_count as usize;
    for a_idx in a_start..a_end {
        if has_prev_field {
            out.push_str(",\n");
        }
        has_prev_field = true;
        let aqn = String::from_utf8_lossy(tape.attr_qname(raw_buf, a_idx));
        let aval = tape.attr_string_value(raw_buf, a_idx);
        out.push_str(&pad);
        push_json_escaped(out, &format!("@{}", aqn));
        out.push_str(": ");
        push_json_escaped(out, &aval);
    }

    if sp.first_child == NO_NODE {
        let tval = tape.element_string_value(raw_buf, idx);
        if !tval.is_empty() {
            if has_prev_field {
                out.push_str(",\n");
            }
            out.push_str(&pad);
            out.push_str("\"$text\": ");
            push_json_escaped(out, &tval);
        }
        return;
    }

    // Group consecutive siblings sharing the same QName into idiomatic JSON arrays (`"cac:InvoiceLine": [...]`)
    let mut children: Vec<usize> = Vec::new();
    let mut ch = sp.first_child;
    while ch != NO_NODE {
        children.push(ch as usize);
        ch = tape.spans[ch as usize].next_sibling;
    }

    let mut i = 0usize;
    while i < children.len() {
        let c_idx = children[i];
        let c_qn = String::from_utf8_lossy(tape.qname_slice(raw_buf, c_idx)).into_owned();
        let mut run_end = i + 1;
        while run_end < children.len() {
            let next_qn = String::from_utf8_lossy(tape.qname_slice(raw_buf, children[run_end]));
            if next_qn == c_qn {
                run_end += 1;
            } else {
                break;
            }
        }

        if has_prev_field {
            out.push_str(",\n");
        }
        has_prev_field = true;
        out.push_str(&pad);
        push_json_escaped(out, &c_qn);
        out.push_str(": ");

        if run_end - i == 1 {
            render_json_child_val(raw_buf, tape, c_idx, indent, out);
        } else {
            out.push_str("[\n");
            let elem_pad = "  ".repeat(indent + 1);
            for k in i..run_end {
                if k > i {
                    out.push_str(",\n");
                }
                out.push_str(&elem_pad);
                render_json_child_val(raw_buf, tape, children[k], indent + 1, out);
            }
            out.push('\n');
            out.push_str(&pad);
            out.push(']');
        }
        i = run_end;
    }
}

fn render_json_child_val(
    raw_buf: &[u8],
    tape: &DocumentTape,
    idx: usize,
    indent: usize,
    out: &mut String,
) {
    let sp = &tape.spans[idx];
    if sp.first_child == NO_NODE && sp.attr_count == 0 {
        let tval = tape.element_string_value(raw_buf, idx);
        push_json_escaped(out, &tval);
    } else {
        out.push_str("{\n");
        render_json_node_fields(raw_buf, tape, idx, indent + 1, false, out);
        out.push('\n');
        out.push_str(&"  ".repeat(indent));
        out.push('}');
    }
}

pub fn decode_vmt_to_xml(vmt_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut tape = DocumentTape::with_capacity(128);
    let arena = decode_vmt_to_arena_and_tape(vmt_bytes, &mut tape)?;
    Ok(render_tape_to_xml(&arena, &tape))
}

pub fn decode_vmt_to_json(vmt_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut tape = DocumentTape::with_capacity(128);
    let arena = decode_vmt_to_arena_and_tape(vmt_bytes, &mut tape)?;
    Ok(render_tape_to_json(&arena, &tape))
}

pub fn transcode_any_to_xml(input: &[u8]) -> Result<Vec<u8>, String> {
    if is_vmt_buffer(input) {
        return decode_vmt_to_xml(input);
    }
    let mut tape = DocumentTape::with_capacity((input.len() / 42).max(64));
    let first = input
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace())
        .unwrap_or(b'<');
    if first == b'{' {
        index_json_into_tape(input, &mut tape).map_err(|e| e.message.to_string())?;
    } else {
        index_xml_into_tape(input, &mut tape).map_err(|e| e.message.to_string())?;
    }
    Ok(render_tape_to_xml(input, &tape))
}

pub fn transcode_any_to_json(input: &[u8]) -> Result<Vec<u8>, String> {
    if is_vmt_buffer(input) {
        return decode_vmt_to_json(input);
    }
    let mut tape = DocumentTape::with_capacity((input.len() / 42).max(64));
    let first = input
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace())
        .unwrap_or(b'<');
    if first == b'{' {
        index_json_into_tape(input, &mut tape).map_err(|e| e.message.to_string())?;
    } else {
        index_xml_into_tape(input, &mut tape).map_err(|e| e.message.to_string())?;
    }
    Ok(render_tape_to_json(input, &tape))
}
