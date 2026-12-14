//! ============================================================================
//! ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! `messy_erp_1000_differential_suite.rs` - 1,050-Document ERP Differential
//! Compliance Suite (0 False Positives / 0 False Negatives):
//!   - Cohort A (450 docs): Messy Peppol BIS 3.0 UBL 2.1 invoices (custom prefixes,
//!     UTF-8 BOM, CRLF, inline XML comments inside numbers, CDATA descriptions)
//!   - Cohort B (300 docs): Messy EN 16931 UBL preprocessed ruleset validation
//!   - Cohort C (300 docs): Messy W3C XSD 1.0 pattern/enum/fractionDigits/sequence suite

#![forbid(unsafe_code)]

use std::path::PathBuf;
use valmatik::{ValMatikPipeline, VmDecimal};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn generate_messy_sap_peppol_ubl(idx: usize, inject_defect: bool) -> (Vec<u8>, Option<&'static str>) {
    let use_bom = idx % 3 == 0;
    let use_crlf = idx % 2 == 1;
    let custom_prefix = idx % 4 == 2;
    let inline_comment_in_num = idx % 5 == 0;

    let l1_cents = 10_000i64 + ((idx as i64 * 137) % 85_000);
    let l2_cents = 5_000i64 + ((idx as i64 * 293) % 45_000);
    let d_l1 = VmDecimal {
        mantissa: l1_cents as i128,
        scale: 2,
    };
    let d_l2 = VmDecimal {
        mantissa: l2_cents as i128,
        scale: 2,
    };
    let d_net = d_l1.checked_add(d_l2).unwrap();
    let d_vat = d_net
        .checked_mul(VmDecimal::from_i64(20))
        .unwrap()
        .checked_div(VmDecimal::from_i64(100))
        .unwrap()
        .round_cents_xpath();
    let d_gross = d_net.checked_add(d_vat).unwrap();

    let mut s_line_ext = d_net.format_fixed_2();
    let s_tax_excl = d_net.format_fixed_2();
    let mut s_tax_incl = d_gross.format_fixed_2();
    let mut s_payable = d_gross.format_fixed_2();
    let s_vat = d_vat.format_fixed_2();
    let mut s_gln = String::from("7300010000001");
    let mut s_price1 = d_l1.format_fixed_2();
    let mut buyer_ref_block = format!("<cbc:BuyerReference>ERP-PO-{:05}</cbc:BuyerReference>", idx);
    let mut expected_rule: Option<&'static str> = None;

    if inject_defect {
        match idx % 6 {
            0 => {
                s_line_ext = d_net
                    .checked_add(VmDecimal::from_i64(5))
                    .unwrap()
                    .format_fixed_2();
                expected_rule = Some("BR-CO-10");
            }
            1 => {
                s_tax_incl = d_gross
                    .checked_add(VmDecimal::from_i64(9))
                    .unwrap()
                    .format_fixed_2();
                expected_rule = Some("BR-CO-15");
            }
            2 => {
                s_payable = d_gross
                    .checked_sub(VmDecimal::from_i64(1))
                    .unwrap()
                    .format_fixed_2();
                expected_rule = Some("BR-CO-16");
            }
            3 => {
                s_gln = String::from("7300010000009");
                expected_rule = Some("PEPPOL-COMMON-R040");
            }
            4 => {
                buyer_ref_block.clear();
                expected_rule = Some("PEPPOL-EN16931-R003");
            }
            _ => {
                s_price1 = format!("-{}", s_price1);
                expected_rule = Some("BR-27");
            }
        }
    }

    let num_pad = |val: &str| -> String {
        if inline_comment_in_num {
            format!("  {}<!-- SAP-FI -->", val)
        } else {
            format!("\n    {}", val)
        }
    };

    let (inv_open, inv_close, cac_p, cbc_p) = if custom_prefix {
        (
            r#"<ubl2:Invoice xmlns:ubl2="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:aggr="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:basic="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">"#,
            "</ubl2:Invoice>",
            "aggr",
            "basic",
        )
    } else {
        (
            r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">"#,
            "</Invoice>",
            "cac",
            "cbc",
        )
    };

    let buyer_ref_final = buyer_ref_block.replace("cbc:", &format!("{}:", cbc_p));

    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- SAP S/4HANA IDoc Export #{idx} -->
{inv_open}
  <{cbc}:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0</{cbc}:CustomizationID>
  <{cbc}:ProfileID>urn:fdc:peppol.eu:2017:poacc:billing:01:1.0</{cbc}:ProfileID>
  <{cbc}:ID>SAP-2026-{idx:06}</{cbc}:ID>
  <{cbc}:IssueDate>2026-10-20</{cbc}:IssueDate>
  <{cbc}:InvoiceTypeCode>380</{cbc}:InvoiceTypeCode>
  <{cbc}:DocumentCurrencyCode>EUR</{cbc}:DocumentCurrencyCode>
  {buyer_ref}
  <{cac}:AccountingSupplierParty>
    <{cac}:Party>
      <{cbc}:EndpointID schemeID="0088">{gln}</{cbc}:EndpointID>
      <{cac}:PartyName><{cbc}:Name><![CDATA[ValMatik Industrial Systems GmbH & Co. KG <Plant #{idx}>]]></{cbc}:Name></{cac}:PartyName>
      <{cac}:PostalAddress>
        <{cbc}:StreetName>Industriestrasse {idx}</{cbc}:StreetName>
        <{cbc}:CityName>Muenchen</{cbc}:CityName>
        <{cbc}:PostalZone>80331</{cbc}:PostalZone>
        <{cac}:Country><{cbc}:IdentificationCode>DE</{cbc}:IdentificationCode></{cac}:Country>
      </{cac}:PostalAddress>
      <{cac}:PartyTaxScheme>
        <{cbc}:CompanyID>DE123456789</{cbc}:CompanyID>
        <{cac}:TaxScheme><{cbc}:ID>VAT</{cbc}:ID></{cac}:TaxScheme>
      </{cac}:PartyTaxScheme>
      <{cac}:PartyLegalEntity><{cbc}:RegistrationName>ValMatik Industrial Systems GmbH</{cbc}:RegistrationName></{cac}:PartyLegalEntity>
    </{cac}:Party>
  </{cac}:AccountingSupplierParty>
  <{cac}:AccountingCustomerParty>
    <{cac}:Party>
      <{cbc}:EndpointID schemeID="0106">87654321</{cbc}:EndpointID>
      <{cac}:PostalAddress>
        <{cbc}:StreetName>Keizersgracht 100</{cbc}:StreetName>
        <{cbc}:CityName>Amsterdam</{cbc}:CityName>
        <{cbc}:PostalZone>1015 CV</{cbc}:PostalZone>
        <{cac}:Country><{cbc}:IdentificationCode>NL</{cbc}:IdentificationCode></{cac}:Country>
      </{cac}:PostalAddress>
      <{cac}:PartyTaxScheme>
        <{cbc}:CompanyID>NL987654321B01</{cbc}:CompanyID>
        <{cac}:TaxScheme><{cbc}:ID>VAT</{cbc}:ID></{cac}:TaxScheme>
      </{cac}:PartyTaxScheme>
      <{cac}:PartyLegalEntity><{cbc}:RegistrationName>EuroLogistics BV</{cbc}:RegistrationName></{cac}:PartyLegalEntity>
    </{cac}:Party>
  </{cac}:AccountingCustomerParty>
  <{cac}:TaxTotal>
    <{cbc}:TaxAmount currencyID="EUR">{vat}</{cbc}:TaxAmount>
    <{cac}:TaxSubtotal>
      <{cbc}:TaxableAmount currencyID="EUR">{net}</{cbc}:TaxableAmount>
      <{cbc}:TaxAmount currencyID="EUR">{vat}</{cbc}:TaxAmount>
      <{cac}:TaxCategory>
        <{cbc}:ID>S</{cbc}:ID>
        <{cbc}:Percent>20</{cbc}:Percent>
        <{cac}:TaxScheme><{cbc}:ID>VAT</{cbc}:ID></{cac}:TaxScheme>
      </{cac}:TaxCategory>
    </{cac}:TaxSubtotal>
  </{cac}:TaxTotal>
  <{cac}:LegalMonetaryTotal>
    <{cbc}:LineExtensionAmount currencyID="EUR">{line_ext}</{cbc}:LineExtensionAmount>
    <{cbc}:TaxExclusiveAmount currencyID="EUR">{tax_excl}</{cbc}:TaxExclusiveAmount>
    <{cbc}:TaxInclusiveAmount currencyID="EUR">{tax_incl}</{cbc}:TaxInclusiveAmount>
    <{cbc}:PayableAmount currencyID="EUR">{payable}</{cbc}:PayableAmount>
  </{cac}:LegalMonetaryTotal>
  <{cac}:InvoiceLine>
    <{cbc}:ID>1</{cbc}:ID>
    <{cbc}:InvoicedQuantity unitCode="C62">1</{cbc}:InvoicedQuantity>
    <{cbc}:LineExtensionAmount currencyID="EUR">{l1}</{cbc}:LineExtensionAmount>
    <{cac}:Item>
      <{cbc}:Name><![CDATA[ERP Batch License Tier A & Support]]></{cbc}:Name>
      <{cac}:ClassifiedTaxCategory><{cbc}:ID>S</{cbc}:ID><{cbc}:Percent>20</{cbc}:Percent><{cac}:TaxScheme><{cbc}:ID>VAT</{cbc}:ID></{cac}:TaxScheme></{cac}:ClassifiedTaxCategory>
    </{cac}:Item>
    <{cac}:Price><{cbc}:PriceAmount currencyID="EUR">{price1}</{cbc}:PriceAmount></{cac}:Price>
  </{cac}:InvoiceLine>
  <{cac}:InvoiceLine>
    <{cbc}:ID>2</{cbc}:ID>
    <{cbc}:InvoicedQuantity unitCode="C62">1</{cbc}:InvoicedQuantity>
    <{cbc}:LineExtensionAmount currencyID="EUR">{l2}</{cbc}:LineExtensionAmount>
    <{cac}:Item>
      <{cbc}:Name>Cloud Gateway Throughput Unit</{cbc}:Name>
      <{cac}:ClassifiedTaxCategory><{cbc}:ID>S</{cbc}:ID><{cbc}:Percent>20</{cbc}:Percent><{cac}:TaxScheme><{cbc}:ID>VAT</{cbc}:ID></{cac}:TaxScheme></{cac}:ClassifiedTaxCategory>
    </{cac}:Item>
    <{cac}:Price><{cbc}:PriceAmount currencyID="EUR">{l2_raw}</{cbc}:PriceAmount></{cac}:Price>
  </{cac}:InvoiceLine>
{inv_close}"#,
        idx = idx,
        inv_open = inv_open,
        inv_close = inv_close,
        cac = cac_p,
        cbc = cbc_p,
        buyer_ref = buyer_ref_final,
        gln = s_gln,
        vat = num_pad(&s_vat),
        net = d_net.format_fixed_2(),
        line_ext = num_pad(&s_line_ext),
        tax_excl = s_tax_excl,
        tax_incl = s_tax_incl,
        payable = s_payable,
        l1 = num_pad(&d_l1.format_fixed_2()),
        l2 = d_l2.format_fixed_2(),
        l2_raw = d_l2.format_fixed_2(),
        price1 = s_price1,
    );

    if use_crlf {
        xml = xml.replace('\n', "\r\n");
    }
    let mut out = Vec::with_capacity(xml.len() + 3);
    if use_bom {
        out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    out.extend_from_slice(xml.as_bytes());
    (out, expected_rule)
}

#[test]
fn test_1050_messy_enterprise_erp_invoices_zero_false_positive_zero_false_negative() {
    let root = workspace_root();

    // Cohort A: 450 messy Peppol BIS 3.0 UBL invoices (225 valid + 225 invalid)
    let mut peppol_pipe = ValMatikPipeline::new("ERP Peppol Differential Suite");
    peppol_pipe
        .add_sch_file(&root.join("rules/CEN-EN16931-UBL.sch"), "CEN EN 16931", "cen")
        .unwrap();
    peppol_pipe
        .add_sch_file(
            &root.join("rules/PEPPOL-EN16931-UBL-2026-05.sch"),
            "PEPPOL BIS 3.0",
            "peppol",
        )
        .unwrap();

    let mut ubl_docs: Vec<(Vec<u8>, Option<&'static str>)> = Vec::with_capacity(450);
    for i in 0..450 {
        let inject = i >= 225;
        ubl_docs.push(generate_messy_sap_peppol_ubl(i, inject));
    }
    let ubl_slices: Vec<&[u8]> = ubl_docs.iter().map(|(b, _)| b.as_slice()).collect();
    let ubl_results = peppol_pipe.validate_batch_parallel(&ubl_slices);

    for (i, res) in ubl_results.iter().enumerate() {
        let rep = res.as_ref().expect("UBL parse error");
        let exp_rule = ubl_docs[i].1;
        if let Some(rule_id) = exp_rule {
            if rep.is_valid || !rep.violations.iter().any(|v| v.id == rule_id) {
                panic!(
                    "UBL False Negative on doc #{}: expected {}, got {:?}",
                    i, rule_id, rep.violations
                );
            }
        } else if !rep.is_valid {
            panic!(
                "UBL False Positive on valid messy ERP doc #{}: got {:?}",
                i, rep.violations
            );
        }
    }

    // Cohort B: 300 messy EN 16931 preprocessed UBL invoices (150 valid + 150 invalid)
    let mut en_pipe = ValMatikPipeline::new("EN 16931 UBL Preprocessed Suite");
    en_pipe
        .add_sch_file(
            &root.join("rules/en16931/EN16931-UBL-validation-preprocessed.sch"),
            "CEN EN 16931 Preprocessed",
            "en16931",
        )
        .unwrap();
    let mut en_docs: Vec<(Vec<u8>, bool)> = Vec::with_capacity(300);
    for i in 0..300 {
        let inject = i >= 150;
        let (raw, _) = generate_messy_sap_peppol_ubl(i * 3, false);
        let mut s = String::from_utf8(raw).unwrap();
        if inject {
            // Mutate only CEN EN 16931 core rules (BR-CO-10 / BR-CO-15 / BR-27)
            match i % 3 {
                0 => s = s.replace("InvoiceTypeCode>380<", "InvoiceTypeCode>999<"),
                1 => s = s.replace("DocumentCurrencyCode>EUR<", "DocumentCurrencyCode>ZZZ<"),
                _ => s = s.replace("<cbc:Percent>20<", "<cbc:Percent>-5<").replace("<basic:Percent>20<", "<basic:Percent>-5<"),
            }
        }
        en_docs.push((s.into_bytes(), inject));
    }
    let en_slices: Vec<&[u8]> = en_docs.iter().map(|(b, _)| b.as_slice()).collect();
    let en_results = en_pipe.validate_batch_parallel(&en_slices);
    for (i, res) in en_results.iter().enumerate() {
        let rep = res.as_ref().expect("EN16931 parse error");
        let expect_invalid = en_docs[i].1;
        if expect_invalid && rep.is_valid {
            panic!("EN16931 False Negative on doc #{}", i);
        } else if !expect_invalid && !rep.is_valid {
            panic!(
                "EN16931 False Positive on valid doc #{}: {:?}",
                i, rep.violations
            );
        }
    }

    // Cohort C: 300 messy W3C XSD 1.0 structured invoices (150 valid + 150 invalid)
    let xsd_path = std::env::temp_dir().join(format!("valmatik-erp-xsd-{}.xsd", std::process::id()));
    std::fs::write(
        &xsd_path,
        r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema">
             <xs:simpleType name="TaxIdType">
               <xs:restriction base="xs:string">
                 <xs:pattern value="[1-9][0-9]{9}"/>
               </xs:restriction>
             </xs:simpleType>
             <xs:simpleType name="CurrencyType">
               <xs:restriction base="xs:string">
                 <xs:enumeration value="EUR"/>
                 <xs:enumeration value="PLN"/>
                 <xs:enumeration value="USD"/>
               </xs:restriction>
             </xs:simpleType>
             <xs:simpleType name="AmountType">
               <xs:restriction base="xs:decimal">
                 <xs:fractionDigits value="2"/>
               </xs:restriction>
             </xs:simpleType>
             <xs:element name="Document">
               <xs:complexType>
                 <xs:sequence>
                   <xs:element name="Version" type="xs:integer"/>
                   <xs:element name="TaxId" type="TaxIdType"/>
                   <xs:element name="Currency" type="CurrencyType"/>
                   <xs:element name="Description" type="xs:string"/>
                   <xs:element name="Total" type="AmountType"/>
                 </xs:sequence>
               </xs:complexType>
             </xs:element>
           </xs:schema>"#,
    )
    .unwrap();
    let mut xsd_pipe = ValMatikPipeline::new("ERP XSD 1.0 Differential Suite");
    xsd_pipe.add_xsd_file(&xsd_path, "ERP XSD 1.0").unwrap();

    let mut xsd_docs: Vec<(Vec<u8>, bool)> = Vec::with_capacity(300);
    for i in 0..300 {
        let inject = i >= 150;
        let valid_id = format!("{:010}", 5260001000u64 + (i as u64));
        let desc = if i % 2 == 0 {
            "<![CDATA[Industrial Valve & Sensor <Rev 3>]]>"
        } else {
            "Standard Maintenance Service"
        };
        let mut s = format!(
            "<Document><Version>3</Version><TaxId>{valid_id}</TaxId><Currency>EUR</Currency><Description>{desc}</Description><Total>2051.50</Total></Document>"
        );
        if inject {
            match i % 4 {
                0 => s = s.replace(&valid_id, "ABC-INVALID"),
                1 => s = s.replace("<Currency>EUR</Currency>", "<Currency>ZZZ</Currency>"),
                2 => s = s.replace("<Total>2051.50</Total>", "<Total>2051.12345</Total>"),
                _ => s = s.replace("<Version>3</Version>", "<UnknownTag>X</UnknownTag><Version>3</Version>"),
            }
        }
        xsd_docs.push((s.into_bytes(), inject));
    }
    let xsd_slices: Vec<&[u8]> = xsd_docs.iter().map(|(b, _)| b.as_slice()).collect();
    let xsd_results = xsd_pipe.validate_batch_parallel(&xsd_slices);
    for (i, res) in xsd_results.iter().enumerate() {
        let rep = res.as_ref().expect("XSD parse error");
        let expect_invalid = xsd_docs[i].1;
        if expect_invalid && rep.is_valid {
            panic!("XSD False Negative on mutated doc #{}", i);
        } else if !expect_invalid && !rep.is_valid {
            panic!("XSD False Positive on valid doc #{}: {:?}", i, rep.violations);
        }
    }
    let _ = std::fs::remove_file(xsd_path);
}
