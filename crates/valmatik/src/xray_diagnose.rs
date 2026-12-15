// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Model-Based Constraint Diagnosis, Counterfactual What-If Impact Simulation,
//! and Consistent Repair Plan (Minimal Correction Subset) Engine for ValMatik X-Ray.
//! Pure safe Rust (`#![forbid(unsafe_code)]`), zero external dependencies, strictly read-only.

use super::{MathProof, q};
use crate::{DocumentTape, RichViolation, ValMatikPipeline, VmDecimal};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use valmatik_tape::tape::SyntaxKind;
use valmatik_xsd::location::LineIndex;

#[derive(Clone, Debug)]
pub struct ConflictFact {
    pub bt: String,
    pub label: String,
    pub value: String,
    pub line: Option<u32>,
    pub node_id: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct ConflictCluster {
    pub id: usize,
    pub kind: &'static str, // "math_contradiction" | "math_chain" | "coupled_rules"
    pub rule_ids: Vec<String>,
    pub shared_fields: Vec<String>,
    pub contradictions: Vec<ConflictFact>,
}

#[derive(Clone, Debug)]
pub struct RepairEdit {
    pub bt: String,
    pub label: String,
    pub node_id: u32,
    pub line: u32,
    pub end_line: u32,
    pub lsp_utf16_col: u32,
    pub end_lsp_utf16_col: u32,
    pub byte_start: usize,
    pub byte_end: usize,
    pub from: String,
    pub to: String,
    pub currency: String,
}

#[derive(Clone, Debug)]
pub struct ImpactDiff {
    pub verified: bool,
    pub resolves: Vec<String>,
    pub introduces: Vec<String>,
    pub remaining_count: usize,
}

impl ImpactDiff {
    pub fn json(&self) -> String {
        let str_arr = |items: &[String]| {
            items
                .iter()
                .map(|s| q(s))
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            r#"{{"verified":{},"resolves":[{}],"introduces":[{}],"remainingCount":{}}}"#,
            self.verified,
            str_arr(&self.resolves),
            str_arr(&self.introduces),
            self.remaining_count,
        )
    }
}

#[derive(Clone, Debug)]
pub struct SingleFixImpact {
    pub rule_id: String,
    pub violation_index: usize,
    pub bt: String,
    pub from: String,
    pub to: String,
    pub impact: ImpactDiff,
}

#[derive(Clone, Debug)]
pub struct RepairPlan {
    pub id: &'static str, // "reconcile_to_lines" | "reconcile_to_header"
    pub cluster_id: usize,
    pub strategy: &'static str, // "auto_edits" | "advisory"
    pub edits: Vec<RepairEdit>,
    pub advisory_deltas: Vec<ConflictFact>,
    pub impact: Option<ImpactDiff>,
}

#[derive(Clone, Debug, Default)]
pub struct DiagnosisReport {
    pub clusters: Vec<ConflictCluster>,
    pub single_impacts: Vec<SingleFixImpact>,
    pub repair_plans: Vec<RepairPlan>,
    pub rule_tags: BTreeMap<String, Vec<String>>,
}

impl DiagnosisReport {
    pub fn json(&self) -> String {
        let opt_u32 = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_else(|| "null".into());
        let str_arr = |items: &[String]| {
            items
                .iter()
                .map(|s| q(s))
                .collect::<Vec<_>>()
                .join(",")
        };
        let fact_json = |f: &ConflictFact| {
            format!(
                r#"{{"bt":{},"label":{},"value":{},"line":{},"nodeId":{}}}"#,
                q(&f.bt),
                q(&f.label),
                q(&f.value),
                opt_u32(f.line),
                opt_u32(f.node_id),
            )
        };
        let impact_json = |imp: &ImpactDiff| imp.json();

        let clusters = self
            .clusters
            .iter()
            .map(|c| {
                let facts = c
                    .contradictions
                    .iter()
                    .map(fact_json)
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    r#"{{"id":{},"kind":{},"ruleIds":[{}],"sharedFields":[{}],"contradictions":[{}]}}"#,
                    c.id,
                    q(c.kind),
                    str_arr(&c.rule_ids),
                    str_arr(&c.shared_fields),
                    facts,
                )
            })
            .collect::<Vec<_>>()
            .join(",");

        let single_impacts = self
            .single_impacts
            .iter()
            .map(|s| {
                format!(
                    r#"{{"ruleId":{},"violationIndex":{},"bt":{},"from":{},"to":{},"impact":{}}}"#,
                    q(&s.rule_id),
                    s.violation_index,
                    q(&s.bt),
                    q(&s.from),
                    q(&s.to),
                    impact_json(&s.impact),
                )
            })
            .collect::<Vec<_>>()
            .join(",");

