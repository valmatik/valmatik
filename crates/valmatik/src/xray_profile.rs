// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Profile evidence and compact tape projection for the manifest-driven X-Ray clients.
use crate::{DocumentTape, xray::q};
use std::fmt::Write;
use valmatik_tape::tape::{NO_NODE, SyntaxKind};

pub fn detect_profile(raw: &[u8], tape: &DocumentTape) -> String {
    if tape.is_empty() {
        return "null".into();
    }
    let root = String::from_utf8_lossy(tape.local_name_slice(raw, 0));
    let namespace = tape.lookup_ns_uri(tape.ns_hashes[0]);
    let syntax = if tape.syntax == SyntaxKind::Json {
        "json"
    } else {
        match root.as_ref() {
            "CrossIndustryInvoice" => "cii",
            "Faktura" => "ksef_fa3",
            "FatturaElettronica" | "FatturaElettronicaSemplificata" => "fatturapa",
            "Invoice"
            | "CreditNote"
            | "DespatchAdvice"
            | "ApplicationResponse"
            | "ReceiptAdvice" => "ubl",
            _ => "xml",
        }
    };
    let mut ids = Vec::new();
    let mut customization = Vec::new();
    let mut nodes = String::new();
    let mut truncated = false;
    for (i, m) in tape.spans.iter().enumerate() {
        let name = tape.local_name_slice(raw, i);
        let parent = tape.parents[i] as usize;
        let is_profile = (parent == 0
            && name == b"CustomizationID"
            && tape.lookup_ns_uri(tape.ns_hashes[i])
                == "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2")
            || (syntax == "cii"
                && parent < i
                && name == b"ID"
                && tape.local_name_slice(raw, parent)
                    == b"GuidelineSpecifiedDocumentContextParameter"
                && tape.parents[parent] < parent as u32
                && tape.local_name_slice(raw, tape.parents[parent] as usize)
                    == b"ExchangedDocumentContext");
        if m.first_child == NO_NODE
            && m.text_len < 2048
            && ids.len() < 16
            && ((parent == 0
                && matches!(
                    name,
                    b"CustomizationID" | b"ProfileID" | b"UBLVersionID" | b"InvoiceTypeCode"
                ))
                || (parent < i
                    && name == b"ID"
                    && matches!(
                        tape.local_name_slice(raw, parent),
                        b"GuidelineSpecifiedDocumentContextParameter"
                            | b"BusinessProcessSpecifiedDocumentContextParameter"
                    ))
                || matches!(name, b"KodFormularza" | b"RodzajFaktury")
                || (name == b"TypeCode"
                    && parent < i
                    && tape.local_name_slice(raw, parent) == b"ExchangedDocument"))
        {
            let value = q(tape.element_string_value(raw, i).trim());
            if is_profile {
                customization.push(value.clone());
            }
            ids.push(value);
        }
        // The projection is optional. Never truncate the validation itself.
        if i >= 50_000 || nodes.len() > 8 * 1024 * 1024 {
            truncated = true;
            break;
        }
        let mut scheme = String::new();
        let mut unit = String::new();
        let mut list_id = String::new();
        let mut mime = String::new();
        for a in m.attr_first as usize..m.attr_first as usize + m.attr_count as usize {
            match tape.attr_local_name(raw, a) {
                b"schemeID" | b"schemeAgencyID" if scheme.is_empty() => {
                    scheme = tape.attr_string_value(raw, a).into_owned()
                }
                b"currencyID" | b"unitCode" if unit.is_empty() => {
                    unit = tape.attr_string_value(raw, a).into_owned()
                }
                b"listID" | b"format" if list_id.is_empty() => {
                    list_id = tape.attr_string_value(raw, a).into_owned()
                }
                b"mimeCode" | b"filename" => {
                    let v = tape.attr_string_value(raw, a);
                    if mime.is_empty() {
                        mime = v.into_owned();
                    } else if !v.is_empty() {
                        mime.push(' ');
                        mime.push_str(&v);
                    }
                }
                _ => {}
            }
        }
        if i != 0 {
            nodes.push(',');
        }
        let len = if m.first_child == NO_NODE {
            m.text_len
        } else {
            0
        };
        if !list_id.is_empty() || !mime.is_empty() {
            write!(
                nodes,
                "[{},{},{},{},{},{},{},{}]",
                q(&String::from_utf8_lossy(name)),
                tape.parents[i],
                m.text_start,
                len,
                q(&scheme),
                q(&unit),
                q(&list_id),
                q(&mime)
            )
            .unwrap();
        } else {
            write!(
                nodes,
                "[{},{},{},{},{},{}]",
                q(&String::from_utf8_lossy(name)),
                tape.parents[i],
                m.text_start,
                len,
                q(&scheme),
                q(&unit)
            )
            .unwrap();
        }
    }
    format!(
        r#"{{"root":{},"namespace":{},"syntax":{},"customizationId":{},"ids":[{}],"nodes":[{}],"truncated":{truncated}}}"#,
        q(&root),
        q(namespace),
        q(syntax),
        if customization.len() == 1 {
            customization[0].as_str()
        } else {
            "null"
        },
        ids.join(","),
        nodes
    )
}
