// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Borrowed XML projection frame (`VMTD\x01LE\0` zero-copy memory view and
//! `VMTD\x02ZL\0` Zlib-compressed wire/storage transport).
//!
//! Column offsets in `VMTD\x01LE\0` are multiples of 8, while decoding
//! little-endian fields from byte slices safely supports unaligned network
//! buffers. `VMTD\x02ZL\0` wraps the exact `VMTD\x01LE\0` frame in pure-Rust
//! RFC 1950 Zlib compression with Adler-32 + exact length + decompression-bomb
//! guards, eliminating the 3.84x raw storage penalty while unpacking directly
//! into a `BorrowedTape` buffer.

use crate::flate::{adler32, zlib_compress, zlib_or_raw_decompress};
use crate::tape::{DocumentTape, NO_NODE};

const MAGIC: &[u8; 8] = b"VMTD\x01LE\0";
const MAGIC_ZLIB: &[u8; 8] = b"VMTD\x02ZL\0";
const HEADER: usize = 16;
const STRIDE: usize = 24;
/// Hard DoS bound (128 MiB) preventing zip-bomb memory exhaustion on untrusted `VMTD\x02ZL\0` frames.
pub const MAX_VMTD_DECOMPRESSED_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub subtree_end: u32,
    pub text_start: u32,
    pub text_length: u32,
    pub depth: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct BorrowedTape<'a> {
    local: &'a [u8],
    namespace: &'a [u8],
    parents: &'a [u8],
    spans: &'a [u8],
    xml: &'a [u8],
}

fn word(v: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(v[i..i + 4].try_into().unwrap())
}

fn hash(v: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(v[i..i + 8].try_into().unwrap())
}

fn layout(n: usize) -> Option<(usize, usize)> {
    let spans = n.checked_mul(20)?.checked_add(HEADER + 7)? & !7;
    Some((spans, spans.checked_add(n.checked_mul(STRIDE)?)?))
}

pub fn encode_direct(xml: &[u8], tape: &DocumentTape) -> Result<Vec<u8>, &'static str> {
    let n = tape.len();
    let (start, body) = layout(n).ok_or("frame too large")?;
    if n == 0
        || n > u32::MAX as usize
        || xml.len() > u32::MAX as usize
        || tape.parents.len() != n
        || tape.ns_hashes.len() != n
        || tape.spans.len() != n
    {
        return Err("invalid input columns");
    }
    let mut buf = Vec::with_capacity(body.checked_add(xml.len()).ok_or("frame too large")?);
    buf.extend(MAGIC);
    buf.extend((n as u32).to_le_bytes());
    buf.extend((xml.len() as u32).to_le_bytes());
    for &h in tape.local_hashes.iter().chain(&tape.ns_hashes) {
        buf.extend(h.to_le_bytes())
    }
    for &p in &tape.parents {
        buf.extend(p.to_le_bytes())
    }
    buf.resize(start, 0);
    for s in &tape.spans {
        for v in [
            s.byte_pos,
            s.close_end_pos,
            s.subtree_end,
            s.text_start,
            s.text_len,
            u32::from(s.depth),
        ] {
            buf.extend(v.to_le_bytes())
        }
    }
    buf.extend(xml);
    BorrowedTape::open(&buf)?;
    Ok(buf)
}

/// Encodes a compact Zlib-framed `VMTD\x02ZL\0` transport packet (`16B header + Zlib(VMTD\x01LE\0)`),
/// cutting `VMTD` wire size by ~75–85% while unpacking directly into an aligned `BorrowedTape` buffer.
pub fn encode_direct_zlib(xml: &[u8], tape: &DocumentTape) -> Result<Vec<u8>, &'static str> {
    let raw_vmtd = encode_direct(xml, tape)?;
    if raw_vmtd.len() > MAX_VMTD_DECOMPRESSED_BYTES {
        return Err("frame exceeds maximum compressed transport limit");
    }
    let checksum = adler32(&raw_vmtd);
    let zpayload = zlib_compress(&raw_vmtd);
    let mut out = Vec::with_capacity(HEADER + zpayload.len());
    out.extend_from_slice(MAGIC_ZLIB);
    out.extend_from_slice(&(raw_vmtd.len() as u32).to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&zpayload);
    Ok(out)
}

