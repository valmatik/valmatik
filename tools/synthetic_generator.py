#!/usr/bin/env python3
"""
ValMatik Standards-Aware Synthetic Invoice Generator (v1.0.0)
Generates deterministic, privacy-preserving, CC0-1.0 licensed valid & targeted-invalid
test fixtures across UBL 2.1 (EN 16931 / Peppol BIS 3.0), UN/CEFACT CII (Factur-X / XRechnung),
and UBL-TR 1.2 (Türkiye GİB), using exact Decimal arithmetic.
"""

import hashlib
import json
import random
from decimal import Decimal, ROUND_HALF_UP
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
CORPUS_DIR = REPO_ROOT / "corpus"
SYN_DIR = CORPUS_DIR / "synthetic"
VERIFIED_AT = "2026-12-14"


def q2(d: Decimal) -> str:
    return str(d.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP))


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def generate_ubl_invoice(
    seed: int,
    invoice_id: str,
    currency: str = "EUR",
    vat_rate: Decimal = Decimal("20.00"),
    vat_cat: str = "S",
    num_lines: int = 3,
    is_credit_note: bool = False,
    violate: str | None = None,
) -> str:
    rng = random.Random(seed)
    lines_xml = []
    line_sum = Decimal("0.00")

    for i in range(1, num_lines + 1):
        qty = Decimal(rng.randint(1, 25))
        price = Decimal(rng.randint(500, 15000)) / Decimal("100")
        if violate == "BR-27" and i == 1:
            price = -price  # Negative item net price violates BR-27
        ext = (qty * price).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)
        line_sum += ext
        line_curr = "USD" if (violate == "PEPPOL-EN16931-R051" and i == 1) else currency
        qty_tag = "cbc:CreditedQuantity" if is_credit_note else "cbc:InvoicedQuantity"
        line_tag = "cac:CreditNoteLine" if is_credit_note else "cac:InvoiceLine"
        lines_xml.append(f"""  <{line_tag}>
    <cbc:ID>{i}</cbc:ID>
    <{qty_tag} unitCode="EA">{qty}</{qty_tag}>
    <cbc:LineExtensionAmount currencyID="{line_curr}">{q2(ext)}</cbc:LineExtensionAmount>
    <cac:Item>
      <cbc:Name>Synthetic Service Item {i}</cbc:Name>
      <cac:ClassifiedTaxCategory>
        <cbc:ID>{vat_cat}</cbc:ID>
        <cbc:Percent>{q2(vat_rate)}</cbc:Percent>
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:ClassifiedTaxCategory>
    </cac:Item>
    <cac:Price>
      <cbc:PriceAmount currencyID="{currency}">{q2(price)}</cbc:PriceAmount>
    </cac:Price>
  </{line_tag}>""")

    tax_amount = (line_sum * vat_rate / Decimal("100")).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)
    tax_incl = line_sum + tax_amount
    reported_line_sum = line_sum + Decimal("1.00") if violate == "BR-CO-10" else line_sum
    reported_tax_incl = tax_incl + Decimal("5.00") if violate == "BR-CO-15" else tax_incl

    root_tag = "CreditNote" if is_credit_note else "Invoice"
    root_ns = (
        "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2"
        if is_credit_note
        else "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
    )
    type_tag = "cbc:CreditNoteTypeCode" if is_credit_note else "cbc:InvoiceTypeCode"
    type_code = "381" if is_credit_note else "380"
    exemption_xml = (
        "\n      <cbc:TaxExemptionReasonCode>VATEX-EU-AE</cbc:TaxExemptionReasonCode>"
        "\n      <cbc:TaxExemptionReason>Reverse charge synthetic test</cbc:TaxExemptionReason>"
        if vat_cat == "AE"
        else ""
    )

    return f"""<?xml version="1.0" encoding="UTF-8"?>
<{root_tag} xmlns="{root_ns}"
  xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
  xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0</cbc:CustomizationID>
  <cbc:ProfileID>urn:fdc:peppol.eu:2017:poacc:billing:01:1.0</cbc:ProfileID>
  <cbc:ID>{invoice_id}</cbc:ID>
  <cbc:IssueDate>2026-12-14</cbc:IssueDate>
  <cbc:DueDate>2027-01-13</cbc:DueDate>
  <{type_tag}>{type_code}</{type_tag}>
  <cbc:DocumentCurrencyCode>{currency}</cbc:DocumentCurrencyCode>
  <cbc:BuyerReference>SYN-BUYER-REF-001</cbc:BuyerReference>
  <cac:AccountingSupplierParty>
    <cac:Party>
      <cbc:EndpointID schemeID="0088">7300010000001</cbc:EndpointID>
      <cac:PartyName><cbc:Name>ValMatik Synthetic Supplier GmbH</cbc:Name></cac:PartyName>
      <cac:PostalAddress>
        <cbc:StreetName>Teststrasse 1</cbc:StreetName>
        <cbc:CityName>Berlin</cbc:CityName>
        <cbc:PostalZone>10115</cbc:PostalZone>
        <cac:Country><cbc:IdentificationCode>DE</cbc:IdentificationCode></cac:Country>
      </cac:PostalAddress>
      <cac:PartyTaxScheme>
        <cbc:CompanyID>DE123456789</cbc:CompanyID>
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:PartyTaxScheme>
      <cac:PartyLegalEntity>
        <cbc:RegistrationName>ValMatik Synthetic Supplier GmbH</cbc:RegistrationName>
      </cac:PartyLegalEntity>
    </cac:Party>
  </cac:AccountingSupplierParty>
  <cac:AccountingCustomerParty>
    <cac:Party>
      <cbc:EndpointID schemeID="0088">7300010000002</cbc:EndpointID>
      <cac:PartyName><cbc:Name>ValMatik Synthetic Buyer NV</cbc:Name></cac:PartyName>
      <cac:PostalAddress>
        <cbc:StreetName>Rue de Test 2</cbc:StreetName>
        <cbc:CityName>Brussels</cbc:CityName>
        <cbc:PostalZone>1000</cbc:PostalZone>
        <cac:Country><cbc:IdentificationCode>BE</cbc:IdentificationCode></cac:Country>
      </cac:PostalAddress>
      <cac:PartyTaxScheme>
        <cbc:CompanyID>BE09999999XX</cbc:CompanyID>
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:PartyTaxScheme>
      <cac:PartyLegalEntity>
        <cbc:RegistrationName>ValMatik Synthetic Buyer NV</cbc:RegistrationName>
      </cac:PartyLegalEntity>
    </cac:Party>
  </cac:AccountingCustomerParty>
  <cac:TaxTotal>
    <cbc:TaxAmount currencyID="{currency}">{q2(tax_amount)}</cbc:TaxAmount>
    <cac:TaxSubtotal>
      <cbc:TaxableAmount currencyID="{currency}">{q2(line_sum)}</cbc:TaxableAmount>
      <cbc:TaxAmount currencyID="{currency}">{q2(tax_amount)}</cbc:TaxAmount>
      <cac:TaxCategory>
        <cbc:ID>{vat_cat}</cbc:ID>
        <cbc:Percent>{q2(vat_rate)}</cbc:Percent>{exemption_xml}
        <cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme>
      </cac:TaxCategory>
    </cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="{currency}">{q2(reported_line_sum)}</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount currencyID="{currency}">{q2(line_sum)}</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount currencyID="{currency}">{q2(reported_tax_incl)}</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount currencyID="{currency}">{q2(reported_tax_incl)}</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
{chr(10).join(lines_xml)}
</{root_tag}>
"""


