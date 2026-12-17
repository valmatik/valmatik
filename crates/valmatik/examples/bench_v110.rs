// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
#![forbid(unsafe_code)]

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Instant,
};
use valmatik::ValMatikPipeline;

fn usage() -> ! {
    eprintln!(
        "Usage: bench_v110 <manifest_txt> <threads> <warmup_passes> <timed_passes> <tsv_out> <sch1> [sch2 ...]"
    );
    std::process::exit(2);
}

fn ranks(n: usize) -> [usize; 3] {
    [50, 95, 99].map(|pct| (n * pct).div_ceil(100).saturating_sub(1))
}

#[cfg(target_os = "linux")]
fn report_peak() -> Result<(), String> {
    let status = fs::read_to_string("/proc/self/status").map_err(|e| e.to_string())?;
    let peak = status.lines().find_map(|s| s.strip_prefix("VmHWM:"))
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse::<u64>().ok()).ok_or("missing VmHWM")?;
    println!("{{\"vmhwm_kib\":{peak}}}");
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(target_os = "linux")]
    if args.first().is_some_and(|arg| arg == "--memory-control") {
        return report_peak();
    }
    if args.first().is_some_and(|arg| arg == "--ranks") {
        for n in &args[1..] {
            println!("{:?}", ranks(n.parse().map_err(|_| "invalid count")?));
        }
        return Ok(());
    }
    if args.len() < 6 {
        usage();
    }
    let manifest_path = PathBuf::from(&args[0]);
    let threads: usize = args[1].parse().map_err(|_| "invalid threads")?;
    let warmup_passes: usize = args[2].parse().map_err(|_| "invalid warmup_passes")?;
    let timed_passes: usize = args[3].parse().map_err(|_| "invalid timed_passes")?;
    let tsv_out = PathBuf::from(&args[4]);
    let sch_files = &args[5..];

    let startup_begin = Instant::now();
    let mut pipe = ValMatikPipeline::new("ValMatik-Bench-v1.1.0");
    for sch in sch_files {
        pipe.add_sch_file(Path::new(sch), sch, sch)?;
    }
    let compile_ms = startup_begin.elapsed().as_secs_f64() * 1000.0;

    let checks: usize = pipe
        .layers
        .iter()
        .flat_map(|l| &l.patterns)
        .flat_map(|p| &p.rules)
        .map(|r| r.checks.len())
        .sum();

    let manifest = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let mut docs: Vec<(String, Vec<u8>)> = Vec::new();
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let bytes = fs::read(trimmed).map_err(|e| format!("{trimmed}: {e}"))?;
        docs.push((trimmed.to_string(), bytes));
    }
    if threads == 0 || timed_passes == 0 || warmup_passes == 0 {
        return Err("expected positive counts".into());
    }
    if docs.is_empty() {
        return Err("empty document manifest".into());
    }
    let n_docs = docs.len();
    let corpus_bytes: usize = docs.iter().map(|(_, b)| b.len()).sum();

    // 1. Parity audit across every document in manifest order
    let mut tsv_lines = Vec::with_capacity(n_docs);
    for (idx, (_, bytes)) in docs.iter().enumerate() {
        let rep = pipe.validate_xml_bytes(bytes)?;
        let mut fatals = BTreeSet::new();
        let mut warnings = BTreeSet::new();
        let mut infos = BTreeSet::new();
        for mut v in rep.violations {
            if v.id.is_empty() {
                v.id = "(anonymous)".into();
            }
            match v.flag.to_ascii_lowercase().as_str() {
                f if f.contains("warn") => {
                    warnings.insert(v.id);
                }
                f if f.contains("info") => {
                    infos.insert(v.id);
                }
                _ => {
                    fatals.insert(v.id);
                }
            }
        }
        let status = if fatals.is_empty() { "PASS" } else { "FAIL" };
        tsv_lines.push(format!(
            "{idx}\t{status}\t{}\t{}\t{}",
            fatals.into_iter().collect::<Vec<_>>().join(" | "),
            warnings.into_iter().collect::<Vec<_>>().join(" | "),
            infos.into_iter().collect::<Vec<_>>().join(" | "),
        ));
    }
    fs::write(&tsv_out, tsv_lines.join("\n") + "\n").map_err(|e| e.to_string())?;

    // 2. Warmup passes
    let warmup_total = warmup_passes * n_docs;
    let warm_begin = Instant::now();
    let mut warmed = 0usize;
    while warm_begin.elapsed().as_secs() < 3 {
        warmed += warmup_total;
        if threads <= 1 {
            for i in 0..warmup_total {
                std::hint::black_box(pipe.validate_xml_bytes(&docs[i % n_docs].1)?);
            }
        } else {
            let next = AtomicUsize::new(0);
            thread::scope(|s| {
                for _ in 0..threads {
                    s.spawn(|| {
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            if i >= warmup_total {
                                break;
                            }
                            std::hint::black_box(
                                pipe.validate_xml_bytes(&docs[i % n_docs].1)
                                    .expect("warmup validation failed"),
                            );
                        }
                    });
                }
            });
        }
    }

    // 3. Timed passes (work-stealing atomic queue across threads)
    let timed_total = timed_passes * n_docs;
    let warm_sec = warm_begin.elapsed().as_secs_f64();
    let mut nanos: Vec<u128> = Vec::with_capacity(timed_total);

    let wall_begin = Instant::now();
    while wall_begin.elapsed().as_secs() < 5 {
        if threads <= 1 {
            for i in 0..timed_total {
                let t0 = Instant::now();
                std::hint::black_box(pipe.validate_xml_bytes(&docs[i % n_docs].1)?);
                nanos.push(t0.elapsed().as_nanos());
            }
        } else {
            let next = AtomicUsize::new(0);
            let parts: Vec<Vec<u128>> = thread::scope(|s| {
                let mut handles = Vec::with_capacity(threads);
                for _ in 0..threads {
                    handles.push(s.spawn(|| {
                        let mut local = Vec::with_capacity(timed_total / threads + 32);
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            if i >= timed_total {
                                break;
                            }
                            let t0 = Instant::now();
                            let res = pipe.validate_xml_bytes(&docs[i % n_docs].1);
                            let dt = t0.elapsed().as_nanos();
                            std::hint::black_box(res.expect("validation failed"));
                            local.push(dt);
                        }
                        local
                    }));
                }
                handles
                    .into_iter()
                    .map(|h| h.join().expect("worker panic"))
                    .collect()
            });
            for part in parts {
                nanos.extend(part);
            }
        }
    }
    let timed_total = nanos.len();
    let total_bytes = (timed_total / n_docs) * corpus_bytes;
    let wall_sec = wall_begin.elapsed().as_secs_f64();
    nanos.sort_unstable();
    let [p50, p95, p99] = ranks(nanos.len()).map(|i| nanos[i] as f64 / 1e6);
    let docs_s = timed_total as f64 / wall_sec;
    #[cfg(target_os = "linux")]
    if std::env::var_os("BENCH_MEMORY_PROBE").is_some() {
        return report_peak();
    }
    let mib_s = (total_bytes as f64 / 1048576.0) / wall_sec;

    println!(
        "{{\"checks\":{checks},\"docs\":{n_docs},\"timed_runs\":{timed_total},\"threads\":{threads},\"compile_ms\":{compile_ms:.2},\"p50_ms\":{p50:.3},\"p95_ms\":{p95:.3},\"p99_ms\":{p99:.3},\"docs_s\":{docs_s:.2},\"mib_s\":{mib_s:.3},\"wall_s\":{wall_sec:.9},\"warmup_s\":{warm_sec:.9},\"warmup_runs\":{warmed}}}"
    );
    Ok(())
}
