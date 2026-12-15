// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Read-only X-Ray Visual Blame inspector for ValMatik Community Edition.
//! Maps byte-exact source spans, contributing invoice lines, and BT-106 = sum(BT-131)
//! diagnostic math without modifying input documents.

use super::*;
#[path = "xray_profile.rs"]
mod profile;
pub use profile::detect_profile;
use std::fmt::Write;
use valmatik_rules::schematron::json_escape;
use valmatik_xsd::location::node_span;

pub fn q(s: &str) -> String {
    format!("\"{}\"", json_escape(s))
}

/// Logical coordinates for the inspector's SVG field projection, in points, top-left origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualBox {
    pub node_id: u32,
    pub page: usize,
    pub x_pt: u32,
    pub y_pt: u32,
    pub w_pt: u32,
    pub h_pt: u32,
}

impl VisualBox {
    pub fn for_row(node_id: u32, row: usize) -> Self {
        Self {
            node_id,
            page: row / 16 + 1,
            x_pt: 22,
            y_pt: 116 + (row % 16) as u32 * 34,
            w_pt: 436,
            h_pt: 32,
        }
    }
}

pub struct Cell {
    pub area: VisualBox,
    pub label: String,
    pub value: String,
    pub span: SourceSpan,
}

pub struct Inspection {
    pub envelope: String,
    pub profile_json: String,
    pub rules: usize,
    pub source: String,
    pub kind: &'static str,
    pub report: ValidationReportV2,
    pub cells: Vec<Cell>,
}

fn label(raw: &[u8], t: &DocumentTape, i: usize) -> String {
    let name = String::from_utf8_lossy(t.local_name_slice(raw, i));
    let parent = t.parents[i] as usize;
    let p = if parent < t.len() {
        t.local_name_slice(raw, parent)
    } else {
        b""
    };
    match (name.as_ref(), p) {
        ("ID", _) if parent == 0 => "BT-1 · Invoice number",
        ("IssueDate", _) => "BT-2 · Issue date",
        ("DocumentCurrencyCode", _) => "BT-5 · Currency code",
        ("LineExtensionAmount", b"LegalMonetaryTotal") => "BT-106 · Sum of line net amounts",
        ("LineExtensionAmount", b"InvoiceLine" | b"CreditNoteLine") => {
            "BT-131 · Invoice line net amount"
        }
        ("TaxExclusiveAmount", _) => "BT-109 · Invoice total without VAT",
        ("TaxInclusiveAmount", _) => "BT-112 · Invoice total with VAT",
        ("PayableAmount", _) => "BT-115 · Amount due for payment",
        ("AllowanceTotalAmount", _) => "BT-107 · Sum of allowances",
        ("ChargeTotalAmount", _) => "BT-108 · Sum of charges",
        ("TaxAmount", b"TaxSubtotal") => "BT-117 · Category tax amount",
        ("TaxableAmount", b"TaxSubtotal") => "BT-116 · Category taxable amount",
        ("PrepaidAmount", _) => "BT-113 · Paid amount",
        ("PayableRoundingAmount", _) => "BT-114 · Rounding amount",
        ("InvoicedQuantity", _) => "BT-129 · Invoiced quantity",
        ("PriceAmount", _) => "BT-146 · Item net price",
        ("P_1", _) => "P_1 · Issue date",
        ("P_2", _) => "P_2 · Invoice number",
        ("P_15", _) => "P_15 · Amount due",
        _ => return name.into_owned(),
    }
    .into()
}

