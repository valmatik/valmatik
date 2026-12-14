//! ============================================================================
//! ValMatik v4.0.0 — Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! Universal Zero-Copy JSON & Canonical JSON-XML Bridge Indexer (`json_indexer.rs`).
//!
//! Supports BOTH:
//!   1. Plain idiomatic JSON invoices (`{"ID": "INV-1", "PayableAmount": 120.50, ...}`)
//!   2. ValMatik Canonical JSON-XML lossless representation (`"$root"`, `"@xmlns"`,
//!      `"@xmlns:cbc"`, `"@currencyID"`, `"$text"`), enabling unmodified W3C XSD 1.0
//!      and ISO Schematron (`queryBinding="xslt2"`) rulesets to validate JSON natively!

#![forbid(unsafe_code)]

use crate::hash::{fnv1a_64, split_qname};
use crate::simd_indexer::ParseError;
use crate::tape::{AttrEntry, DocumentTape, SpanMeta, SyntaxKind, NO_NODE};

pub fn index_json_into_tape(buf: &[u8], tape: &mut DocumentTape) -> Result<(), ParseError> {
    tape.clear(SyntaxKind::Json);
    let pos = skip_ws(buf, 0);
    if pos >= buf.len() || buf[pos] != b'{' {
        return Err(ParseError {
            message: "JSON document root must be an object",
            byte_pos: pos as u32,
        });
    }

    let entries = scan_json_object_entries(buf, pos)?;
    let mut ns_stack: Vec<(u64, u64)> = Vec::with_capacity(8);

    // Detect if root uses `"$root": "QName"` envelope or plain JSON root
    let mut root_qname_start = pos as u32;
    let mut root_qname_len = 0u16;
    for &(ks, kl, vs, _) in &entries {
        let k = &buf[ks..ks + kl];
        if k == b"$root" && vs < buf.len() && buf[vs] == b'"' {
            let (rs, rl, _) = parse_json_string(buf, vs)?;
            root_qname_start = rs as u32;
            root_qname_len = rl as u16;
        } else if k == b"@xmlns" && vs < buf.len() && buf[vs] == b'"' {
            let (us, ul, _) = parse_json_string(buf, vs)?;
            let uri = &buf[us..us + ul];
            let uh = if uri.is_empty() { 0 } else { fnv1a_64(uri) };
            tape.intern_ns_uri(uh, uri);
            ns_stack.push((0, uh));
        } else if let Some(pfx) = k.strip_prefix(b"@xmlns:") {
            if vs < buf.len() && buf[vs] == b'"' {
                let (us, ul, _) = parse_json_string(buf, vs)?;
                let uri = &buf[us..us + ul];
                let uh = if uri.is_empty() { 0 } else { fnv1a_64(uri) };
                tape.intern_ns_uri(uh, uri);
                ns_stack.push((fnv1a_64(pfx), uh));
            }
        }
    }

    let (root_lh, root_nh, root_loff) = if root_qname_len > 0 {
        let qn = &buf[root_qname_start as usize..(root_qname_start as usize + root_qname_len as usize)];
        let (pfx, loc, loff) = split_qname(qn);
        let ph = if pfx.is_empty() { 0 } else { fnv1a_64(pfx) };
        (fnv1a_64(loc), resolve_ns(&ns_stack, ph), loff as u16)
    } else {
        (fnv1a_64(b"Invoice"), resolve_ns(&ns_stack, 0), 0u16)
    };

    let root_idx = tape.push_node(
        root_lh,
        root_nh,
        NO_NODE,
        SpanMeta {
            byte_pos: pos as u32,
            close_end_pos: buf.len().saturating_sub(1) as u32,
            qname_start: root_qname_start,
            qname_len: if root_qname_len > 0 { root_qname_len } else { 1 },
            local_off: root_loff,
            depth: 0,
            ..SpanMeta::default()
        },
    );

    populate_object_into_node(buf, &entries, root_idx, 1, &mut ns_stack, tape)?;
    tape.spans[root_idx as usize].subtree_end = tape.len() as u32;
    Ok(())
}

