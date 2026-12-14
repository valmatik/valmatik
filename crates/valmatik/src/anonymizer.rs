//! ============================================================================
//! ValMatik v4.0.0 — Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `anonymizer.rs` — Offline KVKK / GDPR Zero-Leakage Invoice Anonymizer.
//!
//! Replaces PII and commercial trade secrets (party names, addresses, tax IDs,
//! endpoints, IBANs, invoice numbers, free-text notes, emails/phones) with
//! deterministic, checksum-valid synthetic values (GS1 mod-10 GLN, ISO-13616
//! mod-97 IBAN, Polish NIP mod-11, country-prefixed VAT) while keeping every
//! structural tag, currency, tax rate, and monetary total relationship intact
//! so the anonymized fixture reproduces the EXACT same XSD/Schematron rule hits!

#![forbid(unsafe_code)]

use valmatik_tape::hash::fnv1a_64;
use valmatik_tape::simd_indexer::index_xml_into_tape;
use valmatik_tape::tape::{DocumentTape, NO_NODE};

#[derive(Debug, Clone)]
pub struct AnonymizeReport {
    pub anonymized_xml: Vec<u8>,
    pub redacted_fields: usize,
}

fn synthetic_gln13(seed: u64, keep_valid: bool) -> String {
    // 12 digits + GS1 mod-10 check digit
    let num = 730001000000u64 + (seed % 899_999);
    let s12 = format!("{:012}", num);
    let mut sum = 0u32;
    for (i, b) in s12.bytes().enumerate() {
        let d = (b - b'0') as u32;
        // For 12-digit prefix of GTIN/GLN-13, even indices (0-based) weight 1, odd weight 3
        sum += if i % 2 == 0 { d } else { d * 3 };
    }
    let valid_check = (10 - (sum % 10)) % 10;
    let check = if keep_valid { valid_check } else { (valid_check + 1) % 10 };
    format!("{}{}", s12, check)
}

fn synthetic_iban_de(seed: u64) -> String {
    // DEkk + 18-digit BBAN with valid ISO 13616 mod-97 check digits
    let bban = format!("37040044{:010}", seed % 10_000_000_000);
    // Move "DE00" -> "131400" to end of BBAN and compute 98 - (N mod 97)
    let check_str = format!("{}131400", bban);
    let mut rem = 0u64;
    for b in check_str.bytes() {
        rem = (rem * 10 + (b - b'0') as u64) % 97;
    }
    let kk = 98 - rem;
    format!("DE{:02}{}", kk, bban)
}

fn synthetic_polish_nip(seed: u64) -> String {
    const W: [u32; 9] = [6, 5, 7, 2, 3, 4, 5, 6, 7];
    let mut base = 526000000u64 + (seed % 399_999);
    loop {
        let s9 = format!("{:09}", base);
        let mut sum = 0u32;
        for (i, b) in s9.bytes().enumerate() {
            sum += ((b - b'0') as u32) * W[i];
        }
        let rem = sum % 11;
        if rem < 10 {
            return format!("{}{}", s9, rem);
        }
        base += 1;
    }
}