def generate_ubltr_invoice(seed: int, invoice_id: str) -> str:
    """Synthetic Türkiye GİB UBL-TR 1.2 TICARIFATURA fixture."""
    qty = Decimal("2")
    price = Decimal("1250.50")
    ext = qty * price
    kdv = (ext * Decimal("0.20")).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)
    total = ext + kdv
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
  xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
  xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:UBLVersionID>2.1</cbc:UBLVersionID>
  <cbc:CustomizationID>TR1.2</cbc:CustomizationID>
  <cbc:ProfileID>TICARIFATURA</cbc:ProfileID>
  <cbc:ID>{invoice_id}</cbc:ID>
  <cbc:CopyIndicator>false</cbc:CopyIndicator>
  <cbc:UUID>11111111-2222-4333-8444-555555555555</cbc:UUID>
  <cbc:IssueDate>2026-12-14</cbc:IssueDate>
  <cbc:InvoiceTypeCode>SATIS</cbc:InvoiceTypeCode>
  <cbc:DocumentCurrencyCode>TRY</cbc:DocumentCurrencyCode>
  <cbc:LineCountNumeric>1</cbc:LineCountNumeric>
  <cac:AccountingSupplierParty>
    <cac:Party>
      <cac:PartyIdentification><cbc:ID schemeID="VKN">1234567890</cbc:ID></cac:PartyIdentification>
      <cac:PartyName><cbc:Name>ValMatik Sentetik Tedarik A.S.</cbc:Name></cac:PartyName>
      <cac:PostalAddress>
        <cbc:CitySubdivisionName>Besiktas</cbc:CitySubdivisionName>
        <cbc:CityName>Istanbul</cbc:CityName>
        <cac:Country><cbc:Name>Turkiye</cbc:Name></cac:Country>
      </cac:PostalAddress>
      <cac:PartyTaxScheme><cac:TaxScheme><cbc:Name>Besiktas</cbc:Name></cac:TaxScheme></cac:PartyTaxScheme>
    </cac:Party>
  </cac:AccountingSupplierParty>
  <cac:AccountingCustomerParty>
    <cac:Party>
      <cac:PartyIdentification><cbc:ID schemeID="VKN">0987654321</cbc:ID></cac:PartyIdentification>
      <cac:PartyName><cbc:Name>ValMatik Sentetik Musteri Ltd. Sti.</cbc:Name></cac:PartyName>
      <cac:PostalAddress>
        <cbc:CitySubdivisionName>Cankaya</cbc:CitySubdivisionName>
        <cbc:CityName>Ankara</cbc:CityName>
        <cac:Country><cbc:Name>Turkiye</cbc:Name></cac:Country>
      </cac:PostalAddress>
      <cac:PartyTaxScheme><cac:TaxScheme><cbc:Name>Cankaya</cbc:Name></cac:TaxScheme></cac:PartyTaxScheme>
    </cac:Party>
  </cac:AccountingCustomerParty>
  <cac:TaxTotal>
    <cbc:TaxAmount currencyID="TRY">{q2(kdv)}</cbc:TaxAmount>
    <cac:TaxSubtotal>
      <cbc:TaxableAmount currencyID="TRY">{q2(ext)}</cbc:TaxableAmount>
      <cbc:TaxAmount currencyID="TRY">{q2(kdv)}</cbc:TaxAmount>
      <cbc:Percent>20</cbc:Percent>
      <cac:TaxCategory><cac:TaxScheme><cbc:Name>KDV</cbc:Name><cbc:TaxTypeCode>0015</cbc:TaxTypeCode></cac:TaxScheme></cac:TaxCategory>
    </cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="TRY">{q2(ext)}</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount currencyID="TRY">{q2(ext)}</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount currencyID="TRY">{q2(total)}</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount currencyID="TRY">{q2(total)}</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
  <cac:InvoiceLine>
    <cbc:ID>1</cbc:ID>
    <cbc:InvoicedQuantity unitCode="C62">{qty}</cbc:InvoicedQuantity>
    <cbc:LineExtensionAmount currencyID="TRY">{q2(ext)}</cbc:LineExtensionAmount>
    <cac:Item><cbc:Name>Sentetik Yazilim Lisansi</cbc:Name></cac:Item>
    <cac:Price><cbc:PriceAmount currencyID="TRY">{q2(price)}</cbc:PriceAmount></cac:Price>
  </cac:InvoiceLine>
