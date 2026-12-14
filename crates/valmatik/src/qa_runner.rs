//! ============================================================================
//! ValMatik v1.0.0 Community Edition - Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! `qa_runner.rs` - Zero-Dependency POSIX TAR + CSV Differential Conformance
//! & Multi-Core Throughput Benchmark Runner (`valmatik qa-bench` / `valmatik diff`).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Instant;
use valmatik_rules::schematron::json_escape;
use valmatik_tape::vmt_wire::encode_xml_or_json_to_vmt;

use crate::{ValMatikPipeline, parallel_map_batch};

#[derive(Debug, Clone)]
pub struct QaProfileResult {
    pub profile: String,
    pub exact: usize,
    pub errors_exact: usize,
    pub warnings_exact: usize,
    pub matrix: BTreeMap<(String, String), [usize; 3]>,
    pub groups: BTreeMap<String, [usize; 2]>,
    pub total_files: usize,
    pub total_bytes: usize,
    pub elapsed_ms: f64,
    pub avg_us_per_doc: f64,
    pub docs_per_sec: f64,
    pub malformed_tested: usize,
    pub malformed_rejected: usize,
    pub ok_tested: usize,
    pub ok_passed: usize,
    pub negative_tested: usize,
    pub negative_caught: usize,
    pub panics_or_crashes: usize,
    pub sample_xml_bytes: usize,
    pub sample_vmt_raw_bytes: usize,
    pub sample_vmt_z_bytes: usize,
}

