//! ============================================================================
//! ValMatik v1.0.0 - Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! `exact_decimal_erp_suite.rs` - Proves zero IEEE-754 `f64` binary float drift
//! across `VmDecimal` (128-bit Base-10 `i128` + `u8` scale, 38 digits), XPath 2.0
//! `round()` vs `round-half-to-even()`, and Schematron monetary evaluation.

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

#[test]
fn test_vm_decimal_eliminates_classic_ieee754_f64_bugs() {
    let a = VmDecimal::parse_str("0.1").unwrap();
    let b = VmDecimal::parse_str("0.2").unwrap();
    let c = VmDecimal::parse_str("0.3").unwrap();
    assert_eq!(a.checked_add(b).unwrap(), c);

    let v = VmDecimal::parse_str("1.005").unwrap();
    let hundred = VmDecimal::from_i64(100);
    let scaled = v.checked_mul(hundred).unwrap();
    assert_eq!(scaled.to_string(), "100.5");

    let xpath_rounded = scaled.xpath_round().checked_div(hundred).unwrap();
    assert_eq!(xpath_rounded, VmDecimal::parse_str("1.01").unwrap());
    assert_eq!(v.round_half_to_even(2), VmDecimal::parse_str("1").unwrap());
    let v2 = VmDecimal::parse_str("1.015").unwrap();
    assert_eq!(v2.round_half_to_even(2), VmDecimal::parse_str("1.02").unwrap());

    assert_eq!(
        VmDecimal::parse_str("-100.5").unwrap().xpath_round(),
        VmDecimal::from_i64(-100)
    );
    assert_eq!(
        VmDecimal::parse_str("-100.51").unwrap().xpath_round(),
        VmDecimal::from_i64(-101)
    );

    let big_a = VmDecimal::parse_str("9999999999999999999.99").unwrap();
    let one_cent = VmDecimal::parse_str("0.01").unwrap();
    let big_sum = big_a.checked_add(one_cent).unwrap();
    assert_eq!(big_sum.to_string(), "10000000000000000000");
    assert_ne!(
        big_a, big_sum,
        "128-bit VmDecimal distinguishes 1-cent difference at 10^19 scale"
    );
}

