// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
import fs from "node:fs";
import { createRequire } from "node:module";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";

const require = createRequire(import.meta.url);

function loadEngine(pkgPath) {
  const S = require(pkgPath);
  const platform = typeof S.getPlatform === "function" ? S.getPlatform() : S.internals.getPlatform();
  return { S, platform };
}

function validateOne(S, platform, styles, xmlStr) {
  const doc = platform.parseXmlFromString(xmlStr);
  return styles.map(
    (stylesheetInternal) =>
      S.transform({ stylesheetInternal, sourceNode: doc, destination: "document" }, "sync")
        .principalResult,
  );
}

if (!isMainThread) {
  const { pkgPath, sefPaths, docs } = workerData;
  const { S, platform } = loadEngine(pkgPath);
  const styles = sefPaths.map((p) => JSON.parse(fs.readFileSync(p, "utf8")));
  const nDocs = docs.length;
  parentPort.postMessage({ type: "ready" });
  parentPort.on("message", ({ type, counterBuf, total, record }) => {
    if (type === "stop") {
      process.exit(0);
    }
    const counter = new Int32Array(counterBuf);
    const times = [];
    let sink = 0;
    while (true) {
      const idx = Atomics.add(counter, 0, 1);
      if (idx >= total) break;
      const t0 = record ? process.hrtime.bigint() : 0n;
      sink += validateOne(S, platform, styles, docs[idx % nDocs]).length;
      if (record) times.push(Number(process.hrtime.bigint() - t0));
    }
    parentPort.postMessage({ type: "done", times, sink });
  });
} else {
  const args = process.argv.slice(2);
  if (args.length < 7) {
    console.error(
      "Usage: node bench_multi.mjs <pkg_path> <manifest_txt> <workers> <warmup_passes> <timed_passes> <tsv_out> <sef1> [sef2 ...]",
    );
    process.exit(2);
  }
  const [pkgPath, manifestPath, workersStr, warmupStr, timedStr, tsvOut, ...sefPaths] = args;
  const workers = Number(workersStr);
  const warmupPasses = Number(warmupStr);
  const timedPasses = Number(timedStr);

  const compileStart = process.hrtime.bigint();
  const { S, platform } = loadEngine(pkgPath);
  const styles = sefPaths.map((p) => JSON.parse(fs.readFileSync(p, "utf8")));
  const compileMs = Number(process.hrtime.bigint() - compileStart) / 1e6;

  const docPaths = fs
    .readFileSync(manifestPath, "utf8")
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  const docs = docPaths.map((p) => fs.readFileSync(p, "utf8"));
  const corpusBytes = docPaths.reduce((acc, p) => acc + fs.statSync(p).size, 0);
  const nDocs = docs.length;

  // 1. Parity audit across all documents
  const tsvRows = [];
  for (let i = 0; i < nDocs; i++) {
    const fatals = new Set();
    const warns = new Set();
    const infos = new Set();
    for (const res of validateOne(S, platform, styles, docs[i])) {
      const nodes = S.XPath.evaluate(
        "//*[local-name()='failed-assert' or local-name()='successful-report']",
        res,
        { resultForm: "array" },
      );
      for (const n of nodes) {
        const flag = (
          n.getAttribute("severity") ||
          n.getAttribute("flag") ||
          n.getAttribute("role") ||
          "fatal"
        ).toLowerCase();
        const id = n.getAttribute("id") || "(anonymous)";
        if (flag.includes("warn")) warns.add(id);
        else if (flag.includes("info")) infos.add(id);
        else fatals.add(id);
      }
    }
    tsvRows.push(
      [
        i,
        fatals.size ? "FAIL" : "PASS",
        [...fatals].sort().join(" | "),
        [...warns].sort().join(" | "),
        [...infos].sort().join(" | "),
      ].join("\t"),
    );
  }
  fs.writeFileSync(tsvOut, tsvRows.join("\n") + "\n", "utf8");

  // Persistent warm worker pool so worker spawn / require() / SEF JSON parse are excluded from wall time
  const pool = [];
  if (workers > 1) {
    await Promise.all(
      Array.from({ length: workers }, () =>
        new Promise((resolve, reject) => {
          const w = new Worker(new URL(import.meta.url), {
            workerData: { pkgPath, sefPaths, docs },
          });
          w.once("message", (msg) => {
            if (msg.type === "ready") resolve();
          });
          w.on("error", reject);
          pool.push(w);
        }),
      ),
    );
  }

  async function runWorkers(total, record) {
    if (workers <= 1) {
      const times = [];
      let sink = 0;
      for (let i = 0; i < total; i++) {
        const t0 = record ? process.hrtime.bigint() : 0n;
        sink += validateOne(S, platform, styles, docs[i % nDocs]).length;
        if (record) times.push(Number(process.hrtime.bigint() - t0));
      }
      return { times, sink };
    }
    const counterBuf = new SharedArrayBuffer(4);
    const jobs = pool.map(
      (w) =>
        new Promise((resolve, reject) => {
          w.once("message", resolve);
          w.once("error", reject);
          w.postMessage({ type: "run", counterBuf, total, record });
        }),
    );
    const results = await Promise.all(jobs);
    const times = [];
    let sink = 0;
    for (const r of results) {
      sink += r.sink;
      for (const t of r.times) times.push(t);
    }
    return { times, sink };
  }

  if (warmupPasses > 0) {
    await runWorkers(warmupPasses * nDocs, false);
  }
  const timedTotal = timedPasses * nDocs;
  const wallStart = process.hrtime.bigint();
  const { times } = await runWorkers(timedTotal, true);
  const wallSec = Number(process.hrtime.bigint() - wallStart) / 1e9;
  for (const w of pool) {
    w.terminate();
  }
  times.sort((a, b) => a - b);
  const p50 = times[Math.floor(times.length / 2) - 1] / 1e6;
  const p95 = times[Math.max(0, Math.floor((times.length * 95) / 100) - 1)] / 1e6;
  const p99 = times[Math.max(0, Math.floor((times.length * 99) / 100) - 1)] / 1e6;
  const docsS = timedTotal / wallSec;
  const mibS = (timedPasses * corpusBytes) / 1048576 / wallSec;
  console.log(
    JSON.stringify({
      docs: nDocs,
      timed_runs: timedTotal,
      threads: workers,
      compile_ms: Number(compileMs.toFixed(2)),
      p50_ms: Number(p50.toFixed(3)),
      p95_ms: Number(p95.toFixed(3)),
      p99_ms: Number(p99.toFixed(3)),
      docs_s: Number(docsS.toFixed(2)),
      mib_s: Number(mibS.toFixed(3)),
      wall_s: Number(wallSec.toFixed(4)),
    }),
  );
}