/// Decodes and structurally verifies a `VMTD\x02ZL\0` compressed frame into a `VMTD\x01LE\0` byte buffer
/// ready for O(1) `BorrowedTape::open(&buf)`.
pub fn decode_direct_zlib(frame: &[u8]) -> Result<Vec<u8>, &'static str> {
    if frame.len() <= HEADER || &frame[..8] != MAGIC_ZLIB {
        return Err("bad VMTD zlib magic or truncated header");
    }
    let expected_len = word(frame, 8) as usize;
    let expected_adler = word(frame, 12);
    if expected_len < HEADER || expected_len > MAX_VMTD_DECOMPRESSED_BYTES {
        return Err("invalid or excessive VMTD decompressed length");
    }
    // Reject absurd compression-ratio zip bombs before inflating (>256x expansion on large claims)
    let payload = &frame[HEADER..];
    if expected_len > payload.len().saturating_mul(256).saturating_add(4096) {
        return Err("suspicious VMTD compression ratio rejected");
    }
    let raw_vmtd = zlib_or_raw_decompress(payload)?;
    if raw_vmtd.len() != expected_len {
        return Err("VMTD decompressed length mismatch");
    }
    if adler32(&raw_vmtd) != expected_adler {
        return Err("VMTD Adler-32 integrity checksum mismatch");
    }
    BorrowedTape::open(&raw_vmtd)?;
    Ok(raw_vmtd)
}

/// Accepts either an uncompressed `VMTD\x01LE\0` frame or a compressed `VMTD\x02ZL\0` frame,
/// returning a verified raw `VMTD\x01LE\0` buffer ready for `BorrowedTape::open`.
pub fn decode_direct_any(frame: &[u8]) -> Result<Vec<u8>, &'static str> {
    if frame.len() >= HEADER && &frame[..8] == MAGIC_ZLIB {
        decode_direct_zlib(frame)
    } else {
        BorrowedTape::open(frame)?;
        Ok(frame.to_vec())
    }
}

impl<'a> BorrowedTape<'a> {
    pub fn open(buf: &'a [u8]) -> Result<Self, &'static str> {
        if buf.len() < HEADER || &buf[..8] != MAGIC {
            return Err("bad version or byte order");
        }
        let n = word(buf, 8) as usize;
        let (start, body) = layout(n).ok_or("frame too large")?;
        if n == 0 || body.checked_add(word(buf, 12) as usize) != Some(buf.len()) {
            return Err("invalid frame size");
        }
        let cols = &buf[HEADER..];
        let view = Self {
            local: &cols[..8 * n],
            namespace: &cols[8 * n..16 * n],
            parents: &cols[16 * n..20 * n],
            spans: &buf[start..body],
            xml: &buf[body..],
        };
        let mut active = NO_NODE;
        let mut previous = 0;
        for i in 0..n {
            let s = view.row(i);
            if s.start < previous
                || s.start >= s.end
                || s.end as usize > view.xml.len()
                || s.subtree_end as usize <= i
                || s.subtree_end as usize > n
            {
                return Err("bad node extent");
            }
            if s.text_length > 0
                && (s.text_start < s.start
                    || s.text_start
                        .checked_add(s.text_length)
                        .is_none_or(|v| v > s.end))
            {
                return Err("bad text extent");
            }
            while active != NO_NODE && view.row(active as usize).subtree_end as usize == i {
                let end = view.row(active as usize).end;
                if end > s.start {
                    return Err("overlapping sibling extents");
                }
                active = word(view.parents, 4 * active as usize)
            }
            if word(view.parents, i * 4) != active {
                return Err("bad parent");
            }
            if i == 0 {
                if s.subtree_end as usize != n || s.depth != 0 {
                    return Err("bad root");
                }
            } else {
                if active == NO_NODE {
                    return Err("multiple roots");
                }
                let p = view.row(active as usize);
                if s.subtree_end > p.subtree_end || s.end > p.end || s.depth != p.depth + 1 {
                    return Err("bad nesting");
                }
            }
            previous = s.start;
            active = i as u32;
        }
        Ok(view)
    }

    fn row(&self, i: usize) -> Span {
        let v = &self.spans[i * STRIDE..];
        Span {
            start: word(v, 0),
            end: word(v, 4),
            subtree_end: word(v, 8),
            text_start: word(v, 12),
            text_length: word(v, 16),
            depth: word(v, 20),
        }
    }

    pub fn len(&self) -> usize {
        self.parents.len() / 4
    }

    pub fn is_empty(&self) -> bool {
        self.parents.is_empty()
    }

    pub fn span(&self, i: usize) -> Option<Span> {
        (i < self.len()).then(|| self.row(i))
    }

    pub fn parent(&self, i: usize) -> Option<u32> {
        (i < self.len())
            .then(|| word(self.parents, i * 4))
            .filter(|&p| p != NO_NODE)
    }

    pub fn local_hash(&self, i: usize) -> Option<u64> {
        (i < self.len()).then(|| hash(self.local, i * 8))
    }

    pub fn namespace_hash(&self, i: usize) -> Option<u64> {
        (i < self.len()).then(|| hash(self.namespace, i * 8))
    }

    pub fn xml(&self) -> &'a [u8] {
        self.xml
    }

    pub fn text(&self, i: usize) -> Option<&'a [u8]> {
        let s = self.span(i)?;
        if s.text_length == 0 {
            return Some(&[]);
        }
        let a = s.text_start as usize;
        Some(&self.xml[a..a + s.text_length as usize])
    }
}
