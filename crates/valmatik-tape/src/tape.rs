//! ============================================================================
//! ValMatik v4.0.0 — Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! Cache-Aligned Namespace-Aware SoA `DocumentTape` v4 (`tape.rs`).
//! Supports XML, JSON, and zero-parse `.vmt` (`VMT\x04` ValMatik Binary Tape) on a
//! single unified Structural-of-Arrays memory layout with O(1) child/sibling/subtree jumps.

use std::borrow::Cow;

pub const NO_NODE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxKind {
    Xml,
    Json,
    Vmt,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AttrEntry {
    pub local_hash: u64,
    pub ns_hash: u64,
    pub name_start: u32,
    pub name_len: u16,
    pub local_off: u16,
    pub val_start: u32,
    pub val_len: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SpanMeta {
    pub byte_pos: u32,
    pub close_end_pos: u32,
    pub subtree_end: u32,
    pub first_child: u32,
    pub next_sibling: u32,
    pub qname_start: u32,
    pub qname_len: u16,
    pub local_off: u16,
    pub depth: u16,
    pub attr_count: u16,
    pub attr_first: u32,
    pub text_start: u32,
    pub text_len: u32,
}

impl Default for SpanMeta {
    fn default() -> Self {
        Self {
            byte_pos: 0,
            close_end_pos: 0,
            subtree_end: 0,
            first_child: NO_NODE,
            next_sibling: NO_NODE,
            qname_start: 0,
            qname_len: 0,
            local_off: 0,
            depth: 0,
            attr_count: 0,
            attr_first: 0,
            text_start: 0,
            text_len: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DocumentTape {
    pub syntax: SyntaxKind,
    pub local_hashes: Vec<u64>,
    pub ns_hashes: Vec<u64>,
    pub parents: Vec<u32>,
    pub spans: Vec<SpanMeta>,
    pub attrs: Vec<AttrEntry>,
    /// Interned namespace URI strings encountered in document `(ns_hash, uri_string)`.
    pub ns_uris: Vec<(u64, String)>,
}

impl DocumentTape {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            syntax: SyntaxKind::Xml,
            local_hashes: Vec::with_capacity(cap),
            ns_hashes: Vec::with_capacity(cap),
            parents: Vec::with_capacity(cap),
            spans: Vec::with_capacity(cap),
            attrs: Vec::with_capacity(cap / 2 + 16),
            ns_uris: Vec::with_capacity(8),
        }
    }

    pub fn clear(&mut self, syntax: SyntaxKind) {
        self.syntax = syntax;
        self.local_hashes.clear();
        self.ns_hashes.clear();
        self.parents.clear();
        self.spans.clear();
        self.attrs.clear();
        self.ns_uris.clear();
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.local_hashes.len()
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.local_hashes.is_empty()
    }

    pub fn intern_ns_uri(&mut self, ns_hash: u64, uri: &[u8]) {
        if ns_hash == 0 || self.ns_uris.iter().any(|(h, _)| *h == ns_hash) {
            return;
        }
        self.ns_uris.push((ns_hash, String::from_utf8_lossy(uri).into_owned()));
    }

    pub fn lookup_ns_uri(&self, ns_hash: u64) -> &str {
        for (h, s) in &self.ns_uris {
            if *h == ns_hash {
                return s.as_str();
            }
        }
        ""
    }

    #[inline(always)]
    pub fn push_node(&mut self, local_hash: u64, ns_hash: u64, parent: u32, meta: SpanMeta) -> u32 {
        let idx = self.local_hashes.len() as u32;
        self.local_hashes.push(local_hash);
        self.ns_hashes.push(ns_hash);
        self.parents.push(parent);
        self.spans.push(meta);
        idx
    }

    #[inline(always)]
    pub fn qname_slice<'a>(&self, buf: &'a [u8], idx: usize) -> &'a [u8] {
        let sp = &self.spans[idx];
        let s = sp.qname_start as usize;
        let e = s + (sp.qname_len as usize);
        if e <= buf.len() { &buf[s..e] } else { &[] }
    }

    #[inline(always)]
    pub fn local_name_slice<'a>(&self, buf: &'a [u8], idx: usize) -> &'a [u8] {
        let sp = &self.spans[idx];
        let s = (sp.qname_start + sp.local_off as u32) as usize;
        let e = (sp.qname_start + sp.qname_len as u32) as usize;
        if s <= e && e <= buf.len() { &buf[s..e] } else { &[] }
    }

    #[inline(always)]
    pub fn raw_text_slice<'a>(&self, buf: &'a [u8], idx: usize) -> &'a [u8] {
        let sp = &self.spans[idx];
        let s = sp.text_start as usize;
        let e = s + (sp.text_len as usize);
        if e <= buf.len() { &buf[s..e] } else { &[] }
    }

    #[inline]
    fn decode_leaf_slice<'a>(&self, raw: &'a [u8]) -> Cow<'a, str> {
        match self.syntax {
            SyntaxKind::Xml => decode_xml_entities(raw),
            SyntaxKind::Json => decode_json_escapes(raw),
            SyntaxKind::Vmt => match std::str::from_utf8(raw) {
                Ok(s) => Cow::Borrowed(s),
                Err(_) => Cow::Owned(String::from_utf8_lossy(raw).into_owned()),
            },
        }
    }

    /// Computes XPath string-value of an element across XML, JSON, and `.vmt` arenas.
    pub fn element_string_value<'a>(&self, buf: &'a [u8], idx: usize) -> Cow<'a, str> {
        let sp = &self.spans[idx];
        if sp.first_child == NO_NODE {
            self.decode_leaf_slice(self.raw_text_slice(buf, idx))
        } else {
            let mut out = String::new();
            let end = sp.subtree_end as usize;
            for i in (idx + 1)..end {
                if self.spans[i].first_child == NO_NODE && self.spans[i].text_len > 0 {
                    out.push_str(&self.decode_leaf_slice(self.raw_text_slice(buf, i)));
                }
            }
            Cow::Owned(out)
        }
    }

    pub fn attr_string_value<'a>(&self, buf: &'a [u8], attr_idx: usize) -> Cow<'a, str> {
        let a = &self.attrs[attr_idx];
        let s = a.val_start as usize;
        let e = s + (a.val_len as usize);
        let raw = if e <= buf.len() { &buf[s..e] } else { &[] };
        self.decode_leaf_slice(raw)
    }

    pub fn attr_local_name<'a>(&self, buf: &'a [u8], attr_idx: usize) -> &'a [u8] {
        let a = &self.attrs[attr_idx];
        let s = (a.name_start + a.local_off as u32) as usize;
        let e = (a.name_start + a.name_len as u32) as usize;
        if s <= e && e <= buf.len() { &buf[s..e] } else { &[] }
    }

    pub fn attr_qname<'a>(&self, buf: &'a [u8], attr_idx: usize) -> &'a [u8] {
        let a = &self.attrs[attr_idx];
        let s = a.name_start as usize;
        let e = s + (a.name_len as usize);
        if e <= buf.len() { &buf[s..e] } else { &[] }
    }

    #[inline]
    pub fn get_attr_by_local_hash(&self, elem_idx: usize, attr_local_hash: u64) -> Option<usize> {
        let sp = &self.spans[elem_idx];
        let start = sp.attr_first as usize;
        let end = start + (sp.attr_count as usize);
        for a_idx in start..end {
            if self.attrs[a_idx].local_hash == attr_local_hash {
                return Some(a_idx);
            }
        }
        None
    }

    /// Generates Canonical SVRL `location` XPath (`/*:Invoice[namespace-uri()='...'][1]/...`)
    /// and human-readable XPath (`/Invoice[1]/cac:LegalMonetaryTotal[1]`).
    pub fn build_svrl_and_pretty_xpath(&self, buf: &[u8], node_idx: usize) -> (String, String) {
        let mut chain = Vec::with_capacity(8);
        let mut cur = node_idx as u32;
        while cur != NO_NODE && (cur as usize) < self.len() {
            chain.push(cur as usize);
            cur = self.parents[cur as usize];
        }
        chain.reverse();

        let mut svrl = String::with_capacity(chain.len() * 88);
        let mut pretty = String::with_capacity(chain.len() * 24);

        for &idx in &chain {
            let lh = self.local_hashes[idx];
            let nh = self.ns_hashes[idx];
            let local_str = String::from_utf8_lossy(self.local_name_slice(buf, idx));
            let qname_str = String::from_utf8_lossy(self.qname_slice(buf, idx));

            let mut pos_idx = 1u32;
            let p = self.parents[idx];
            if p != NO_NODE {
                let mut sib = self.spans[p as usize].first_child;
                while sib != NO_NODE && (sib as usize) < idx {
                    let s_u = sib as usize;
                    if self.local_hashes[s_u] == lh && self.ns_hashes[s_u] == nh {
                        pos_idx += 1;
                    }
                    sib = self.spans[s_u].next_sibling;
                }
            }

            let uri = self.lookup_ns_uri(nh);
            if uri.is_empty() {
                svrl.push_str(&format!("/*:{}[{}]", local_str, pos_idx));
            } else {
                svrl.push_str(&format!("/*:{}[namespace-uri()='{}'][{}]", local_str, uri, pos_idx));
            }
            pretty.push_str(&format!("/{}[{}]", qname_str, pos_idx));
        }

        (svrl, pretty)
    }

    pub fn locate_span_details(&self, buf: &[u8], node_idx: usize) -> (u32, u32, u32, String) {
        if self.syntax == SyntaxKind::Vmt {
            let qn = String::from_utf8_lossy(self.qname_slice(buf, node_idx));
            return ((node_idx + 1) as u32, (node_idx + 1) as u32, 1, format!("<{}> [VMT node #{}]", qn, node_idx));
        }
        let sp = &self.spans[node_idx];
        let (start_line, col) = Self::locate_line_col(buf, sp.byte_pos);
        let end_line = if sp.first_child == NO_NODE && sp.close_end_pos > sp.byte_pos {
            Self::locate_line_col(buf, sp.close_end_pos).0
        } else {
            start_line
        };
        let snippet = extract_source_line(buf, sp.byte_pos as usize);
        (start_line, end_line, col, snippet)
    }

    pub fn locate_line_col(buf: &[u8], byte_offset: u32) -> (u32, u32) {
        let target = (byte_offset as usize).min(buf.len());
        let slice = &buf[..target];
        #[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
        {
            if std::is_x86_feature_detected!("avx2") {
                return unsafe { locate_line_col_avx2(slice) };
            }
        }
        locate_line_col_scalar(slice)
    }
}

