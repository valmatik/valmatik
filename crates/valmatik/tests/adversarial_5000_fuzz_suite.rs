//! ============================================================================
//! ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! `adversarial_5000_fuzz_suite.rs` - Deterministic 5,000-Payload Adversarial
//! Security & Memory-Safety Fuzz Suite:
//!   - 1,500-level deep XML nesting bombs (`MAX_XML_DEPTH = 512` DoS guard)
//!   - Pathological ReDoS regex inputs against Thompson NFA (`CompiledRegex`)
//!   - Corrupted / bit-flipped / truncated XML, JSON, `.vmpack`, Zlib streams,
//!     and `VMT4` / `VMTD` binary wire containers
//!   - Verifies zero panics, zero out-of-bounds reads, and zero infinite loops

#![forbid(unsafe_code)]

use std::path::PathBuf;
use valmatik::{
    CompiledRegex, DocumentTape, ValMatikPipeline, decode_vmpack, extract_facturx_from_pdf,
};

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn gen_range(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next() as usize) % upper
        }
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn test_5000_adversarial_fuzz_mutations_zero_panics_and_bounded_dos_guards() {
    let root = workspace_root();
    let mut pipe = ValMatikPipeline::new("Adversarial Fuzz Gatekeeper");
    pipe.add_sch_file(&root.join("rules/CEN-EN16931-UBL.sch"), "CEN EN 16931", "cen")
        .unwrap();

    // 1. Deep XML Nesting Bomb (`1,500` levels > `MAX_XML_DEPTH = 512`)
    let mut bomb = String::with_capacity(12_000);
    for _ in 0..1500 {
        bomb.push_str("<a>");
    }
    for _ in 0..1500 {
        bomb.push_str("</a>");
    }
    let bomb_res = pipe.validate_bytes(bomb.as_bytes());
    assert!(
        bomb_res.is_err(),
        "1,500-level XML depth bomb must be rejected by MAX_XML_DEPTH=512"
    );

    // 2. Pathological ReDoS candidate on Thompson NFA (`(a+)+b` against 2,000 'a's + '!')
    let nfa = CompiledRegex::compile("(a+)+b", "").unwrap();
    let evil_input = format!("{}!", "a".repeat(2000));
    assert!(
        !nfa.is_full_match(&evil_input),
        "Zero-backtracking Thompson NFA must reject 2,000-char ReDoS payload in O(N) time"
    );

    // 3. Seed corpus for 5,000 deterministic mutations across XML, JSON, VMT, and PDF headers
    let seed_ubl =
        std::fs::read(root.join("fixtures/torture/peppol_err1_math_mismatch.xml")).unwrap();
    let seed_ok = std::fs::read(root.join("fixtures/official/peppol.xml")).unwrap();
    let seed_json = br#"{"Invoice":{"cbc:ID":"J-1","cac:InvoiceLine":[{"cbc:ID":"1","cbc:LineExtensionAmount":100.50}]}}"#.to_vec();
    let seed_pdf = b"%PDF-1.7\n1 0 obj << /Type /Catalog >> endobj\nstream\x78\x9c\x03\x00\x00\x00\x00\x01endstream\n%%EOF".to_vec();

    let seeds: [&[u8]; 4] = [&seed_ubl, &seed_ok, &seed_pdf, &seed_json];
    let mut rng = XorShift64(0xCA4_4A71_2026_0003);
    let mut tape = DocumentTape::with_capacity(256);

    for iter in 0..5000usize {
        let base = seeds[iter % seeds.len()];
        let mut mutated = base.to_vec();

        match iter % 6 {
            0 => {
                let cut = rng.gen_range(mutated.len().max(1));
                mutated.truncate(cut);
            }
            1 => {
                let flips = 1 + rng.gen_range(16);
                for _ in 0..flips {
                    if !mutated.is_empty() {
                        let pos = rng.gen_range(mutated.len());
                        mutated[pos] ^= (1u8 << (rng.next() % 8)).max(1);
                    }
                }
            }
            2 => {
                let tokens: [&[u8]; 7] = [
                    b"<![CDATA[unclosed",
                    b"<!--unclosed",
                    b"<?xml-pi",
                    b"<x a=\"unclosed>",
                    b"</mismatched>",
                    b"\x00\xFF\xFE\x80<<<>>>",
                    b"%PDF-1.7\nstream\x78\x9c\xff\xffendstream",
                ];
                let tok = tokens[rng.gen_range(tokens.len())];
                let pos = rng.gen_range(mutated.len().saturating_add(1));
                let pos = pos.min(mutated.len());
                mutated.splice(pos..pos, tok.iter().copied());
            }
            3 => {
                let len = iter % 130;
                mutated.clear();
                for _ in 0..len {
                    mutated.push((rng.next() & 0xFF) as u8);
                }
            }
            4 => {
                mutated = b"VMTPv400".to_vec();
                for _ in 0..48 {
                    mutated.push((rng.next() & 0xFF) as u8);
                }
            }
            _ => {
                let len = 31 + (iter % 97);
                mutated.clear();
                let alphabet = b"<>\"'/\n\r\t a0=";
                for _ in 0..len {
                    mutated.push(alphabet[rng.gen_range(alphabet.len())]);
                }
            }
        }

        let _ = valmatik_tape::simd_indexer::index_xml_into_tape(&mutated, &mut tape);
        let _ = valmatik_tape::json_indexer::index_json_into_tape(&mutated, &mut tape);
        let _ = pipe.validate_bytes(&mutated);
        let _ = extract_facturx_from_pdf(&mutated);
        let _ = decode_vmpack(&mutated);
        let _ = valmatik_tape::flate::zlib_or_raw_decompress(&mutated);
    }
}

