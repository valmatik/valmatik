//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `pdf_extractor.rs` — Zero-Dependency Hybrid PDF/A-3 (`Factur-X` / `ZUGFeRD` / `XRechnung`)
//! Container Auditor & Embedded XML Extractor.
//!
//! Directly inspects a `%PDF-1.x` binary buffer in microseconds:
//!   1. Extracts XMP RDF metadata (`pdfaid:part`, `pdfaid:conformance`, `fx:DocumentFileName`,
//!      `fx:ConformanceLevel`, `fx:Version`).
//!   2. Locates the `/Filespec` (`factur-x.xml`, `zugferd-invoice.xml`, `ZUGFeRD-invoice.xml`,
//!      or `xrechnung.xml`) and verifies `/AFRelationship` (`/Alternative`, `/Data`, `/Source`).
//!   3. Resolves the `/EF << /F N 0 R >>` indirect `/EmbeddedFile` object, decompresses `/FlateDecode`
//!      (via `crate::flate::zlib_or_raw_decompress`) or reads raw XML streams, and returns the exact
//!      embedded e-invoice XML bytes + container audit metadata!

#![forbid(unsafe_code)]

use crate::flate::zlib_or_raw_decompress;

#[derive(Debug, Clone)]
pub struct HybridPdfExtraction {
    pub embedded_filename: String,
    pub af_relationship: Option<String>,
    pub pdfa_part: Option<String>,
    pub pdfa_conformance: Option<String>,
    pub fx_conformance_level: Option<String>,
    pub fx_version: Option<String>,
    pub has_output_intent_srgb: bool,
    pub xml_bytes: Vec<u8>,
}

#[inline]
pub fn is_pdf_buffer(raw: &[u8]) -> bool {
    let trimmed = raw
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|i| &raw[i..])
        .unwrap_or(raw);
    trimmed.starts_with(b"%PDF-")
}

pub fn extract_facturx_from_pdf(pdf: &[u8]) -> Result<HybridPdfExtraction, String> {
    if !is_pdf_buffer(pdf) {
        return Err("Not a valid %PDF- document".into());
    }

    let lossy = String::from_utf8_lossy(pdf);
    let has_output_intent_srgb =
        lossy.contains("/GTS_PDFA1") || lossy.contains("OutputIntents");

    // 1. Extract XMP RDF metadata (either uncompressed XMP packet as required by PDF/A-3, or compressed)
    let mut pdfa_part = extract_xml_tag_text(&lossy, "pdfaid:part");
    let mut pdfa_conformance = extract_xml_tag_text(&lossy, "pdfaid:conformance");
    let mut fx_conformance_level = extract_xml_tag_text(&lossy, "fx:ConformanceLevel");
    let mut fx_version = extract_xml_tag_text(&lossy, "fx:Version");
    let xmp_doc_name = extract_xml_tag_text(&lossy, "fx:DocumentFileName");

    // 2. Locate `/Filespec` referencing `.xml` attachment
    const KNOWN_NAMES: [&str; 4] = [
        "factur-x.xml",
        "xrechnung.xml",
        "zugferd-invoice.xml",
        "ZUGFeRD-invoice.xml",
    ];
    let mut embedded_filename = xmp_doc_name.unwrap_or_else(|| String::from("factur-x.xml"));
    let mut af_relationship = None;
    let mut ef_obj_id: Option<u32> = None;

    for candidate in KNOWN_NAMES {
        let mut cur = 0usize;
        let mut hit_any = false;
        while cur < pdf.len() {
            let Some(rel_pos) = find_subslice(&pdf[cur..], candidate.as_bytes()) else { break };
            let pos = cur + rel_pos;
            hit_any = true;
            embedded_filename = candidate.to_string();
            let win_start = pos.saturating_sub(400);
            let win_end = (pos + 600).min(pdf.len());
            let win_cow = String::from_utf8_lossy(&pdf[win_start..win_end]);
            let win = win_cow.as_ref();
            if af_relationship.is_none() {
                if let Some(rel) = extract_pdf_name_after(win, "/AFRelationship") {
                    af_relationship = Some(rel);
                }
            }
            if ef_obj_id.is_none() {
                if let Some(ef_pos) = win.find("/EF") {
                    if let Some(obj_num) = parse_first_indirect_ref(&win[ef_pos..]) {
                        ef_obj_id = Some(obj_num);
                    }
                }
            }
            cur = pos + candidate.len();
        }
        if hit_any {
            break;
        }
    }

    // 3. Extract the `/EmbeddedFile` object stream if found via object ID, or scan all `/EmbeddedFile` streams!
    let mut xml_bytes: Option<Vec<u8>> = None;
    if let Some(oid) = ef_obj_id {
        if let Some(decoded) = extract_pdf_object_stream(pdf, oid) {
            if looks_like_xml(&decoded) {
                xml_bytes = Some(decoded);
            }
        }
    }

    // Fallback: scan every `/Type /EmbeddedFile` or `/Subtype /text#2Fxml` stream in the PDF
    if xml_bytes.is_none() {
        let mut search_from = 0usize;
        while search_from < pdf.len() {
            let next_hit = find_subslice(&pdf[search_from..], b"/EmbeddedFile")
                .or_else(|| find_subslice(&pdf[search_from..], b"text#2Fxml"))
                .or_else(|| find_subslice(&pdf[search_from..], b"text/xml"));
            let Some(rel) = next_hit else { break };
            let abs = search_from + rel;
            if let Some(decoded) = extract_stream_after_dict(pdf, abs) {
                if looks_like_xml(&decoded) {
                    xml_bytes = Some(decoded);
                    break;
                }
            }
            search_from = abs + 10;
        }
    }

    // Also check if XMP metadata was stored in a compressed `/Metadata` stream
    if fx_conformance_level.is_none() {
        if let Some(mpos) = find_subslice(pdf, b"/Subtype /XML") {
            if let Some(xmp_raw) = extract_stream_after_dict(pdf, mpos) {
                let xs = String::from_utf8_lossy(&xmp_raw);
                pdfa_part = pdfa_part.or_else(|| extract_xml_tag_text(&xs, "pdfaid:part"));
                pdfa_conformance =
                    pdfa_conformance.or_else(|| extract_xml_tag_text(&xs, "pdfaid:conformance"));
                fx_conformance_level =
                    fx_conformance_level.or_else(|| extract_xml_tag_text(&xs, "fx:ConformanceLevel"));
                fx_version = fx_version.or_else(|| extract_xml_tag_text(&xs, "fx:Version"));
            }
        }
    }

    let xml = xml_bytes.ok_or_else(|| {
        String::from("No embedded Factur-X / ZUGFeRD / XRechnung XML payload found in PDF")
    })?;

    Ok(HybridPdfExtraction {
        embedded_filename,
        af_relationship,
        pdfa_part,
        pdfa_conformance,
        fx_conformance_level,
        fx_version,
        has_output_intent_srgb,
        xml_bytes: xml,
    })
}