/// Read-only diagnostic provenance for UBL BR-CO-10 (`BT-106 = sum(BT-131)`).
/// Identifies the header total node, contributing line nodes, and exact decimal sum
/// without mutating or generating replacement patches.
fn diagnose_line_total_blame(
    raw: &[u8],
    t: &DocumentTape,
    target: usize,
) -> Option<(String, Vec<u32>)> {
    let tag = |i: usize| t.local_name_slice(raw, i);
    let parent = |i: usize| t.parents[i] as usize;
    let currency = |i: usize| {
        let m = t.spans[i];
        (m.attr_first as usize..m.attr_first as usize + m.attr_count as usize)
            .find(|&j| t.attr_local_name(raw, j) == b"currencyID")
            .map(|j| t.attr_string_value(raw, j).into_owned())
    };
    if target >= t.len()
        || tag(target) != b"LineExtensionAmount"
        || parent(target) >= t.len()
        || tag(parent(target)) != b"LegalMonetaryTotal"
        || parent(parent(target)) != 0
    {
        return None;
    }
    let unit = currency(target);
    let mut sum = VmDecimal::ZERO;
    let mut ids = Vec::new();
    let mut lines = 0;
    let mut headers = 0;
    for i in 1..t.len() {
        let p = parent(i);
        if p == 0 && matches!(tag(i), b"InvoiceLine" | b"CreditNoteLine") {
            lines += 1;
        }
        if tag(i) != b"LineExtensionAmount" || p >= t.len() {
            continue;
        }
        if tag(p) == b"LegalMonetaryTotal" {
            headers += 1;
        }
        if parent(p) != 0 || !matches!(tag(p), b"InvoiceLine" | b"CreditNoteLine") {
            continue;
        }
        if currency(i) != unit
            || currency(i).as_deref() == Some("")
            || ids.last().is_some_and(|&v| parent(v as usize) == p)
        {
            return None;
        }
        let n = VmDecimal::parse_str(t.element_string_value(raw, i).trim())?;
        if n.normalize().scale > 2 {
            return None;
        }
        sum = sum.checked_add(n)?;
        ids.push(i as u32);
    }
    if ids.is_empty() || ids.len() != lines || headers != 1 {
        return None;
    }
    Some((sum.format_fixed_2(), ids))
}

fn syntax(raw: &[u8], t: &DocumentTape, pos: usize, code: &str, msg: &str) -> RichViolation {
    let end = if raw.get(pos) == Some(&b'<') {
        raw[pos..]
            .iter()
            .position(|&x| x == b'>')
            .map_or(pos + 1, |n| pos + n + 1)
    } else {
        pos + std::str::from_utf8(raw.get(pos..).unwrap_or_default())
            .ok()
            .and_then(|s| s.chars().next())
            .map_or(1, char::len_utf8)
    };
    let primary = SourceSpan::at(raw, pos, end);
    let mut spans = Box::new(Locations {
        primary,
        ..Default::default()
    });
    if msg.contains("Mismatched")
        && let Some((i, m)) = t
            .spans
            .iter()
            .enumerate()
            .rev()
            .find(|(_, m)| m.subtree_end == 0)
    {
        spans.related_spans.push(RelatedSpan {
            node_id: Some(i as u32),
            span: SourceSpan::at(raw, m.byte_pos as usize, m.close_end_pos as usize + 1),
            value: None,
        });
    }
    RichViolation {
        source: "Parser".into(),
        layer_key: "parser".into(),
        id: code.into(),
        flag: "fatal".into(),
        message: msg.into(),
        line: primary.line,
        end_line: primary.end_line,
        column: primary.column,
        spans,
        ..Default::default()
    }
}

