//! ============================================================================
//! ValMatik Community Edition - Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! 4-Crate Open-Core Community Edition facade:
//!   - `valmatik-tape`  : 4-tier SIMD XML/JSON `DocumentTape`, `.vmt` (`VMT\x04`) and `VMTD` wire formats,
//!                        128-bit `VmDecimal`, and Factur-X PDF/A-3 XML extractor
//!   - `valmatik-xsd`   : `#![forbid(unsafe_code)]` W3C XSD 1.0 validator, `SourceSpan`, Thompson NFA regex
//!   - `valmatik-rules` : `#![forbid(unsafe_code)]` 16-byte XPath 2.0 / ISO Schematron bytecode VM,
//!                        `ExactDecimal` & `StrictXPath20` modes, `valmatik prove`, `.vmpack` bundles
//!   - `valmatik`       : CLI, Read-Only X-Ray visual blame inspector, `lsp`, offline `anonymize`,
//!                        multi-core CPU `qa_runner`, C-ABI FFI, Node-API addon, and `wasm32` target
//!
//! ## Validate XML against an in-memory Schematron rule
//!
//! ```rust
//! use valmatik::{CompiledLayer, ValMatikPipeline};
//!
//! let rules = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt2">
//!   <pattern id="ids"><rule context="Invoice">
//!     <assert id="ID-1" flag="fatal" test="ID">An invoice needs an ID.</assert>
//!   </rule></pattern>
//! </schema>"#;
//! let mut pipeline = ValMatikPipeline::new("Invoices");
//! pipeline.layers.push(CompiledLayer::compile_sch_bytes(rules, None, "ids.sch", "ids")?);
//! assert!(pipeline.validate_xml_bytes(b"<Invoice><ID>42</ID></Invoice>")?.is_valid);
//! assert!(!pipeline.validate_xml_bytes(b"<Invoice/>")?.is_valid);
//! # Ok::<(), String>(())
//! ```

#![cfg_attr(feature = "safe-only", forbid(unsafe_code))]

#[cfg(not(target_arch = "wasm32"))]
pub mod anonymizer;
pub mod incremental;
#[cfg(all(feature = "c-abi", not(feature = "safe-only")))]
pub mod napi_bridge;
#[cfg(not(target_arch = "wasm32"))]
pub mod qa_runner;
#[cfg(not(target_arch = "wasm32"))]
mod qa_xsd;
#[cfg(not(target_arch = "wasm32"))]
pub mod rpc;
#[cfg(target_arch = "wasm32")]
pub mod wasm_inspector;
pub mod xray;

#[cfg(not(target_arch = "wasm32"))]
pub use anonymizer::{AnonymizeReport, anonymize_invoice_xml};
pub use valmatik_rules::schematron::{CompiledLayer, RichViolation, ValidationReportV2};
pub use valmatik_rules::vm_expr::NumericMode;
pub use valmatik_rules::vmpack::{VmPackEntry, decode_vmpack, encode_sch_pack, encode_vmpack};
pub use valmatik_tape::active_simd_tier;
pub use valmatik_tape::decimal::VmDecimal;
pub use valmatik_tape::direct::{
    BorrowedTape, Span as BorrowedSpan, decode_direct_any, decode_direct_zlib, encode_direct,
    encode_direct_zlib,
};
pub use valmatik_tape::pdf_extractor::{
    HybridPdfExtraction, extract_facturx_from_pdf, is_pdf_buffer,
};
pub use valmatik_tape::tape::DocumentTape;
pub use valmatik_tape::vmt_wire::{
    VMT_MAGIC, VmtStats, decode_vmt_to_arena_and_tape, decode_vmt_to_json, decode_vmt_to_xml,
    encode_tape_to_vmt_with_stats, encode_xml_or_json_to_vmt, is_vmt_buffer, render_tape_to_json,
    render_tape_to_xml, transcode_any_to_json, transcode_any_to_xml,
};
pub use valmatik_xsd::xsd_engine::CompiledXsdSchema;
pub use valmatik_xsd::xsd_regex::CompiledRegex;
pub use valmatik_xsd::{Locations, RelatedSpan, SourceSpan};

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