#[test]
fn test_schematron_exact_decimal_on_high_precision_erp_invoice() {
    let root = workspace_root();
    let mut pipe = ValMatikPipeline::new("Exact Decimal ERP Test (by Can Matik)");
    pipe.add_sch_file(&root.join("rules/CEN-EN16931-UBL.sch"), "CEN EN 16931", "cen")
        .unwrap();
    pipe.add_sch_file(
        &root.join("rules/PEPPOL-EN16931-UBL-2026-05.sch"),
        "PEPPOL BIS 3.0",
        "peppol",
    )
    .unwrap();

    let valid_high_prec_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
         xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
         xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0</cbc:CustomizationID>
  <cbc:ProfileID>urn:fdc:peppol.eu:2017:poacc:billing:01:1.0</cbc:ProfileID>
  <cbc:ID>DEC-ERP-2026-0001</cbc:ID>
  <cbc:IssueDate>2026-11-15</cbc:IssueDate>
  <cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode>
  <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
  <cbc:BuyerReference>SAP-FI-990011</cbc:BuyerReference>
  <cac:AccountingSupplierParty>
    <cac:Party>
      <cbc:EndpointID schemeID="0088">7300010000001</cbc:EndpointID>
      <cac:PostalAddress><cac:Country><cbc:IdentificationCode>DE</cbc:IdentificationCode></cac:Country></cac:PostalAddress>
      <cac:PartyTaxScheme><cbc:CompanyID>DE123456789</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme>
      <cac:PartyLegalEntity><cbc:RegistrationName>ValMatik Systems GmbH</cbc:RegistrationName></cac:PartyLegalEntity>
    </cac:Party>
  </cac:AccountingSupplierParty>
  <cac:AccountingCustomerParty>
    <cac:Party>
      <cbc:EndpointID schemeID="0106">12345678</cbc:EndpointID>
      <cac:PostalAddress><cac:Country><cbc:IdentificationCode>NL</cbc:IdentificationCode></cac:Country></cac:PostalAddress>
      <cac:PartyTaxScheme><cbc:CompanyID>NL987654321B01</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme>
      <cac:PartyLegalEntity><cbc:RegistrationName>Global Clearing BV</cbc:RegistrationName></cac:PartyLegalEntity>
    </cac:Party>
  </cac:AccountingCustomerParty>
  <cac:Delivery>
    <cbc:ActualDeliveryDate>2026-11-14</cbc:ActualDeliveryDate>
    <cac:DeliveryLocation>
      <cac:Address><cac:Country><cbc:IdentificationCode>NL</cbc:IdentificationCode></cac:Country></cac:Address>
    </cac:DeliveryLocation>
  </cac:Delivery>
  <cac:TaxTotal>
    <cbc:TaxAmount currencyID="EUR">0.00</cbc:TaxAmount>
    <cac:TaxSubtotal>
      <cbc:TaxableAmount currencyID="EUR">12345678901234.30</cbc:TaxableAmount>
      <cbc:TaxAmount currencyID="EUR">0.00</cbc:TaxAmount>
      <cac:TaxCategory>
        <cbc:ID>K</cbc:ID>
        <cbc:Percent>0</cbc:Percent>
        <cbc:TaxExemptionReason>Intra-community supply</cbc:TaxExemptionReason>
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:TaxCategory>
    </cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="EUR">12345678901234.30</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount currencyID="EUR">12345678901234.30</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount currencyID="EUR">12345678901234.30</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount currencyID="EUR">12345678901234.30</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
  <cac:InvoiceLine>
    <cbc:ID>1</cbc:ID>
    <cbc:InvoicedQuantity unitCode="C62">1</cbc:InvoicedQuantity>
    <cbc:LineExtensionAmount currencyID="EUR">12345678901234.10</cbc:LineExtensionAmount>
    <cac:Item>
      <cbc:Name>Intercompany Treasury Tranche A</cbc:Name>
      <cac:ClassifiedTaxCategory><cbc:ID>K</cbc:ID><cbc:Percent>0</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory>
    </cac:Item>
    <cac:Price><cbc:PriceAmount currencyID="EUR">12345678901234.10</cbc:PriceAmount></cac:Price>
  </cac:InvoiceLine>
  <cac:InvoiceLine>
    <cbc:ID>2</cbc:ID>
    <cbc:InvoicedQuantity unitCode="C62">1</cbc:InvoicedQuantity>
    <cbc:LineExtensionAmount currencyID="EUR">0.20</cbc:LineExtensionAmount>
    <cac:Item>
      <cbc:Name>FX Rounding Adjustment</cbc:Name>
      <cac:ClassifiedTaxCategory><cbc:ID>K</cbc:ID><cbc:Percent>0</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory>
    </cac:Item>
    <cac:Price><cbc:PriceAmount currencyID="EUR">0.20</cbc:PriceAmount></cac:Price>
  </cac:InvoiceLine>
</Invoice>"#;

    let rep = pipe.validate_bytes(valid_high_prec_xml.as_bytes()).unwrap();
    assert!(
        rep.is_valid,
        "Expected 0 fatal violations on 16-digit exact decimal invoice, got: {:?}",
        rep.violations
    );

    let off_by_one_cent = valid_high_prec_xml.replace(
        "<cbc:PayableAmount currencyID=\"EUR\">12345678901234.30</cbc:PayableAmount>",
        "<cbc:PayableAmount currencyID=\"EUR\">12345678901234.31</cbc:PayableAmount>",
    );
    let rep_bad = pipe.validate_bytes(off_by_one_cent.as_bytes()).unwrap();
    assert!(!rep_bad.is_valid);
    assert!(
        rep_bad.violations.iter().any(|v| v.id == "BR-CO-16"),
        "Expected BR-CO-16 on 1-cent discrepancy at 16-digit scale"
    );
}