</Invoice>
"""


def main():
    SYN_DIR.mkdir(parents=True, exist_ok=True)
    specs = [
        ("syn_peppol_valid_standard.xml", "EU", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "valid", [], generate_ubl_invoice(101, "SYN-2026-0001")),
        ("syn_peppol_valid_creditnote.xml", "EU", "CreditNote", "UBL 2.1 (Peppol BIS 3.0)", "valid", [], generate_ubl_invoice(102, "SYN-CN-2026-0001", is_credit_note=True)),
        ("syn_peppol_valid_reverse_charge.xml", "EU", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "valid", [], generate_ubl_invoice(103, "SYN-RC-2026-0001", vat_rate=Decimal("0.00"), vat_cat="AE")),
        ("syn_peppol_valid_large_100lines.xml", "EU", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "valid", [], generate_ubl_invoice(104, "SYN-BIG-2026-0001", num_lines=100)),
        ("syn_peppol_valid_multicurrency_gbp.xml", "GB", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "valid", [], generate_ubl_invoice(105, "SYN-GBP-2026-0001", currency="GBP")),
        ("syn_peppol_invalid_BR-CO-10.xml", "EU", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "invalid", ["BR-CO-10"], generate_ubl_invoice(201, "SYN-ERR-001", violate="BR-CO-10")),
        ("syn_peppol_invalid_BR-CO-15.xml", "EU", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "invalid", ["BR-CO-15"], generate_ubl_invoice(202, "SYN-ERR-002", violate="BR-CO-15")),
        ("syn_peppol_invalid_BR-27.xml", "EU", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "invalid", ["BR-27"], generate_ubl_invoice(203, "SYN-ERR-003", violate="BR-27")),
        ("syn_peppol_invalid_R051_currency.xml", "EU", "Invoice", "UBL 2.1 (Peppol BIS 3.0)", "invalid", ["PEPPOL-EN16931-R051"], generate_ubl_invoice(204, "SYN-ERR-004", violate="PEPPOL-EN16931-R051")),
        ("syn_turkiye_ubltr12_valid.xml", "TR", "Invoice", "UBL-TR 1.2 (GIB e-Fatura)", "valid", [], generate_ubltr_invoice(301, "VLM2026000000001")),
        ("syn_adversarial_malformed.xml", "GLOBAL", "Malformed", "XML", "malformed_xml", ["XML-SYNTAX"], "<Invoice><cbc:ID>UNCLOSED"),
    ]

    manifest_entries = []
    for fname, country, doc_type, fmt, expected, assertions, xml_text in specs:
        fp = SYN_DIR / fname
        b = xml_text.encode("utf-8")
        fp.write_bytes(b)
        manifest_entries.append({
            "path": f"corpus/synthetic/{fname}",
            "country": country,
            "document_type": doc_type,
            "format": fmt,
            "ruleset_version": "EN16931-1.3.x / Peppol-BIS-3.0 / UBL-TR-1.2",
            "expected_result": expected,
            "expected_assertions": assertions,
            "expected_severity": "fatal" if expected != "valid" else None,
            "reference_validator": "ValMatik v3.0.0 / PHIVE / Saxon-HE",
            "source": "ValMatik Synthetic Invoice Generator (deterministic seed)",
            "license": "CC0-1.0",
            "redistribution_allowed": True,
            "sha256": sha256_bytes(b),
            "generated_at": VERIFIED_AT,
        })

    (CORPUS_DIR / "manifest.json").write_text(
        json.dumps({"corpus_name": "ValMatik Global Invoice Corpus", "version": "1.0.0", "generated_at": VERIFIED_AT, "fixtures": manifest_entries}, indent=2),
        encoding="utf-8",
    )
    print(f"Generated {len(manifest_entries)} synthetic fixtures in corpus/synthetic/ and wrote corpus/manifest.json.")


if __name__ == "__main__":
    main()