// Browser hosts measure elapsed time externally; std::time::Instant::now()
// is unavailable on wasm32-unknown-unknown.
#[cfg(target_arch = "wasm32")]
struct Instant;
#[cfg(target_arch = "wasm32")]
impl Instant {
    fn now() -> Self {
        Self
    }
    fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

use valmatik_tape::json_indexer::index_json_into_tape;
use valmatik_tape::simd_indexer::{TagBucketIndex, index_xml_into_tape};

pub const ENGINE_AUTHOR: &str = "Can Matik";
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ENGINE_BANNER: &str = concat!(
    "ValMatik v",
    env!("CARGO_PKG_VERSION"),
    " Community Edition (Can Matik, 2025-2026)"
);

/// Zero-dependency multi-core CPU work-stealing batch helper (`0` `unsafe` blocks).
pub fn parallel_map_batch<T, R, F>(items: &[T], worker_fn: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    if items.len() <= 4 {
        return items.iter().map(&worker_fn).collect();
    }
    let n_threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(items.len());
    let next_idx = AtomicUsize::new(0);

    let mut pairs: Vec<(usize, R)> = thread::scope(|s| {
        let mut handles = Vec::with_capacity(n_threads);
        for _ in 0..n_threads {
            handles.push(s.spawn(|| {
                let mut local_out = Vec::new();
                loop {
                    let i = next_idx.fetch_add(1, Ordering::Relaxed);
                    if i >= items.len() {
                        break;
                    }
                    local_out.push((i, worker_fn(&items[i])));
                }
                local_out
            }));
        }
        let mut all = Vec::with_capacity(items.len());
        for h in handles {
            if let Ok(part) = h.join() {
                all.extend(part);
            }
        }
        all
    });
    pairs.sort_by_key(|(idx, _)| *idx);
    pairs.into_iter().map(|(_, r)| r).collect()
}

#[derive(Clone)]
pub struct ValMatikPipeline {
    pub ruleset_label: String,
    pub numeric_mode: NumericMode,
    pub xsd_schemas: Vec<CompiledXsdSchema>,
    pub layers: Vec<CompiledLayer>,
}

impl ValMatikPipeline {
    pub fn new(ruleset_label: impl Into<String>) -> Self {
        Self {
            ruleset_label: ruleset_label.into(),
            numeric_mode: NumericMode::ExactDecimal,
            xsd_schemas: Vec::new(),
            layers: Vec::new(),
        }
    }

    pub fn with_numeric_mode(mut self, mode: NumericMode) -> Self {
        self.numeric_mode = mode;
        self
    }

    pub fn add_xsd_file(
        &mut self,
        path: &Path,
        source_label: impl Into<String>,
    ) -> Result<(), String> {
        let xsd = CompiledXsdSchema::compile_from_file(path, source_label)?;
        self.xsd_schemas.push(xsd);
        Ok(())
    }

    pub fn add_sch_file(
        &mut self,
        path: &Path,
        source_label: impl Into<String>,
        layer_key: impl Into<String>,
    ) -> Result<(), String> {
        let layer = CompiledLayer::compile_sch_file(path, source_label, layer_key)?;
        self.layers.push(layer);
        Ok(())
    }

    pub fn add_vmql_str(
        &mut self,
        vmql_src: &str,
        source_label: impl Into<String>,
        layer_key: impl Into<String>,
    ) -> Result<(), String> {
        let layer = CompiledLayer::compile_vmql_str(vmql_src, source_label, layer_key)?;
        self.layers.push(layer);
        Ok(())
    }

    pub fn add_vmpack_bytes(&mut self, pack_bytes: &[u8]) -> Result<(), String> {
        let decoded = decode_vmpack(pack_bytes)?;
        self.layers.extend(decoded);
        Ok(())
    }

