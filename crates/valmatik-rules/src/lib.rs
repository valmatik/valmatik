//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `valmatik-rules` — 100% Memory-Safe (`#![forbid(unsafe_code)]`) Provenance-Tracking
//! Columnar Rule Engine (`VmExpr` with Exact 128-Bit `VmDecimal`), `BlameTrace`,
//! ISO Schematron (`.sch`/`.xsl`), Native `VM-QL` (`.vmql`), and `.vmpack` Bundles.

#![forbid(unsafe_code)]

pub mod analysis;
pub mod smt2;
pub mod xsd_bridge;
mod path_vm;
pub mod schematron;
pub mod vm_expr;
pub mod vmpack;
use valmatik_xsd::calendar;
mod cpu;