        let repair_plans = self
            .repair_plans
            .iter()
            .map(|p| {
                let edits = p
                    .edits
                    .iter()
                    .map(|e| {
                        format!(
                            r#"{{"bt":{},"label":{},"nodeId":{},"line":{},"span":{{"line":{},"end_line":{},"lsp_utf16_col":{},"end_lsp_utf16_col":{}}},"byteStart":{},"byteEnd":{},"from":{},"to":{},"currency":{}}}"#,
                            q(&e.bt),
                            q(&e.label),
                            e.node_id,
                            e.line,
                            e.line,
                            e.end_line,
                            e.lsp_utf16_col,
                            e.end_lsp_utf16_col,
                            e.byte_start,
                            e.byte_end,
                            q(&e.from),
                            q(&e.to),
                            q(&e.currency),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let adv = p
                    .advisory_deltas
                    .iter()
                    .map(fact_json)
                    .collect::<Vec<_>>()
                    .join(",");
                let imp = p
                    .impact
                    .as_ref()
                    .map(impact_json)
                    .unwrap_or_else(|| "null".into());
                format!(
                    r#"{{"id":{},"clusterId":{},"strategy":{},"edits":[{}],"advisoryDeltas":[{}],"impact":{}}}"#,
                    q(p.id),
                    p.cluster_id,
                    q(p.strategy),
                    edits,
                    adv,
                    imp,
                )
            })
            .collect::<Vec<_>>()
            .join(",");

        let rule_tags = self
            .rule_tags
            .iter()
            .map(|(k, v)| format!(r#"{}:[{}]"#, q(k), str_arr(v)))
            .collect::<Vec<_>>()
            .join(",");

        format!(
            r#"{{"clusters":[{}],"singleImpacts":[{}],"repairPlans":[{}],"ruleTags":{{{}}}}}"#,
            clusters, single_impacts, repair_plans, rule_tags
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Syn {
    Ubl,
    Cii,
    Other,
}

fn detect_syn(raw: &[u8], t: &DocumentTape) -> Syn {
    if t.is_empty() || t.syntax != SyntaxKind::Xml {
        return Syn::Other;
    }
    match t.local_name_slice(raw, 0) {
        b"Invoice" | b"CreditNote" => Syn::Ubl,
        b"CrossIndustryInvoice" => Syn::Cii,
        _ => Syn::Other,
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

fn norm_vat_key(cat: String, pct: Option<String>) -> (String, String) {
    let c = cat.trim().to_ascii_uppercase();
    let p = pct
        .and_then(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(
                    VmDecimal::parse_str(trimmed)
                        .map(|d| d.normalize().to_string())
                        .unwrap_or_else(|| trimmed.to_string()),
                )
            }
        })
        .unwrap_or_default();
    (c, p)
}

fn is_generic_container_tag(name: &str) -> bool {
    matches!(
        name,
        "Invoice"
            | "CreditNote"
            | "CrossIndustryInvoice"
            | "SupplyChainTradeTransaction"
            | "ApplicableHeaderTradeAgreement"
            | "ApplicableHeaderTradeDelivery"
            | "ApplicableHeaderTradeSettlement"
            | "ExchangedDocument"
            | "Party"
            | "Item"
            | "ID"
            | "Name"
            | "Code"
            | "TaxScheme"
            | "TaxCategory"
            | "ClassifiedTaxCategory"
            | "AllowanceCharge"
            | "DocumentCurrencyCode"
            | "InvoiceCurrencyCode"
            | "@currencyID"
            | "@unitCode"
            | "@schemeID"
            | "@listID"
    )
}

fn is_math_or_vat_rule(id: &str) -> bool {
    let u = id.to_ascii_uppercase();
    u.starts_with("BR-CO-1")
        || u.starts_with("IBR-CO-1")
        || u.starts_with("IBR-106")
        || u == "PEPPOL-EN16931-R120"
        || matches!(
            u.as_str(),
            "BR-S-08"
                | "BR-S-09"
                | "BR-Z-08"
                | "BR-Z-09"
                | "BR-E-08"
                | "BR-E-09"
                | "BR-AE-08"
                | "BR-AE-09"
                | "BR-IC-08"
                | "BR-IC-09"
                | "BR-G-08"
                | "BR-G-09"
                | "BR-O-08"
                | "BR-O-09"
                | "BR-IG-09"
                | "BR-IP-09"
        )
}

fn is_signed_xml(raw: &[u8]) -> bool {
    // Detect actual XMLDSig cryptographic signatures without false-positiving on unsigned UBL <cac:Signature> metadata.
    raw.windows(34)
        .any(|w| w == b"http://www.w3.org/2000/09/xmldsig#")
        || raw
            .windows(11)
            .any(|w| w == b":SignedInfo" || w == b"<SignedInfo")
        || raw
            .windows(15)
            .any(|w| w == b":SignatureValue" || w == b"<SignatureValue")
}

/// Applies non-overlapping byte-range edits to an in-memory copy of `raw` and runs `pipeline`
/// to compute the exact counterfactual `ImpactDiff` without mutating the original document.
pub fn simulate_edits(
    pipeline: &ValMatikPipeline,
    raw: &[u8],
    baseline_violations: &[RichViolation],
    edits: &[RepairEdit],
) -> Option<ImpactDiff> {
    if edits.is_empty() {
        return None;
    }
    let mut sorted: Vec<&RepairEdit> = edits.iter().collect();
    sorted.sort_by_key(|e| (e.byte_start, e.byte_end));
    let mut prev_end = 0usize;
    let mut candidate = Vec::with_capacity(raw.len() + 64);
    for e in &sorted {
        if e.byte_start < prev_end || e.byte_end > raw.len() || e.byte_start > e.byte_end {
            return None;
        }
        // Only patch plain XML text values (never touch tags or entities)
        if raw[e.byte_start..e.byte_end]
            .iter()
            .any(|b| matches!(b, b'<' | b'>' | b'&'))
            || e.to
                .as_bytes()
                .iter()
                .any(|&b| b < 0x20 || matches!(b, b'<' | b'>' | b'&'))
        {
            return None;
        }
        candidate.extend_from_slice(&raw[prev_end..e.byte_start]);
        candidate.extend_from_slice(e.to.as_bytes());
        prev_end = e.byte_end;
    }
    candidate.extend_from_slice(&raw[prev_end..]);

    let after = pipeline.validate_xml_bytes(&candidate).ok()?;

    let mut before_counts: BTreeMap<String, usize> = BTreeMap::new();
    for v in baseline_violations {
        if v.flag != "info" {
            *before_counts.entry(v.id.clone()).or_insert(0) += 1;
        }
    }
    let mut after_counts: BTreeMap<String, usize> = BTreeMap::new();
    for v in &after.violations {
        if v.flag != "info" {
            *after_counts.entry(v.id.clone()).or_insert(0) += 1;
        }
    }

    let mut resolves = Vec::new();
    for (id, &bc) in &before_counts {
        let ac = after_counts.get(id).copied().unwrap_or(0);
        if ac < bc {
            resolves.push(id.clone());
        }
    }
    let mut introduces = Vec::new();
    for (id, &ac) in &after_counts {
        let bc = before_counts.get(id).copied().unwrap_or(0);
        if ac > bc {
            introduces.push(id.clone());
        }
    }
    let remaining_count = after.violations.iter().filter(|v| v.flag != "info").count();
    Some(ImpactDiff {
        verified: true,
        resolves,
        introduces,
        remaining_count,
    })
}

/// On-demand counterfactual dry-run for large documents (`> 256 KiB`) where eager simulation
/// was skipped during `xray::inspect()`. Strictly read-only on an in-memory working copy.
pub fn simulate_raw_edits(
    pipeline: &ValMatikPipeline,
    raw: &[u8],
    specs: &[(usize, usize, String)],
) -> Result<ImpactDiff, String> {
    if is_signed_xml(raw) {
        return Err("Signed XML cannot be simulated for working-copy edits".into());
    }
    if specs.is_empty() || specs.len() > 256 {
        return Err("Invalid edit batch size".into());
    }
    let baseline = pipeline.validate_xml_bytes(raw)?;
    let edits: Vec<RepairEdit> = specs
        .iter()
        .map(|(s, e, to)| RepairEdit {
            bt: String::new(),
            label: String::new(),
            node_id: 0,
            line: 0,
            end_line: 0,
            lsp_utf16_col: 1,
            end_lsp_utf16_col: 1,
            byte_start: *s,
            byte_end: *e,
            from: String::new(),
            to: to.clone(),
            currency: String::new(),
        })
        .collect();
    simulate_edits(pipeline, raw, &baseline.violations, &edits)
        .ok_or_else(|| "Unable to simulate edits against document".into())
}

fn plain_value_edit(
    raw: &[u8],
    t: &DocumentTape,
    lines: &LineIndex,
    node: usize,
    bt: &str,
    label: &str,
    expected: VmDecimal,
    currency: &str,
) -> Option<RepairEdit> {
    let actual = dec_of(raw, t, node)?;
    if actual == expected {
        return None;
    }
    let (_, val_span) = lines.node_span(raw, t, node);
    let vs = val_span?;
    if vs.byte_end > raw.len()
        || raw[vs.byte_start..vs.byte_end]
            .iter()
            .any(|b| matches!(b, b'<' | b'>' | b'&'))
    {
        return None;
    }
    let raw_from = String::from_utf8_lossy(&raw[vs.byte_start..vs.byte_end]).into_owned();
    Some(RepairEdit {
        bt: bt.into(),
        label: label.into(),
        node_id: node as u32,
        line: vs.line,
        end_line: vs.end_line,
        lsp_utf16_col: vs.lsp_utf16_col,
        end_lsp_utf16_col: vs.end_lsp_utf16_col,
        byte_start: vs.byte_start,
        byte_end: vs.byte_end,
        from: raw_from,
        to: expected.format_fixed_2(),
        currency: currency.into(),
    })
}

struct PropagatedAccounting {
    edits: Vec<RepairEdit>,
    contradictions: Vec<ConflictFact>,
    advisory_deltas: Vec<ConflictFact>,
}

fn propagate_accounting(
    raw: &[u8],
    t: &DocumentTape,
    lines: &LineIndex,
    syn: Syn,
) -> Option<PropagatedAccounting> {
    if syn == Syn::Other {
        return None;
    }
    let cur = {
        let target = if syn == Syn::Ubl {
            b"DocumentCurrencyCode".as_slice()
        } else {
            b"InvoiceCurrencyCode".as_slice()
        };
        (1..t.len())
            .find(|&i| tag(raw, t, i) == target)
            .map(|i| text_trimmed(raw, t, i))
            .unwrap_or_default()
    };

    let totals = match syn {
        Syn::Ubl => (1..t.len())
            .find(|&i| tag(raw, t, i) == b"LegalMonetaryTotal" && parent_of(t, i) == Some(0))?,
        Syn::Cii => (1..t.len())
            .find(|&i| tag(raw, t, i) == b"SpecifiedTradeSettlementHeaderMonetarySummation")?,
        Syn::Other => return None,
    };

    // 1. Sum lines (BT-131) & group by normalized VAT (cat, rate)
    let mut lines_sum = VmDecimal::ZERO;
    let mut line_count = 0usize;
    let mut vat_base_by_key: BTreeMap<(String, String), VmDecimal> = BTreeMap::new();
    for i in 1..t.len() {
        let is_line = match syn {
            Syn::Ubl => {
                parent_of(t, i) == Some(0)
                    && matches!(tag(raw, t, i), b"InvoiceLine" | b"CreditNoteLine")
            }
            Syn::Cii => tag(raw, t, i) == b"IncludedSupplyChainTradeLineItem",
            Syn::Other => false,
        };
        if !is_line {
            continue;
        }
        let amt = match syn {
            Syn::Ubl => find_direct_child(raw, t, i, b"LineExtensionAmount"),
            Syn::Cii => find_first_descendant(raw, t, i, b"LineTotalAmount"),
            Syn::Other => None,
        }?;
        let d = dec_of(raw, t, amt)?;
        lines_sum = lines_sum.checked_add(d)?;
        line_count += 1;

        let vk = match syn {
            Syn::Ubl => find_direct_child(raw, t, i, b"Item")
                .and_then(|it| find_direct_child(raw, t, it, b"ClassifiedTaxCategory"))
                .map(|tc| {
                    let cat = find_direct_child(raw, t, tc, b"ID")
                        .map(|n| text_trimmed(raw, t, n))
                        .unwrap_or_default();
                    let pct =
                        find_direct_child(raw, t, tc, b"Percent").map(|n| text_trimmed(raw, t, n));
                    norm_vat_key(cat, pct)
                }),
            Syn::Cii => find_first_descendant(raw, t, i, b"ApplicableTradeTax").map(|tc| {
                let cat = find_direct_child(raw, t, tc, b"CategoryCode")
                    .map(|n| text_trimmed(raw, t, n))
                    .unwrap_or_default();
                let pct = find_direct_child(raw, t, tc, b"RateApplicablePercent")
                    .map(|n| text_trimmed(raw, t, n));
                norm_vat_key(cat, pct)
            }),
            Syn::Other => None,
        };
        if let Some(k) = vk {
            if !k.0.is_empty() {
                let e = vat_base_by_key.entry(k).or_insert(VmDecimal::ZERO);
                *e = e.checked_add(d)?;
            }
        }
    }
    if line_count == 0 {
        return None;
    }

    // 2. Document-level allowances (BT-92) and charges (BT-99)
    let mut allow_sum = VmDecimal::ZERO;
    let mut charge_sum = VmDecimal::ZERO;
    for i in 1..t.len() {
        let is_ac = match syn {
            Syn::Ubl => parent_of(t, i) == Some(0) && tag(raw, t, i) == b"AllowanceCharge",
            Syn::Cii => {
                tag(raw, t, i) == b"SpecifiedTradeAllowanceCharge"
                    && parent_of(t, i)
                        .is_some_and(|p| tag(raw, t, p) == b"ApplicableHeaderTradeSettlement")
            }
            Syn::Other => false,
        };
        if !is_ac {
            continue;
        }
        let is_charge = match syn {
            Syn::Ubl => find_direct_child(raw, t, i, b"ChargeIndicator")
                .map(|n| text_trimmed(raw, t, n).eq_ignore_ascii_case("true")),
            Syn::Cii => find_first_descendant(raw, t, i, b"Indicator")
                .map(|n| text_trimmed(raw, t, n).eq_ignore_ascii_case("true")),
            Syn::Other => None,
        };
        let Some(is_charge) = is_charge else { continue };
        let amt = match syn {
            Syn::Ubl => find_direct_child(raw, t, i, b"Amount"),
            Syn::Cii => find_direct_child(raw, t, i, b"ActualAmount"),
            Syn::Other => None,
        };
        let Some(amt) = amt else { continue };
        let Some(d) = dec_of(raw, t, amt) else { continue };
        if is_charge {
            charge_sum = charge_sum.checked_add(d)?;
        } else {
            allow_sum = allow_sum.checked_add(d)?;
        }
        let vk = match syn {
            Syn::Ubl => find_direct_child(raw, t, i, b"TaxCategory").map(|tc| {
                let cat = find_direct_child(raw, t, tc, b"ID")
                    .map(|n| text_trimmed(raw, t, n))
                    .unwrap_or_default();
                let pct =
                    find_direct_child(raw, t, tc, b"Percent").map(|n| text_trimmed(raw, t, n));
                norm_vat_key(cat, pct)
            }),
            Syn::Cii => find_direct_child(raw, t, i, b"CategoryTradeTax").map(|tc| {
                let cat = find_direct_child(raw, t, tc, b"CategoryCode")
                    .map(|n| text_trimmed(raw, t, n))
                    .unwrap_or_default();
                let pct = find_direct_child(raw, t, tc, b"RateApplicablePercent")
                    .map(|n| text_trimmed(raw, t, n));
                norm_vat_key(cat, pct)
            }),
            Syn::Other => None,
        };
        if let Some(k) = vk {
            if !k.0.is_empty() {
                let e = vat_base_by_key.entry(k).or_insert(VmDecimal::ZERO);
                *e = if is_charge {
                    e.checked_add(d)?
                } else {
                    e.checked_sub(d)?
                };
            }
        }
    }

    let bt106_node = find_direct_child(
        raw,
        t,
        totals,
        if syn == Syn::Ubl {
            b"LineExtensionAmount".as_slice()
        } else {
            b"LineTotalAmount".as_slice()
        },
    );
    let bt107_node = find_direct_child(raw, t, totals, b"AllowanceTotalAmount");
    let bt108_node = find_direct_child(raw, t, totals, b"ChargeTotalAmount");
    let bt109_node = find_direct_child(
        raw,
        t,
        totals,
        if syn == Syn::Ubl {
            b"TaxExclusiveAmount".as_slice()
        } else {
            b"TaxBasisTotalAmount".as_slice()
        },
    );
    let bt112_node = find_direct_child(
        raw,
        t,
        totals,
        if syn == Syn::Ubl {
            b"TaxInclusiveAmount".as_slice()
        } else {
            b"GrandTotalAmount".as_slice()
        },
    );
    let bt113_node = find_direct_child(
        raw,
        t,
        totals,
        if syn == Syn::Ubl {
            b"PrepaidAmount".as_slice()
        } else {
            b"TotalPrepaidAmount".as_slice()
        },
    );
    let bt114_node = find_direct_child(
        raw,
        t,
        totals,
        if syn == Syn::Ubl {
            b"PayableRoundingAmount".as_slice()
        } else {
            b"RoundingAmount".as_slice()
        },
    );
    let bt115_node = find_direct_child(
        raw,
        t,
        totals,
        if syn == Syn::Ubl {
            b"PayableAmount".as_slice()
        } else {
            b"DuePayableAmount".as_slice()
        },
    );

    let bt110_node = match syn {
        Syn::Ubl => (1..t.len()).find_map(|i| {
            if parent_of(t, i) == Some(0) && tag(raw, t, i) == b"TaxTotal" {
                let amt = find_direct_child(raw, t, i, b"TaxAmount")?;
                let c = attr_of(raw, t, amt, b"currencyID").unwrap_or_default();
                if cur.is_empty() || c == cur {
                    return Some(amt);
                }
            }
            None
        }),
        Syn::Cii => direct_children(t, totals).into_iter().find(|&c| {
            tag(raw, t, c) == b"TaxTotalAmount"
                && attr_of(raw, t, c, b"currencyID")
                    .map(|u| cur.is_empty() || u.is_empty() || u == cur)
                    .unwrap_or(true)
        }),
        Syn::Other => None,
    };

    let exp_bt106 = lines_sum;
    let exp_bt107 = allow_sum;
    let exp_bt108 = charge_sum;
    let exp_bt109 = exp_bt106.checked_sub(exp_bt107)?.checked_add(exp_bt108)?;

    let mut edits = Vec::new();
    let mut actual_bt116_sum = VmDecimal::ZERO;
    let mut bt116_count = 0usize;
    let mut first_bt116_node: Option<usize> = None;
    let mut exp_bt110 = VmDecimal::ZERO;
    let mut any_subtotal = false;

    // 3. Propagate VAT Breakdown (BG-23: BT-116 & BT-117)
    let hundred = VmDecimal::from_i64(100);
    for i in 1..t.len() {
        let is_sub = match syn {
            Syn::Ubl => {
                tag(raw, t, i) == b"TaxSubtotal"
                    && parent_of(t, i)
                        .is_some_and(|p| tag(raw, t, p) == b"TaxTotal" && parent_of(t, p) == Some(0))
            }
            Syn::Cii => {
                tag(raw, t, i) == b"ApplicableTradeTax"
                    && parent_of(t, i)
                        .is_some_and(|p| tag(raw, t, p) == b"ApplicableHeaderTradeSettlement")
            }
            Syn::Other => false,
        };
        if !is_sub {
            continue;
        }
        any_subtotal = true;
        let taxable_node = find_direct_child(
            raw,
            t,
            i,
            if syn == Syn::Ubl {
                b"TaxableAmount".as_slice()
            } else {
                b"BasisAmount".as_slice()
            },
        );
        let tax_node = find_direct_child(
            raw,
            t,
            i,
            if syn == Syn::Ubl {
                b"TaxAmount".as_slice()
            } else {
                b"CalculatedAmount".as_slice()
            },
        );
        let cat = find_first_descendant(
            raw,
            t,
            i,
            if syn == Syn::Ubl {
                b"ID".as_slice()
            } else {
                b"CategoryCode".as_slice()
            },
        )
        .map(|n| text_trimmed(raw, t, n))
        .unwrap_or_default();
        let pct_str = find_first_descendant(
            raw,
            t,
            i,
            if syn == Syn::Ubl {
                b"Percent".as_slice()
            } else {
                b"RateApplicablePercent".as_slice()
            },
        )
        .map(|n| text_trimmed(raw, t, n));
        let key = norm_vat_key(cat.clone(), pct_str.clone());
        let rate_dec = pct_str
            .as_deref()
            .and_then(VmDecimal::parse_str)
            .unwrap_or(VmDecimal::ZERO);

        if let Some(tn) = taxable_node {
            if let Some(act_base) = dec_of(raw, t, tn) {
                actual_bt116_sum = actual_bt116_sum.checked_add(act_base)?;
                bt116_count += 1;
                if first_bt116_node.is_none() {
                    first_bt116_node = Some(tn);
                }
            }
        }

        if let Some(&exp_base) = vat_base_by_key.get(&key) {
            let exp_tax = exp_base
                .checked_mul(rate_dec)?
                .checked_div(hundred)?
                .round_half_to_even(2);
            exp_bt110 = exp_bt110.checked_add(exp_tax)?;
            let cat_lbl = if key.1.is_empty() {
                format!("VAT {} taxable amount", key.0)
            } else {
                format!("VAT {} {}% taxable amount", key.0, key.1)
            };
            let tax_lbl = if key.1.is_empty() {
                format!("VAT {} tax amount", key.0)
            } else {
                format!("VAT {} {}% tax amount", key.0, key.1)
            };
            if let Some(tn) = taxable_node {
                if let Some(ed) =
                    plain_value_edit(raw, t, lines, tn, "BT-116", &cat_lbl, exp_base, &cur)
                {
                    edits.push(ed);
                }
            }
            if let Some(xn) = tax_node {
                if let Some(ed) =
                    plain_value_edit(raw, t, lines, xn, "BT-117", &tax_lbl, exp_tax, &cur)
                {
                    edits.push(ed);
                }
            }
        } else if let Some(xn) = tax_node {
            if let Some(d) = dec_of(raw, t, xn) {
                exp_bt110 = exp_bt110.checked_add(d)?;
            }
        }
    }

    if !any_subtotal {
        if let Some(n) = bt110_node {
            exp_bt110 = dec_of(raw, t, n).unwrap_or(VmDecimal::ZERO);
        }
    }

    let prepaid = bt113_node
        .and_then(|n| dec_of(raw, t, n))
        .unwrap_or(VmDecimal::ZERO);
    let rounding = bt114_node
        .and_then(|n| dec_of(raw, t, n))
        .unwrap_or(VmDecimal::ZERO);
    let exp_bt112 = exp_bt109.checked_add(exp_bt110)?;
    let exp_bt115 = exp_bt112.checked_sub(prepaid)?.checked_add(rounding)?;

    // Header edits
    if let Some(n) = bt106_node {
        if let Some(ed) = plain_value_edit(
            raw,
            t,
            lines,
            n,
            "BT-106",
            "Sum of line net amounts",
            exp_bt106,
            &cur,
        ) {
            edits.push(ed);
        }
    }
    if let Some(n) = bt107_node {
        if let Some(ed) = plain_value_edit(
            raw,
            t,
            lines,
            n,
            "BT-107",
            "Sum of document allowances",
            exp_bt107,
            &cur,
        ) {
            edits.push(ed);
        }
    }
    if let Some(n) = bt108_node {
        if let Some(ed) = plain_value_edit(
            raw,
            t,
            lines,
            n,
            "BT-108",
            "Sum of document charges",
            exp_bt108,
            &cur,
        ) {
            edits.push(ed);
        }
    }
    if let Some(n) = bt109_node {
        if let Some(ed) = plain_value_edit(
            raw,
            t,
            lines,
            n,
            "BT-109",
            "Invoice total without VAT",
            exp_bt109,
            &cur,
        ) {
            edits.push(ed);
        }
    }
    if let Some(n) = bt110_node {
        if let Some(ed) = plain_value_edit(
            raw,
            t,
            lines,
            n,
            "BT-110",
            "Invoice total VAT amount",
            exp_bt110,
            &cur,
        ) {
            edits.push(ed);
        }
    }
    if let Some(n) = bt112_node {
        if let Some(ed) = plain_value_edit(
            raw,
            t,
            lines,
            n,
            "BT-112",
            "Invoice total with VAT",
            exp_bt112,
            &cur,
        ) {
            edits.push(ed);
        }
    }
    if let Some(n) = bt115_node {
        if let Some(ed) = plain_value_edit(
            raw,
            t,
            lines,
            n,
            "BT-115",
            "Amount due for payment",
            exp_bt115,
            &cur,
        ) {
            edits.push(ed);
        }
    }

    edits.sort_by_key(|e| e.byte_start);

    // 4. Detect multi-way baseline contradictions across Lines vs Taxable vs Header!
    let mut distinct_vals = BTreeSet::new();
    let mut contradictions = Vec::new();
    let actual_bt106 = bt106_node.and_then(|n| dec_of(raw, t, n));
    let actual_bt109 = bt109_node.and_then(|n| dec_of(raw, t, n));

    distinct_vals.insert(exp_bt109.format_fixed_2());
    if let Some(a106) = actual_bt106 {
        let adj = a106.checked_sub(exp_bt107)?.checked_add(exp_bt108)?;
        distinct_vals.insert(adj.format_fixed_2());
    }
    if let Some(a109) = actual_bt109 {
        distinct_vals.insert(a109.format_fixed_2());
    }
    if bt116_count > 0 {
        distinct_vals.insert(actual_bt116_sum.format_fixed_2());
    }

    if distinct_vals.len() >= 2 {
        contradictions.push(ConflictFact {
            bt: "BT-131".into(),
            label: format!("Lines net total ({line_count})"),
            value: format!("{} {}", exp_bt109.format_fixed_2(), cur).trim().into(),
            line: None,
            node_id: None,
        });
        if bt116_count > 0 && actual_bt116_sum != exp_bt109 {
            contradictions.push(ConflictFact {
                bt: "BT-116".into(),
                label: "VAT taxable base sum".into(),
                value: format!("{} {}", actual_bt116_sum.format_fixed_2(), cur)
                    .trim()
                    .into(),
                line: first_bt116_node.map(|n| lines.node_span(raw, t, n).0.line),
                node_id: first_bt116_node.map(|n| n as u32),
            });
        }
        if let (Some(n), Some(a106)) = (bt106_node, actual_bt106) {
            if a106 != exp_bt106 {
                contradictions.push(ConflictFact {
                    bt: "BT-106".into(),
                    label: "Header line subtotal".into(),
                    value: format!("{} {}", a106.format_fixed_2(), cur).trim().into(),
                    line: Some(lines.node_span(raw, t, n).0.line),
                    node_id: Some(n as u32),
                });
            }
        }
        if let (Some(n), Some(a109)) = (bt109_node, actual_bt109) {
            if a109 != exp_bt109 && actual_bt106 != Some(a109) {
                contradictions.push(ConflictFact {
                    bt: "BT-109".into(),
                    label: "Header net total".into(),
                    value: format!("{} {}", a109.format_fixed_2(), cur).trim().into(),
                    line: Some(lines.node_span(raw, t, n).0.line),
                    node_id: Some(n as u32),
                });
            }
        }
    }

    // 5. Advisory deltas if the user instead trusts the header figure (Plan B)
    let mut advisory_deltas = Vec::new();
    if let Some(a109) = actual_bt109.or(actual_bt106) {
        if let Some(line_gap) = a109.checked_sub(exp_bt109) {
            if !line_gap.is_zero() {
                let sign = if line_gap.mantissa > 0 { "+" } else { "-" };
                advisory_deltas.push(ConflictFact {
                    bt: "BT-131".into(),
                    label: "Line items vs header net".into(),
                    value: format!("{}{} {}", sign, line_gap.abs().format_fixed_2(), cur)
                        .trim()
                        .into(),
                    line: None,
                    node_id: None,
                });
            }
        }
        if bt116_count > 0 {
            if let Some(tax_gap) = a109.checked_sub(actual_bt116_sum) {
                if !tax_gap.is_zero() {
                    let sign = if tax_gap.mantissa > 0 { "+" } else { "-" };
                    advisory_deltas.push(ConflictFact {
                        bt: "BT-116".into(),
                        label: "VAT taxable base vs header net".into(),
                        value: format!("{}{} {}", sign, tax_gap.abs().format_fixed_2(), cur)
                            .trim()
                            .into(),
                        line: first_bt116_node.map(|n| lines.node_span(raw, t, n).0.line),
                        node_id: first_bt116_node.map(|n| n as u32),
                    });
                }
            }
        }
    }

    Some(PropagatedAccounting {
        edits,
        contradictions,
        advisory_deltas,
    })
}

/// Runs Model-Based Constraint Diagnosis across all failing violations in `violations`,
/// clustering coupled rules, running fast counterfactual dry-runs on candidate fixes,
/// and generating verified Minimal Correction Sets (MCS) without modifying `raw`.
pub fn diagnose_constraints(
    pipeline: &ValMatikPipeline,
    raw: &[u8],
    t: &DocumentTape,
    violations: &[RichViolation],
    proofs: &[MathProof],
) -> DiagnosisReport {
    if violations.is_empty() || t.is_empty() {
        return DiagnosisReport::default();
    }

    // 1. Collect static AST rule->field dependencies across all compiled Schematron layers
    let mut all_deps: HashMap<String, BTreeSet<String>> = HashMap::new();
    for layer in &pipeline.layers {
        for (id, tags) in valmatik_rules::analysis::rule_field_deps(layer) {
            all_deps.entry(id).or_default().extend(tags);
        }
    }

    let failing_ids: BTreeSet<String> = violations.iter().map(|v| v.id.clone()).collect();
    let mut rule_tags: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for id in &failing_ids {
        if let Some(tags) = all_deps.get(id) {
            rule_tags.insert(id.clone(), tags.iter().cloned().collect());
        }
    }

    // 2. Union-Find clustering of failing violations by shared XML nodes, AST semantic fields, or math DAG
    let n = violations.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    fn union(p: &mut [usize], a: usize, b: usize) {
        let ra = find(p, a);
        let rb = find(p, b);
        if ra != rb {
            p[rb] = ra;
        }
    }

    let mut by_node: HashMap<u32, usize> = HashMap::new();
    let mut by_field: HashMap<String, usize> = HashMap::new();
    let mut first_math: Option<usize> = None;

    for (idx, v) in violations.iter().enumerate() {
        if is_math_or_vat_rule(&v.id) {
            if let Some(fm) = first_math {
                union(&mut parent, fm, idx);
            } else {
                first_math = Some(idx);
            }
        }
        if let Some(nid) = v.node_id {
            if let Some(&prev) = by_node.get(&nid) {
                union(&mut parent, prev, idx);
            } else {
                by_node.insert(nid, idx);
            }
        }
        if let Some(tags) = rule_tags.get(&v.id) {
            for tg in tags {
                if is_generic_container_tag(tg) {
                    continue;
                }
                if let Some(&prev) = by_field.get(tg) {
                    union(&mut parent, prev, idx);
                } else {
                    by_field.insert(tg.clone(), idx);
                }
            }
        }
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for idx in 0..n {
        let root = find(&mut parent, idx);
        groups.entry(root).or_default().push(idx);
    }

    let syn = detect_syn(raw, t);
    let line_index = LineIndex::build(raw);
    let can_simulate = syn != Syn::Other
        && raw.len() <= 262_144
        && violations.len() <= 64
        && !is_signed_xml(raw);

    let propagated = if first_math.is_some() {
        propagate_accounting(raw, t, &line_index, syn)
    } else {
        None
    };

    let mut clusters = Vec::new();
    let mut repair_plans = Vec::new();
    let mut next_cid = 1usize;

    for indices in groups.values() {
        let mut rids = BTreeSet::new();
        let mut has_math = false;
        let mut field_counts: BTreeMap<String, usize> = BTreeMap::new();
        for &idx in indices {
            let vid = &violations[idx].id;
            if is_math_or_vat_rule(vid) {
                has_math = true;
            }
            if rids.insert(vid.clone()) {
                if let Some(tags) = rule_tags.get(vid) {
                    for tg in tags {
                        if !is_generic_container_tag(tg) {
                            *field_counts.entry(tg.clone()).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        if rids.len() < 2 && !(has_math && propagated.as_ref().is_some_and(|p| p.edits.len() >= 2)) {
            continue;
        }
        let cid = next_cid;
        next_cid += 1;

        let shared_fields: Vec<String> = field_counts
            .into_iter()
            .filter(|(_, cnt)| *cnt >= 2)
            .map(|(k, _)| k)
            .take(8)
            .collect();

        let (kind, contradictions) = if has_math {
            if let Some(ref prop) = propagated {
                if prop.contradictions.len() >= 2 {
                    ("math_contradiction", prop.contradictions.clone())
                } else {
                    ("math_chain", vec![])
                }
            } else {
                ("math_chain", vec![])
            }
        } else {
            ("coupled_rules", vec![])
        };

        clusters.push(ConflictCluster {
            id: cid,
            kind,
            rule_ids: rids.into_iter().collect(),
            shared_fields,
            contradictions,
        });

        if has_math {
            if let Some(ref prop) = propagated {
                if !prop.edits.is_empty() {
                    let impact = if can_simulate {
                        simulate_edits(pipeline, raw, violations, &prop.edits)
                    } else {
                        Some(ImpactDiff {
                            verified: false,
                            resolves: vec![],
                            introduces: vec![],
                            remaining_count: violations.len(),
                        })
                    };
                    repair_plans.push(RepairPlan {
                        id: "reconcile_to_lines",
                        cluster_id: cid,
                        strategy: "auto_edits",
                        edits: prop.edits.clone(),
                        advisory_deltas: vec![],
                        impact,
                    });
                }
                if !prop.advisory_deltas.is_empty() {
                    repair_plans.push(RepairPlan {
                        id: "reconcile_to_header",
                        cluster_id: cid,
                        strategy: "advisory",
                        edits: vec![],
                        advisory_deltas: prop.advisory_deltas.clone(),
                        impact: None,
                    });
                }
            }
        }
    }

    // 3. Counterfactual single-field quick-fix ripple check (catches whack-a-mole before click!)
    let mut single_impacts = Vec::new();
    if can_simulate {
        let mut tested = 0usize;
        for proof in proofs {
            if tested >= 4 {
                break;
            }
            if !matches!(
                proof.target_bt.as_str(),
                "BT-106" | "BT-107" | "BT-108" | "BT-109" | "BT-110" | "BT-112" | "BT-115" | "BT-116" | "BT-117"
            ) {
                continue;
            }
            let Some(tn) = proof.target_node else { continue };
            let Some(exp_dec) = VmDecimal::parse_str(&proof.computed) else { continue };
            let Some(edit) = plain_value_edit(
                raw,
                t,
                &line_index,
                tn as usize,
                &proof.target_bt,
                &proof.target_label,
                exp_dec,
                &proof.currency,
            ) else {
                continue;
            };
            tested += 1;
            if let Some(impact) = simulate_edits(pipeline, raw, violations, &[edit.clone()]) {
                single_impacts.push(SingleFixImpact {
                    rule_id: proof.violation_id.clone(),
                    violation_index: proof.violation_index,
                    bt: edit.bt,
                    from: edit.from,
                    to: edit.to,
                    impact,
                });
            }
        }
    }

    DiagnosisReport {
        clusters,
        single_impacts,
        repair_plans,
        rule_tags,
    }
}