    /// Validates `.xml`, `.json`, `.vmt` (`VMT\x04` binary tape), or hybrid Factur-X/ZUGFeRD `.pdf` in-memory.
    pub fn validate_bytes(&self, raw_input: &[u8]) -> Result<ValidationReportV2, String> {
        let mut tape = DocumentTape::with_capacity((raw_input.len() / 42).max(64));
        let mut regex_cache = HashMap::new();
        self.validate_bytes_with_scratch(raw_input, &mut tape, &mut regex_cache)
    }

    /// Strictly validates an XML document (rejecting non-XML JSON/binary inputs, e.g. for W3C XML QA suites).
    pub fn validate_xml_bytes(&self, raw_xml: &[u8]) -> Result<ValidationReportV2, String> {
        self.validate_xml_bytes_coded(raw_xml)
            .map_err(|(_, message)| message)
    }

    /// Preserve the parser code independently of the human-readable message.
    pub fn validate_xml_bytes_coded(
        &self,
        raw_xml: &[u8],
    ) -> Result<ValidationReportV2, (&'static str, String)> {
        self.validate_xml_profile(raw_xml, None)
    }

    /// QA-catalog mode stops at the first failing validation layer. Schema findings
    /// use libxml2-style IDs, optionally including instance locations.
    pub fn validate_xml_qa_catalog(
        &self,
        raw_xml: &[u8],
        located: bool,
    ) -> Result<ValidationReportV2, (&'static str, String)> {
        self.validate_xml_profile(raw_xml, Some(located))
    }

    fn validate_xml_profile(
        &self,
        raw_xml: &[u8],
        schema_export: Option<bool>,
    ) -> Result<ValidationReportV2, (&'static str, String)> {
        let t0 = Instant::now();
        let mut tape = DocumentTape::with_capacity((raw_xml.len() / 42).max(64));
        let mut regex_cache = HashMap::new();
        index_xml_into_tape(raw_xml, &mut tape).map_err(|e| {
            let (line, col) = DocumentTape::locate_line_col(raw_xml, e.byte_pos);
            (
                e.code(),
                format!(
                    "XML syntax error at line {}, col {}: {}",
                    line, col, e.message
                ),
            )
        })?;
        self.evaluate_indexed_tape(
            raw_xml,
            &tape,
            Vec::new(),
            &mut regex_cache,
            t0,
            schema_export,
        )
        .map_err(|e| ("EVALUATION_ERROR", e))
    }

    pub fn validate_bytes_with_scratch(
        &self,
        raw_input: &[u8],
        tape: &mut DocumentTape,
        regex_cache: &mut HashMap<String, CompiledRegex>,
    ) -> Result<ValidationReportV2, String> {
        let t0 = Instant::now();

        // 0. Native Zero-XML-Parse `.vmt` (`VMT\x04`) Binary Wire Format fast path
        if is_vmt_buffer(raw_input) {
            let vmt_arena = decode_vmt_to_arena_and_tape(raw_input, tape)?;
            return self.evaluate_indexed_tape(&vmt_arena, tape, Vec::new(), regex_cache, t0, None);
        }

        // 1. Automatic container unwrapping for hybrid Factur-X / ZUGFeRD PDF/A-3 (`%PDF-`)
        let mut pdf_audit_violations: Vec<RichViolation> = Vec::new();
        let extracted_pdf_buf: Option<Vec<u8>>;
        let raw: &[u8] = if is_pdf_buffer(raw_input) {
            let ext = extract_facturx_from_pdf(raw_input)?;
            if ext.pdfa_part.as_deref() != Some("3") {
                pdf_audit_violations.push(make_container_violation(
                    "PDFA3-PART",
                    format!(
                        "[PDFA3-PART] Hybrid Factur-X / ZUGFeRD container must declare pdfaid:part=3, found {:?}.",
                        ext.pdfa_part
                    ),
                ));
            }
            if !ext.has_output_intent_srgb {
                pdf_audit_violations.push(make_container_violation(
                    "PDFA3-COLOR-INTENT",
                    String::from(
                        "[PDFA3-COLOR-INTENT] Missing /GTS_PDFA1 sRGB OutputIntent in PDF/A-3 container.",
                    ),
                ));
            }
            extracted_pdf_buf = Some(ext.xml_bytes);
            extracted_pdf_buf.as_deref().unwrap()
        } else {
            raw_input
        };

        let first_non_ws = raw
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace())
            .unwrap_or(b'<');
        if first_non_ws == b'{' {
            index_json_into_tape(raw, tape).map_err(|e| {
                let (line, col) = DocumentTape::locate_line_col(raw, e.byte_pos);
                format!(
                    "JSON syntax error at line {}, col {}: {}",
                    line, col, e.message
                )
            })?;
        } else {
            index_xml_into_tape(raw, tape).map_err(|e| {
                let (line, col) = DocumentTape::locate_line_col(raw, e.byte_pos);
                format!(
                    "XML syntax error at line {}, col {}: {}",
                    line, col, e.message
                )
            })?;
        }