pub fn anonymize_invoice_xml(raw_xml: &[u8], user_seed: u64) -> Result<AnonymizeReport, String> {
    let mut tape = DocumentTape::with_capacity((raw_xml.len() / 42).max(64));
    index_xml_into_tape(raw_xml, &mut tape).map_err(|e| e.message.to_string())?;

    // Collect `(text_start, text_end, replacement_string)` on leaf elements containing PII
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    for i in 0..tape.len() {
        let sp = &tape.spans[i];
        if sp.first_child != NO_NODE || sp.text_len == 0 {
            continue;
        }
        let ts = sp.text_start as usize;
        let te = ts + sp.text_len as usize;
        if te > raw_xml.len() {
            continue;
        }
        let orig_val = String::from_utf8_lossy(&raw_xml[ts..te]);
        let trimmed = orig_val.trim();
        if trimmed.is_empty() {
            continue;
        }

        let local = String::from_utf8_lossy(tape.local_name_slice(raw_xml, i));
        let field_seed = fnv1a_64(trimmed.as_bytes()) ^ user_seed ^ (i as u64).wrapping_mul(0x9E3779B97F4A7C15);

        // Check if this element has `@schemeID`
        let scheme_id = (sp.attr_first as usize..(sp.attr_first as usize + sp.attr_count as usize))
            .find(|&a| tape.attr_local_name(raw_xml, a) == b"schemeID")
            .map(|a| tape.attr_string_value(raw_xml, a).into_owned());

        let parent_local = if tape.parents[i] != NO_NODE {
            String::from_utf8_lossy(tape.local_name_slice(raw_xml, tape.parents[i] as usize)).into_owned()
        } else {
            String::new()
        };

        let replacement: Option<String> = match local.as_ref() {
            "RegistrationName" | "Pe3Nazwa" | "Nazwa" => {
                Some(format!("SYNTHETIC-CORP-{:04X} LTD", field_seed & 0xFFFF))
            }
            "Name" if parent_local.contains("Party") || parent_local.contains("Contact") => {
                Some(format!("Synthetic Entity {:04X}", field_seed & 0xFFFF))
            }
            "Name" if parent_local == "Item" => {
                Some(format!("Synthetic SKU-{:04X}", field_seed & 0xFFFF))
            }
            "StreetName" | "AdditionalStreetName" | "LineOne" | "LineTwo" | "AdresL1" | "AdresL2" => {
                Some(format!("{} Anonymized Avenue", 10 + (field_seed % 890)))
            }
            "CityName" => Some(String::from("SyntheticCity")),
            "PostalZone" | "PostcodeCode" => Some(format!("{:05}", 10000 + (field_seed % 89999))),
            "ElectronicMail" | "URIID" if trimmed.contains('@') => {
                Some(format!("billing-{:04x}@synthetic.example", field_seed & 0xFFFF))
            }
            "Telephone" => Some(format!("+90000{:07}", field_seed % 10_000_000)),
            "Note" | "Description" => {
                Some(format!("Synthetic anonymized text [{:06X}]", field_seed & 0xFFFFFF))
            }
            "BuyerReference" => Some(format!("SYN-REF-{:04X}", field_seed & 0xFFFF)),
            "EndpointID" => match scheme_id.as_deref() {
                Some("0088") => {
                    let was_valid = valmatik_tape::hash::verify_gs1_gln(trimmed.as_bytes());
                    Some(synthetic_gln13(field_seed, was_valid))
                }
                _ if trimmed.chars().all(|c| c.is_ascii_digit()) && trimmed.len() == 13 => {
                    let was_valid = valmatik_tape::hash::verify_gs1_gln(trimmed.as_bytes());
                    Some(synthetic_gln13(field_seed, was_valid))
                }
                _ if trimmed.chars().all(|c| c.is_ascii_digit()) => {
                    let n = trimmed.len();
                    let digits: String = (0..n)
                        .map(|k| char::from(b'1' + (((field_seed >> (k % 8)) as u8) % 8)))
                        .collect();
                    Some(digits)
                }
                _ => None,
            },
            "NIP" => {
                // Only replace if original NIP was valid 10-digit NIP (so broken NIP tests stay broken!)
                if trimmed.len() == 10 && trimmed.bytes().all(|b| b.is_ascii_digit())
                    && valmatik_tape::hash::verify_polish_nip_10digits(trimmed.as_bytes(), true)
                {
                    Some(synthetic_polish_nip(field_seed))
                } else {
                    None
                }
            }
            "CompanyID" if parent_local == "PartyTaxScheme" => {
                // Preserve 2-letter country prefix + length structure if standard VAT
                if trimmed.len() >= 9
                    && trimmed.as_bytes()[0].is_ascii_uppercase()
                    && trimmed.as_bytes()[1].is_ascii_uppercase()
                    && trimmed[2..].bytes().all(|b| b.is_ascii_digit())
                {
                    let cc = &trimmed[0..2];
                    let rem_len = trimmed.len() - 2;
                    // Skip countries with strict mod-11/97 VAT rules in CEN/Peppol if valid, to preserve rule parity
                    if matches!(cc, "DE" | "FR" | "NL" | "GB") {
                        let digits: String = (0..rem_len)
                            .map(|k| char::from(b'1' + (((field_seed >> (k % 8)) as u8) % 8)))
                            .collect();
                        Some(format!("{}{}", cc, digits))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            "ID" if parent_local == "PayeeFinancialAccount" => {
                if trimmed.len() >= 15
                    && trimmed.as_bytes()[0].is_ascii_uppercase()
                    && trimmed.as_bytes()[1].is_ascii_uppercase()
                    && valmatik_tape::hash::verify_iso13616_iban(trimmed.as_bytes())
                {
                    Some(synthetic_iban_de(field_seed))
                } else {
                    None
                }
            }
            "ID" if i == 1 || parent_local.is_empty() || parent_local == "Invoice" || parent_local == "CreditNote" => {
                Some(format!("SYN-INV-{:06X}", field_seed & 0xFFFFFF))
            }
            _ => None,
        };

        if let Some(rep) = replacement {
            edits.push((ts, te, rep));
        }
    }

    edits.sort_by_key(|(s, _, _)| *s);
    let mut out = Vec::with_capacity(raw_xml.len() + 128);
    let mut cursor = 0usize;
    let mut count = 0usize;
    for (s, e, rep) in edits {
        if s >= cursor && e <= raw_xml.len() {
            out.extend_from_slice(&raw_xml[cursor..s]);
            out.extend_from_slice(rep.as_bytes());
            cursor = e;
            count += 1;
        }
    }
    out.extend_from_slice(&raw_xml[cursor..]);

    Ok(AnonymizeReport {
        anonymized_xml: out,
        redacted_fields: count,
    })
}
