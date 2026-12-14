//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `vmpack.rs` — Checksummed Binary Ruleset Bundle (`.vmpack`) for Zero-XML-Parse
//! Cold Starts & Signed Enterprise Ruleset Distribution.
//!
//! Binary layout:
//!   - Magic: `b"VMTPv400"` (8 bytes)
//!   - FNV-1a 64-bit integrity checksum of compressed payload (8 bytes LE)
//!   - Layer count `u32` LE (4 bytes)
//!   - RFC 1950 Zlib-compressed canonical `VM-QL` + embedded dictionary table

use valmatik_tape::flate::{zlib_compress, zlib_or_raw_decompress};
use valmatik_tape::hash::fnv1a_64;

use crate::schematron::CompiledLayer;

const SCH_MAGIC: &[u8; 8] = b"VMTPv410";
const VMPACK_MAGIC: &[u8; 8] = b"VMTPv400";

#[derive(Debug, Clone)]
pub struct VmPackEntry {
    pub layer_key: String,
    pub source_label: String,
    pub ns_pairs: Vec<(String, String)>,
    pub vmql_source: String,
}

pub fn encode_vmpack(entries: &[VmPackEntry]) -> Vec<u8> {
    let mut body = Vec::with_capacity(entries.len() * 16384);
    body.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for e in entries {
        write_str(&mut body, &e.layer_key);
        write_str(&mut body, &e.source_label);
        let mut full_dsl = String::with_capacity(e.vmql_source.len() + 512);
        for (pfx, uri) in &e.ns_pairs {
            if !e.vmql_source.contains(&format!("namespace {} =", pfx)) {
                full_dsl.push_str(&format!("namespace {} = \"{}\";\n", pfx, uri));
            }
        }
        full_dsl.push_str(&e.vmql_source);
        write_str(&mut body, &full_dsl);
    }

    let compressed = zlib_compress(&body);
    let checksum = fnv1a_64(&compressed);

    let mut out = Vec::with_capacity(16 + compressed.len());
    out.extend_from_slice(VMPACK_MAGIC);
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&compressed);
    out
}

/// Source-preserving bundle. Retain Schematron pattern boundaries, functions,
/// includes and external XML databases. Build native indexes when opening.
pub fn encode_sch_pack(
    entries: &[(String, String, std::path::PathBuf)],
) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    body.extend((entries.len() as u32).to_le_bytes());
    for (key, label, path) in entries {
        let raw = std::fs::read(path).map_err(|e| e.to_string())?;
        let layer = CompiledLayer::compile_sch_bytes(&raw, path.parent(), label, key)?;
        write_str(&mut body, key);
        write_str(&mut body, label);
        write_str(
            &mut body,
            std::str::from_utf8(&raw).map_err(|e| e.to_string())?,
        );
        body.extend((layer.includes.len() as u32).to_le_bytes());
        for (name, data) in &layer.includes {
            write_str(&mut body, name);
            write_str(
                &mut body,
                std::str::from_utf8(data).map_err(|e| e.to_string())?,
            );
        }
        let mut docs: Vec<_> = layer.ext_docs.iter().collect();
        docs.sort_by_key(|(_, d)| d.0);
        body.extend((docs.len() as u32).to_le_bytes());
        for (name, (_, db)) in docs {
            write_str(&mut body, name);
            write_str(
                &mut body,
                std::str::from_utf8(&db.raw).map_err(|e| e.to_string())?,
            );
        }
    }
    let compressed = zlib_compress(&body);
    let mut out = SCH_MAGIC.to_vec();
    out.extend(fnv1a_64(&compressed).to_le_bytes());
    out.extend(compressed);
    Ok(out)
}

fn resources(body: &[u8], pos: &mut usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let len = body
        .get(*pos..)
        .and_then(|v| v.get(..4))
        .ok_or("Missing resource count")?;
    let n = u32::from_le_bytes(len.try_into().unwrap());
    *pos += 4;
    let mut out = Vec::new();
    for _ in 0..n {
        out.push((read_str(body, pos)?, read_str(body, pos)?.into_bytes()))
    }
    Ok(out)
}

pub fn decode_vmpack(pack_bytes: &[u8]) -> Result<Vec<CompiledLayer>, String> {
    let sch = pack_bytes.starts_with(SCH_MAGIC);
    if pack_bytes.len() < 16 || (!sch && !pack_bytes.starts_with(VMPACK_MAGIC)) {
        return Err("Invalid .vmpack header magic (expected VMTPv400 or VMTPv410)".into());
    }
    let expected_hash = u64::from_le_bytes(pack_bytes[8..16].try_into().unwrap());
    let compressed = &pack_bytes[16..];
    let actual_hash = fnv1a_64(compressed);
    if actual_hash != expected_hash {
        return Err(format!(
            ".vmpack integrity check failed: checksum {:016x} != {:016x}",
            actual_hash, expected_hash
        ));
    }

    let body = zlib_or_raw_decompress(compressed)
        .map_err(|e| format!(".vmpack decompression failed: {}", e))?;
    if body.len() < 4 {
        return Err("Truncated .vmpack payload".into());
    }
    let count = u32::from_le_bytes(body[0..4].try_into().unwrap()) as usize;
    let mut pos = 4usize;
    let mut layers = Vec::new();
    for _ in 0..count {
        let key = read_str(&body, &mut pos)?;
        let label = read_str(&body, &mut pos)?;
        let dsl = read_str(&body, &mut pos)?;
        let compiled = if sch {
            let includes = resources(&body, &mut pos)?.into_iter().collect();
            let docs = resources(&body, &mut pos)?;
            CompiledLayer::compile_resources(dsl.as_bytes(), None, label, key, includes, docs)?
        } else {
            CompiledLayer::compile_vmql_str(&dsl, label, key)?
        };
        layers.push(compiled);
    }
    if pos != body.len() {
        return Err("Unexpected trailing bundle bytes".into());
    }
    Ok(layers)
}

fn write_str(buf: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
    buf.extend_from_slice(b);
}

fn read_str(buf: &[u8], pos: &mut usize) -> Result<String, String> {
    if *pos + 4 > buf.len() {
        return Err("Unexpected EOF reading .vmpack string length".into());
    }
    let len = u32::from_le_bytes(buf[*pos..*pos + 4].try_into().unwrap()) as usize;
    *pos += 4;
    if len > buf.len().saturating_sub(*pos) {
        return Err("Unexpected EOF reading .vmpack string body".into());
    }
    let s = std::str::from_utf8(&buf[*pos..*pos + len])
        .map_err(|_| "Invalid UTF-8 in .vmpack".to_string())?
        .to_string();
    *pos += len;
    Ok(s)
}