        self.evaluate_indexed_tape(raw, tape, pdf_audit_violations, regex_cache, t0, None)
    }

    fn evaluate_indexed_tape(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        mut violations: Vec<RichViolation>,
        regex_cache: &mut HashMap<String, CompiledRegex>,
        t0: Instant,
        schema_export: Option<bool>,
    ) -> Result<ValidationReportV2, String> {
        let mut layer_keys: Vec<String> = Vec::new();

        #[cfg(target_arch = "wasm32")]
        let _ = schema_export;
        for xsd in &self.xsd_schemas {
            if !layer_keys.iter().any(|k| k == "xsd") {
                layer_keys.push(String::from("xsd"));
            }
            violations.extend(xsd.validate_document(raw, tape));
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(located) = schema_export
                && !violations.is_empty()
            {
                for v in &mut violations {
                    qa_xsd::adapt(v, raw, tape, located)
                }
                return Ok(ValidationReportV2::from_violations(
                    &self.ruleset_label,
                    &layer_keys,
                    violations,
                    tape.len(),
                    t0.elapsed().as_secs_f64() * 1e6,
                ));
            }
        }
        let buckets = TagBucketIndex::build(tape);

        for layer in &self.layers {
            if !layer_keys.contains(&layer.layer_key) {
                layer_keys.push(layer.layer_key.clone());
            }
            layer.evaluate_into_with_mode(
                raw,
                tape,
                &buckets,
                regex_cache,
                self.numeric_mode,
                &mut violations,
            );
        }

        #[cfg(not(target_arch = "wasm32"))]
        if schema_export.is_some() {
            for v in &mut violations {
                qa_runner::label_anonymous(v)
            }
        }
        let elapsed_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
        Ok(ValidationReportV2::from_violations(
            &self.ruleset_label,
            &layer_keys,
            violations,
            tape.len(),
            elapsed_us,
        ))
    }

    /// Multi-core work-stealing parallel batch validation across CPU-SIMD hardware threads.
    pub fn validate_batch_parallel(
        &self,
        docs: &[&[u8]],
    ) -> Vec<Result<ValidationReportV2, String>> {
        parallel_map_batch(docs, |raw| self.validate_bytes(raw))
    }
}

fn make_container_violation(id: &str, message: String) -> RichViolation {
    RichViolation {
        spans: Default::default(),
        source: String::from("ISO 19005-3 PDF/A-3B Container"),
        layer_key: String::from("pdfa3"),
        id: id.to_string(),
        flag: String::from("fatal"),
        location: String::from("/PDF/Catalog"),
        pretty_xpath: String::from("/PDF/Catalog"),
        focal_xpath: String::from("/PDF/Catalog"),
        test: String::from("ISO 19005-3 / Factur-X 1.0 Container Integrity"),
        message,
        line: 1,
        end_line: 1,
        column: 1,
        matched_tag: String::from("PDF/A-3"),
        xml_snippet: String::new(),
        actual_value: None,
        expected_value: None,
        missing_elements: Vec::new(),
        formula_hint: None,
    }
}

