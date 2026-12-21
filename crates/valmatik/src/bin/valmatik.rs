//! ============================================================================
//! ValMatik v1.0.0 Community Edition CLI - Created, Architected & Engineered by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================

#![forbid(unsafe_code)]

use std::env;
use std::path::Path;
use std::time::Instant;

use valmatik::{
    CompiledLayer, ENGINE_AUTHOR, ENGINE_VERSION, NumericMode, ValMatikPipeline, active_simd_tier,
    anonymize_invoice_xml, encode_sch_pack, encode_xml_or_json_to_vmt,
    qa_runner::run_profile_with_format, transcode_any_to_json, transcode_any_to_xml,
};

fn input_error(message: impl std::fmt::Display) -> ! {
    eprintln!("{message}");
    std::process::exit(2)
}

fn print_usage() {
    eprintln!(
        "ValMatik v{ver} Community Edition (by {auth}) - Tri-Format (XML / JSON / .vmt) CPU-SIMD Validation Engine\n\
         Created, Architected & Engineered by {auth} (2025-2026)\n\
         Usage:\n\
         \x20 valmatik info\n\
         \x20 valmatik validate [--xpath20-strict] [--label NAME] [--xsd LBL=FILE] [--sch K=LBL=FILE] [--vmql K=LBL=FILE] [--vmpack FILE] <doc.xml|.json|.vmt|.pdf>\n\
         \x20 valmatik xray <file> [--sch FILE] [--xsd FILE] [--format html|pretty|json|sarif|github] [-o FILE]\n\
         \x20 valmatik transcode <input.xml|.json|.vmt> -o <output.vmt|.json|.xml> [--raw-vmt]\n\
         \x20 valmatik prove <file.sch> ... [--cert] [--emit-lean FILE] [--proven-only] [--fail-on-proven] [--track security|spec|all]\n\
         \x20 valmatik anonymize <invoice.xml> [-o <clean_synthetic.xml>] [--seed N]\n\
         \x20 valmatik lsp [--sch FILE] [--xsd FILE]\n\
         \x20 valmatik pack-rules [--sch K=LBL=FILE ...] -o <bundle.vmpack>\n\
         \x20 valmatik transpile-vmql <input.sch> [-o <output.vmql>]\n\
         \x20 valmatik qa-bench|diff [--qa-catalog] [--profile NAME] [--xsd ...] [--sch ...] --tar <profile.tar> --csv <profile.csv> [--limit N]",
        ver = ENGINE_VERSION,
        auth = ENGINE_AUTHOR
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    match args[0].as_str() {
        "--version" | "-V" | "version" => {
            println!(
                "valmatik {} Community Edition (Created, Architected & Engineered by {}, 2025-2026)",
                ENGINE_VERSION, ENGINE_AUTHOR
            );
        }
        "info" => {
            let hw_threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4);
            println!(
                "Engine        : ValMatik v{} Community Edition (Rust 2024) by {}",
                ENGINE_VERSION, ENGINE_AUTHOR
            );
            println!("Author        : {} (Apache-2.0 OR MIT)", ENGINE_AUTHOR);
            println!(
                "Wire Formats  : XML 1.0, RFC 8259 JSON, ValMatik Binary Tape (.vmt / VMT\\x04), Factur-X PDF/A-3 extract"
            );
            println!(
                "Numeric Core  : 128-bit Base-10 VmDecimal + W3C XPath 2.0 Strict Promotion (--xpath20-strict)"
            );
            println!(
                "CPU-SIMD Tier : {} ({} hardware threads)",
                active_simd_tier(),
                hw_threads
            );
            #[cfg(feature = "safe-only")]
            println!("Safety Mode   : 100% Pure Safe Rust (--features safe-only, 0 unsafe blocks)");
        }
        "lsp" => {
            let (p, rest) = parse_pipeline_and_docs(&args[1..]);
            if !rest.is_empty() {
                input_error("Expected pipeline flags for stdio mode")
            }
            valmatik::rpc::run_lsp(&p).unwrap_or_else(|e| input_error(e));
        }
        "xray" | "validate" if args[0] == "xray" || args.iter().any(|a| a == "--format") => {
            let mut fmt = if args[0] == "xray" { "html" } else { "json" };
            let mut out = None;
            let mut rest = vec![];
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--format" => fmt = it.next().unwrap_or_else(|| input_error("Missing format")),
                    "-o" | "--output" => {
                        out = Some(
                            it.next()
                                .unwrap_or_else(|| input_error("Missing output file")),
                        )
                    }
                    _ => rest.push(a.clone()),
                }
            }
            let (p, docs) = parse_pipeline_and_docs(&rest);
            if docs.len() != 1 {
                input_error("Expected one invoice")
            }
            let path = &docs[0];
            let b = std::fs::read(path).unwrap_or_else(|e| input_error(e));
            let inspection = valmatik::xray::inspect(&p, &b).unwrap_or_else(|e| input_error(e));
            let data = inspection
                .render(path, fmt)
                .unwrap_or_else(|e| input_error(e));
            if let Some(dest) = out {
                if Path::new(dest).canonicalize().ok() == Path::new(path).canonicalize().ok() {
                    input_error("Output must differ from the source")
                }
                std::fs::write(dest, data).unwrap_or_else(|e| input_error(e))
            } else {
                println!("{data}")
            }
            if args[0] == "validate" && !inspection.report.is_valid {
                std::process::exit(1)
            }
        }
        "validate" => {
            let (pipe, docs) = parse_pipeline_and_docs(&args[1..]);
            if docs.is_empty() {
                eprintln!("No target document specified.");
                std::process::exit(1);
            }
            for dp in &docs {
                let raw = std::fs::read(dp).expect("Failed reading input file");
                match pipe.validate_bytes(&raw) {
                    Ok(rep) => print!("{}", rep.to_valmatik_json()),
                    Err(e) => {
                        println!(
                            "{{\"isValid\":false,\"error\":\"{}\"}}",
                            e.replace('"', "\\\"")
                        )
                    }
                }
            }
        }
        "transcode" => {
            if args.len() < 4 {
                eprintln!(
                    "Usage: valmatik transcode <input.xml|.json|.vmt> -o <output.vmt|.json|.xml> [--raw-vmt]"
                );
                std::process::exit(1);
            }
            let in_path = &args[1];
            let out_pos = args
                .iter()
                .position(|a| a == "-o")
                .expect("Missing -o <output>");
            let out_path = args.get(out_pos + 1).expect("Missing output filename");
            let raw_vmt = args.iter().any(|a| a == "--raw-vmt");
            let raw_in = std::fs::read(in_path).expect("Failed reading input file");
            let t0 = Instant::now();

            let out_bytes = if out_path.ends_with(".vmt") {
                let (vmt, stats) =
                    encode_xml_or_json_to_vmt(&raw_in, !raw_vmt).expect("VMT encode failed");
                let us = t0.elapsed().as_secs_f64() * 1e6;
                std::fs::write(out_path, &vmt).expect("Failed writing .vmt");
                println!(
                    "{{\"engine\":\"ValMatik v{ENGINE_VERSION} (by Can Matik)\",\"format\":\"VMT\\\\x04\",\"compressed\":{},\
                     \"inputBytes\":{},\"outputBytes\":{},\"compressionRatio\":{:.2},\"nodes\":{},\"attrs\":{},\
                     \"dictEntries\":{},\"elapsedMicros\":{:.2}}}",
                    stats.compressed,
                    stats.input_bytes,
                    stats.vmt_bytes,
                    stats.compression_ratio,
                    stats.node_count,
                    stats.attr_count,
                    stats.dict_entries,
                    us
                );
                return;
            } else if out_path.ends_with(".json") {
                transcode_any_to_json(&raw_in).expect("JSON transcode failed")
            } else {
                transcode_any_to_xml(&raw_in).expect("XML transcode failed")
            };
            let us = t0.elapsed().as_secs_f64() * 1e6;
            std::fs::write(out_path, &out_bytes).expect("Failed writing transcoded file");
            println!(
                "{{\"engine\":\"ValMatik v{ENGINE_VERSION} (by Can Matik)\",\"inputBytes\":{},\"outputBytes\":{},\"elapsedMicros\":{:.2}}}",
                raw_in.len(),
                out_bytes.len(),
                us
            );
        }
        "anonymize" => {
            if args.len() < 2 {
                eprintln!(
                    "Usage: valmatik anonymize <invoice.xml> [-o <clean_synthetic.xml>] [--seed N]"
                );
                std::process::exit(1);
            }
            let raw = std::fs::read(&args[1]).expect("Failed reading XML");
            let seed: u64 = args
                .windows(2)
                .find(|w| w[0] == "--seed")
                .and_then(|w| w[1].parse().ok())
                .unwrap_or(0xCA4_4A71C_2026);
            let t0 = Instant::now();
            let rep = anonymize_invoice_xml(&raw, seed).expect("Anonymization failed");
            let us = t0.elapsed().as_secs_f64() * 1e6;
            if let Some(pos) = args.iter().position(|a| a == "-o") {
                if let Some(out_p) = args.get(pos + 1) {
                    std::fs::write(out_p, &rep.anonymized_xml)
                        .expect("Failed writing anonymized XML");
                    println!(
                        "{{\"engine\":\"ValMatik Anonymizer v{ENGINE_VERSION} (by Can Matik)\",\"redactedFields\":{},\"bytes\":{},\"elapsedMicros\":{:.2}}}",
                        rep.redacted_fields,
                        rep.anonymized_xml.len(),
                        us
                    );
                    return;
                }
            }
            print!("{}", String::from_utf8_lossy(&rep.anonymized_xml));
        }
        "prove" => {
            if args.len() < 2 {
                eprintln!(
                    "Usage: valmatik prove <file.sch> ... [--cert] [--emit-lean FILE] [--proven-only] [--track security|spec|all]"
                );
                std::process::exit(2)
            }
            use valmatik_rules::{
                analysis::{Certainty, TriageTrack, prove_certificate},
                schematron::json_escape as esc,
            };
            let mut cert_mode = false;
            let mut proven_only = false;
            let mut fail_on_proven = false;
            let mut emit_lean: Option<String> = None;
            let mut track_filter = "all".to_string();
            let mut files: Vec<String> = Vec::new();
            let mut idx = 1;
            while idx < args.len() {
                match args[idx].as_str() {
                    "--cert" => cert_mode = true,
                    "--proven-only" => proven_only = true,
                    "--fail-on-proven" => fail_on_proven = true,
                    "--emit-lean" => {
                        idx += 1;
                        if idx >= args.len() {
                            eprintln!("--emit-lean requires an output path");
                            std::process::exit(2);
                        }
                        emit_lean = Some(args[idx].clone());
                    }
                    "--track" => {
                        idx += 1;
                        if idx >= args.len() {
                            eprintln!("--track requires security|spec|all");
                            std::process::exit(2);
                        }
                        match args[idx].as_str() {
                            "security" | "spec" | "all" => track_filter = args[idx].clone(),
                            bad => {
                                eprintln!("Invalid --track value '{bad}': expected security|spec|all");
                                std::process::exit(2);
                            }
                        }
                    }
                    other => files.push(other.to_string()),
                }
                idx += 1;
            }
            if emit_lean.is_some() && files.len() != 1 {
                eprintln!("--emit-lean requires exactly one input Schematron file");
                std::process::exit(2);
            }
            let mut failed = false;
            for file in &files {
                match CompiledLayer::compile_sch_file(Path::new(file), file, "analysis") {
                    Ok(layer) => {
                        let cert = prove_certificate(&layer, file);
                        if fail_on_proven && cert.has_proven_violations() {
                            failed = true;
                        }
                        if let Some(ref lean_out) = emit_lean {
                            if let Err(e) = std::fs::write(lean_out, cert.to_lean4()) {
                                failed = true;
                                eprintln!("Failed to write Lean 4 certificate {lean_out}: {e}");
                            } else {
                                eprintln!("Wrote Lean 4 soundness certificate -> {lean_out}");
                            }
                        }
                        if cert_mode {
                            println!("{}", cert.to_json());
                        } else {
                            for f in &cert.findings {
                                if proven_only && f.certainty != Certainty::Proven {
                                    continue;
                                }
                                if track_filter == "security"
                                    && f.triage != TriageTrack::SecurityRuntime
                                {
                                    continue;
                                }
                                if track_filter == "spec" && f.triage != TriageTrack::SpecDefect {
                                    continue;
                                }
                                println!(
                                    r#"{{"file":"{}","certainty":"{}","triage":"{}","pattern":{},"rule":{},"kind":"{}","id":"{}","context":"{}","evidence":"{}"}}"#,
                                    esc(file),
                                    f.certainty.as_str(),
                                    f.triage.as_str(),
                                    f.pattern,
                                    f.rule,
                                    f.kind,
                                    esc(&f.id),
                                    esc(&f.context),
                                    esc(&f.evidence)
                                );
                            }
                        }
                        eprintln!(
                            "{file}: {} patterns, {} checks, {} CPU programs, {} findings (verdict: {})",
                            cert.patterns,
                            cert.checks,
                            layer.compiled_test_count(),
                            cert.findings.len(),
                            cert.overall_verdict()
                        );
                    }
                    Err(e) => {
                        failed = true;
                        eprintln!("{file}: ERROR {e}")
                    }
                }
            }
            if failed {
                std::process::exit(2)
            }
        }
        "qa-bench" | "diff" => {
            let mut tar_path: Option<String> = None;
            let mut qa_catalog = false;
            let mut csv_path: Option<String> = None;
            let mut profile_name = String::from("QA-Profile");
            let mut limit: Option<usize> = None;
            let mut pipe_args: Vec<String> = Vec::new();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--qa-catalog" => {
                        qa_catalog = true;
                        i += 1;
                    }
                    "--tar" if i + 1 < args.len() => {
                        tar_path = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--csv" if i + 1 < args.len() => {
                        csv_path = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--profile" if i + 1 < args.len() => {
                        profile_name = args[i + 1].clone();
                        i += 2;
                    }
                    "--limit" if i + 1 < args.len() => {
                        limit = Some(
                            args[i + 1]
                                .parse()
                                .unwrap_or_else(|_| input_error("Invalid --limit")),
                        );
                        i += 2;
                    }
                    other => {
                        pipe_args.push(other.to_string());
                        i += 1;
                    }
                }
            }
            let (pipe, unexpected) = parse_pipeline_and_docs(&pipe_args);
            if !unexpected.is_empty() {
                input_error(format!("Unexpected QA arguments {unexpected:?}"))
            }
            let tp = tar_path.unwrap_or_else(|| input_error("Missing --tar <profile.tar>"));
            let cp = csv_path.unwrap_or_else(|| input_error("Missing --csv <profile.csv>"));
            let tar_bytes = std::fs::read(&tp)
                .unwrap_or_else(|e| input_error(format!("Failed reading TAR: {e}")));
            let csv_text = std::fs::read_to_string(&cp)
                .unwrap_or_else(|e| input_error(format!("Failed reading CSV: {e}")));
            let res = run_profile_with_format(
                &profile_name,
                &pipe,
                &tar_bytes,
                &csv_text,
                limit,
                qa_catalog,
            )
            .unwrap_or_else(|e| {
                eprintln!("QA input: {e}");
                std::process::exit(2)
            });
            let mismatch = args[0] == "diff" && res.exact != res.total_files;
            println!("{}", res.to_json());
            if mismatch {
                std::process::exit(1);
            }
        }
        "pack-rules" => {
            let mut entries = Vec::new();
            let mut out_file = String::from("bundle.vmpack");
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--sch" && i + 1 < args.len() {
                    let (key, lbl, fp) = parse_triple_spec(&args[i + 1]);
                    entries.push((key, lbl, Path::new(&fp).to_owned()));
                    i += 2;
                } else if args[i] == "-o" && i + 1 < args.len() {
                    out_file = args[i + 1].clone();
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if entries.is_empty() {
                eprintln!("Missing --sch");
                std::process::exit(2)
            }
            let packed = encode_sch_pack(&entries).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(2)
            });
            std::fs::write(&out_file, &packed).expect("Failed writing .vmpack");
            println!(
                "{{\"bundle\":\"{}\",\"layers\":{},\"bytes\":{}}}",
                out_file,
                entries.len(),
                packed.len()
            );
        }
        "transpile-vmql" => {
            if args.len() < 2 {
                eprintln!("Usage: valmatik transpile-vmql <input.sch> [-o <output.vmql>]");
                std::process::exit(1);
            }
            let in_path = Path::new(&args[1]);
            let raw = std::fs::read(in_path).expect("Failed reading .sch");
            let ns_pairs = extract_ns_pairs(&String::from_utf8_lossy(&raw));
            let layer = CompiledLayer::compile_sch_file(
                in_path,
                in_path.file_name().unwrap().to_string_lossy(),
                "transpiled",
            )
            .expect("Compile error");
            let vmql = layer.transpile_to_vmql(&ns_pairs);
            if let Some(pos) = args.iter().position(|a| a == "-o") {
                if let Some(op) = args.get(pos + 1) {
                    std::fs::write(op, &vmql).expect("Failed writing .vmql");
                    eprintln!(
                        "Transpiled {} patterns -> '{}' ({} B)",
                        layer.patterns.len(),
                        op,
                        vmql.len()
                    );
                    return;
                }
            }
            print!("{}", vmql);
        }
        _ => {
            print_usage();
            std::process::exit(1);
        }
    }
}

