//! ============================================================================
//! ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! Verifies:
//!   1. `.vmt` (`VMT\x04`) tri-format parity (`XML <-> VMT <-> JSON`) on Peppol UBL and W3C XSD 1.0
//!   2. CEN EN 16931 Issue #526 (`StrictXPath20` vs `ExactDecimal`) promotion behavior
//!   3. Rule-less `<pattern id="variable-pattern">` global `<let>` promotion across patterns
//!   4. Offline GDPR/KVKK `anonymize_invoice_xml` with check-digit and validation-outcome parity

#![forbid(unsafe_code)]

use std::path::PathBuf;
use valmatik::{
    CompiledLayer, NumericMode, ValMatikPipeline, anonymize_invoice_xml, decode_vmt_to_json,
    decode_vmt_to_xml, encode_xml_or_json_to_vmt, transcode_any_to_json, transcode_any_to_xml,
};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn test_tri_format_xml_vmt_json_100_percent_validation_parity() {
    let root = workspace_root();

    let mut ubl_pipe = ValMatikPipeline::new("Tri-Format Peppol UBL Parity");
    ubl_pipe
        .add_sch_file(&root.join("rules/CEN-EN16931-UBL.sch"), "CEN EN 16931", "cen")
        .unwrap();
    ubl_pipe
        .add_sch_file(
            &root.join("rules/PEPPOL-EN16931-UBL-2026-05.sch"),
            "Peppol BIS 3.0",
            "peppol",
        )
        .unwrap();

    for rel in [
        "fixtures/official/peppol.xml",
        "fixtures/official/base-example.xml",
        "fixtures/torture/peppol_err1_math_mismatch.xml",
        "fixtures/torture/peppol_err3_vat_category_mismatch.xml",
    ] {
        let xml_bytes = std::fs::read(root.join(rel)).unwrap();
        let rep_xml = ubl_pipe.validate_bytes(&xml_bytes).unwrap();

        let (vmt_raw, stats_raw) = encode_xml_or_json_to_vmt(&xml_bytes, false).unwrap();
        let (vmt_z, stats_z) = encode_xml_or_json_to_vmt(&xml_bytes, true).unwrap();
        assert!(stats_raw.vmt_bytes < stats_raw.input_bytes);
        assert!(stats_z.compression_ratio > 3.0);

        let rep_vmt_raw = ubl_pipe.validate_bytes(&vmt_raw).unwrap();
        let rep_vmt_z = ubl_pipe.validate_bytes(&vmt_z).unwrap();

        let json_bytes = transcode_any_to_json(&xml_bytes).unwrap();
        let rep_json = ubl_pipe.validate_bytes(&json_bytes).unwrap();

        let (vmt_from_json, _) = encode_xml_or_json_to_vmt(&json_bytes, true).unwrap();
        let roundtrip_xml = decode_vmt_to_xml(&vmt_from_json).unwrap();
        let rep_rt_xml = ubl_pipe.validate_bytes(&roundtrip_xml).unwrap();
        let roundtrip_from_json =
            transcode_any_to_xml(&decode_vmt_to_json(&vmt_z).unwrap()).unwrap();
        let rep_rt2 = ubl_pipe.validate_bytes(&roundtrip_from_json).unwrap();

        let xml_ids: Vec<&str> = rep_xml.violations.iter().map(|v| v.id.as_str()).collect();
        let vmt_raw_ids: Vec<&str> = rep_vmt_raw
            .violations
            .iter()
            .map(|v| v.id.as_str())
            .collect();
        let vmt_z_ids: Vec<&str> = rep_vmt_z.violations.iter().map(|v| v.id.as_str()).collect();
        let json_ids: Vec<&str> = rep_json.violations.iter().map(|v| v.id.as_str()).collect();
        let rt_ids: Vec<&str> = rep_rt_xml.violations.iter().map(|v| v.id.as_str()).collect();
        let rt2_ids: Vec<&str> = rep_rt2.violations.iter().map(|v| v.id.as_str()).collect();

        assert_eq!(rep_xml.is_valid, rep_vmt_raw.is_valid);
        assert_eq!(xml_ids, vmt_raw_ids);
        assert_eq!(xml_ids, vmt_z_ids);
        assert_eq!(xml_ids, json_ids);
        assert_eq!(xml_ids, rt_ids);
        assert_eq!(xml_ids, rt2_ids);
    }

    // Verify W3C XSD 1.0 parity across XML, .vmt, and JSON
    let xsd_file = std::env::temp_dir().join(format!("valmatik-tri-{}.xsd", std::process::id()));
    std::fs::write(
        &xsd_file,
        r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema">
             <xs:element name="Order">
               <xs:complexType>
                 <xs:sequence>
                   <xs:element name="Code">
                     <xs:simpleType>
                       <xs:restriction base="xs:string">
                         <xs:pattern value="[A-Z]{2}-[0-9]{4}"/>
                       </xs:restriction>
                     </xs:simpleType>
                   </xs:element>
                   <xs:element name="Amount" type="xs:decimal"/>
                 </xs:sequence>
               </xs:complexType>
             </xs:element>
           </xs:schema>"#,
    )
    .unwrap();
    let mut xsd_pipe = ValMatikPipeline::new("XSD Tri-Format");
    xsd_pipe.add_xsd_file(&xsd_file, "Order XSD").unwrap();
    for (xml, expect_valid) in [
        (b"<Order><Code>EU-2026</Code><Amount>100.50</Amount></Order>".as_slice(), true),
        (b"<Order><Code>BAD</Code><Amount>100.50</Amount></Order>".as_slice(), false),
        (b"<Order><Code>EU-2026</Code><Extra>1</Extra></Order>".as_slice(), false),
    ] {
        let (vmt, _) = encode_xml_or_json_to_vmt(xml, true).unwrap();
        let json = transcode_any_to_json(xml).unwrap();
        assert_eq!(xsd_pipe.validate_bytes(xml).unwrap().is_valid, expect_valid);
        assert_eq!(xsd_pipe.validate_bytes(&vmt).unwrap().is_valid, expect_valid);
        assert_eq!(xsd_pipe.validate_bytes(&json).unwrap().is_valid, expect_valid);
    }
    let _ = std::fs::remove_file(xsd_file);
}