// ============================================================================
// C-ABI FFI (`cdylib`) - Excluded automatically under `--features safe-only`
// ============================================================================
#[cfg(all(feature = "c-abi", not(feature = "safe-only")))]
mod c_ffi {
    use super::*;
    use std::ffi::{CStr, CString};
    use std::os::raw::c_char;

    #[unsafe(no_mangle)]
    pub extern "C" fn valmatik_v4_author() -> *const c_char {
        c"Can Matik".as_ptr()
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn valmatik_v4_pipeline_new(
        label_c: *const c_char,
    ) -> *mut ValMatikPipeline {
        let label = if label_c.is_null() {
            format!("ValMatik v{ENGINE_VERSION} (by Can Matik)")
        } else {
            unsafe { CStr::from_ptr(label_c) }
                .to_string_lossy()
                .into_owned()
        };
        Box::into_raw(Box::new(ValMatikPipeline::new(label)))
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn valmatik_v4_pipeline_add_sch(
        pipe: *mut ValMatikPipeline,
        path_c: *const c_char,
        source_c: *const c_char,
        key_c: *const c_char,
    ) -> i32 {
        if pipe.is_null() || path_c.is_null() {
            return -1;
        }
        let p = unsafe { &mut *pipe };
        let path_str = unsafe { CStr::from_ptr(path_c) }.to_string_lossy();
        let src = if source_c.is_null() {
            String::from("Schematron")
        } else {
            unsafe { CStr::from_ptr(source_c) }
                .to_string_lossy()
                .into_owned()
        };
        let key = if key_c.is_null() {
            String::from("rules")
        } else {
            unsafe { CStr::from_ptr(key_c) }
                .to_string_lossy()
                .into_owned()
        };
        match p.add_sch_file(Path::new(path_str.as_ref()), src, key) {
            Ok(()) => 0,
            Err(_) => -2,
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn valmatik_v4_pipeline_add_xsd(
        pipe: *mut ValMatikPipeline,
        path_c: *const c_char,
        source_c: *const c_char,
    ) -> i32 {
        if pipe.is_null() || path_c.is_null() {
            return -1;
        }
        let p = unsafe { &mut *pipe };
        let path_str = unsafe { CStr::from_ptr(path_c) }.to_string_lossy();
        let src = if source_c.is_null() {
            String::from("W3C XSD 1.0")
        } else {
            unsafe { CStr::from_ptr(source_c) }
                .to_string_lossy()
                .into_owned()
        };
        match p.add_xsd_file(Path::new(path_str.as_ref()), src) {
            Ok(()) => 0,
            Err(_) => -2,
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn valmatik_v4_validate_json(
        pipe: *const ValMatikPipeline,
        doc_ptr: *const u8,
        doc_len: usize,
    ) -> *mut c_char {
        if pipe.is_null() || doc_ptr.is_null() {
            return std::ptr::null_mut();
        }
        let p = unsafe { &*pipe };
        let slice = unsafe { std::slice::from_raw_parts(doc_ptr, doc_len) };
        let json = match p.validate_bytes(slice) {
            Ok(rep) => rep.to_valmatik_json(),
            Err(e) => format!(
                "{{\"isValid\":false,\"error\":\"{}\"}}",
                e.replace('"', "\\\"")
            ),
        };
        CString::new(json)
            .map(|cs| cs.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn valmatik_v4_string_free(s: *mut c_char) {
        if !s.is_null() {
            unsafe { drop(CString::from_raw(s)) };
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn valmatik_v4_pipeline_free(pipe: *mut ValMatikPipeline) {
        if !pipe.is_null() {
            unsafe { drop(Box::from_raw(pipe)) };
        }
    }
}