pub fn inspect(p: &ValMatikPipeline, input: &[u8]) -> Result<Inspection, String> {
    let mut envelope = String::from("null");
    let (raw, kind) = if is_vmt_buffer(input) {
        (decode_vmt_to_xml(input)?, "VMT / decoded XML")
    } else if is_pdf_buffer(input) {
        let pdf = extract_facturx_from_pdf(input)?;
        let field = |s: Option<String>| s.map_or("null".into(), |v| q(&v));
        envelope = format!(
            r#"{{"part":{},"conformance":{},"profile":{},"version":{},"file":{},"relationship":{},"outputIntent":{},"visualMismatch":null}}"#,
            field(pdf.pdfa_part),
            field(pdf.pdfa_conformance),
            field(pdf.fx_conformance_level),
            field(pdf.fx_version),
            q(&pdf.embedded_filename),
            field(pdf.af_relationship),
            pdf.has_output_intent_srgb
        );
        (pdf.xml_bytes, "PDF / attached XML")
    } else if input
        .iter()
        .find(|c| !c.is_ascii_whitespace())
        .is_some_and(|b| matches!(b, b'{' | b'['))
    {
        (input.to_vec(), "JSON")
    } else {
        (input.to_vec(), "XML")
    };
    let source = String::from_utf8(raw).map_err(|_| "Source is not valid UTF-8")?;
    let b = source.as_bytes();
    let mut t = DocumentTape::with_capacity(64);
    let parsed = if kind == "JSON" {
        index_json_into_tape(b, &mut t)
    } else {
        index_xml_into_tape(b, &mut t)
    };
    let profile_json = if parsed.is_ok() {
        detect_profile(b, &t)
    } else {
        "null".into()
    };
    let mut report = match parsed {
        Err(e) => ValidationReportV2::from_violations(
            &p.ruleset_label,
            &["parser".to_string()],
            vec![syntax(b, &t, e.byte_pos as usize, e.code(), &e.message)],
            0,
            0.,
        ),
        Ok(()) => {
            if kind.starts_with("VMT") {
                p.validate_xml_bytes(b)?
            } else {
                p.validate_bytes(input)?
            }
        }
    };
    if report.node_count > 0 {
        for v in &mut report.violations {
            if v.id != "BR-CO-10" {
                continue;
            }
            let Some((target, (expected_sum, ids))) =
                (1..t.len()).find_map(|i| diagnose_line_total_blame(b, &t, i).map(|r| (i, r)))
            else {
                continue;
            };
            v.spans = Locations::capture(b, &t, target, None, &ids, false);
            let Some(span) = v.value_span else { continue };
            v.line = span.line;
            v.end_line = span.end_line;
            v.column = span.column;
            v.focal_xpath = t.build_svrl_and_pretty_xpath(b, target).1;
            v.actual_value = Some(source[span.byte_start..span.byte_end].into());
            v.expected_value = Some(expected_sum);
            v.formula_hint = Some("BT-106 = Σ BT-131".into());
        }
    }
    let mut cells = Vec::new();
    if report.node_count > 0 {
        let ids: std::collections::HashSet<u32> = report
            .violations
            .iter()
            .flat_map(|v| {
                v.node_id
                    .into_iter()
                    .chain(v.related_spans.iter().filter_map(|r| r.node_id))
            })
            .collect();
        for i in 0..t.len() {
            let text = label(b, &t, i);
            let (mut span, _) =
                if text.starts_with("BT-") || text.starts_with("P_") || ids.contains(&(i as u32)) {
                    node_span(b, &t, i)
                } else {
                    continue;
                };
            if let Some(v) = report
                .violations
                .iter()
                .find(|v| v.node_id == Some(i as u32) && v.attr_span.is_some())
            {
                span = v.primary
            }
            let value = source
                .get(span.byte_start..span.byte_end)
                .unwrap_or("")
                .chars()
                .take(120)
                .collect();
            cells.push(Cell {
                area: VisualBox::for_row(i as u32, cells.len()),
                label: text,
                value,
                span,
            });
        }
    }
    Ok(Inspection {
        profile_json,
        envelope,
        rules: p.layers.len() + p.xsd_schemas.len(),
        source,
        kind,
        report,
        cells,
    })
}

impl Inspection {
    pub fn json(&self) -> String {
        let cells = self
            .cells
            .iter()
            .map(|c| {
                let a = c.area;
                format!(
                    r#"{{"node":{},"label":{},"value":{},"span":{},"page":{},"x":{},"y":{},"w":{},"h":{}}}"#,
                    a.node_id,
                    q(&c.label),
                    q(&c.value),
                    c.span.json(),
                    a.page,
                    a.x_pt,
                    a.y_pt,
                    a.w_pt,
                    a.h_pt
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"envelope":{},"profile":{},"renderedPdfFields":[],"layers":{},"engineVersion":{},"sourceKind":{},"report":{},"cells":[{}],"patch":null}}"#,
            self.envelope,
            self.profile_json,
            self.rules,
            q(ENGINE_VERSION),
            q(self.kind),
            self.report.to_valmatik_json(),
            cells
        )
    }

    pub fn states(&self) -> String {
        format!(
            r#"[{{"source":{},"data":{}}}]"#,
            q(&self.source),
            self.json()
        )
    }

    pub fn html(&self) -> String {
        include_str!("xray.html")
            .replace("__ENGINE__", ENGINE_VERSION)
            .replace(
                "__MODEL__",
                &include_str!("xray_model.mjs").replace("export ", ""),
            )
            .replace("__MANIFEST__", include_str!("ui_manifest.json"))
            .replace("__I18N__", include_str!("xray_i18n.json"))
            .replace(
                "__STATES__",
                &self
                    .states()
                    .replace('<', "\\u003c")
                    .replace('>', "\\u003e")
                    .replace('&', "\\u0026"),
            )
    }
}