#[test]
fn test_cen_en16931_issue_526_strict_xpath20_vs_exact_decimal_mode() {
    let vmql_rule = r#"
        rule ROUND-CHECK [fatal] on /* {
            assert round(Amt * 100) div 100 = 1.01
                -> "Expected 1.01";
        }
    "#;
    let xml = br#"<Invoice><Amt>1.005</Amt></Invoice>"#;

    let mut pipe_dec =
        ValMatikPipeline::new("ExactDecimal").with_numeric_mode(NumericMode::ExactDecimal);
    pipe_dec.add_vmql_str(vmql_rule, "Test", "t").unwrap();
    assert!(pipe_dec.validate_bytes(xml).unwrap().is_valid);

    let mut pipe_xp20 =
        ValMatikPipeline::new("StrictXPath20").with_numeric_mode(NumericMode::StrictXPath20);
    pipe_xp20.add_vmql_str(vmql_rule, "Test", "t").unwrap();
    assert!(!pipe_xp20.validate_bytes(xml).unwrap().is_valid);

    let vmql_cast = r#"
        rule ROUND-CAST [fatal] on /* {
            assert round(xs:decimal(Amt) * 100) div 100 = 1.01
                -> "Expected 1.01";
        }
    "#;
    let mut pipe_xp20_cast =
        ValMatikPipeline::new("StrictXPath20Cast").with_numeric_mode(NumericMode::StrictXPath20);
    pipe_xp20_cast.add_vmql_str(vmql_cast, "Test", "t").unwrap();
    assert!(pipe_xp20_cast.validate_bytes(xml).unwrap().is_valid);
}

#[test]
fn test_ruleless_variable_pattern_lets_promote_to_global_scope() {
    let sch = r#"<?xml version="1.0" encoding="UTF-8"?>
<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt2">
  <pattern id="variable-pattern">
    <let name="EMAIL-REGEX" value="'^[^@\s]+@([^@.\s]+\.)+[^@.\s]+$'"/>
    <let name="SPEC-ID" value="concat('urn:example:spec:', '3.0')"/>
  </pattern>
  <pattern id="checks">
    <rule context="Doc">
      <assert id="V-1" flag="fatal" test="Spec = $SPEC-ID">Spec mismatch</assert>
      <assert id="V-2" flag="warning" test="matches(Email, $EMAIL-REGEX)">Invalid email</assert>
    </rule>
  </pattern>
</schema>"#;

    let layer = CompiledLayer::compile_sch_bytes(sch.as_bytes(), None, "VarPat", "vp").unwrap();
    let mut pipe = ValMatikPipeline::new("Variable Pattern Global Lets");
    pipe.layers.push(layer);

    let ok = pipe
        .validate_xml_bytes(b"<Doc><Spec>urn:example:spec:3.0</Spec><Email>ops@example.com</Email></Doc>")
        .unwrap();
    assert!(ok.is_valid && ok.violations.is_empty());

    let bad = pipe
        .validate_xml_bytes(b"<Doc><Spec>urn:example:spec:2.0</Spec><Email>not-an-email</Email></Doc>")
        .unwrap();
    assert!(!bad.is_valid);
    assert!(bad.violations.iter().any(|v| v.id == "V-1" && v.flag == "fatal"));
    assert!(bad.violations.iter().any(|v| v.id == "V-2" && v.flag == "warning"));
}

#[test]
fn test_kvkk_gdpr_anonymizer_preserves_checksums_and_validation_outcome() {
    let root = workspace_root();
    let mut pipe = ValMatikPipeline::new("Anonymizer Parity");
    pipe.add_sch_file(&root.join("rules/CEN-EN16931-UBL.sch"), "CEN", "cen")
        .unwrap();
    pipe.add_sch_file(
        &root.join("rules/PEPPOL-EN16931-UBL-2026-05.sch"),
        "Peppol",
        "peppol",
    )
    .unwrap();

    for rel in [
        "fixtures/official/peppol.xml",
        "fixtures/torture/peppol_err1_math_mismatch.xml",
    ] {
        let orig = std::fs::read(root.join(rel)).unwrap();
        let rep_before = pipe.validate_bytes(&orig).unwrap();
        let anon = anonymize_invoice_xml(&orig, 20261214).unwrap();
        assert!(anon.redacted_fields >= 5);

        let anon_str = String::from_utf8_lossy(&anon.anonymized_xml);
        assert!(anon_str.contains("SYNTHETIC-CORP-") || anon_str.contains("SYN-INV-"));

        let rep_after = pipe.validate_bytes(&anon.anonymized_xml).unwrap();
        let ids_before: Vec<&str> = rep_before.violations.iter().map(|v| v.id.as_str()).collect();
        let ids_after: Vec<&str> = rep_after.violations.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids_before, ids_after);
    }
}
