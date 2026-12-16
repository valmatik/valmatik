// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
import net.sf.saxon.s9api.*;
import javax.xml.transform.stream.StreamSource;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;

public class BenchMulti {
  static final Processor proc = new Processor(false);
  static XsltExecutable[] styles;
  static boolean useXslt30;

  // Only the CEN SchXslt2 sheet is independent of a global document.
  // Peppol globals depend on each invoice and cannot survive a context change.
  static final ThreadLocal<Xslt30Transformer> cen = ThreadLocal.withInitial(() -> styles[0].load30());
  static final ThreadLocal<DocumentBuilder> builders = ThreadLocal.withInitial(proc::newDocumentBuilder);

  static XdmNode[] validate(byte[] xml) throws Exception {
    DocumentBuilder db = builders.get();
    XdmNode doc = db.build(new StreamSource(new ByteArrayInputStream(xml)));
    XdmNode[] results = new XdmNode[styles.length];
    for (int i = 0; i < styles.length; i++) {
      XdmDestination dest = new XdmDestination();
      if (useXslt30) {
        Xslt30Transformer tr = i == 0 ? cen.get() : styles[i].load30();
        if (i != 0) tr.setGlobalContextItem(doc);
        tr.applyTemplates(doc, dest);
      } else {
        XsltTransformer tr = styles[i].load();
        tr.setInitialContextNode(doc);
        tr.setDestination(dest);
        tr.transform();
      }
      results[i] = dest.getXdmNode();
    }
    return results;
  }

  static int[] ranks(int n) {
    return Arrays.stream(new int[]{50, 95, 99})
        .map(p -> (int) ((n * (long) p + 99) / 100) - 1).toArray();
  }