impl QaProfileResult {
    pub fn to_json(&self) -> String {
        let raw_ratio = if self.sample_vmt_raw_bytes > 0 {
            self.sample_xml_bytes as f64 / self.sample_vmt_raw_bytes as f64
        } else {
            1.0
        };
        let z_ratio = if self.sample_vmt_z_bytes > 0 {
            self.sample_xml_bytes as f64 / self.sample_vmt_z_bytes as f64
        } else {
            1.0
        };
        let matrix = self
            .matrix
            .iter()
            .map(|((class, id), [tp, fp, negative])| {
                format!(
                    r#"{{"class":"{}","id":"{}","tp":{},"fp":{},"fn":{}}}"#,
                    class,
                    json_escape(id),
                    tp,
                    fp,
                    negative
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let groups = self
            .groups
            .iter()
            .map(|(name, [total, hits])| {
                format!(
                    r#""{}":{{"total":{},"exact":{}}}"#,
                    json_escape(name),
                    total,
                    hits
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let extra = format!(
            r#""exact":{},"errorsExact":{},"warningsExact":{},"groups":{{{}}},"matrix":[{}]"#,
            self.exact, self.errors_exact, self.warnings_exact, groups, matrix
        );
        format!(
            "{{{},\"profile\":\"{}\",\"totalFiles\":{},\"totalBytes\":{},\"elapsedMs\":{:.2},\
             \"avgMicrosPerDoc\":{:.2},\"docsPerSec\":{:.0},\"malformedTested\":{},\"malformedRejected\":{},\
             \"okTested\":{},\"okPassed\":{},\"negativeTested\":{},\"negativeCaught\":{},\
             \"panics\":{},\"vmtRawRatio\":{:.2},\"vmtCompactRatio\":{:.2}}}",
            extra,
            json_escape(&self.profile),
            self.total_files,
            self.total_bytes,
            self.elapsed_ms,
            self.avg_us_per_doc,
            self.docs_per_sec,
            self.malformed_tested,
            self.malformed_rejected,
            self.ok_tested,
            self.ok_passed,
            self.negative_tested,
            self.negative_caught,
            self.panics_or_crashes,
            raw_ratio,
            z_ratio
        )
    }
}

/// Zero-dependency POSIX USTAR `.tar` reader: extracts `(relative_path, slice)` in O(N) single pass.
pub fn parse_posix_tar<'a>(tar_bytes: &'a [u8]) -> Vec<(String, &'a [u8])> {
    let mut entries = Vec::with_capacity(2600);
    let mut pos = 0usize;
    while pos + 512 <= tar_bytes.len() {
        let hdr = &tar_bytes[pos..pos + 512];
        if hdr.iter().all(|&b| b == 0) {
            break;
        }
        let typeflag = hdr[156];
        let name_end = hdr[0..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name = String::from_utf8_lossy(&hdr[0..name_end]);
        let prefix_end = hdr[345..500].iter().position(|&b| b == 0).unwrap_or(155);
        let prefix = String::from_utf8_lossy(&hdr[345..345 + prefix_end]);

        let full_name = if prefix.is_empty() {
            name.into_owned()
        } else {
            format!("{}/{}", prefix, name)
        };

        let size_raw = String::from_utf8_lossy(&hdr[124..136]);
        let size_clean = size_raw.trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
        let file_size = usize::from_str_radix(size_clean, 8).unwrap_or(0);

        let data_start = pos + 512;
        let data_end = data_start.saturating_add(file_size).min(tar_bytes.len());
        if typeflag == 0 || typeflag == b'0' {
            entries.push((full_name, &tar_bytes[data_start..data_end]));
        }
        let padded = file_size.saturating_add(511) & !511;
        pos = data_start.saturating_add(padded);
    }
    entries
}

pub fn run_qa_profile_tar(
    profile_name: &str,
    pipe: &ValMatikPipeline,
    tar_bytes: &[u8],
    csv_text: &str,
    max_files: Option<usize>,
) -> QaProfileResult {
    try_run_qa_profile_tar(profile_name, pipe, tar_bytes, csv_text, max_files)
        .expect("Invalid QA input")
}

type Ids = BTreeSet<String>;
fn ids(s: &str) -> Ids {
    s.split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn record(line: &str) -> Result<Vec<String>, String> {
    let mut quoted = false;
    let mut field = String::new();
    let mut fields = vec![];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ';' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    if quoted {
        return Err("Unterminated quoted CSV field".into());
    }
    fields.push(field);
    Ok(fields)
}

pub fn try_run_qa_profile_tar(
    profile_name: &str,
    pipe: &ValMatikPipeline,
    tar_bytes: &[u8],
    csv_text: &str,
    max_files: Option<usize>,
) -> Result<QaProfileResult, String> {
    run_profile_with_format(profile_name, pipe, tar_bytes, csv_text, max_files, false)
}

pub fn run_profile_with_format(
    profile_name: &str,
    pipe: &ValMatikPipeline,
    tar_bytes: &[u8],
    csv_text: &str,
    max_files: Option<usize>,
    qa_catalog: bool,
) -> Result<QaProfileResult, String> {
    let tar_entries = parse_posix_tar(tar_bytes);
    let mut expect_map = HashMap::new();
    let mut lines = csv_text.trim_start_matches('\u{feff}').lines();
    let header = record(lines.next().ok_or("Missing CSV header")?)?;
    let col = |name: &str| {
        header
            .iter()
            .position(|s| s == name)
            .ok_or_else(|| format!("Missing {name}"))
    };
    let (file, status, err, info) = (
        col("file")?,
        col("result")?,
        col("error_ids_or_parser_code")?,
        col("warnings_or_info")?,
    );
    let hash = col("sha256").ok();
    for line in lines.filter(|s| !s.is_empty()) {
        let c = record(line)?;
        if c.len() != header.len() || !matches!(c[status].as_str(), "PASS" | "FAIL") {
            return Err(format!("Bad expectation row: {}", c[0]));
        }
        if expect_map
            .insert(
                c[file].clone(),
                (
                    c[status] == "PASS",
                    ids(&c[err]),
                    ids(&c[info]),
                    hash.map(|i| c[i].clone()),
                ),
            )
            .is_some()
        {
            return Err(format!("Duplicate CSV path {}", c[file]));
        }
    }
    let mut selected = vec![];
    let mut expected = vec![];
    for (path, raw) in tar_entries.iter().take(max_files.unwrap_or(usize::MAX)) {
        let rel = if expect_map.contains_key(path) {
            path.as_str()
        } else {
            path.split_once('/').map_or(path.as_str(), |p| p.1)
        };
        let exp = expect_map
            .remove(rel)
            .ok_or_else(|| format!("Unmatched or duplicate TAR path {path}"))?;
        if let Some(digest) = &exp.3 {
            if !sha256_hex(raw).eq_ignore_ascii_case(digest) {
                return Err(format!("SHA256 mismatch {path}"));
            }
        }
        expected.push((rel, exp));
        selected.push((path, raw));
    }
    if selected.is_empty() || (max_files.is_none() && !expect_map.is_empty()) {
        return Err(format!(
            "Incomplete QA input: {} unmatched CSV rows",
            expect_map.len()
        ));
    }
    let total_bytes: usize = selected.iter().map(|(_, b)| b.len()).sum();

    let mut sample_xml_bytes = 0usize;
    let mut sample_vmt_raw_bytes = 0usize;
    let mut sample_vmt_z_bytes = 0usize;
    let mut sampled = 0usize;
    for (name, bytes) in &selected {
        if name.contains("/OK/") && sampled < 10 {
            if let (Ok((v_raw, _)), Ok((v_z, _))) = (
                encode_xml_or_json_to_vmt(bytes, false),
                encode_xml_or_json_to_vmt(bytes, true),
            ) {
                sample_xml_bytes += bytes.len();
                sample_vmt_raw_bytes += v_raw.len();
                sample_vmt_z_bytes += v_z.len();
                sampled += 1;
            }
        }
    }

    let t0 = Instant::now();
    let outcomes = parallel_map_batch(&selected, |(name, raw)| {
        let mut fatal = Ids::new();
        let mut warnings = Ids::new();
        let result = if qa_catalog {
            pipe.validate_xml_qa_catalog(raw, name.split('/').any(|part| part == "XSD"))
        } else {
            pipe.validate_xml_bytes_coded(raw)
        };
        match result {
            Ok(r) => {
                for mut v in r.violations {
                    if v.id.is_empty() {
                        v.id = "(anonymous)".into()
                    }
                    if matches!(v.flag.as_str(), "warning" | "info") {
                        warnings.insert(v.id);
                    } else {
                        fatal.insert(v.id);
                    }
                }
                (r.is_valid, false, fatal, warnings)
            }
            Err((code, _)) => {
                fatal.insert(code.into());
                (false, code != "EVALUATION_ERROR", fatal, warnings)
            }
        }
    });
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut malformed_tested = 0usize;
    let mut malformed_rejected = 0usize;
    let mut ok_tested = 0usize;
    let mut ok_passed = 0usize;
    let mut negative_tested = 0usize;
    let mut negative_caught = 0usize;

    let (mut exact, mut errors_exact, mut warnings_exact) = (0, 0, 0);
    let mut matrix = BTreeMap::new();
    let mut groups = BTreeMap::new();
    for ((rel, (pass, errors, info, _)), (ok, syntax, fatal, warnings)) in
        expected.into_iter().zip(outcomes)
    {
        let group = rel.split('/').next().unwrap_or_default();
        match group {
            "OK" => {
                ok_tested += 1;
                ok_passed += usize::from(ok)
            }
            "MALFORMED" => {
                malformed_tested += 1;
                malformed_rejected += usize::from(syntax)
            }
            _ if !pass => {
                negative_tested += 1;
                negative_caught += usize::from(!ok)
            }
            _ => {}
        }
        let matched = usize::from(pass == ok && errors == fatal && info == warnings);
        exact += matched;
        errors_exact += usize::from(errors == fatal);
        warnings_exact += usize::from(info == warnings);
        let counts = groups.entry(group.to_owned()).or_insert([0; 2]);
        counts[0] += 1;
        counts[1] += matched;
        for (class, want, got) in [
            ("error", &errors, &fatal),
            ("warning_or_info", &info, &warnings),
        ] {
            for id in want.union(got) {
                let idx = if !want.contains(id) {
                    1
                } else if !got.contains(id) {
                    2
                } else {
                    0
                };
                matrix
                    .entry((class.to_string(), id.clone()))
                    .or_insert([0; 3])[idx] += 1;
            }
        }
    }
    let n = selected.len();
    let avg_us = if n > 0 {
        (elapsed_ms * 1000.0) / (n as f64)
    } else {
        0.0
    };
    let dps = if elapsed_ms > 0.0 {
        (n as f64) / (elapsed_ms / 1000.0)
    } else {
        0.0
    };

    Ok(QaProfileResult {
        exact,
        errors_exact,
        warnings_exact,
        matrix,
        groups,
        profile: profile_name.to_string(),
        total_files: n,
        total_bytes,
        elapsed_ms,
        avg_us_per_doc: avg_us,
        docs_per_sec: dps,
        malformed_tested,
        malformed_rejected,
        ok_tested,
        ok_passed,
        negative_tested,
        negative_caught,
        panics_or_crashes: 0,
        sample_xml_bytes,
        sample_vmt_raw_bytes,
        sample_vmt_z_bytes,
    })
}

/// Pure-safe FIPS 180-4 SHA-256 hex digest for QA archive entry verification.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, b) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(out, "{word:08x}");
    }
    out
}

pub(crate) fn label_anonymous(v: &mut crate::RichViolation) {
    if !v.id.is_empty() {
        return;
    }
    let Some((_, rest)) = v.message.split_once('[') else {
        return;
    };
    let Some((label, _)) = rest.split_once(']') else {
        return;
    };
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    if label.is_empty() {
        return;
    }
    let mut test = String::new();
    let mut tail = v.test.as_str();
    while let Some((head, rest)) = tail.split_once('{') {
        test.push_str(head);
        let Some((body, after)) = rest.split_once('}') else {
            test.push('{');
            tail = rest;
            break;
        };
        let numbers = body.split(',').map(str::trim).collect::<Vec<_>>();
        if numbers
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            test.push_str(&numbers.join(" "));
        } else {
            test.push('{');
            test.push_str(body);
            test.push('}');
        }
        tail = after;
    }
    test.push_str(tail);
    v.id = format!("{label}-{:06x}", sha1_prefix(test.as_bytes()));
}

fn sha1_prefix(data: &[u8]) -> u32 {
    let mut bytes = data.to_vec();
    bytes.push(0x80);
    while bytes.len() % 64 != 56 {
        bytes.push(0)
    }
    bytes.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    let mut state = [
        0x67452301u32,
        0xefcdab89,
        0x98badcfe,
        0x10325476,
        0xc3d2e1f0,
    ];
    for block in bytes.chunks_exact(64) {
        let mut words = [0u32; 80];
        for (slot, b) in words.iter_mut().zip(block.chunks_exact(4)) {
            *slot = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..80 {
            words[i] =
                (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1)
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, w) in words.into_iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (c & d) | (b & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }
        for (x, y) in state.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y)
        }
    }
    state[0] >> 8
}

#[cfg(test)]
mod fingerprints {
    #[test]
    fn published_vectors() {
        assert_eq!(super::sha1_prefix(b"abc"), 0xa9993e);
        assert_eq!(
            super::sha1_prefix(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            0x84983e
        );
        assert_eq!(
            super::sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
