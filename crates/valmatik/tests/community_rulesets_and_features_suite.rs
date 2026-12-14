//! ============================================================================
//! ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! End-to-end verification of bundled public EN 16931 & Peppol BIS rulesets,
//! exact rule-ID / BlameTrace parity, and `.vmpack` tamper rejection.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use valmatik::{CompiledLayer, ValMatikPipeline, VmPackEntry, decode_vmpack, encode_vmpack};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn collect_files_with_exts(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_with_exts(&p, exts, out);
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if exts.contains(&ext) {
                out.push(p);
            }
        }
    }
}

#[test]
fn test_all_public_en16931_and_peppol_schematrons_compile_cleanly() {
    let root = workspace_root();
    let rules_dir = root.join("rules");

    let mut sch_files = Vec::new();
    collect_files_with_exts(&rules_dir, &["sch"], &mut sch_files);
    sch_files.sort();
    assert_eq!(
        sch_files.len(),
        5,
        "Expected 5 public EN 16931 and Peppol .sch rulesets in rules/, found {}",
        sch_files.len()
    );

    let mut total_compiled_patterns = 0usize;
    let mut total_checks = 0usize;
    for sf in &sch_files {
        let layer = CompiledLayer::compile_sch_file(
            sf,
            sf.file_name().unwrap().to_string_lossy(),
            "audit",
        )
        .unwrap_or_else(|e| panic!("Failed compiling {}: {}", sf.display(), e));
        total_compiled_patterns += layer.patterns.len();
        total_checks += layer
            .patterns
            .iter()
            .flat_map(|p| &p.rules)
            .map(|r| r.checks.len())
            .sum::<usize>();
    }
    assert!(total_compiled_patterns >= 15);
    assert!(total_checks >= 2000);
}

#[test]
fn test_peppol_err1_to_err4_exact_rule_id_and_blame_trace_parity() {
    let root = workspace_root();
    let mut pipe_may2026 = ValMatikPipeline::new("PEPPOL BIS 3.0 (May 2026 v3.0.20)");
    pipe_may2026
        .add_sch_file(&root.join("rules/CEN-EN16931-UBL.sch"), "CEN EN 16931", "cen")
        .unwrap();
    pipe_may2026
        .add_sch_file(
            &root.join("rules/PEPPOL-EN16931-UBL-2026-05.sch"),
            "OpenPeppol BIS 3.0",
            "peppol",
        )
        .unwrap();

    let cases: &[(&str, &[&str])] = &[
        (
            "fixtures/torture/peppol_err1_math_mismatch.xml",
            &["BR-CO-10", "BR-CO-15", "BR-CO-16", "PEPPOL-COMMON-R040"],
        ),
        (
            "fixtures/torture/peppol_err2_missing_ref_and_endpoint.xml",
            &[
                "PEPPOL-EN16931-R003",
                "PEPPOL-EN16931-R010",
                "PEPPOL-EN16931-R020",
            ],
        ),
        (
            "fixtures/torture/peppol_err3_vat_category_mismatch.xml",
            &[
                "BR-E-05",
                "BR-E-09",
                "BR-E-10",
                "BR-S-05",
                "PEPPOL-COMMON-R040",
            ],
        ),
        (
            "fixtures/torture/peppol_err4_negative_price_and_currency.xml",
            &[
                "BR-27",
                "BR-CL-25",
                "BR-CO-15",
                "PEPPOL-COMMON-R040",
                "PEPPOL-EN16931-CL008",
                "PEPPOL-EN16931-R051",
            ],
        ),
    ];

    for (rel_path, expected_ids) in cases {
        let raw = std::fs::read(root.join(rel_path)).unwrap();
        let rep = pipe_may2026.validate_bytes(&raw).unwrap();
        assert!(!rep.is_valid);
        let got_ids: BTreeSet<&str> = rep
            .violations
            .iter()
            .filter(|v| v.flag == "fatal")
            .map(|v| v.id.as_str())
            .collect();
        let exp_set: BTreeSet<&str> = expected_ids.iter().copied().collect();
        assert_eq!(
            got_ids, exp_set,
            "Exact fatal rule-ID mismatch on {}",
            rel_path
        );

        if rel_path.contains("err1") {
            let brco10 = rep.violations.iter().find(|v| v.id == "BR-CO-10").unwrap();
            assert_eq!(brco10.line, 79);
            assert_eq!(brco10.actual_value.as_deref(), Some("150"));
            assert_eq!(brco10.expected_value.as_deref(), Some("== 100"));
        }
    }
}

#[test]
fn test_vmpack_binary_bundle_roundtrip_and_tamper_rejection() {
    let root = workspace_root();
    let cen_path = root.join("rules/CEN-EN16931-UBL.sch");
    let ns_pairs = vec![
        (
            "cbc".to_string(),
            "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2".to_string(),
        ),
        (
            "cac".to_string(),
            "urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2".to_string(),
        ),
        (
            "ubl".to_string(),
            "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2".to_string(),
        ),
        (
            "cn".to_string(),
            "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2".to_string(),
        ),
    ];
    let layer = CompiledLayer::compile_sch_file(&cen_path, "CEN EN 16931", "cen").unwrap();
    let vmql = layer.transpile_to_vmql(&ns_pairs);

    let packed = encode_vmpack(&[VmPackEntry {
        layer_key: "cen".into(),
        source_label: "CEN EN 16931".into(),
        ns_pairs,
        vmql_source: vmql,
    }]);
    assert!(packed.starts_with(b"VMTPv400"));

    let mut pipe_pack = ValMatikPipeline::new("VMPACK Test");
    pipe_pack.add_vmpack_bytes(&packed).unwrap();

    let err1 = std::fs::read(root.join("fixtures/torture/peppol_err1_math_mismatch.xml")).unwrap();
    let rep = pipe_pack.validate_bytes(&err1).unwrap();
    let ids: BTreeSet<&str> = rep.violations.iter().map(|v| v.id.as_str()).collect();
    assert!(ids.contains("BR-CO-10") && ids.contains("BR-CO-15") && ids.contains("BR-CO-16"));

    let mut tampered = packed.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 0x01;
    assert!(
        decode_vmpack(&tampered).is_err(),
        "Tampered .vmpack must be rejected by checksum or Zlib verifier"
    );
}