  public static void main(String[] args) throws Exception {
    if (args.length > 0 && args[0].equals("--ranks")) {
      for (int i = 1; i < args.length; i++)
        System.out.println(Arrays.toString(ranks(Integer.parseInt(args[i]))));
      return;
    }
    if (args.length < 7) {
      System.err.println("Usage: BenchMulti <manifest_txt> <threads> <warmup_passes> <timed_passes> <xslt30|xslt20> <tsv_out> <xsl1> [xsl2 ...]");
      System.exit(2);
    }
    Path manifestPath = Path.of(args[0]);
    int threads = Integer.parseInt(args[1]);
    int warmupPasses = Integer.parseInt(args[2]);
    int timedPasses = Integer.parseInt(args[3]);
    useXslt30 = "xslt30".equals(args[4]);
    Path tsvOut = Path.of(args[5]);

    long compileStart = System.nanoTime();
    XsltCompiler compiler = proc.newXsltCompiler();
    styles = new XsltExecutable[args.length - 6];
    for (int i = 6; i < args.length; i++) {
      styles[i - 6] = compiler.compile(new StreamSource(new File(args[i])));
    }
    double compileMs = (System.nanoTime() - compileStart) / 1e6;

    List<String> lines = Files.readAllLines(manifestPath, StandardCharsets.UTF_8);
    List<byte[]> dataList = new ArrayList<>();
    long corpusBytes = 0;
    for (String l : lines) {
      String trimmed = l.trim();
      if (trimmed.isEmpty()) continue;
      byte[] b = Files.readAllBytes(Path.of(trimmed));
      dataList.add(b);
      corpusBytes += b.length;
    }
    int nDocs = dataList.size();
    if (nDocs == 0 || threads < 1 || warmupPasses < 1 || timedPasses < 1)
      throw new IllegalArgumentException("Empty manifest or non-positive counts");
    if (useXslt30 && (!Path.of(args[6]).getFileName().toString().equals("CEN.sx2.xsl")))
      throw new IllegalArgumentException("Expected the context-independent CEN stylesheet first");
    byte[][] data = dataList.toArray(new byte[0][]);

    // 1. Parity audit across all documents
    XPathExecutable query = proc.newXPathCompiler().compile("//*[local-name()='failed-assert' or local-name()='successful-report']");
    try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(tsvOut, StandardCharsets.UTF_8))) {
      for (int i = 0; i < nDocs; i++) {
        Set<String> fatals = new TreeSet<>(), warns = new TreeSet<>(), infos = new TreeSet<>();
        for (XdmNode node : validate(data[i])) {
          XPathSelector q = query.load();
          q.setContextItem(node);
          for (XdmItem it : q) {
            XdmNode e = (XdmNode) it;
            String sev = e.getAttributeValue(new QName("severity"));
            String flag = sev != null && !sev.isEmpty() ? sev : e.getAttributeValue(new QName("flag"));
            if (flag == null || flag.isEmpty()) flag = e.getAttributeValue(new QName("role"));
            String id = e.getAttributeValue(new QName("id"));
            String rid = (id == null || id.isEmpty()) ? "(anonymous)" : id;
            String low = flag == null ? "fatal" : flag.toLowerCase(Locale.ROOT);
            if (low.contains("warn")) warns.add(rid);
            else if (low.contains("info")) infos.add(rid);
            else fatals.add(rid);
          }
        }
        out.println(i + "\t" + (fatals.isEmpty() ? "PASS" : "FAIL") + "\t" + String.join(" | ", fatals) + "\t" + String.join(" | ", warns) + "\t" + String.join(" | ", infos));
      }
    }

    // 2. Persistent warm pool across warmup and timed passes
    ExecutorService pool = threads > 1 ? Executors.newFixedThreadPool(threads) : null;
    try {
      long start = System.nanoTime();
      int warmupTotal = Math.multiplyExact(warmupPasses, nDocs);
      int warmed = 0;
      do {
        runPool(pool, threads, warmupTotal, nDocs, data, false);
        warmed += warmupTotal;
      } while (System.nanoTime() - start < 3_000_000_000L);
      double warmSec = (System.nanoTime() - start) / 1e9;

      int batch = Math.multiplyExact(timedPasses, nDocs);
      List<long[]> batches = new ArrayList<>();
      long wallStart = System.nanoTime();
      do {
        batches.add(runPool(pool, threads, batch, nDocs, data, true));
      } while (System.nanoTime() - wallStart < 5_000_000_000L);
      double wallSec = (System.nanoTime() - wallStart) / 1e9;
      long[] times = batches.stream().flatMapToLong(Arrays::stream).toArray();
      int timedTotal = times.length;
      Arrays.sort(times);
      int[] indexes = ranks(times.length);
      double p50 = times[indexes[0]] / 1e6;
      double p95 = times[indexes[1]] / 1e6;
      double p99 = times[indexes[2]] / 1e6;
      double docsS = timedTotal / wallSec;
      double mibS = ((double) (timedTotal / nDocs) * corpusBytes / 1048576.0) / wallSec;

      System.out.printf(
          Locale.ROOT,
          "{\"docs\":%d,\"timed_runs\":%d,\"threads\":%d,\"mode\":\"%s\",\"compile_ms\":%.2f,\"p50_ms\":%.3f,\"p95_ms\":%.3f,\"p99_ms\":%.3f,\"docs_s\":%.2f,\"mib_s\":%.3f,\"wall_s\":%.9f,\"warmup_s\":%.9f,\"warmup_runs\":%d}%n",
          nDocs, timedTotal, threads, useXslt30 ? "xslt30" : "xslt20", compileMs, p50, p95, p99, docsS, mibS, wallSec, warmSec, warmed);
    } finally {
      if (pool != null) pool.shutdown();
    }
  }

  static long[] runPool(ExecutorService pool, int threads, int total, int nDocs, byte[][] data, boolean record) throws Exception {
    if (threads <= 1) {
      long[] out = record ? new long[total] : null;
      int sink = 0;
      for (int i = 0; i < total; i++) {
        long t0 = record ? System.nanoTime() : 0;
        sink += validate(data[i % nDocs]).length;
        if (record) out[i] = System.nanoTime() - t0;
      }
      if (sink < 0) System.err.println(sink);
      return out;
    }

    AtomicInteger next = new AtomicInteger(0);
    long[] out = record ? new long[total] : null;
    List<Future<Integer>> futures = new ArrayList<>(threads);
    for (int w = 0; w < threads; w++) {
      futures.add(pool.submit(() -> {
        int sink = 0;
        while (true) {
          int idx = next.getAndIncrement();
          if (idx >= total) break;
          long t0 = record ? System.nanoTime() : 0;
          sink += validate(data[idx % nDocs]).length;
          if (record) out[idx] = System.nanoTime() - t0;
        }
        return sink;
      }));
    }
    int totalSink = 0;
    for (Future<Integer> f : futures) totalSink += f.get();
    if (totalSink < 0) System.err.println(totalSink);
    return out;
  }
}
