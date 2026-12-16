// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
import fs from "node:fs";
import { createRequire } from "node:module";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";

const require = createRequire(import.meta.url);

function ranks(n) {
  return [50, 95, 99].map(p => Math.ceil(n * p / 100) - 1);
}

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

function runBatch(S, platform, styles, docs, counterBuf, minimum, deadline, record) {
  const counter = new Int32Array(counterBuf);
  const times = [];
  let sink = 0;
  while (true) {
    // Close the queue only at a corpus boundary. Workers can start the next
    // pass without waiting for the slowest invoice in the previous one.
    const idx = Atomics.load(counter, 0);
    if (idx >= minimum && idx % docs.length === 0 && process.hrtime.bigint() >= deadline) break;
    if (Atomics.compareExchange(counter, 0, idx, idx + 1) !== idx) continue;
    const t0 = record ? process.hrtime.bigint() : 0n;
    sink += validateOne(S, platform, styles, docs[idx % docs.length]).length;
    if (record) times.push(Number(process.hrtime.bigint() - t0));
  }
  return { times, sink };
}

if (!isMainThread) {
  const { pkgPath, sefPaths, docs } = workerData;
  const { S, platform } = loadEngine(pkgPath);
  const styles = sefPaths.map((p) => JSON.parse(fs.readFileSync(p, "utf8")));
  parentPort.postMessage({ type: "ready" });
  parentPort.on("message", ({ type, counterBuf, minimum, deadline, record }) => {
    if (type === "stop") {
      process.exit(0);
    }
    const { times, sink } = runBatch(S, platform, styles, docs, counterBuf, minimum, deadline, record);
    parentPort.postMessage({ type: "done", times, sink });
  });
} else {
  const args = process.argv.slice(2);
  if (args[0] === "--ranks") {
    for (const n of args.slice(1)) console.log(JSON.stringify(ranks(Number(n))));
    process.exit(0);
  }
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

  if (![workers, warmupPasses, timedPasses].every(n => Number.isSafeInteger(n) && n > 0))
    throw new Error("Expected positive counts");
  const loadStart = process.hrtime.bigint();
  const { S, platform } = loadEngine(pkgPath);
  const styles = sefPaths.map((p) => JSON.parse(fs.readFileSync(p, "utf8")));
  const loadMs = Number(process.hrtime.bigint() - loadStart) / 1e6;

  const docPaths = fs
    .readFileSync(manifestPath, "utf8")
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  const docs = docPaths.map((p) => fs.readFileSync(p, "utf8"));
  const corpusBytes = docPaths.reduce((acc, p) => acc + fs.statSync(p).size, 0);
  const nDocs = docs.length;

  if (!nDocs) throw new Error("Empty manifest");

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
      Array.from({ length: workers - 1 }, () =>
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

  // Main is worker zero: it performs parity and takes jobs from the same queue.
  // N workers therefore load exactly N copies of SaxonJS and the SEFs.
  async function runWorkers(minimum, deadline, record) {
    const counterBuf = new SharedArrayBuffer(4);
    const jobs = pool.map(w => new Promise((resolve, reject) => {
      const onError = err => { w.off("message", onMessage); reject(err); };
      const onMessage = msg => { w.off("error", onError); resolve(msg); };
      w.once("message", onMessage);
      w.once("error", onError);
      w.postMessage({ type: "run", counterBuf, minimum, deadline, record });
    }));
    const local = runBatch(S, platform, styles, docs, counterBuf, minimum, deadline, record);
    const results = [local, ...(await Promise.all(jobs))];
    const total = Atomics.load(new Int32Array(counterBuf), 0);
    if (total < minimum || total % nDocs || results.reduce((sum, r) => sum + r.sink, 0) !== total * styles.length)
      throw new Error("Incomplete transform batch");
    return {total, times: results.flatMap(r => r.times)};
  }

  let times, warmupRuns, warmupSec, wallSec;
  try {
    const warmStart = process.hrtime.bigint();
    const warm = await runWorkers(warmupPasses * nDocs, warmStart + 3_000_000_000n, false);
    warmupRuns = warm.total;
    warmupSec = Number(process.hrtime.bigint() - warmStart) / 1e9;
    const wallStart = process.hrtime.bigint();
    const timed = await runWorkers(timedPasses * nDocs, wallStart + 5_000_000_000n, true);
    wallSec = Number(process.hrtime.bigint() - wallStart) / 1e9;
    times = timed.times;
    if (times.length !== timed.total) throw new Error("Incomplete latency samples");
  } finally {
    await Promise.all(pool.map(w => w.terminate()));
  }
  const timedTotal = times.length;
  times.sort((a, b) => a - b);
  const [p50, p95, p99] = ranks(times.length).map(i => times[i] / 1e6);
  const docsS = timedTotal / wallSec;
  const mibS = ((timedTotal / nDocs) * corpusBytes) / 1048576 / wallSec;
  console.log(
    JSON.stringify({
      docs: nDocs,
      timed_runs: timedTotal,
      threads: workers,
      engine_sef_load_ms: Number(loadMs.toFixed(2)),
      warmup_s: warmupSec,
      warmup_runs: warmupRuns,
      p50_ms: Number(p50.toFixed(3)),
      p95_ms: Number(p95.toFixed(3)),
      p99_ms: Number(p99.toFixed(3)),
      docs_s: Number(docsS.toFixed(2)),
      mib_s: Number(mibS.toFixed(3)),
      wall_s: wallSec,
    }),
  );
}
