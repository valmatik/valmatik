// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
#![forbid(unsafe_code)]

use valmatik::{CompiledLayer, SourceSpan, ValMatikPipeline, xray::inspect};

const XML: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
 xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
 xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:ID>INV-2048</cbc:ID>
  <cbc:IssueDate>2026-12-15</cbc:IssueDate>
  <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
  <cac:InvoiceLine>
    <cbc:ID>1</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">60.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
  <cac:InvoiceLine>
    <cbc:ID>2</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">40.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="EUR">150.00</cbc:LineExtensionAmount>
  </cac:LegalMonetaryTotal>
</Invoice>"#;
const RULE: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<!-- Copyright (c) 2025-2026 Can Matik. SPDX-License-Identifier: Apache-2.0 OR MIT -->
<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt2">
 <title>Invoice net reconciliation</title>
 <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>
 <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
 <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
 <pattern id="Totals"><rule context="cac:LegalMonetaryTotal">
 <assert id="BR-CO-10" flag="fatal" test="xs:decimal(cbc:LineExtensionAmount) = sum(//cac:InvoiceLine/cbc:LineExtensionAmount)">Net total must equal the sum of the invoice lines.</assert>
 </rule></pattern>
</schema>"#;

fn pipeline(rule: &[u8]) -> ValMatikPipeline {
    let mut p = ValMatikPipeline::new("lab");
    p.layers
        .push(CompiledLayer::compile_sch_bytes(rule, None, "Lab", "lab").unwrap());
    p
}

fn rule(context: &str, test: &str) -> ValMatikPipeline {
    pipeline(
        format!(
            r#"<schema xmlns="http://purl.oclc.org/dsdl/schematron"><pattern><rule context="{context}"><assert id="check" flag="fatal" test="{test}">check</assert></rule></pattern></schema>"#
        )
        .as_bytes(),
    )
}

#[test]
fn total_blame_is_local_and_read_only() {
    let p = pipeline(RULE);
    let v = inspect(&p, XML).unwrap();
    let e = &v.report.violations[0];
    assert_eq!(&XML[e.byte_start..e.byte_end], b"150.00");
    assert_eq!(
        e.related_spans
            .iter()
            .map(|r| r.span.line)
            .collect::<Vec<_>>(),
        [10, 14]
    );
    assert_eq!(e.related_spans[0].value.unwrap().format_fixed_2(), "60.00");
    assert_eq!(e.expected_value.as_deref(), Some("100.00"));
    assert_eq!(e.formula_hint.as_deref(), Some("BT-106 = Σ BT-131"));
    assert!(
        v.render("file.xml", "sarif")
            .unwrap()
            .contains("relatedLocations")
    );
    assert!(v.render("file.xml", "pretty").unwrap().contains("^^^^^^"));
    assert!(
        v.render("file.xml", "pretty")
            .unwrap()
            .contains("expected sum 100.00")
    );
    assert!(v.render("a,b.xml", "github").unwrap().contains("a%2Cb.xml"));
    assert!(v.html().contains("BT-106"));
    assert!(v.json().contains(valmatik::ENGINE_VERSION));
    assert!(v.json().contains("\"patch\":null"));
}

#[test]
fn mixed_currency_omits_line_sum_expectation() {
    let changed = std::str::from_utf8(XML)
        .unwrap()
        .replacen("EUR\">60", "GBP\">60", 1);
    let v = inspect(&pipeline(RULE), changed.as_bytes()).unwrap();
    assert!(!v.report.is_valid);
    assert_ne!(
        v.report.violations[0].expected_value.as_deref(),
        Some("100.00")
    );
}

#[test]
fn scalar_utf8_utf16_and_attr() {
    let x = "<d>😀ç<a currencyID=\"ZZZ\">3.5</a></d>";
    let v = inspect(&rule("a", "@currencyID = 'EUR'"), x.as_bytes()).unwrap();
    let s = v.report.violations[0].attr_span.unwrap();
    assert_eq!(&x[s.byte_start..s.byte_end], "currencyID=\"ZZZ\"");
    assert_eq!(s.column + 1, s.lsp_utf16_col);
    assert_eq!(s.column + 4, s.utf8_col);
    let y = "a\r\n😀x";
    let a = SourceSpan::at(y.as_bytes(), 7, 8);
    assert_eq!(
        (a.line, a.column, a.lsp_utf16_col, a.end_column),
        (2, 2, 3, 3)
    );
}

