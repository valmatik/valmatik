// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Read-only Arithmetic Proof & Root-Cause Cascade DAG for ValMatik X-Ray.
//! Computes exact 128-bit base-10 decimal equation proofs for EN 16931, Peppol BIS,
//! XRechnung, and PINT-AE math rules across UBL 2.1 and UN/CEFACT CII D16B
//! without modifying input documents.

use super::q;
use crate::{DocumentTape, Locations, RichViolation, SourceSpan, VmDecimal};
use std::collections::{BTreeMap, BTreeSet};
use valmatik_tape::tape::SyntaxKind;
use valmatik_xsd::location::LineIndex;

#[derive(Clone, Debug)]
pub struct ProofTerm {
    pub op: &'static str, // "+", "-", "*", "/"
    pub bt: String,
    pub label: String,
    pub value: String,
    pub node_id: Option<u32>,
    pub line: Option<u32>,
    pub present: bool,
    pub detail: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ProofSuspect {
    pub kind: &'static str, // "line_fault" | "exact_delta" | "negative_line"
    pub term_index: usize,
    pub bt: String,
    pub label: String,
    pub value: String,
    pub node_id: Option<u32>,
    pub line: Option<u32>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ProofGroup {
    pub key: String,
    pub count: usize,
    pub sum: String,
}

#[derive(Clone, Debug)]
pub struct MathProof {
    pub violation_id: String,
    pub violation_index: usize,
    pub formula: String,
    pub target_bt: String,
    pub target_label: String,
    pub target_value: String,
    pub target_node: Option<u32>,
    pub target_line: Option<u32>,
    pub target_span: Option<SourceSpan>,
    pub terms: Vec<ProofTerm>,
    pub computed: String,
    pub delta: String,
    pub currency: String,
    pub root_cause: bool,
    pub caused_by: Vec<String>,
    pub cascades_to: Vec<String>,
    pub suspects: Vec<ProofSuspect>,
    pub groups: Vec<ProofGroup>,
    pub rounding_drift: bool,
}

impl MathProof {
    pub fn json(&self) -> String {
        let opt_u32 = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_else(|| "null".into());
        let opt_str = |v: &Option<String>| v.as_deref().map(q).unwrap_or_else(|| "null".into());
        let terms_json = self
            .terms
            .iter()
            .map(|t| {
                format!(
                    r#"{{"op":{},"bt":{},"label":{},"value":{},"nodeId":{},"line":{},"present":{},"detail":{}}}"#,
                    q(t.op),
                    q(&t.bt),
                    q(&t.label),
                    q(&t.value),
                    opt_u32(t.node_id),
                    opt_u32(t.line),
                    t.present,
                    opt_str(&t.detail),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let suspects_json = self
            .suspects
            .iter()
            .map(|s| {
                format!(
                    r#"{{"kind":{},"termIndex":{},"bt":{},"label":{},"value":{},"nodeId":{},"line":{},"detail":{}}}"#,
                    q(s.kind),
                    s.term_index,
                    q(&s.bt),
                    q(&s.label),
                    q(&s.value),
                    opt_u32(s.node_id),
                    opt_u32(s.line),
                    opt_str(&s.detail),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let groups_json = self
            .groups
            .iter()
            .map(|g| {
                format!(
                    r#"{{"key":{},"count":{},"sum":{}}}"#,
                    q(&g.key),
                    g.count,
                    q(&g.sum),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let str_arr = |list: &[String]| {
            list.iter()
                .map(|s| q(s))
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            r#"{{"violationIndex":{},"ruleId":{},"formula":{},"target":{{"bt":{},"label":{},"value":{},"nodeId":{},"line":{}}},"terms":[{}],"computed":{},"delta":{},"currency":{},"rootCause":{},"causedBy":[{}],"cascadesTo":[{}],"suspects":[{}],"groups":[{}],"roundingDrift":{}}}"#,
            self.violation_index,
            q(&self.violation_id),
            q(&self.formula),
            q(&self.target_bt),
            q(&self.target_label),
            q(&self.target_value),
            opt_u32(self.target_node),
            opt_u32(self.target_line),
            terms_json,
            q(&self.computed),
            q(&self.delta),
            q(&self.currency),
            self.root_cause,
            str_arr(&self.caused_by),
            str_arr(&self.cascades_to),
            suspects_json,
            groups_json,
            self.rounding_drift,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Ubl,
    Cii,
    Other,
}

fn detect_syntax(raw: &[u8], t: &DocumentTape) -> Syntax {
    if t.is_empty() || t.syntax != SyntaxKind::Xml {
        return Syntax::Other;
    }
    match t.local_name_slice(raw, 0) {
        b"Invoice" | b"CreditNote" => Syntax::Ubl,
        b"CrossIndustryInvoice" => Syntax::Cii,
        _ => Syntax::Other,
    }
}

fn tag<'a>(raw: &'a [u8], t: &DocumentTape, i: usize) -> &'a [u8] {
    if i < t.len() {
        t.local_name_slice(raw, i)
    } else {
        b""
    }
}

fn parent_of(t: &DocumentTape, i: usize) -> Option<usize> {
    let p = t.parents.get(i).copied()? as usize;
    (p < t.len() && p != i).then_some(p)
}

fn text_trimmed(raw: &[u8], t: &DocumentTape, i: usize) -> String {
    t.element_string_value(raw, i).trim().to_string()
}

fn dec_of(raw: &[u8], t: &DocumentTape, i: usize) -> Option<VmDecimal> {
    VmDecimal::parse_str(t.element_string_value(raw, i).trim())
}

fn attr_of(raw: &[u8], t: &DocumentTape, i: usize, attr: &[u8]) -> Option<String> {
    let m = t.spans.get(i)?;
    (m.attr_first as usize..m.attr_first as usize + m.attr_count as usize)
        .find(|&j| t.attr_local_name(raw, j) == attr)
        .map(|j| t.attr_string_value(raw, j).into_owned())
}

fn normalize_vat_pct(raw_pct: String) -> String {
    VmDecimal::parse_str(&raw_pct)
        .map(|d| d.normalize().to_string())
        .unwrap_or(raw_pct)
}

fn direct_children(t: &DocumentTape, parent: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let end = t.spans.get(parent).map_or(t.len(), |m| {
        let e = m.subtree_end as usize;
        if e > parent && e <= t.len() {
            e
        } else {
            t.len()
        }
    });
    for i in (parent + 1)..end {
        if t.parents[i] as usize == parent {
            out.push(i);
        }
    }
    out
}

fn find_direct_child(raw: &[u8], t: &DocumentTape, parent: usize, name: &[u8]) -> Option<usize> {
    direct_children(t, parent)
        .into_iter()
        .find(|&i| tag(raw, t, i) == name)
}

fn find_first_descendant(raw: &[u8], t: &DocumentTape, parent: usize, name: &[u8]) -> Option<usize> {
    let end = t.spans.get(parent).map_or(t.len(), |m| {
        let e = m.subtree_end as usize;
        if e > parent && e <= t.len() {
            e
        } else {
            t.len()
        }
    });
    ((parent + 1)..end).find(|&i| tag(raw, t, i) == name)
}

fn doc_currency(raw: &[u8], t: &DocumentTape, syn: Syntax) -> String {
    let target = match syn {
        Syntax::Ubl => b"DocumentCurrencyCode".as_slice(),
        Syntax::Cii => b"InvoiceCurrencyCode".as_slice(),
        Syntax::Other => return String::new(),
    };
    (1..t.len())
        .find(|&i| tag(raw, t, i) == target)
        .map(|i| text_trimmed(raw, t, i))
        .unwrap_or_default()
}

fn format_signed_delta(actual: VmDecimal, expected: VmDecimal) -> String {
    let diff = actual.checked_sub(expected).unwrap_or(VmDecimal::ZERO);
    if diff.is_zero() {
        "0.00".into()
    } else if diff.mantissa > 0 {
        format!("+{}", diff.format_fixed_2())
    } else {
        format!("-{}", diff.abs().format_fixed_2())
    }
}

fn canonical_math_key(id: &str) -> &'static str {
    let up = id.to_ascii_uppercase();
    if up == "BR-CO-10" || up.starts_with("IBR-CO-10") || up.starts_with("IBR-106") {
        "BR-CO-10"
    } else if up == "BR-CO-11" || up.starts_with("IBR-CO-11") {
        "BR-CO-11"
    } else if up == "BR-CO-12" || up.starts_with("IBR-CO-12") {
        "BR-CO-12"
    } else if up == "BR-CO-13" || up.starts_with("IBR-CO-13") {
        "BR-CO-13"
    } else if up == "BR-CO-14" || up.starts_with("IBR-CO-14") {
        "BR-CO-14"
    } else if up == "BR-CO-15" || up.starts_with("IBR-CO-15") {
        "BR-CO-15"
    } else if up == "BR-CO-16" || up.starts_with("IBR-CO-16") {
        "BR-CO-16"
    } else if up == "BR-CO-17" || up.starts_with("IBR-CO-17") || up == "BR-S-09" || up == "BR-IG-09" || up == "BR-IP-09" {
        "BR-CO-17"
    } else if matches!(
        up.as_str(),
        "BR-S-08" | "BR-Z-08" | "BR-E-08" | "BR-AE-08" | "BR-IC-08" | "BR-G-08" | "BR-O-08"
    ) {
        "BR-TAX-08"
    } else if up == "PEPPOL-EN16931-R120" {
        "PEPPOL-EN16931-R120"
    } else {
        ""
    }
}

fn upstream_deps(key: &str) -> &'static [&'static str] {
    match key {
        "BR-CO-10" => &["PEPPOL-EN16931-R120"],
        "BR-CO-13" => &["BR-CO-10", "BR-CO-11", "BR-CO-12"],
        "BR-TAX-08" => &["PEPPOL-EN16931-R120"],
        "BR-CO-17" => &["BR-TAX-08"],
        "BR-CO-14" => &["BR-CO-17"],
        "BR-CO-15" => &["BR-CO-13", "BR-CO-14"],
        "BR-CO-16" => &["BR-CO-15"],
        _ => &[],
    }
}

fn downstream_deps(key: &str) -> &'static [&'static str] {
    match key {
        "PEPPOL-EN16931-R120" => &["BR-CO-10", "BR-TAX-08"],
        "BR-CO-10" | "BR-CO-11" | "BR-CO-12" => &["BR-CO-13"],
        "BR-TAX-08" => &["BR-CO-17"],
        "BR-CO-17" => &["BR-CO-14"],
        "BR-CO-13" | "BR-CO-14" => &["BR-CO-15"],
        "BR-CO-15" => &["BR-CO-16"],
        _ => &[],
    }
}

fn find_header_totals_parent(raw: &[u8], t: &DocumentTape, syn: Syntax) -> Option<usize> {
    match syn {
        Syntax::Ubl => (1..t.len())
            .find(|&i| tag(raw, t, i) == b"LegalMonetaryTotal" && parent_of(t, i) == Some(0)),
        Syntax::Cii => (1..t.len())
            .find(|&i| tag(raw, t, i) == b"SpecifiedTradeSettlementHeaderMonetarySummation"),
        Syntax::Other => None,
    }
}

fn make_term(
    raw: &[u8],
    t: &DocumentTape,
    lines: &LineIndex,
    op: &'static str,
    bt: &str,
    label: &str,
    node: Option<usize>,
    detail: Option<String>,
) -> (ProofTerm, VmDecimal) {
    if let Some(idx) = node {
        let dec = dec_of(raw, t, idx).unwrap_or(VmDecimal::ZERO);
        let val = dec.format_fixed_2();
        (
            ProofTerm {
                op,
                bt: bt.into(),
                label: label.into(),
                value: val,
                node_id: Some(idx as u32),
                line: Some(lines.node_span(raw, t, idx).0.line),
                present: true,
                detail,
            },
            dec,
        )
    } else {
        (
            ProofTerm {
                op,
                bt: bt.into(),
                label: label.into(),
                value: "0.00".into(),
                node_id: None,
                line: None,
                present: false,
                detail,
            },
            VmDecimal::ZERO,
        )
    }
}

fn build_br_co_10(raw: &[u8], t: &DocumentTape, lines: &LineIndex, syn: Syntax, v_idx: usize, vid: &str, cur: &str) -> Option<MathProof> {
    let totals = find_header_totals_parent(raw, t, syn)?;
    let target_tag = if syn == Syntax::Ubl { b"LineExtensionAmount".as_slice() } else { b"LineTotalAmount".as_slice() };
    let target = find_direct_child(raw, t, totals, target_tag)?;
    let target_dec = dec_of(raw, t, target)?;
    let target_unit = if syn == Syntax::Ubl { attr_of(raw, t, target, b"currencyID") } else { None };

    let mut terms = Vec::new();
    let mut term_decs = Vec::new();
    let mut vat_buckets: BTreeMap<String, (usize, VmDecimal)> = BTreeMap::new();
    let mut sum = VmDecimal::ZERO;
    let mut line_num = 0usize;

    for i in 1..t.len() {
        let is_line = match syn {
            Syntax::Ubl => parent_of(t, i) == Some(0) && matches!(tag(raw, t, i), b"InvoiceLine" | b"CreditNoteLine"),
            Syntax::Cii => tag(raw, t, i) == b"IncludedSupplyChainTradeLineItem",
            Syntax::Other => false,
        };
        if !is_line {
            continue;
        }
        line_num += 1;
        let amt_node = match syn {
            Syntax::Ubl => find_direct_child(raw, t, i, b"LineExtensionAmount"),
            Syntax::Cii => find_first_descendant(raw, t, i, b"LineTotalAmount"),
            Syntax::Other => None,
        };
        let Some(amt) = amt_node else { return None; };
        if syn == Syntax::Ubl {
            let lu = attr_of(raw, t, amt, b"currencyID");
            if lu != target_unit || lu.as_deref() == Some("") {
                return None;
            }
        }
        let d = dec_of(raw, t, amt)?;
        if d.normalize().scale > 2 {
            return None;
        }
        sum = sum.checked_add(d)?;
        let vat_key = match syn {
            Syntax::Ubl => find_direct_child(raw, t, i, b"Item")
                .and_then(|it| find_direct_child(raw, t, it, b"ClassifiedTaxCategory"))
                .and_then(|tc| {
                    let cat = find_direct_child(raw, t, tc, b"ID").map(|n| text_trimmed(raw, t, n)).unwrap_or_default();
                    if cat.is_empty() { return None; }
                    let pct = find_direct_child(raw, t, tc, b"Percent").map(|n| text_trimmed(raw, t, n)).filter(|s| !s.is_empty()).map(normalize_vat_pct);
                    Some(match pct { Some(p) => format!("{cat} {p}%"), None => cat })
                }),
            Syntax::Cii => find_first_descendant(raw, t, i, b"ApplicableTradeTax")
                .and_then(|tc| {
                    let cat = find_direct_child(raw, t, tc, b"CategoryCode").map(|n| text_trimmed(raw, t, n)).unwrap_or_default();
                    if cat.is_empty() { return None; }
                    let pct = find_direct_child(raw, t, tc, b"RateApplicablePercent").map(|n| text_trimmed(raw, t, n)).filter(|s| !s.is_empty()).map(normalize_vat_pct);
                    Some(match pct { Some(p) => format!("{cat} {p}%"), None => cat })
                }),
            Syntax::Other => None,
        };
        if let Some(key) = vat_key {
            let entry = vat_buckets.entry(key).or_insert((0, VmDecimal::ZERO));
            entry.0 += 1;
            if let Some(next_sum) = entry.1.checked_add(d) {
                entry.1 = next_sum;
            }
        }
        let item_name = match syn {
            Syntax::Ubl => find_direct_child(raw, t, i, b"Item")
                .and_then(|it| find_direct_child(raw, t, it, b"Name"))
                .map(|n| text_trimmed(raw, t, n)),
            Syntax::Cii => find_first_descendant(raw, t, i, b"SpecifiedTradeProduct")
                .and_then(|it| find_direct_child(raw, t, it, b"Name"))
                .map(|n| text_trimmed(raw, t, n)),
            Syntax::Other => None,
        };
        let line_id = find_first_descendant(raw, t, i, if syn == Syntax::Ubl { b"ID".as_slice() } else { b"LineID".as_slice() })
            .map(|n| text_trimmed(raw, t, n))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| line_num.to_string());
        terms.push(ProofTerm {
            op: "+",
            bt: "BT-131".into(),
            label: format!("Line {line_id} net amount"),
            value: d.format_fixed_2(),
            node_id: Some(amt as u32),
            line: Some(lines.node_span(raw, t, amt).0.line),
            present: true,
            detail: item_name.filter(|s| !s.is_empty()),
        });
        term_decs.push(d);
    }
    if terms.is_empty() {
        return None;
    }

    let abs_diff = target_dec.checked_sub(sum).map(|d| d.abs()).unwrap_or(VmDecimal::ZERO);
    let mut suspects = Vec::new();
    let mut flagged = BTreeSet::new();
    if !abs_diff.is_zero() {
        for (ti, &d) in term_decs.iter().enumerate() {
            if d.abs() == abs_diff && suspects.len() < 5 {
                flagged.insert(ti);
                let tm = &terms[ti];
                suspects.push(ProofSuspect {
                    kind: "exact_delta",
                    term_index: ti,
                    bt: tm.bt.clone(),
                    label: tm.label.clone(),
                    value: tm.value.clone(),
                    node_id: tm.node_id,
                    line: tm.line,
                    detail: tm.detail.clone(),
                });
            }
        }
    }
    let mut neg_added = 0usize;
    for (ti, &d) in term_decs.iter().enumerate() {
        if d.mantissa < 0 && !flagged.contains(&ti) && neg_added < 3 {
            flagged.insert(ti);
            neg_added += 1;
            let tm = &terms[ti];
            suspects.push(ProofSuspect {
                kind: "negative_line",
                term_index: ti,
                bt: tm.bt.clone(),
                label: tm.label.clone(),
                value: tm.value.clone(),
                node_id: tm.node_id,
                line: tm.line,
                detail: tm.detail.clone(),
            });
        }
    }
    let rounding_drift = terms.len() > 8
        && !abs_diff.is_zero()
        && abs_diff <= VmDecimal { mantissa: terms.len() as i128, scale: 2 }
        && abs_diff <= VmDecimal { mantissa: 500, scale: 2 };
    let groups: Vec<ProofGroup> = vat_buckets
        .into_iter()
        .map(|(key, (count, gsum))| ProofGroup {
            key,
            count,
            sum: gsum.format_fixed_2(),
        })
        .collect();

    let (span, val_span) = lines.node_span(raw, t, target);
    Some(MathProof {
        violation_id: vid.into(),
        violation_index: v_idx,
        formula: "BT-106 = Σ BT-131".into(),
        target_bt: "BT-106".into(),
        target_label: "Sum of line net amounts".into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms,
        computed: sum.format_fixed_2(),
        delta: format_signed_delta(target_dec, sum),
        currency: target_unit.unwrap_or_else(|| cur.into()),
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects,
        groups,
        rounding_drift,
    })
}

fn build_br_co_11_12(
    raw: &[u8],
    t: &DocumentTape,
    lines: &LineIndex,
    syn: Syntax,
    v_idx: usize,
    vid: &str,
    cur: &str,
    is_charge: bool,
) -> Option<MathProof> {
    let totals = find_header_totals_parent(raw, t, syn)?;
    let target_tag = if is_charge { b"ChargeTotalAmount".as_slice() } else { b"AllowanceTotalAmount".as_slice() };
    let target = find_direct_child(raw, t, totals, target_tag)?;
    let target_dec = dec_of(raw, t, target)?;

    let mut terms = Vec::new();
    let mut sum = VmDecimal::ZERO;
    let mut idx_no = 0usize;

    for i in 1..t.len() {
        let is_ac = match syn {
            Syntax::Ubl => parent_of(t, i) == Some(0) && tag(raw, t, i) == b"AllowanceCharge",
            Syntax::Cii => {
                tag(raw, t, i) == b"SpecifiedTradeAllowanceCharge"
                    && parent_of(t, i).is_some_and(|p| tag(raw, t, p) == b"ApplicableHeaderTradeSettlement")
            }
            Syntax::Other => false,
        };
        if !is_ac {
            continue;
        }
        let ind = match syn {
            Syntax::Ubl => find_direct_child(raw, t, i, b"ChargeIndicator")
                .map(|n| text_trimmed(raw, t, n).eq_ignore_ascii_case("true")),
            Syntax::Cii => find_first_descendant(raw, t, i, b"Indicator")
                .map(|n| text_trimmed(raw, t, n).eq_ignore_ascii_case("true")),
            Syntax::Other => None,
        };
        if ind != Some(is_charge) {
            continue;
        }
        let amt = match syn {
            Syntax::Ubl => find_direct_child(raw, t, i, b"Amount"),
            Syntax::Cii => find_direct_child(raw, t, i, b"ActualAmount"),
            Syntax::Other => None,
        }?;
        let d = dec_of(raw, t, amt)?;
        sum = sum.checked_add(d)?;
        idx_no += 1;
        let reason = find_direct_child(raw, t, i, if syn == Syntax::Ubl { b"AllowanceChargeReason".as_slice() } else { b"Reason".as_slice() })
            .map(|n| text_trimmed(raw, t, n))
            .filter(|s| !s.is_empty());
        terms.push(ProofTerm {
            op: "+",
            bt: if is_charge { "BT-99" } else { "BT-92" }.into(),
            label: format!("Document {} #{idx_no}", if is_charge { "charge" } else { "allowance" }),
            value: d.format_fixed_2(),
            node_id: Some(amt as u32),
            line: Some(lines.node_span(raw, t, amt).0.line),
            present: true,
            detail: reason,
        });
    }

    let (span, val_span) = lines.node_span(raw, t, target);
    Some(MathProof {
        violation_id: vid.into(),
        violation_index: v_idx,
        formula: if is_charge { "BT-108 = Σ BT-99" } else { "BT-107 = Σ BT-92" }.into(),
        target_bt: if is_charge { "BT-108" } else { "BT-107" }.into(),
        target_label: if is_charge { "Sum of document charges" } else { "Sum of document allowances" }.into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms,
        computed: sum.format_fixed_2(),
        delta: format_signed_delta(target_dec, sum),
        currency: cur.into(),
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects: vec![],
        groups: vec![],
        rounding_drift: false,
    })
}

fn build_br_co_13(raw: &[u8], t: &DocumentTape, lines: &LineIndex, syn: Syntax, v_idx: usize, vid: &str, cur: &str) -> Option<MathProof> {
    let totals = find_header_totals_parent(raw, t, syn)?;
    let (line_tag, net_tag) = if syn == Syntax::Ubl {
        (b"LineExtensionAmount".as_slice(), b"TaxExclusiveAmount".as_slice())
    } else {
        (b"LineTotalAmount".as_slice(), b"TaxBasisTotalAmount".as_slice())
    };
    let target = find_direct_child(raw, t, totals, net_tag)?;
    let target_dec = dec_of(raw, t, target)?;

    let bt106_node = find_direct_child(raw, t, totals, line_tag);
    let bt107_node = find_direct_child(raw, t, totals, b"AllowanceTotalAmount");
    let bt108_node = find_direct_child(raw, t, totals, b"ChargeTotalAmount");

    let (t106, d106) = make_term(raw, t, lines, "+", "BT-106", "Line subtotal", bt106_node, None);
    let (t107, d107) = make_term(raw, t, lines, "-", "BT-107", "Document allowances", bt107_node, None);
    let (t108, d108) = make_term(raw, t, lines, "+", "BT-108", "Document charges", bt108_node, None);

    let computed = d106.checked_sub(d107)?.checked_add(d108)?;
    let (span, val_span) = lines.node_span(raw, t, target);
    let unit = attr_of(raw, t, target, b"currencyID").unwrap_or_else(|| cur.into());

    Some(MathProof {
        violation_id: vid.into(),
        violation_index: v_idx,
        formula: "BT-109 = BT-106 − BT-107 + BT-108".into(),
        target_bt: "BT-109".into(),
        target_label: "Invoice total without VAT".into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms: vec![t106, t107, t108],
        computed: computed.format_fixed_2(),
        delta: format_signed_delta(target_dec, computed),
        currency: unit,
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects: vec![],
        groups: vec![],
        rounding_drift: false,
    })
}

fn find_header_vat_total(raw: &[u8], t: &DocumentTape, syn: Syntax, cur: &str) -> Option<usize> {
    match syn {
        Syntax::Ubl => {
            // Find root cac:TaxTotal/cbc:TaxAmount whose currencyID matches document currency (BT-110, not BT-111)
            let mut fallback = None;
            for i in 1..t.len() {
                if parent_of(t, i) == Some(0) && tag(raw, t, i) == b"TaxTotal" {
                    if let Some(amt) = find_direct_child(raw, t, i, b"TaxAmount") {
                        let c = attr_of(raw, t, amt, b"currencyID").unwrap_or_default();
                        if cur.is_empty() || c == cur {
                            return Some(amt);
                        }
                        if fallback.is_none() {
                            fallback = Some(amt);
                        }
                    }
                }
            }
            fallback
        }
        Syntax::Cii => {
            let totals = find_header_totals_parent(raw, t, syn)?;
            let mut fallback = None;
            for c in direct_children(t, totals) {
                if tag(raw, t, c) == b"TaxTotalAmount" {
                    let cu = attr_of(raw, t, c, b"currencyID").unwrap_or_default();
                    if cur.is_empty() || cu == cur || cu.is_empty() {
                        return Some(c);
                    }
                    if fallback.is_none() {
                        fallback = Some(c);
                    }
                }
            }
            fallback
        }
        Syntax::Other => None,
    }
}

fn build_br_co_14(raw: &[u8], t: &DocumentTape, lines: &LineIndex, syn: Syntax, v_idx: usize, vid: &str, cur: &str) -> Option<MathProof> {
    let target = find_header_vat_total(raw, t, syn, cur)?;
    let target_dec = dec_of(raw, t, target)?;
    let mut terms = Vec::new();
    let mut sum = VmDecimal::ZERO;

    for i in 1..t.len() {
        let is_sub = match syn {
            Syntax::Ubl => tag(raw, t, i) == b"TaxSubtotal",
            Syntax::Cii => {
                tag(raw, t, i) == b"ApplicableTradeTax"
                    && parent_of(t, i).is_some_and(|p| tag(raw, t, p) == b"ApplicableHeaderTradeSettlement")
            }
            Syntax::Other => false,
        };
        if !is_sub {
            continue;
        }
        let amt = match syn {
            Syntax::Ubl => find_direct_child(raw, t, i, b"TaxAmount"),
            Syntax::Cii => find_direct_child(raw, t, i, b"CalculatedAmount"),
            Syntax::Other => None,
        };
        let Some(amt) = amt else { continue; };
        let d = dec_of(raw, t, amt)?;
        sum = sum.checked_add(d)?;
        let cat = find_first_descendant(raw, t, i, if syn == Syntax::Ubl { b"ID".as_slice() } else { b"CategoryCode".as_slice() })
            .map(|n| text_trimmed(raw, t, n))
            .unwrap_or_default();
        let rate = find_first_descendant(raw, t, i, if syn == Syntax::Ubl { b"Percent".as_slice() } else { b"RateApplicablePercent".as_slice() })
            .map(|n| text_trimmed(raw, t, n))
            .unwrap_or_default();
        let detail = match (cat.is_empty(), rate.is_empty()) {
            (false, false) => Some(format!("VAT {cat} · {rate}%")),
            (false, true) => Some(format!("VAT {cat}")),
            _ => None,
        };
        terms.push(ProofTerm {
            op: "+",
            bt: "BT-117".into(),
            label: "Category VAT amount".into(),
            value: d.format_fixed_2(),
            node_id: Some(amt as u32),
            line: Some(lines.node_span(raw, t, amt).0.line),
            present: true,
            detail,
        });
    }
    if terms.is_empty() {
        return None;
    }

    let (span, val_span) = lines.node_span(raw, t, target);
    Some(MathProof {
        violation_id: vid.into(),
        violation_index: v_idx,
        formula: "BT-110 = Σ BT-117".into(),
        target_bt: "BT-110".into(),
        target_label: "Invoice total VAT amount".into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms,
        computed: sum.format_fixed_2(),
        delta: format_signed_delta(target_dec, sum),
        currency: cur.into(),
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects: vec![],
        groups: vec![],
        rounding_drift: false,
    })
}

fn build_br_co_15(raw: &[u8], t: &DocumentTape, lines: &LineIndex, syn: Syntax, v_idx: usize, vid: &str, cur: &str) -> Option<MathProof> {
    let totals = find_header_totals_parent(raw, t, syn)?;
    let (net_tag, gross_tag) = if syn == Syntax::Ubl {
        (b"TaxExclusiveAmount".as_slice(), b"TaxInclusiveAmount".as_slice())
    } else {
        (b"TaxBasisTotalAmount".as_slice(), b"GrandTotalAmount".as_slice())
    };
    let target = find_direct_child(raw, t, totals, gross_tag)?;
    let target_dec = dec_of(raw, t, target)?;

    let bt109_node = find_direct_child(raw, t, totals, net_tag);
    let bt110_node = find_header_vat_total(raw, t, syn, cur);

    let (t109, d109) = make_term(raw, t, lines, "+", "BT-109", "Net total without VAT", bt109_node, None);
    let (t110, d110) = make_term(raw, t, lines, "+", "BT-110", "Total VAT amount", bt110_node, None);

    let computed = d109.checked_add(d110)?;
    let (span, val_span) = lines.node_span(raw, t, target);
    let unit = attr_of(raw, t, target, b"currencyID").unwrap_or_else(|| cur.into());

    Some(MathProof {
        violation_id: vid.into(),
        violation_index: v_idx,
        formula: "BT-112 = BT-109 + BT-110".into(),
        target_bt: "BT-112".into(),
        target_label: "Invoice total with VAT".into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms: vec![t109, t110],
        computed: computed.format_fixed_2(),
        delta: format_signed_delta(target_dec, computed),
        currency: unit,
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects: vec![],
        groups: vec![],
        rounding_drift: false,
    })
}

fn build_br_co_16(raw: &[u8], t: &DocumentTape, lines: &LineIndex, syn: Syntax, v_idx: usize, vid: &str, cur: &str) -> Option<MathProof> {
    let totals = find_header_totals_parent(raw, t, syn)?;
    let (gross_tag, paid_tag, round_tag, due_tag) = if syn == Syntax::Ubl {
        (
            b"TaxInclusiveAmount".as_slice(),
            b"PrepaidAmount".as_slice(),
            b"PayableRoundingAmount".as_slice(),
            b"PayableAmount".as_slice(),
        )
    } else {
        (
            b"GrandTotalAmount".as_slice(),
            b"TotalPrepaidAmount".as_slice(),
            b"RoundingAmount".as_slice(),
            b"DuePayableAmount".as_slice(),
        )
    };
    let target = find_direct_child(raw, t, totals, due_tag)?;
    let target_dec = dec_of(raw, t, target)?;

    let bt112_node = find_direct_child(raw, t, totals, gross_tag);
    let bt113_node = find_direct_child(raw, t, totals, paid_tag);
    let bt114_node = find_direct_child(raw, t, totals, round_tag);

    let (t112, d112) = make_term(raw, t, lines, "+", "BT-112", "Total with VAT", bt112_node, None);
    let (t113, d113) = make_term(raw, t, lines, "-", "BT-113", "Paid amount", bt113_node, None);
    let (t114, d114) = make_term(raw, t, lines, "+", "BT-114", "Rounding amount", bt114_node, None);

    let computed = d112.checked_sub(d113)?.checked_add(d114)?;
    let (span, val_span) = lines.node_span(raw, t, target);
    let unit = attr_of(raw, t, target, b"currencyID").unwrap_or_else(|| cur.into());

    Some(MathProof {
        violation_id: vid.into(),
        violation_index: v_idx,
        formula: "BT-115 = BT-112 − BT-113 + BT-114".into(),
        target_bt: "BT-115".into(),
        target_label: "Amount due for payment".into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms: vec![t112, t113, t114],
        computed: computed.format_fixed_2(),
        delta: format_signed_delta(target_dec, computed),
        currency: unit,
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects: vec![],
        groups: vec![],
        rounding_drift: false,
    })
}

fn find_enclosing(raw: &[u8], t: &DocumentTape, start: usize, container_tag: &[u8]) -> Option<usize> {
    let mut cur = start;
    for _ in 0..16 {
        if cur >= t.len() {
            return None;
        }
        if tag(raw, t, cur) == container_tag {
            return Some(cur);
        }
        cur = parent_of(t, cur)?;
    }
    None
}

fn build_br_co_17(
    raw: &[u8],
    t: &DocumentTape,
    lines: &LineIndex,
    syn: Syntax,
    v: &RichViolation,
    v_idx: usize,
    cur: &str,
) -> Option<MathProof> {
    let container_tag = if syn == Syntax::Ubl { b"TaxSubtotal".as_slice() } else { b"ApplicableTradeTax".as_slice() };
    let container = v
        .node_id
        .and_then(|n| find_enclosing(raw, t, n as usize, container_tag))
        .or_else(|| (1..t.len()).find(|&i| tag(raw, t, i) == container_tag))?;

    let (taxable_tag, tax_tag, rate_tag) = if syn == Syntax::Ubl {
        (b"TaxableAmount".as_slice(), b"TaxAmount".as_slice(), b"Percent".as_slice())
    } else {
        (b"BasisAmount".as_slice(), b"CalculatedAmount".as_slice(), b"RateApplicablePercent".as_slice())
    };
    let target = find_direct_child(raw, t, container, tax_tag)?;
    let target_dec = dec_of(raw, t, target)?;
    let taxable_node = find_direct_child(raw, t, container, taxable_tag)?;
    let rate_node = find_first_descendant(raw, t, container, rate_tag)?;

    let (t116, d116) = make_term(raw, t, lines, "+", "BT-116", "Taxable amount", Some(taxable_node), None);
    let rate_dec = dec_of(raw, t, rate_node)?;
    let t119 = ProofTerm {
        op: "*",
        bt: "BT-119".into(),
        label: "VAT rate (%)".into(),
        value: format!("{}%", rate_dec),
        node_id: Some(rate_node as u32),
        line: Some(lines.node_span(raw, t, rate_node).0.line),
        present: true,
        detail: None,
    };

    let hundred = VmDecimal::from_i64(100);
    let computed = d116
        .checked_mul(rate_dec)?
        .checked_div(hundred)?
        .round_half_to_even(2);
    let (span, val_span) = lines.node_span(raw, t, target);

    Some(MathProof {
        violation_id: v.id.clone(),
        violation_index: v_idx,
        formula: "BT-117 = round(BT-116 × BT-119 / 100, 2)".into(),
        target_bt: "BT-117".into(),
        target_label: "Category VAT amount".into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms: vec![t116, t119],
        computed: computed.format_fixed_2(),
        delta: format_signed_delta(target_dec, computed),
        currency: cur.into(),
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects: vec![],
        groups: vec![],
        rounding_drift: false,
    })
}

fn build_line_calc_r120(
    raw: &[u8],
    t: &DocumentTape,
    lines: &LineIndex,
    syn: Syntax,
    v: &RichViolation,
    v_idx: usize,
    cur: &str,
) -> Option<MathProof> {
    if syn != Syntax::Ubl {
        return None;
    }
    let line_node = v.node_id.and_then(|n| {
        find_enclosing(raw, t, n as usize, b"InvoiceLine")
            .or_else(|| find_enclosing(raw, t, n as usize, b"CreditNoteLine"))
    })?;
    let target = find_direct_child(raw, t, line_node, b"LineExtensionAmount")?;
    let target_dec = dec_of(raw, t, target)?;
    let qty_node = find_direct_child(raw, t, line_node, b"InvoicedQuantity")
        .or_else(|| find_direct_child(raw, t, line_node, b"CreditedQuantity"))?;
    let price_grp = find_direct_child(raw, t, line_node, b"Price")?;
    let price_node = find_direct_child(raw, t, price_grp, b"PriceAmount")?;
    let base_node = find_direct_child(raw, t, price_grp, b"BaseQuantity");

    let qty = dec_of(raw, t, qty_node)?;
    let price = dec_of(raw, t, price_node)?;
    let base = base_node.and_then(|n| dec_of(raw, t, n)).unwrap_or(VmDecimal::ONE);
    if base.is_zero() {
        return None;
    }

    let mut terms = vec![
        ProofTerm {
            op: "+",
            bt: "BT-129".into(),
            label: "Invoiced quantity".into(),
            value: qty.to_string(),
            node_id: Some(qty_node as u32),
            line: Some(lines.node_span(raw, t, qty_node).0.line),
            present: true,
            detail: attr_of(raw, t, qty_node, b"unitCode"),
        },
        ProofTerm {
            op: "*",
            bt: "BT-146".into(),
            label: "Item net price".into(),
            value: price.format_fixed_2(),
            node_id: Some(price_node as u32),
            line: Some(lines.node_span(raw, t, price_node).0.line),
            present: true,
            detail: None,
        },
    ];
    let mut calc = qty.checked_mul(price)?.checked_div(base)?;
    if let Some(bn) = base_node {
        if base != VmDecimal::ONE {
            terms.push(ProofTerm {
                op: "/",
                bt: "BT-149".into(),
                label: "Price base quantity".into(),
                value: base.to_string(),
                node_id: Some(bn as u32),
                line: Some(lines.node_span(raw, t, bn).0.line),
                present: true,
                detail: None,
            });
        }
    }
    for ac in direct_children(t, line_node) {
        if tag(raw, t, ac) != b"AllowanceCharge" {
            continue;
        }
        let is_charge = find_direct_child(raw, t, ac, b"ChargeIndicator")
            .map(|n| text_trimmed(raw, t, n).eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if let Some(amt) = find_direct_child(raw, t, ac, b"Amount") {
            if let Some(d) = dec_of(raw, t, amt) {
                calc = if is_charge {
                    calc.checked_add(d)?
                } else {
                    calc.checked_sub(d)?
                };
                terms.push(ProofTerm {
                    op: if is_charge { "+" } else { "-" },
                    bt: if is_charge { "BT-141" } else { "BT-136" }.into(),
                    label: if is_charge { "Line charge" } else { "Line allowance" }.into(),
                    value: d.format_fixed_2(),
                    node_id: Some(amt as u32),
                    line: Some(lines.node_span(raw, t, amt).0.line),
                    present: true,
                    detail: None,
                });
            }
        }
    }
    let computed = calc.round_half_to_even(2);
    let (span, val_span) = lines.node_span(raw, t, target);

    Some(MathProof {
        violation_id: v.id.clone(),
        violation_index: v_idx,
        formula: "BT-131 = (BT-129 × BT-146 / BT-149) − BT-136 + BT-141".into(),
        target_bt: "BT-131".into(),
        target_label: "Invoice line net amount".into(),
        target_value: target_dec.format_fixed_2(),
        target_node: Some(target as u32),
        target_line: Some(span.line),
        target_span: val_span.or(Some(span)),
        terms,
        computed: computed.format_fixed_2(),
        delta: format_signed_delta(target_dec, computed),
        currency: cur.into(),
        root_cause: true,
        caused_by: vec![],
        cascades_to: vec![],
        suspects: vec![],
        groups: vec![],
        rounding_drift: false,
    })
}

/// Computes read-only structured arithmetic proofs and root-cause cascade annotations
/// across all failing math rules in `violations`, and enriches missing spans/expected values.
pub fn analyze_math_proofs(
    raw: &[u8],
    t: &DocumentTape,
    violations: &mut [RichViolation],
) -> Vec<MathProof> {
    let syn = detect_syntax(raw, t);
    if syn == Syntax::Other || t.is_empty() {
        return Vec::new();
    }
    let cur = doc_currency(raw, t, syn);
    let line_index = LineIndex::build(raw);

    // Map canonical math keys present in current failing violations -> deduplicated violation IDs (O(V))
    let mut present_keys: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    for v in violations.iter() {
        let k = canonical_math_key(&v.id);
        if !k.is_empty() {
            present_keys.entry(k).or_default().insert(v.id.clone());
        }
    }

    let mut proofs = Vec::new();

    for (idx, v) in violations.iter_mut().enumerate() {
        let key = canonical_math_key(&v.id);
        let maybe = match key {
            "BR-CO-10" => build_br_co_10(raw, t, &line_index, syn, idx, &v.id, &cur),
            "BR-CO-11" => build_br_co_11_12(raw, t, &line_index, syn, idx, &v.id, &cur, false),
            "BR-CO-12" => build_br_co_11_12(raw, t, &line_index, syn, idx, &v.id, &cur, true),
            "BR-CO-13" => build_br_co_13(raw, t, &line_index, syn, idx, &v.id, &cur),
            "BR-CO-14" => build_br_co_14(raw, t, &line_index, syn, idx, &v.id, &cur),
            "BR-CO-15" => build_br_co_15(raw, t, &line_index, syn, idx, &v.id, &cur),
            "BR-CO-16" => build_br_co_16(raw, t, &line_index, syn, idx, &v.id, &cur),
            "BR-CO-17" => build_br_co_17(raw, t, &line_index, syn, v, idx, &cur),
            "PEPPOL-EN16931-R120" => build_line_calc_r120(raw, t, &line_index, syn, v, idx, &cur),
            _ => None,
        };

        let Some(mut proof) = maybe else { continue; };

        // Compute transitive upstream & downstream failing rules in O(1) per canonical key
        let mut up_ids = BTreeSet::new();
        let mut stack: Vec<&str> = upstream_deps(key).to_vec();
        while let Some(u) = stack.pop() {
            if let Some(pids) = present_keys.get(u) {
                for pid in pids {
                    if pid != &v.id {
                        up_ids.insert(pid.clone());
                    }
                }
            }
            for &next in upstream_deps(u) {
                stack.push(next);
            }
        }

        let mut down_ids = BTreeSet::new();
        let mut dstack: Vec<&str> = downstream_deps(key).to_vec();
        while let Some(d) = dstack.pop() {
            if let Some(pids) = present_keys.get(d) {
                for pid in pids {
                    if pid != &v.id {
                        down_ids.insert(pid.clone());
                    }
                }
            }
            for &next in downstream_deps(d) {
                dstack.push(next);
            }
        }

        proof.caused_by = up_ids.into_iter().collect();
        proof.cascades_to = down_ids.into_iter().collect();
        proof.root_cause = proof.caused_by.is_empty();

        // Enrich violation spans, expected value & formula hint cleanly (preserving exact spans)
        if let Some(target_node) = proof.target_node {
            let term_nodes: Vec<u32> = proof
                .terms
                .iter()
                .filter_map(|tm| tm.node_id)
                .collect();
            let captured = Locations::capture_with_index(raw, t, target_node as usize, None, &term_nodes, false, &line_index);
            if let Some(vspan) = captured.value_span {
                v.spans = captured;
                v.line = vspan.line;
                v.end_line = vspan.end_line;
                v.column = vspan.column;
                v.focal_xpath = t.build_svrl_and_pretty_xpath(raw, target_node as usize).1;
            }
        }
        v.actual_value = Some(proof.target_value.clone());
        v.expected_value = Some(proof.computed.clone());
        v.formula_hint = Some(proof.formula.clone());

        proofs.push(proof);
    }

    // Cross-link failing line-level R120 proofs directly onto BR-CO-10 suspects
    let r120_nodes: BTreeSet<u32> = proofs
        .iter()
        .filter(|p| canonical_math_key(&p.violation_id) == "PEPPOL-EN16931-R120")
        .filter_map(|p| p.target_node)
        .collect();
    if !r120_nodes.is_empty() {
        for proof in &mut proofs {
            if canonical_math_key(&proof.violation_id) != "BR-CO-10" {
                continue;
            }
            let mut fault_suspects = Vec::new();
            let mut fault_indices = BTreeSet::new();
            for (ti, tm) in proof.terms.iter().enumerate() {
                if let Some(nid) = tm.node_id {
                    if r120_nodes.contains(&nid) && fault_suspects.len() < 5 {
                        fault_indices.insert(ti);
                        fault_suspects.push(ProofSuspect {
                            kind: "line_fault",
                            term_index: ti,
                            bt: tm.bt.clone(),
                            label: tm.label.clone(),
                            value: tm.value.clone(),
                            node_id: tm.node_id,
                            line: tm.line,
                            detail: tm.detail.clone(),
                        });
                    }
                }
            }
            if !fault_suspects.is_empty() {
                proof.suspects.retain(|s| !fault_indices.contains(&s.term_index));
                fault_suspects.extend(proof.suspects.drain(..));
                proof.suspects = fault_suspects;
            }
        }
    }

    proofs
}