fn resolve_ns(ns_stack: &[(u64, u64)], pfx_hash: u64) -> u64 {
    for &(ph, uh) in ns_stack.iter().rev() {
        if ph == pfx_hash {
            return uh;
        }
    }
    0
}

#[inline(always)]
fn skip_ws(buf: &[u8], mut pos: usize) -> usize {
    while pos < buf.len() && buf[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

fn link_child(tape: &mut DocumentTape, parent: u32, last_child: &mut u32, child: u32) {
    if *last_child == NO_NODE {
        tape.spans[parent as usize].first_child = child;
    } else {
        tape.spans[*last_child as usize].next_sibling = child;
    }
    *last_child = child;
}

fn parse_json_string(buf: &[u8], pos: usize) -> Result<(usize, usize, usize), ParseError> {
    if pos >= buf.len() || buf[pos] != b'"' {
        return Err(ParseError {
            message: "Expected JSON string quote",
            byte_pos: pos as u32,
        });
    }
    let start = pos + 1;
    let mut i = start;
    while i < buf.len() {
        if buf[i] == b'\\' {
            i += 2;
            continue;
        }
        if buf[i] == b'"' {
            return Ok((start, i - start, i + 1));
        }
        i += 1;
    }
    Err(ParseError {
        message: "Unclosed JSON string",
        byte_pos: pos as u32,
    })
}

/// Skips over any valid JSON value starting at `pos` and returns `(val_start, after_val_pos)`.
fn skip_json_value(buf: &[u8], mut pos: usize) -> Result<(usize, usize), ParseError> {
    pos = skip_ws(buf, pos);
    if pos >= buf.len() {
        return Err(ParseError {
            message: "Unexpected EOF in JSON value",
            byte_pos: pos as u32,
        });
    }
    let start = pos;
    match buf[pos] {
        b'"' => {
            let (_, _, next) = parse_json_string(buf, pos)?;
            Ok((start, next))
        }
        b'{' => {
            let mut depth = 0usize;
            while pos < buf.len() {
                match buf[pos] {
                    b'"' => {
                        let (_, _, next) = parse_json_string(buf, pos)?;
                        pos = next;
                        continue;
                    }
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok((start, pos + 1));
                        }
                    }
                    _ => {}
                }
                pos += 1;
            }
            Err(ParseError {
                message: "Unclosed JSON object",
                byte_pos: start as u32,
            })
        }
        b'[' => {
            let mut depth = 0usize;
            while pos < buf.len() {
                match buf[pos] {
                    b'"' => {
                        let (_, _, next) = parse_json_string(buf, pos)?;
                        pos = next;
                        continue;
                    }
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok((start, pos + 1));
                        }
                    }
                    _ => {}
                }
                pos += 1;
            }
            Err(ParseError {
                message: "Unclosed JSON array",
                byte_pos: start as u32,
            })
        }
        _ => {
            while pos < buf.len()
                && !matches!(buf[pos], b',' | b'}' | b']')
                && !buf[pos].is_ascii_whitespace()
            {
                pos += 1;
            }
            if pos == start {
                return Err(ParseError {
                    message: "Invalid JSON scalar token",
                    byte_pos: start as u32,
                });
            }
            Ok((start, pos))
        }
    }
}

/// Scans immediate `(key_start, key_len, val_start, val_end)` entries of a JSON object at `obj_pos`.
fn scan_json_object_entries(
    buf: &[u8],
    obj_pos: usize,
) -> Result<Vec<(usize, usize, usize, usize)>, ParseError> {
    let mut pos = skip_ws(buf, obj_pos + 1);
    let mut entries = Vec::new();
    if pos < buf.len() && buf[pos] == b'}' {
        return Ok(entries);
    }
    loop {
        pos = skip_ws(buf, pos);
        let (ks, kl, after_k) = parse_json_string(buf, pos)?;
        pos = skip_ws(buf, after_k);
        if pos >= buf.len() || buf[pos] != b':' {
            return Err(ParseError {
                message: "Expected ':' in JSON object",
                byte_pos: pos as u32,
            });
        }
        let (vs, ve) = skip_json_value(buf, pos + 1)?;
        entries.push((ks, kl, vs, ve));
        pos = skip_ws(buf, ve);
        if pos < buf.len() && buf[pos] == b',' {
            pos += 1;
        } else if pos < buf.len() && buf[pos] == b'}' {
            return Ok(entries);
        } else {
            return Err(ParseError {
                message: "Expected ',' or '}' in JSON object",
                byte_pos: pos as u32,
            });
        }
    }
}