#[test]
fn different_branch_and_sum_trace() {
    let p = rule("line", "../currency = 'EUR'");
    let x = b"<doc><currency>USD</currency><line>42</line></doc>";
    let v = inspect(&p, x).unwrap();
    let s = v.report.violations[0].primary;
    assert_eq!(&x[s.byte_start..s.byte_end], b"USD");
    let x = b"<doc><amount>5</amount><amount>10</amount><total>99</total></doc>";
    let v = inspect(&rule("doc", "total = sum(amount)"), x).unwrap();
    assert_eq!(v.report.violations[0].related_spans.len(), 2);
}

#[test]
fn malformed_has_two_sides() {
    let x = b"<doc>\n <a>12</b></doc>";
    let v = inspect(&ValMatikPipeline::new("lab"), x).unwrap();
    let e = &v.report.violations[0];
    assert!(!v.report.is_valid);
    assert_eq!(&x[e.byte_start..e.byte_end], b"</b>");
    let s = e.related_spans[0].span;
    assert_eq!(&x[s.byte_start..s.byte_end], b"<a>");
}

#[test]
fn json_offsets_and_html_escape() {
    let x = r#"{"n":["2","3"],"title":"</script><em>"}"#;
    let v = inspect(&rule("n", ".='4'"), x.as_bytes()).unwrap();
    assert_eq!(v.report.violations.len(), 2);
    let vals: Vec<_> = v
        .report
        .violations
        .iter()
        .map(|e| &x[e.byte_start..e.byte_end])
        .collect();
    assert_eq!(vals, ["2", "3"]);
    assert!(!v.html().contains("</script><em>"));
}

#[test]
fn vmt_origins_preserve_xray_blame() {
    let p = pipeline(RULE);
    let (wire, _) = valmatik::encode_xml_or_json_to_vmt(XML, false).unwrap();
    let decoded = inspect(&p, &wire).unwrap();
    assert!(decoded.kind.starts_with("VMT"));
    assert_eq!(decoded.report.violations[0].id, "BR-CO-10");
    assert_eq!(
        decoded.report.violations[0].expected_value.as_deref(),
        Some("100.00")
    );
}

#[test]
fn anonymous_and_explicit_errors_are_local() {
    let doc = inspect(&rule("doc", "required"), b"<doc>\n<other/>\n</doc>").unwrap();
    assert_eq!(doc.report.violations[0].suggested_insert_line, Some(3));
    let p = rule("doc", "count(item)=1");
    let v = inspect(&p, b"<doc><item>1</item><item>2</item></doc>").unwrap();
    assert_eq!(v.report.violations[0].related_spans.len(), 2);
}