#[test]
fn test_5000_adversarial_vmt4_and_vmtd_binary_wire_mutations() {
    use valmatik::{
        BorrowedTape, decode_direct_any, decode_direct_zlib, decode_vmt_to_arena_and_tape,
        encode_direct, encode_direct_zlib, encode_xml_or_json_to_vmt,
    };
    use valmatik_tape::simd_indexer::index_xml_into_tape;

    let root = workspace_root();
    let seed_ubl =
        std::fs::read(root.join("fixtures/torture/peppol_err1_math_mismatch.xml")).unwrap();
    let seed_ok = std::fs::read(root.join("fixtures/official/base-example.xml")).unwrap();

    let mut tape_ubl = DocumentTape::with_capacity(256);
    index_xml_into_tape(&seed_ubl, &mut tape_ubl).unwrap();
    let raw_vmtd = encode_direct(&seed_ubl, &tape_ubl).unwrap();
    let z_vmtd = encode_direct_zlib(&seed_ubl, &tape_ubl).unwrap();
    assert!(
        z_vmtd.len() * 2 < raw_vmtd.len(),
        "Compressed VMTD ({} B) must reduce raw VMTD ({} B) by >50%",
        z_vmtd.len(),
        raw_vmtd.len()
    );
    let unpacked = decode_direct_zlib(&z_vmtd).unwrap();
    assert_eq!(unpacked, raw_vmtd);
    let view = BorrowedTape::open(&unpacked).unwrap();
    assert_eq!(view.len(), tape_ubl.len());
    assert_eq!(view.xml(), seed_ubl.as_slice());
    assert_eq!(decode_direct_any(&z_vmtd).unwrap(), raw_vmtd);
    assert_eq!(decode_direct_any(&raw_vmtd).unwrap(), raw_vmtd);

    let mut tape_ok = DocumentTape::with_capacity(256);
    index_xml_into_tape(&seed_ok, &mut tape_ok).unwrap();
    let raw_vmtd_ok = encode_direct(&seed_ok, &tape_ok).unwrap();
    let z_vmtd_ok = encode_direct_zlib(&seed_ok, &tape_ok).unwrap();

    let vmt4_ubl = encode_xml_or_json_to_vmt(&seed_ubl, true).unwrap().0;
    let vmt4_ok = encode_xml_or_json_to_vmt(&seed_ok, false).unwrap().0;

    let seeds: [&[u8]; 6] = [
        &vmt4_ubl,
        &vmt4_ok,
        &raw_vmtd,
        &raw_vmtd_ok,
        &z_vmtd,
        &z_vmtd_ok,
    ];
    let mut rng = XorShift64(0x5A17_5000_2026_1214);
    let mut scratch_tape = DocumentTape::with_capacity(128);

    for iter in 0..5000usize {
        let base = seeds[iter % seeds.len()];
        let mut mutated = base.to_vec();

        match iter % 6 {
            0 => {
                let cut = rng.gen_range(mutated.len().max(1));
                mutated.truncate(cut);
            }
            1 => {
                let flips = 1 + rng.gen_range(12);
                for _ in 0..flips {
                    if !mutated.is_empty() {
                        let pos = rng.gen_range(mutated.len());
                        mutated[pos] ^= (1u8 << (rng.next() % 8)).max(1);
                    }
                }
            }
            2 => {
                if mutated.len() >= 16 {
                    let spoof: [u8; 4] = match (iter / 6) % 4 {
                        0 => u32::MAX.to_le_bytes(),
                        1 => (0x7FFF_FFFFu32).to_le_bytes(),
                        2 => (200_000_000u32).to_le_bytes(),
                        _ => 0u32.to_le_bytes(),
                    };
                    let off = if (iter / 6) % 2 == 0 { 8 } else { 12 };
                    mutated[off..off + 4].copy_from_slice(&spoof);
                }
            }
            3 => {
                let magics: [&[u8]; 3] = [b"VMT\x04", b"VMTD\x01LE\0", b"VMTD\x02ZL\0"];
                let m = magics[rng.gen_range(magics.len())];
                let n = m.len().min(mutated.len());
                mutated[..n].copy_from_slice(&m[..n]);
            }
            4 => {
                let len = iter % 65;
                mutated.clear();
                for _ in 0..len {
                    mutated.push((rng.next() & 0xFF) as u8);
                }
            }
            _ => {
                let extra = 1 + (iter % 37);
                for _ in 0..extra {
                    mutated.push((rng.next() & 0xFF) as u8);
                }
            }
        }

        let _ = decode_vmt_to_arena_and_tape(&mutated, &mut scratch_tape);
        let _ = BorrowedTape::open(&mutated);
        let _ = decode_direct_zlib(&mutated);
        let _ = decode_direct_any(&mutated);
    }
}