fn region(file: &str, s: SourceSpan) -> String {
    let uri = file
        .replace('\\', "/")
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23")
        .replace('?', "%3F");
    let mut out = format!(r#""artifactLocation":{{"uri":{}}}"#, q(&uri));
    if s.line > 0 {
        write!(
            out,
            r#","region":{{"startLine":{},"startColumn":{},"endLine":{},"endColumn":{},"byteOffset":{},"byteLength":{}}}"#,
            s.line,
            s.lsp_utf16_col,
            s.end_line,
            s.end_lsp_utf16_col,
            s.byte_start,
            s.byte_end - s.byte_start
        )
        .unwrap();
    }
    format!(r#"{{"physicalLocation":{{{out}}}}}"#)
}

fn github(s: &str) -> String {
    s.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
        .replace(',', "%2C")
        .replace(':', "%3A")
}

impl Inspection {
    pub fn render(&self, file: &str, fmt: &str) -> Result<String, String> {
        if fmt == "json" {
            return Ok(self.json());
        }
        if fmt == "html" {
            return Ok(self.html());
        }
        if !matches!(fmt, "pretty" | "sarif" | "github") {
            return Err(format!("Unknown diagnostic format {fmt}"));
        }
        let mut out = String::new();
        let mut results = vec![];
        let path = if matches!(self.kind, "XML" | "JSON") {
            file.to_string()
        } else {
            format!("{file}.extracted.xml")
        };
        let lines = self.source.lines().collect::<Vec<_>>();
        for v in &self.report.violations {
            let s = v.primary;
            let level = match v.flag.as_str() {
                "info" => "note",
                "warning" => "warning",
                _ => "error",
            };
            let id = if v.id.is_empty() { "anonymous" } else { &v.id };
            match fmt {
                "sarif" => {
                    let others = v
                        .related_spans
                        .iter()
                        .map(|r| region(&path, r.span))
                        .collect::<Vec<_>>()
                        .join(",");
                    results.push(format!(
                        r#"{{"ruleId":{},"level":{},"message":{{"text":{}}},"locations":[{}],"relatedLocations":[{}]}}"#,
                        q(id),
                        q(level),
                        q(&v.message),
                        region(&path, s),
                        others
                    ));
                }
                "github" => {
                    let name = if level == "note" { "notice" } else { level };
                    writeln!(
                        out,
                        "::{name} file={},line={},col={},endLine={},endColumn={},title={}::{}",
                        github(&path),
                        s.line.max(1),
                        s.column.max(1),
                        s.end_line.max(1),
                        s.end_column.max(1),
                        github(id),
                        github(&v.message)
                    )
                    .unwrap();
                }
                _ => {
                    writeln!(
                        out,
                        "{level}[{id}] {}\n  --> {path}:{}:{}",
                        v.message, s.line, s.column
                    )
                    .unwrap();
                    let mut frame = |s: SourceSpan, ch: char| {
                        for no in s.line..=s.end_line {
                            if let Some(line) = lines.get(no.saturating_sub(1) as usize) {
                                let col = if no == s.line {
                                    s.column.saturating_sub(1) as usize
                                } else {
                                    0
                                };
                                let end = if no == s.end_line {
                                    s.end_column.saturating_sub(1) as usize
                                } else {
                                    line.chars().count()
                                };
                                let pad = line
                                    .chars()
                                    .take(col)
                                    .map(|x| if x == '\t' { '\t' } else { ' ' })
                                    .collect::<String>();
                                writeln!(
                                    out,
                                    "{no:>5} | {line}\n      | {pad}{}",
                                    ch.to_string().repeat(end.saturating_sub(col).max(1))
                                )
                                .unwrap()
                            }
                        }
                    };
                    frame(s, '^');
                    for related in &v.related_spans {
                        frame(related.span, '-')
                    }
                    if let Some(h) = &v.formula_hint {
                        writeln!(out, "      = {h}").unwrap()
                    }
                    if let Some(exp) = &v.expected_value {
                        writeln!(out, "      = expected sum {exp}").unwrap()
                    }
                }
            }
        }
        if fmt == "sarif" {
            return Ok(format!(
                r#"{{"$schema":"https://json.schemastore.org/sarif-2.1.0.json","version":"2.1.0","runs":[{{"tool":{{"driver":{{"name":"ValMatik","version":{}}}}},"columnKind":"utf16CodeUnits","results":[{}]}}]}}"#,
                q(ENGINE_VERSION),
                results.join(",")
            ));
        }
        if fmt == "pretty" {
            writeln!(
                out,
                "ValMatik {ENGINE_VERSION} · {} · {} finding(s)",
                if self.report.is_valid { "PASS" } else { "FAIL" },
                self.report.violations.len()
            )
            .unwrap()
        }
        Ok(out)
    }
}
