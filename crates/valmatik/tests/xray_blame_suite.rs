// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
#![forbid(unsafe_code)]

use valmatik::{CompiledLayer, SourceSpan, ValMatikPipeline, xray::inspect};

const XML: &[u8] = include_bytes!("../../../examples/xray/invoice.xml");
const RULE: &[u8] = include_bytes!("../../../examples/xray/total.sch");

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