fn populate_object_into_node(
    buf: &[u8],
    entries: &[(usize, usize, usize, usize)],
    node_idx: u32,
    child_depth: u16,
    ns_stack: &mut Vec<(u64, u64)>,
    tape: &mut DocumentTape,
) -> Result<(), ParseError> {
    if child_depth as usize > crate::simd_indexer::MAX_XML_DEPTH {
        return Err(ParseError {
            message: "Maximum nesting depth exceeded in JSON",
            byte_pos: tape.spans[node_idx as usize].byte_pos,
        });
    }

    // Pass 1: Scoped `@xmlns` declarations & `@attribute` entries + `$text` leaf value
    let ns_mark = ns_stack.len();
    for &(ks, kl, vs, _ve) in entries {
        let key = &buf[ks..ks + kl];
        if key == b"@xmlns" {
            if buf[vs] == b'"' {
                let (us, ul, _) = parse_json_string(buf, vs)?;
                let uri = &buf[us..us + ul];
                let uh = if uri.is_empty() { 0 } else { fnv1a_64(uri) };
                tape.intern_ns_uri(uh, uri);
                if node_idx > 0 {
                    ns_stack.push((0, uh));
                }
            }
        } else if let Some(pfx) = key.strip_prefix(b"@xmlns:") {
            if buf[vs] == b'"' {
                let (us, ul, _) = parse_json_string(buf, vs)?;
                let uri = &buf[us..us + ul];
                let uh = if uri.is_empty() { 0 } else { fnv1a_64(uri) };
                tape.intern_ns_uri(uh, uri);
                if node_idx > 0 {
                    ns_stack.push((fnv1a_64(pfx), uh));
                }
            }
        }
    }

    // Re-resolve this node's namespace if it introduced a local `@xmlns`
    if ns_stack.len() > ns_mark {
        let qn = tape.qname_slice(buf, node_idx as usize);
        let (pfx, _, _) = split_qname(qn);
        let ph = if pfx.is_empty() { 0 } else { fnv1a_64(pfx) };
        tape.ns_hashes[node_idx as usize] = resolve_ns(ns_stack, ph);
    }

    let attr_first = tape.attrs.len() as u32;
    let mut attr_count = 0u16;
    for &(ks, kl, vs, ve) in entries {
        let key = &buf[ks..ks + kl];
        if key == b"$root" || key == b"$vmt" || key == b"@xmlns" || key.starts_with(b"@xmlns:") {
            continue;
        }
        if let Some(attr_qn) = key.strip_prefix(b"@") {
            let (apfx, aloc, aloff) = split_qname(attr_qn);
            let aph = if apfx.is_empty() { 0 } else { fnv1a_64(apfx) };
            let anh = if apfx.is_empty() { 0 } else { resolve_ns(ns_stack, aph) };
            let (val_s, val_l) = extract_scalar_span(buf, vs, ve)?;
            tape.attrs.push(AttrEntry {
                local_hash: fnv1a_64(aloc),
                ns_hash: anh,
                name_start: (ks + 1) as u32,
                name_len: (kl - 1) as u16,
                local_off: aloff as u16,
                val_start: val_s as u32,
                val_len: val_l as u32,
            });
            attr_count += 1;
        } else if key == b"$text" {
            let (ts, tl) = extract_scalar_span(buf, vs, ve)?;
            tape.spans[node_idx as usize].text_start = ts as u32;
            tape.spans[node_idx as usize].text_len = tl as u32;
        }
    }
    tape.spans[node_idx as usize].attr_first = attr_first;
    tape.spans[node_idx as usize].attr_count = attr_count;

    // Pass 2: Child elements (preserving exact document sequence, including `$children` ordered lists if present)
    let mut last_child = NO_NODE;
    for &(ks, kl, vs, ve) in entries {
        let key = &buf[ks..ks + kl];
        if key.starts_with(b"@") || key == b"$root" || key == b"$vmt" || key == b"$text" {
            continue;
        }
        emit_json_child_value(
            buf,
            ks,
            kl,
            vs,
            ve,
            node_idx,
            &mut last_child,
            child_depth,
            ns_stack,
            tape,
        )?;
    }

    ns_stack.truncate(ns_mark);
    Ok(())
}