#[test]
fn profile_evidence_comes_from_the_tape_not_comments() {
    let doc = br#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
        xmlns:b="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
        <!-- <b:CustomizationID>wrong</b:CustomizationID> -->
        <b:CustomizationID>billing:3.1</b:CustomizationID>
        <b:ProfileID>profile</b:ProfileID>
        <b:ID schemeID="0009">42</b:ID></Invoice>"#;
    let x = inspect(&ValMatikPipeline::new("test"), doc).unwrap();
    assert!(
        x.profile_json
            .contains(r#""customizationId":"billing:3.1""#)
    );
    assert!(x.profile_json.contains(r#""syntax":"ubl""#));
    assert!(x.profile_json.contains("0009"));
    assert!(!x.profile_json.contains("wrong"));
    let bad = inspect(&ValMatikPipeline::new("test"), b"<Invoice>").unwrap();
    assert_eq!(bad.profile_json, "null");
}

#[test]
fn offline_inspector_embeds_model_and_safely_escaped_payload() {
    let x = inspect(&pipeline(RULE), XML).unwrap();
    for marker in ["__MODEL__", "__MANIFEST__", "__I18N__", "__STATES__"] {
        assert!(!x.html().contains(marker));
    }
    for key in ["rawSeverity", "effectiveSeverity"] {
        assert!(x.json().contains(key));
    }
    let doc = br#"<Faktura><Fa><P_15>100</P_15></Fa></Faktura>"#;
    let x = inspect(&ValMatikPipeline::new("test"), doc).unwrap();
    assert!(x.profile_json.contains("ksef_fa3"));
}

#[test]
fn math_proof_tree_and_cascade_dag_for_ubl_and_cii() {
    let sch = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <pattern>
        <rule context="LegalMonetaryTotal">
          <assert id="BR-CO-13" flag="fatal" test="TaxExclusiveAmount = LineExtensionAmount">BR-CO-13</assert>
          <assert id="BR-CO-15" flag="fatal" test="TaxInclusiveAmount = TaxExclusiveAmount + ../TaxTotal/TaxAmount">BR-CO-15</assert>
          <assert id="BR-CO-16" flag="fatal" test="PayableAmount = TaxInclusiveAmount">BR-CO-16</assert>
        </rule>
      </pattern>
    </schema>"#;
    let inv = br#"<Invoice>
      <DocumentCurrencyCode>EUR</DocumentCurrencyCode>
      <TaxTotal><TaxAmount currencyID="EUR">20.00</TaxAmount></TaxTotal>
      <LegalMonetaryTotal>
        <LineExtensionAmount currencyID="EUR">100.00</LineExtensionAmount>
        <TaxExclusiveAmount currencyID="EUR">150.00</TaxExclusiveAmount>
        <TaxInclusiveAmount currencyID="EUR">250.00</TaxInclusiveAmount>
        <PayableAmount currencyID="EUR">200.00</PayableAmount>
      </LegalMonetaryTotal>
    </Invoice>"#;
    let res = inspect(&pipeline(sch), inv).unwrap();
    assert_eq!(res.proofs.len(), 3);
    let p13 = res.proofs.iter().find(|p| p.violation_id == "BR-CO-13").unwrap();
    assert_eq!(p13.computed, "100.00");
    assert_eq!(p13.target_value, "150.00");
    assert_eq!(p13.delta, "+50.00");
    assert!(p13.root_cause);
    assert!(p13.caused_by.is_empty());
    assert!(p13.cascades_to.contains(&"BR-CO-15".to_string()));
    assert!(p13.cascades_to.contains(&"BR-CO-16".to_string()));
    assert_eq!(p13.terms.len(), 3);
    assert!(p13.terms[0].present && p13.terms[0].bt == "BT-106");
    assert!(!p13.terms[1].present && p13.terms[1].bt == "BT-107");
    assert!(!p13.terms[2].present && p13.terms[2].bt == "BT-108");

    let p15 = res.proofs.iter().find(|p| p.violation_id == "BR-CO-15").unwrap();
    assert!(!p15.root_cause);
    assert!(p15.caused_by.contains(&"BR-CO-13".to_string()));
    assert_eq!(p15.computed, "170.00");

    let p16 = res.proofs.iter().find(|p| p.violation_id == "BR-CO-16").unwrap();
    assert!(!p16.root_cause);
    assert!(p16.caused_by.contains(&"BR-CO-13".to_string()));
    assert!(p16.caused_by.contains(&"BR-CO-15".to_string()));
    assert_eq!(p16.computed, "250.00");
    assert!(res.json().contains("\"proofs\":["));
    assert!(res.json().contains("\"patch\":null"));
}

#[test]
fn large_2000_line_math_proof_suspects_groups_and_line_index_parity() {
    let sch = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
      <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>
      <pattern>
        <rule context="cac:LegalMonetaryTotal">
          <assert id="BR-CO-10" flag="fatal" test="xs:decimal(cbc:LineExtensionAmount) = sum(../cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount))">BR-CO-10</assert>
        </rule>
        <rule context="cac:InvoiceLine">
          <assert id="PEPPOL-EN16931-R120" flag="fatal" test="xs:decimal(cbc:LineExtensionAmount) = xs:decimal(cbc:InvoicedQuantity) * xs:decimal(cac:Price/cbc:PriceAmount)">R120</assert>
        </rule>
      </pattern>
    </schema>"#;

    let mut xml = String::with_capacity(700_000);
    xml.push_str(
        "<Invoice xmlns=\"urn:oasis:names:specification:ubl:schema:xsd:Invoice-2\" \
xmlns:cac=\"urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2\" \
xmlns:cbc=\"urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2\">\n\
<cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>\n\
<cac:LegalMonetaryTotal>\n\
  <cbc:LineExtensionAmount currencyID=\"EUR\">20125.00</cbc:LineExtensionAmount>\n\
</cac:LegalMonetaryTotal>\n",
    );
    // 2,000 lines:
    // - 1,997 standard lines at 10.00 (even lines S 19%, odd lines S 7%)
    // - Line 400: negative credit line -15.00 (S 19%)
    // - Line 1000: 50.00 exact delta match (S 7%)
    // - Line 1450: R120 line fault (qty 2 * 25.00 != 120.00) (S 19%)
    // True sum = 1997*10 - 15 + 50 + 120 = 20,125.00 -> set header to 20,175.00 (+50.00 diff)
    xml = xml.replace("20125.00", "20175.00");
    for i in 1..=2000usize {
        let (qty, price, net, name) = match i {
            400 => ("-1", "15.00", "-15.00", "Credit adjustment"),
            1000 => ("1", "50.00", "50.00", "Unmatched surcharge"),
            1450 => ("2", "25.00", "120.00", "Miscalculated bundle"),
            _ => ("1", "10.00", "10.00", "Standard widget"),
        };
        let pct = if i % 2 == 0 { "19" } else { "7" };
        xml.push_str(&format!(
            "<cac:InvoiceLine><cbc:ID>{i}</cbc:ID><cbc:InvoicedQuantity unitCode=\"C62\">{qty}</cbc:InvoicedQuantity>\
<cbc:LineExtensionAmount currencyID=\"EUR\">{net}</cbc:LineExtensionAmount>\
<cac:Item><cbc:Name>{name}</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>{pct}</cbc:Percent></cac:ClassifiedTaxCategory></cac:Item>\
<cac:Price><cbc:PriceAmount currencyID=\"EUR\">{price}</cbc:PriceAmount></cac:Price></cac:InvoiceLine>\n"
        ));
    }
    xml.push_str("</Invoice>\n");

    let res = inspect(&pipeline(sch), xml.as_bytes()).unwrap();
    let p10 = res
        .proofs
        .iter()
        .find(|p| p.violation_id == "BR-CO-10")
        .expect("BR-CO-10 proof");
    assert_eq!(p10.terms.len(), 2000);
    assert_eq!(p10.computed, "20125.00");
    assert_eq!(p10.target_value, "20175.00");
    assert_eq!(p10.delta, "+50.00");
    assert!(!p10.rounding_drift);

    // VAT groups: S 19% (1,000 even lines) and S 7% (1,000 odd lines)
    assert_eq!(p10.groups.len(), 2);
    let g19 = p10.groups.iter().find(|g| g.key == "S 19%").unwrap();
    let g7 = p10.groups.iter().find(|g| g.key == "S 7%").unwrap();
    assert_eq!(g19.count, 1000);
    assert_eq!(g19.sum, "10125.00");
    assert_eq!(g7.count, 1000);
    assert_eq!(g7.sum, "10000.00");

    // Suspects: line_fault (Line 1450) first, then exact_delta (Line 1000), then negative_line (Line 400)
    assert_eq!(p10.suspects[0].kind, "line_fault");
    assert_eq!(p10.suspects[0].term_index, 1449);
    assert!(p10.suspects.iter().any(|s| s.kind == "exact_delta" && s.term_index == 999));
    assert!(p10.suspects.iter().any(|s| s.kind == "negative_line" && s.term_index == 399));

    // Verify LineIndex span matches SourceSpan::at exactly on the 2,000th contributor
    let v10 = res.report.violations.iter().find(|v| v.id == "BR-CO-10").unwrap();
    assert_eq!(v10.related_spans.len(), 2000);
    let last_span = v10.related_spans[1999].span;
    assert_eq!(
        last_span,
        SourceSpan::at(xml.as_bytes(), last_span.byte_start, last_span.byte_end)
    );
    let json = res.json();
    assert!(json.contains("\"kind\":\"line_fault\""));
    assert!(json.contains("\"key\":\"S 19%\""));
    assert!(json.contains("\"roundingDrift\":false"));

    // Rounding drift detection on > 8 lines with small <= N*0.01 diff
    let mut drift = String::from(
        "<Invoice xmlns=\"urn:oasis:names:specification:ubl:schema:xsd:Invoice-2\" \
xmlns:cac=\"urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2\" \
xmlns:cbc=\"urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2\">\n\
<cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>\n\
<cac:LegalMonetaryTotal><cbc:LineExtensionAmount currencyID=\"EUR\">100.03</cbc:LineExtensionAmount></cac:LegalMonetaryTotal>\n",
    );
    for i in 1..=10 {
        drift.push_str(&format!(
            "<cac:InvoiceLine><cbc:ID>{i}</cbc:ID><cbc:InvoicedQuantity unitCode=\"C62\">1</cbc:InvoicedQuantity>\
<cbc:LineExtensionAmount currencyID=\"EUR\">10.00</cbc:LineExtensionAmount>\
<cac:Item><cbc:Name>Item {i}</cbc:Name></cac:Item><cac:Price><cbc:PriceAmount currencyID=\"EUR\">10.00</cbc:PriceAmount></cac:Price></cac:InvoiceLine>\n"
        ));
    }
    drift.push_str("</Invoice>\n");
    let drift_res = inspect(&pipeline(sch), drift.as_bytes()).unwrap();
    let dp = drift_res.proofs.iter().find(|p| p.violation_id == "BR-CO-10").unwrap();
    assert!(dp.rounding_drift);
    assert!(drift_res.json().contains("\"roundingDrift\":true"));
}

#[test]
fn large_2000_line_all_failing_r120_is_linear_and_normalizes_vat_rates() {
    let sch = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
      <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>
      <pattern>
        <rule context="cac:LegalMonetaryTotal">
          <assert id="BR-CO-10" flag="fatal" test="xs:decimal(cbc:LineExtensionAmount) = sum(../cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount))">BR-CO-10</assert>
        </rule>
        <rule context="cac:InvoiceLine">
          <assert id="PEPPOL-EN16931-R120" flag="fatal" test="xs:decimal(cbc:LineExtensionAmount) = xs:decimal(cbc:InvoicedQuantity) * xs:decimal(cac:Price/cbc:PriceAmount)">R120</assert>
        </rule>
      </pattern>
    </schema>"#;

    let mut xml = String::with_capacity(700_000);
    xml.push_str(
        "<Invoice xmlns=\"urn:oasis:names:specification:ubl:schema:xsd:Invoice-2\" \
xmlns:cac=\"urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2\" \
xmlns:cbc=\"urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2\">\n\
<cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>\n\
<cac:LegalMonetaryTotal>\n\
  <cbc:LineExtensionAmount currencyID=\"EUR\">10000.00</cbc:LineExtensionAmount>\n\
</cac:LegalMonetaryTotal>\n",
    );
    // Every single one of the 2,000 lines fails R120 (qty 2 * price 5.00 = 10.00 != 11.00)
    // and mixes "19" and "19.00" VAT percents to verify normalization merges them into one "S 19%" bucket.
    for i in 1..=2000usize {
        let pct = if i % 2 == 0 { "19.00" } else { "19" };
        xml.push_str(&format!(
            "<cac:InvoiceLine><cbc:ID>{i}</cbc:ID><cbc:InvoicedQuantity unitCode=\"C62\">2</cbc:InvoicedQuantity>\
<cbc:LineExtensionAmount currencyID=\"EUR\">11.00</cbc:LineExtensionAmount>\
<cac:Item><cbc:Name>Faulty {i}</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>{pct}</cbc:Percent></cac:ClassifiedTaxCategory></cac:Item>\
<cac:Price><cbc:PriceAmount currencyID=\"EUR\">5.00</cbc:PriceAmount></cac:Price></cac:InvoiceLine>\n"
        ));
    }
    xml.push_str("</Invoice>\n");

    let t0 = std::time::Instant::now();
    let res = inspect(&pipeline(sch), xml.as_bytes()).unwrap();
    let elapsed_ms = t0.elapsed().as_millis();
    assert_eq!(res.report.violations.len(), 2001);
    assert_eq!(res.proofs.len(), 2001);
    let p10 = res.proofs.iter().find(|p| p.violation_id == "BR-CO-10").unwrap();
    assert_eq!(p10.groups.len(), 1, "19 and 19.00 must normalize into one VAT group");
    assert_eq!(p10.groups[0].key, "S 19%");
    assert_eq!(p10.groups[0].count, 2000);
    assert_eq!(p10.groups[0].sum, "22000.00");
    assert!(!p10.root_cause);
    assert_eq!(p10.caused_by, vec!["PEPPOL-EN16931-R120".to_string()]);
    assert_eq!(p10.suspects.len(), 5);
    assert!(p10.suspects.iter().all(|s| s.kind == "line_fault"));
    assert!(
        elapsed_ms < 5000,
        "2,000-violation xray::inspect should remain linear (took {} ms)",
        elapsed_ms
    );
}

#[test]
fn line_index_locate_details_matches_tape_across_crlf_utf8_and_vmt() {
    use valmatik_tape::{simd_indexer::index_xml_into_tape, tape::DocumentTape};
    use valmatik_xsd::location::LineIndex;

    let xml = "<?xml version=\"1.0\"?>\r\n<doc>\r\n  <a id=\"1\">😀ç</a>\n  <b>\r\n    42\r\n  </b>\n</doc>\n";
    let raw = xml.as_bytes();
    let mut tape = DocumentTape::with_capacity(8);
    index_xml_into_tape(raw, &mut tape).unwrap();
    let idx = LineIndex::build(raw);
    for node in 0..tape.len() {
        assert_eq!(
            idx.locate_details(raw, &tape, node),
            tape.locate_span_details(raw, node),
            "mismatch at node {node}"
        );
    }
}

#[test]
fn reasoner_detects_3_way_contradiction_ripple_and_verifies_consistent_mcs_repair() {
    let sch = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
      <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>
      <pattern>
        <rule context="cac:LegalMonetaryTotal">
          <assert id="BR-CO-10" flag="fatal" test="xs:decimal(cbc:LineExtensionAmount) = sum(../cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount))">BR-CO-10</assert>
          <assert id="BR-CO-13" flag="fatal" test="xs:decimal(cbc:TaxExclusiveAmount) = xs:decimal(cbc:LineExtensionAmount)">BR-CO-13</assert>
          <assert id="BR-CO-15" flag="fatal" test="xs:decimal(cbc:TaxInclusiveAmount) = xs:decimal(cbc:TaxExclusiveAmount) + xs:decimal(../cac:TaxTotal/cbc:TaxAmount)">BR-CO-15</assert>
          <assert id="BR-CO-16" flag="fatal" test="xs:decimal(cbc:PayableAmount) = xs:decimal(cbc:TaxInclusiveAmount)">BR-CO-16</assert>
        </rule>
        <rule context="cac:TaxTotal/cac:TaxSubtotal">
          <assert id="BR-S-08" flag="fatal" test="xs:decimal(cbc:TaxableAmount) = sum(../../cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount))">BR-S-08</assert>
          <assert id="BR-CO-17" flag="fatal" test="xs:decimal(cbc:TaxAmount) = round(xs:decimal(cbc:TaxableAmount) * xs:decimal(cac:TaxCategory/cbc:Percent)) div 100">BR-CO-17</assert>
        </rule>
        <rule context="cac:TaxTotal">
          <assert id="BR-CO-14" flag="fatal" test="xs:decimal(cbc:TaxAmount) = sum(cac:TaxSubtotal/xs:decimal(cbc:TaxAmount))">BR-CO-14</assert>
        </rule>
      </pattern>
    </schema>"#;

    // 3-way contradiction:
    // - Lines (BT-131): 60.00 + 40.00 = 100.00 (VAT S 20%)
    // - TaxableAmount (BT-116): 120.00 (disagrees with BOTH lines and header!)
    // - Header BT-106 & BT-109: 150.00 (currently BR-CO-13 passes only because both are 150.00!)
    // - TaxAmount BT-117 & BT-110: 30.00, Gross/Payable: 180.00
    let inv = br#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
 xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
 xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
  <cac:TaxTotal>
    <cbc:TaxAmount currencyID="EUR">30.00</cbc:TaxAmount>
    <cac:TaxSubtotal>
      <cbc:TaxableAmount currencyID="EUR">120.00</cbc:TaxableAmount>
      <cbc:TaxAmount currencyID="EUR">30.00</cbc:TaxAmount>
      <cac:TaxCategory>
        <cbc:ID>S</cbc:ID>
        <cbc:Percent>20.00</cbc:Percent>
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:TaxCategory>
    </cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="EUR">150.00</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount currencyID="EUR">150.00</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount currencyID="EUR">180.0</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount currencyID="EUR">180</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
  <cac:InvoiceLine>
    <cbc:ID>1</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">60.00</cbc:LineExtensionAmount>
    <cac:Item><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>20</cbc:Percent></cac:ClassifiedTaxCategory></cac:Item>
  </cac:InvoiceLine>
  <cac:InvoiceLine>
    <cbc:ID>2</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">40.00</cbc:LineExtensionAmount>
    <cac:Item><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>20.00</cbc:Percent></cac:ClassifiedTaxCategory></cac:Item>
  </cac:InvoiceLine>
</Invoice>"#;

    let res = inspect(&pipeline(sch), inv).unwrap();
    let diag = &res.diagnosis;
    assert_eq!(diag.clusters.len(), 1);
    let cl = &diag.clusters[0];
    assert_eq!(cl.kind, "math_contradiction");
    assert!(cl.rule_ids.contains(&"BR-CO-10".to_string()));
    assert!(cl.rule_ids.contains(&"BR-S-08".to_string()));
    assert!(cl.rule_ids.contains(&"BR-CO-17".to_string()));
    // 3 conflicting baselines: Lines=100.00, Taxable=120.00, Header=150.00
    assert_eq!(cl.contradictions.len(), 3);

    // Counterfactual single-field ripple check: fixing ONLY BT-106 -> 100.00 triggers BR-CO-13!
    let sf = diag
        .single_impacts
        .iter()
        .find(|s| s.rule_id == "BR-CO-10")
        .expect("single impact for BR-CO-10");
    assert!(sf.impact.verified);
    assert!(sf.impact.resolves.contains(&"BR-CO-10".to_string()));
    assert!(
        sf.impact.introduces.contains(&"BR-CO-13".to_string()),
        "Expected BR-CO-13 ripple warning, got {:?}",
        sf.impact
    );

    // Consistent Repair Plan (MCS): reconciling all 7 coupled fields drops ALL errors to 0!
    // Also verifies AUD-049: exact raw XML slices ("180.0", "180") are preserved in RepairEdit.from!
    let plan = diag
        .repair_plans
        .iter()
        .find(|p| p.id == "reconcile_to_lines")
        .expect("reconcile_to_lines MCS plan");
    assert_eq!(plan.edits.len(), 7);
    assert_eq!(
        plan.edits.iter().find(|e| e.bt == "BT-112").unwrap().from,
        "180.0"
    );
    assert_eq!(
        plan.edits.iter().find(|e| e.bt == "BT-115").unwrap().from,
        "180"
    );
    let imp = plan.impact.as_ref().expect("verified MCS dry-run");
    assert!(imp.verified);
    assert!(imp.introduces.is_empty());
    assert_eq!(imp.remaining_count, 0);
    assert!(imp.resolves.contains(&"BR-CO-10".to_string()));
    assert!(imp.resolves.contains(&"BR-S-08".to_string()));
    assert!(imp.resolves.contains(&"BR-CO-17".to_string()));

    // Advisory hypothesis (Plan B): header 150.00 shows +50.00 line gap & +30.00 taxable gap
    let adv = diag
        .repair_plans
        .iter()
        .find(|p| p.id == "reconcile_to_header")
        .expect("advisory Plan B");
    assert_eq!(adv.advisory_deltas.len(), 2);
    assert!(res.json().contains("\"diagnosis\":{"));

    // On-demand simulation API (used by WASM vm_simulate_edits for >256 KiB docs)
    let raw_specs: Vec<(usize, usize, String)> = plan
        .edits
        .iter()
        .map(|e| (e.byte_start, e.byte_end, e.to.clone()))
        .collect();
    let on_demand = valmatik::xray::simulate_raw_edits(&pipeline(sch), inv, &raw_specs).unwrap();
    assert!(on_demand.verified);
    assert!(on_demand.introduces.is_empty());
    assert_eq!(on_demand.remaining_count, 0);
    // Reject XML injection & signed XML
    assert!(valmatik::xray::simulate_raw_edits(
        &pipeline(sch),
        inv,
        &[(plan.edits[0].byte_start, plan.edits[0].byte_end, "<evil/>".into())]
    )
    .is_err());
    assert!(valmatik::xray::simulate_raw_edits(
        &pipeline(sch),
        b"<Invoice><ds:Signature xmlns:ds=\"http://www.w3.org/2000/09/xmldsig#\"><ds:SignedInfo/></ds:Signature></Invoice>",
        &[(0, 1, "1".into())]
    )
    .is_err());

    // AUD-050: Unsigned UBL <cac:Signature> metadata must NOT disable counterfactual dry-run,
    // and prefixed cbc:ID on an unrelated rule must NOT fuse it into the math conflict cluster!
    let sch_with_unrelated = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
  <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>
  <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
  <pattern id="math">
    <rule context="cac:LegalMonetaryTotal">
      <assert id="BR-CO-10" flag="fatal" test="number(cbc:LineExtensionAmount) = sum(../cac:InvoiceLine/cbc:LineExtensionAmount)">BT-106 mismatch</assert>
    </rule>
    <rule context="cac:AccountingSupplierParty">
      <assert id="UNRELATED-ID-CHECK" flag="fatal" test="string-length(cbc:ID) &gt; 99">Unrelated ID rule</assert>
    </rule>
  </pattern>
</schema>"#;
    let inv_with_cac_sig = br#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
  xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
  xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
  <cac:Signature><cbc:ID>urn:oasis:names:specification:ubl:dsig:enveloped:xades</cbc:ID></cac:Signature>
  <cac:AccountingSupplierParty><cbc:ID>SUP-1</cbc:ID></cac:AccountingSupplierParty>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="EUR">150.00</cbc:LineExtensionAmount>
  </cac:LegalMonetaryTotal>
  <cac:InvoiceLine><cbc:ID>1</cbc:ID><cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount></cac:InvoiceLine>
</Invoice>"#;
    let res2 = inspect(&pipeline(sch_with_unrelated), inv_with_cac_sig).unwrap();
    // Prefixed cbc:ID must be normalized to local "ID" and filtered out so clusters stay separate!
    assert!(
        !res2.diagnosis.clusters.iter().any(|c| {
            c.rule_ids.contains(&"BR-CO-10".to_string())
                && c.rule_ids.contains(&"UNRELATED-ID-CHECK".to_string())
        }),
        "Prefixed cbc:ID must not fuse unrelated rules: {:?}",
        res2.diagnosis.clusters
    );
    // Unsigned <cac:Signature> metadata must NOT block dry-run simulation!
    assert!(
        res2.diagnosis
            .single_impacts
            .iter()
            .any(|s| s.rule_id == "BR-CO-10" && s.impact.verified),
        "Unsigned <cac:Signature> falsely blocked dry-run"
    );
}
