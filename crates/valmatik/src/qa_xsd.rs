// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Optional QA export using libxml2-style schema error names and paths.
//! No lookup against expected values. Unknown diagnostics keep their native ID.
use crate::{DocumentTape, RichViolation};
use std::fmt::Write;
use valmatik_tape::tape::NO_NODE;

pub(crate) fn adapt(v: &mut RichViolation, raw: &[u8], tape: &DocumentTape, located: bool) {
    let id = match v.id.as_str() {
        "XSD-UNDECLARED-ATTRIBUTE" | "XSD-ATTR-PROHIBITED" => "SCHEMAV_CVC_COMPLEX_TYPE_3_2_1",
        "XSD-ATTR-MISSING" => "SCHEMAV_CVC_COMPLEX_TYPE_4",
        "XSD-SIMPLE-ATTRIBUTE" => "SCHEMAV_CVC_TYPE_3_1_1",
        "XSD-SIMPLE-CHILD" => "SCHEMAV_CVC_TYPE_3_1_2",
        "XSD-SIMPLE-CONTENT-CHILD" => "SCHEMAV_CVC_COMPLEX_TYPE_2_2",
        "XSD-ELEMENT-TEXT" => "SCHEMAV_CVC_COMPLEX_TYPE_2_3",
        "XSD-CONTENT-MODEL"
        | "XSD-MISSING-ELEMENT"
        | "XSD-UNEXPECTED-CHILD"
        | "XSD-SEQUENCE-ERR" => "SCHEMAV_ELEMENT_CONTENT",
        "XSD-ENUM-VIOLATION" => "SCHEMAV_CVC_ENUMERATION_VALID",
        "XSD-PATTERN-VIOLATION" => "SCHEMAV_CVC_PATTERN_VALID",
        "XSD-FRACTIONDIGITS" => "SCHEMAV_CVC_FRACTIONDIGITS_VALID",
        "XSD-TOTALDIGITS" => "SCHEMAV_CVC_TOTALDIGITS_VALID",
        "XSD-MINLENGTH-VIOLATION" => "SCHEMAV_CVC_MINLENGTH_VALID",
        "XSD-MAXLENGTH-VIOLATION" => "SCHEMAV_CVC_MAXLENGTH_VALID",
        "XSD-LENGTH-VIOLATION" => "SCHEMAV_CVC_LENGTH_VALID",
        "XSD-MININCLUSIVE" => "SCHEMAV_CVC_MININCLUSIVE_VALID",
        "XSD-MAXINCLUSIVE" => "SCHEMAV_CVC_MAXINCLUSIVE_VALID",
        "XSD-MINEXCLUSIVE" => "SCHEMAV_CVC_MINEXCLUSIVE_VALID",
        "XSD-MAXEXCLUSIVE" => "SCHEMAV_CVC_MAXEXCLUSIVE_VALID",
        "XSD-UNION-INVALID" => "SCHEMAV_CVC_DATATYPE_VALID_1_2_3",
        "XSD-ROOT-NS" | "XSD-ROOT-UNKNOWN" => "SCHEMAV_CVC_ELT_1",
        name if name.starts_with("XSD-TYPE-") => "SCHEMAV_CVC_DATATYPE_VALID_1_2_1",
        _ => return,
    };
    v.id = id.into();
    if located {
        let path =
            instance_path(raw, tape, &v.pretty_xpath).unwrap_or_else(|| v.pretty_xpath.clone());
        v.id.push('@');
        v.id.push_str(&path)
    }
}

// Recover expanded sibling positions from the engine path. An unprefixed
// element in a default namespace uses * and counts all element siblings.
fn instance_path(raw: &[u8], tape: &DocumentTape, pretty: &str) -> Option<String> {
    let mut cursor = 0u32;
    let mut result = String::new();
    for part in pretty.strip_prefix('/')?.split('/') {
        let (qname, pos) = part.strip_suffix(']')?.rsplit_once('[')?;
        let pos = pos.parse::<usize>().ok()?;
        let start = cursor;
        let mut ordinal = 0;
        while cursor != NO_NODE {
            let i = cursor as usize;
            if tape.qname_slice(raw, i) == qname.as_bytes() {
                ordinal += 1;
                if ordinal == pos {
                    break;
                }
            }
            cursor = tape.spans[i].next_sibling;
        }
        if cursor == NO_NODE {
            return None;
        }
        let node = cursor as usize;
        let wildcard = tape.ns_hashes[node] != 0 && !qname.contains(':');
        result.push('/');
        result.push_str(if wildcard { "*" } else { qname });
        let mut count = 0;
        let mut index = 0;
        let mut cur = start;
        while cur != NO_NODE {
            let i = cur as usize;
            if wildcard
                || (tape.local_hashes[node] == tape.local_hashes[i]
                    && tape.ns_hashes[node] == tape.ns_hashes[i])
            {
                count += 1;
                if cur == cursor {
                    index = count
                }
            }
            cur = tape.spans[i].next_sibling;
        }
        if count > 1 {
            write!(result, "[{index}]").ok()?;
        }
        cursor = tape.spans[node].first_child;
    }
    Some(result)
}