fn extract_source_line(buf: &[u8], pos: usize) -> String {
    if buf.is_empty() {
        return String::new();
    }
    let p = pos.min(buf.len() - 1);
    let mut ls = p;
    while ls > 0 && buf[ls - 1] != b'\n' {
        ls -= 1;
    }
    let mut le = p;
    while le < buf.len() && buf[le] != b'\n' && buf[le] != b'\r' {
        le += 1;
    }
    let raw_line = String::from_utf8_lossy(&buf[ls..le]);
    let trimmed = raw_line.trim();
    if trimmed.chars().count() > 160 {
        let prefix: String = trimmed.chars().take(157).collect();
        format!("{}...", prefix)
    } else {
        trimmed.to_string()
    }
}

/// Fast zero-copy RFC 8259 JSON string escape decoder: returns `Cow::Borrowed` when no `\` is present.
pub fn decode_json_escapes<'a>(raw: &'a [u8]) -> Cow<'a, str> {
    if !raw.contains(&b'\\') {
        return match std::str::from_utf8(raw) {
            Ok(s) => Cow::Borrowed(s),
            Err(_) => Cow::Owned(String::from_utf8_lossy(raw).into_owned()),
        };
    }
    let s = String::from_utf8_lossy(raw);
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('b') => out.push('\u{0008}'),
                Some('f') => out.push('\u{000C}'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('u') => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        if let Some(hc) = chars.next() {
                            hex.push(hc);
                        }
                    }
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(uc) = char::from_u32(code) {
                            out.push(uc);
                        }
                    }
                }
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// Fast zero-copy XML entity & XDM leaf text decoder.
pub fn decode_xml_entities<'a>(raw: &'a [u8]) -> Cow<'a, str> {
    if !raw.contains(&b'&') && !raw.contains(&b'<') {
        return match std::str::from_utf8(raw) {
            Ok(s) => Cow::Borrowed(s),
            Err(_) => Cow::Owned(String::from_utf8_lossy(raw).into_owned()),
        };
    }
    let s = String::from_utf8_lossy(raw);
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"<!--") {
            if let Some(end_c) = s[i + 4..].find("-->") {
                i += 4 + end_c + 3;
                continue;
            }
        } else if bytes[i..].starts_with(b"<![CDATA[") {
            if let Some(end_cd) = s[i + 9..].find("]]>") {
                out.push_str(&s[i + 9..i + 9 + end_cd]);
                i += 9 + end_cd + 3;
                continue;
            }
        } else if bytes[i..].starts_with(b"<?") {
            if let Some(end_pi) = s[i + 2..].find("?>") {
                i += 2 + end_pi + 2;
                continue;
            }
        }
        if bytes[i] == b'&' {
            if let Some(semi) = s[i..].find(';') {
                let ent = &s[i + 1..i + semi];
                let decoded = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => {
                        ent[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    i += semi + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    Cow::Owned(out)
}

fn locate_line_col_scalar(slice: &[u8]) -> (u32, u32) {
    let mut line = 1u32;
    let mut last_nl = 0usize;
    let mut has_nl = false;
    for (i, &b) in slice.iter().enumerate() {
        if b == b'\n' {
            line += 1;
            last_nl = i;
            has_nl = true;
        }
    }
    let col = if has_nl {
        (slice.len() - last_nl) as u32
    } else {
        (slice.len() + 1) as u32
    };
    (line, col)
}

#[cfg(all(target_arch = "x86_64", not(feature = "safe-only")))]
#[target_feature(enable = "avx2")]
unsafe fn locate_line_col_avx2(slice: &[u8]) -> (u32, u32) {
    use std::arch::x86_64::*;
    let nl_vec = _mm256_set1_epi8(b'\n' as i8);
    let mut i = 0usize;
    let len = slice.len();
    let mut lines = 1u32;
    let mut last_nl_pos: Option<usize> = None;

    while i + 32 <= len {
        let chunk = unsafe { _mm256_loadu_si256(slice.as_ptr().add(i) as *const __m256i) };
        let cmp = _mm256_cmpeq_epi8(chunk, nl_vec);
        let mask = _mm256_movemask_epi8(cmp) as u32;
        if mask != 0 {
            lines += mask.count_ones();
            let highest_bit = 31 - mask.leading_zeros() as usize;
            last_nl_pos = Some(i + highest_bit);
        }
        i += 32;
    }
    while i < len {
        if slice[i] == b'\n' {
            lines += 1;
            last_nl_pos = Some(i);
        }
        i += 1;
    }
    let col = match last_nl_pos {
        Some(p) => (len - p) as u32,
        None => (len + 1) as u32,
    };
    (lines, col)
}
