//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `valmatik-xsd` — 100% Memory-Safe (`#![forbid(unsafe_code)]`) Multi-File W3C XSD 1.0
//! Structural & Datatype Engine + Zero-ReDoS Thompson NFA Regular Expression Engine.

#![forbid(unsafe_code)]

pub mod xsd_engine;
pub mod xsd_regex;

/// Shared rich violation diagnostic structure across XSD 1.0, ISO Schematron, VM-QL, and PDF/A-3 layers.
pub mod location;
pub use location::{SourceSpan, RelatedSpan, Locations};
#[derive(Debug, Clone, Default)]
pub struct RichViolation {
    pub spans: Box<Locations>,
    pub source: String,
    pub layer_key: String,
    pub id: String,
    pub flag: String,
    pub location: String,
    pub pretty_xpath: String,
    pub focal_xpath: String,
    pub test: String,
    pub message: String,
    pub line: u32,
    pub end_line: u32,
    pub column: u32,
    pub matched_tag: String,
    pub xml_snippet: String,
    pub actual_value: Option<String>,
    pub expected_value: Option<String>,
    pub missing_elements: Vec<String>,
    pub formula_hint: Option<String>,
}
pub mod calendar;