fn extract_scalar_span(buf: &[u8], vs: usize, ve: usize) -> Result<(usize, usize), ParseError> {
    if buf[vs] == b'"' {
        let (s, l, _) = parse_json_string(buf, vs)?;
        Ok((s, l))
    } else if &buf[vs..ve] == b"null" {
        Ok((vs, 0))
    } else {
        Ok((vs, ve - vs))
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_json_child_value(
    buf: &[u8],
    ks: usize,
    kl: usize,
    vs: usize,
    ve: usize,
    parent: u32,
    last_child: &mut u32,
    depth: u16,
    ns_stack: &mut Vec<(u64, u64)>,
    tape: &mut DocumentTape,
) -> Result<(), ParseError> {
    let qn = &buf[ks..ks + kl];
    let (pfx, loc, loff) = split_qname(qn);
    let ph = if pfx.is_empty() { 0 } else { fnv1a_64(pfx) };
    let nh = resolve_ns(ns_stack, ph);
    let lh = fnv1a_64(loc);

    match buf[vs] {
        b'{' => {
            let child_entries = scan_json_object_entries(buf, vs)?;
            let idx = tape.push_node(
                lh,
                nh,
                parent,
                SpanMeta {
                    byte_pos: ks.saturating_sub(1) as u32,
                    close_end_pos: ve.saturating_sub(1) as u32,
                    qname_start: ks as u32,
                    qname_len: kl as u16,
                    local_off: loff as u16,
                    depth,
                    ..SpanMeta::default()
                },
            );
            link_child(tape, parent, last_child, idx);
            populate_object_into_node(buf, &child_entries, idx, depth + 1, ns_stack, tape)?;
            tape.spans[idx as usize].subtree_end = tape.len() as u32;
            Ok(())
        }
        b'[' => {
            let mut pos = skip_ws(buf, vs + 1);
            if pos < ve && buf[pos] == b']' {
                return Ok(());
            }
            loop {
                pos = skip_ws(buf, pos);
                let (elem_vs, elem_ve) = skip_json_value(buf, pos)?;
                let before=tape.len();
                emit_json_child_value(
                    buf, ks, kl, elem_vs, elem_ve, parent, last_child, depth, ns_stack, tape,
                )?;
                // The property name is shared, but each array element has its own source location.
                if tape.len()>before && buf.get(elem_vs)!=Some(&b'[') {
                    tape.spans[before].byte_pos=elem_vs as u32;
                }
                pos = skip_ws(buf, elem_ve);
                if pos < ve && buf[pos] == b',' {
                    pos += 1;
                } else if pos < ve && buf[pos] == b']' {
                    return Ok(());
                } else {
                    return Err(ParseError {
                        message: "Expected ',' or ']' in JSON array",
                        byte_pos: pos as u32,
                    });
                }
            }
        }
        _ => {
            let (ts, tl) = extract_scalar_span(buf, vs, ve)?;
            let idx = tape.push_node(
                lh,
                nh,
                parent,
                SpanMeta {
                    byte_pos: ks.saturating_sub(1) as u32,
                    close_end_pos: ve.saturating_sub(1) as u32,
                    qname_start: ks as u32,
                    qname_len: kl as u16,
                    local_off: loff as u16,
                    depth,
                    text_start: ts as u32,
                    text_len: tl as u32,
                    ..SpanMeta::default()
                },
            );
            tape.spans[idx as usize].subtree_end = idx + 1;
            link_child(tape, parent, last_child, idx);
            Ok(())
        }
    }
}