fn looks_like_xml(b: &[u8]) -> bool {
    let s = String::from_utf8_lossy(&b[..b.len().min(512)]);
    s.contains("CrossIndustryInvoice")
        || s.contains(":Invoice")
        || s.contains("<Invoice")
        || s.contains(":CreditNote")
        || s.contains("<Faktura")
        || s.trim_start().starts_with("<?xml")
}

fn extract_xml_tag_text(s: &str, tag: &str) -> Option<String> {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let start = s.find(&open)?;
    let after_gt = s[start..].find('>')? + start + 1;
    let end = s[after_gt..].find(&close)? + after_gt;
    Some(s[after_gt..end].trim().to_string())
}

fn extract_pdf_name_after(s: &str, key: &str) -> Option<String> {
    let idx = s.find(key)? + key.len();
    let rest = s[idx..].trim_start();
    if let Some(after_slash) = rest.strip_prefix('/') {
        let end = after_slash
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>' | '<' | '[' | ']' | '('))
            .unwrap_or(after_slash.len());
        return Some(after_slash[..end].to_string());
    }
    None
}

fn parse_first_indirect_ref(s: &str) -> Option<u32> {
    let toks: Vec<&str> = s.split_whitespace().take(12).collect();
    for w in toks.windows(3) {
        if w[2].starts_with('R') && w[1] == "0" {
            let clean = w[0].trim_start_matches(|c: char| !c.is_ascii_digit());
            if let Ok(id) = clean.parse::<u32>() {
                return Some(id);
            }
        }
    }
    None
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn extract_pdf_object_stream(pdf: &[u8], obj_id: u32) -> Option<Vec<u8>> {
    let marker1 = format!("\n{} 0 obj", obj_id);
    let marker2 = format!("\r{} 0 obj", obj_id);
    let pos = find_subslice(pdf, marker1.as_bytes())
        .or_else(|| find_subslice(pdf, marker2.as_bytes()))?;
    extract_stream_after_dict(pdf, pos + 1)
}

fn extract_stream_after_dict(pdf: &[u8], dict_pos: usize) -> Option<Vec<u8>> {
    let search_slice = &pdf[dict_pos..pdf.len().min(dict_pos + 2048)];
    let stream_kw = find_subslice(search_slice, b"stream")?;
    let dict_bytes = &search_slice[..stream_kw];
    let is_flate = find_subslice(dict_bytes, b"/FlateDecode").is_some();

    let mut data_start = dict_pos + stream_kw + 6;
    if data_start < pdf.len() && pdf[data_start] == b'\r' {
        data_start += 1;
    }
    if data_start < pdf.len() && pdf[data_start] == b'\n' {
        data_start += 1;
    }

    let endstream_rel = find_subslice(&pdf[data_start..], b"endstream")?;
    let mut data_end = data_start + endstream_rel;
    while data_end > data_start && matches!(pdf[data_end - 1], b'\n' | b'\r') {
        data_end -= 1;
    }

    let raw_stream = &pdf[data_start..data_end];
    if is_flate {
        zlib_or_raw_decompress(raw_stream).ok()
    } else {
        Some(raw_stream.to_vec())
    }
}
