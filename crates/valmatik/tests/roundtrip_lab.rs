// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Deterministic functional properties on 50,000 generated XML, JSON, `.vmt`, and `.vmpack` inputs.
#![forbid(unsafe_code)]

use valmatik::*;

#[test]
fn fifty_thousand_generated_cases() {
    let pipe = ValMatikPipeline::new("roundtrip");
    let mut tape = DocumentTape::with_capacity(16);
    for i in 0..50000u32 {
        let n = i.wrapping_mul(2654435761);
        let xml = format!("<Invoice><ID>{n}</ID><Text>Matik ç Ω</Text></Invoice>");
        let data = xml.as_bytes();
        match i % 8 {
            0 | 1 => {
                assert_eq!(pipe.validate_xml_bytes(data).unwrap().node_count, 3)
            }
            2 | 3 => {
                let json = format!(r#"{{"Invoice":{{"ID":"{n}","Text":"Matik ç Ω"}}}}"#);
                assert!(pipe.validate_bytes(json.as_bytes()).unwrap().is_valid);
            }
            4 | 5 | 6 => {
                let (v, _) = encode_xml_or_json_to_vmt(data, i % 8 != 4).unwrap();
                let arena = decode_vmt_to_arena_and_tape(&v, &mut tape).unwrap();
                assert_eq!(tape.element_string_value(&arena, 1), n.to_string());
            }
            _ => {
                let dsl =
                    format!(r#"rule A [fatal] on Invoice {{ assert ID = '{n}' -> "wrong"; }}"#);
                let v = encode_vmpack(&[VmPackEntry {
                    layer_key: "k".into(),
                    source_label: "lab".into(),
                    ns_pairs: vec![],
                    vmql_source: dsl,
                }]);
                let mut p = ValMatikPipeline::new("pack");
                p.add_vmpack_bytes(&v).unwrap();
                assert!(p.validate_xml_bytes(data).unwrap().is_valid);
                assert!(
                    !p.validate_xml_bytes(b"<Invoice><ID>other</ID></Invoice>")
                        .unwrap()
                        .is_valid
                )
            }
        }
    }
}