fn parse_pipeline_and_docs(args: &[String]) -> (ValMatikPipeline, Vec<String>) {
    let mut label = format!("ValMatik v{ENGINE_VERSION} (by Can Matik)");
    let mut pipe = ValMatikPipeline::new(&label);
    let mut docs = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--xpath20-strict" => {
                pipe.numeric_mode = NumericMode::StrictXPath20;
                i += 1;
            }
            "--exact-decimal" => {
                pipe.numeric_mode = NumericMode::ExactDecimal;
                i += 1;
            }
            "--batch" | "--batch-size" if i + 1 < args.len() => {
                i += 2;
            }
            "--label" if i + 1 < args.len() => {
                label = args[i + 1].clone();
                pipe.ruleset_label = label.clone();
                i += 2;
            }
            "--xsd" if i + 1 < args.len() => {
                let spec = &args[i + 1];
                let (lbl, fp) = spec
                    .split_once('=')
                    .unwrap_or(("W3C XSD 1.0", spec.as_str()));
                pipe.add_xsd_file(Path::new(fp), lbl)
                    .unwrap_or_else(|e| input_error(format!("XSD compile error: {e}")));
                i += 2;
            }
            "--sch" if i + 1 < args.len() => {
                let (k, lbl, fp) = parse_triple_spec(&args[i + 1]);
                pipe.add_sch_file(Path::new(&fp), lbl, k)
                    .unwrap_or_else(|e| input_error(format!("Schematron compile error: {e}")));
                i += 2;
            }
            "--vmql" if i + 1 < args.len() => {
                let (k, lbl, fp) = parse_triple_spec(&args[i + 1]);
                let dsl = std::fs::read_to_string(&fp)
                    .unwrap_or_else(|e| input_error(format!("Failed reading .vmql: {e}")));
                pipe.add_vmql_str(&dsl, lbl, k)
                    .unwrap_or_else(|e| input_error(format!("VM-QL compile error: {e}")));
                i += 2;
            }
            "--vmpack" if i + 1 < args.len() => {
                let bytes = std::fs::read(&args[i + 1])
                    .unwrap_or_else(|e| input_error(format!("Failed reading .vmpack: {e}")));
                pipe.add_vmpack_bytes(&bytes)
                    .unwrap_or_else(|e| input_error(format!(".vmpack decode error: {e}")));
                i += 2;
            }
            other => {
                docs.push(other.to_string());
                i += 1;
            }
        }
    }
    (pipe, docs)
}

fn parse_triple_spec(spec: &str) -> (String, String, String) {
    let parts: Vec<&str> = spec.splitn(3, '=').collect();
    match parts.len() {
        3 => (parts[0].into(), parts[1].into(), parts[2].into()),
        2 => (parts[0].into(), parts[0].to_uppercase(), parts[1].into()),
        _ => ("rules".into(), "Schematron".into(), spec.into()),
    }
}

fn extract_ns_pairs(raw_str: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in raw_str.lines() {
        let t = line.trim();
        if (t.starts_with("<ns ") || t.contains(":ns "))
            && t.contains("prefix=")
            && t.contains("uri=")
        {
            if let (Some(p), Some(u)) = (extract_xml_attr(t, "prefix"), extract_xml_attr(t, "uri"))
            {
                out.push((p, u));
            }
        }
    }
    out
}

fn extract_xml_attr(line: &str, name: &str) -> Option<String> {
    let pat = format!("{}=\"", name);
    let idx = line.find(&pat)?;
    let rest = &line[idx + pat.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}
