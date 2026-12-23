import { publish, versionAssets, versionLauncher } from "./seo.js";
import { createHash } from "node:crypto";
import { mkdirSync, readdirSync } from "node:fs";
import { build } from "esbuild";
import { readFileSync, writeFileSync, copyFileSync, existsSync } from "node:fs";
import { resolve, join, basename } from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
process.chdir(fileURLToPath(new URL(".", import.meta.url)));
const dir = resolve(
  process.argv[2] || process.env.SITE_DIR || "../../valmatik-site",
);
const path = (name) => join(dir, name);
const read = (name) => readFileSync(name, "utf8");
const page = read(path("index.html"));
if (!page.includes('id="playground"') || !page.includes("ValMatik"))
  throw Error("Expected the ValMatik static site directory");
mkdirSync(path("proofs"), { recursive: true });
const proofRevisions = {};
for (const chart of ["kani", "lean"]) {
  for (const suffix of ["-preview.webp", "-verification.webp", "-graph.json"]) {
    const name = chart + suffix;
    const src = "../assets/charts/" + name;
    const bytes = name.endsWith(".json") ? read(src).replace(/\r\n/g, "\n") : readFileSync(src);
    proofRevisions[name] = createHash("sha256").update(bytes).digest("hex").slice(0,16);
    writeFileSync(path("assets/" + name), bytes);
  }
}
for (const file of ["proofs.js", "proofs.css"]) {
  copyFileSync(file, path("assets/" + file));
}
for (const svg of ["saxon-benchmark-dark.svg", "saxon-benchmark-light.svg"]) {
  copyFileSync("../assets/charts/" + svg, path("assets/" + svg));
}
const catalog = JSON.parse(read("../crates/valmatik/src/ui_manifest.json"));
for (const { packId } of catalog.packs) {
  if (!existsSync(path("packs/" + packId + ".vmpack")))
    throw Error("Missing pack " + packId);
}
execFileSync(
  "cargo",
  [
    "rustc",
    "-p",
    "valmatik",
    "--locked",
    "--profile", "browser",
    "--target",
    "wasm32-unknown-unknown",
    "--lib",
    "--no-default-features",
    "--features",
    "safe-only",
    "--",
    "-C",
    "link-arg=--export-all",
  ],
  { cwd: "..", stdio: "inherit" },
);
execFileSync(
  process.platform === "win32" ? "python" : "python3",
  [
    "tools/offline_xray.py",
    "--web",
    "target/wasm32-unknown-unknown/browser/valmatik.wasm",
    path("wasm/valmatik.wasm"),
  ],
  { cwd: "..", stdio: "inherit" },
);
const wasmRevision = createHash("sha256").update(readFileSync(path("wasm/valmatik.wasm"))).digest("hex").slice(0, 16);
// Normalize CRLF -> LF when hashing text assets so Windows and Linux CI compute identical digests.
const hash16 = (file) =>
  createHash("sha256")
    .update(readFileSync(file, "utf8").replace(/\r\n/g, "\n"))
    .digest("hex")
    .slice(0, 16);

// Stage 1: Copy static packs & build worker + CSS first so playground embeds their exact content hashes.
copyFileSync(
  "../crates/valmatik/src/ui_manifest.json",
  path("packs/ui_manifest.json"),
);
copyFileSync(
  "../crates/valmatik/src/bt_registry.json",
  path("packs/bt_registry.json"),
);
const uiManifestRevision = hash16(path("packs/ui_manifest.json"));
const btRegistryRevision = hash16(path("packs/bt_registry.json"));

const workerBuild = await build({
  metafile: true,
  absWorkingDir: process.cwd(),
  entryPoints: { "validator.worker": "./validator.worker.js", workbench: "./workbench.css" },
  define: { __WASM_REVISION__: JSON.stringify(wasmRevision) },
  bundle: true,
  format: "esm",
  target: "es2022",
  splitting: true,
  minify: true,
  outdir: path("assets"),
  chunkNames: "xray-[name]-[hash]",
  legalComments: "inline",
});
const workerRevision = hash16(path("assets/validator.worker.js"));

// Stage 2: Bundle playground launcher & split chunks with exact worker + pack revisions.
const { metafile } = await build({
  metafile: true,
  absWorkingDir: process.cwd(),
  entryPoints: { playground: "./launcher.js" },
  define: {
    __WASM_REVISION__: JSON.stringify(wasmRevision),
    __WORKER_REVISION__: JSON.stringify(workerRevision),
    __BT_REGISTRY_REVISION__: JSON.stringify(btRegistryRevision),
    __UI_MANIFEST_REVISION__: JSON.stringify(uiManifestRevision),
  },
  bundle: true,
  format: "esm",
  target: "es2022",
  splitting: true,
  minify: true,
  outdir: path("assets"),
  chunkNames: "xray-[name]-[hash]",
  legalComments: "inline",
});
// Report compatibility chunks outside the publish directory. Cached launchers still need them.
const assetFiles = readdirSync(path("assets")).filter((file) => /\.(?:css|js)$/.test(file) && !/^xray-.+\.js$/.test(file)).sort();
assetFiles.push("saxon-benchmark-dark.svg", "saxon-benchmark-light.svg");
const assetRevisions = Object.fromEntries(assetFiles.map((file) => [file, hash16(path("assets/" + file))]));
function proofUrls(html) {
  return html.replace(/\/assets\/((?:lean|kani)-(?:preview\.webp|verification\.webp|graph\.json))(?:\?v=[\w-]+)?/g,
    (_,file)=>"/assets/"+file+"?v="+proofRevisions[file]);
}
writeFileSync(path("proofs/index.html"), proofUrls(versionAssets(read("proofs.html"), assetRevisions)));
const launcherRevision = assetRevisions["playground.js"];
const outputs = [
  ...Object.keys(workerBuild.metafile.outputs),
  ...Object.keys(metafile.outputs),
].map((file) => basename(file)).sort();
const retained = readdirSync(path("assets"))
  .filter((file) => /^xray-.+\.js$/.test(file) && !outputs.includes(file))
  .sort();
mkdirSync("../target", { recursive: true });
writeFileSync(
  "../target/xray-assets.json",
  JSON.stringify(
    {
      launcherRevision,
      wasmRevision,
      workerRevision,
      btRegistryRevision,
      uiManifestRevision,
      assetRevisions,
      outputs,
      retained,
    },
    null,
    2,
  ) + "\n",
);
console.log("Retained X-Ray chunks outside this build:", retained);
copyFileSync(
  "node_modules/pdfjs-dist/build/pdf.worker.min.mjs",
  path("assets/pdf.worker.min.mjs"),
);
mkdirSync(path("packs/i18n"), { recursive: true });
for (const loc of ["en", "tr", "de", "fr", "pl", "ar", "es"]) {
  copyFileSync(`i18n/rules.${loc}.json`, path(`packs/i18n/rules.${loc}.json`));
}
copyFileSync("chapters.vtt", path("assets/chapters.vtt"));
mkdirSync(path("docs"), { recursive: true });
if (process.env.SKIP_SEO_PUBLISH !== "1") {
  publish(read, (file, content) => writeFileSync(path(file), proofUrls(content)), catalog, assetRevisions);
} else {
  writeFileSync(path("index.html"), versionAssets(versionLauncher(proofUrls(page), launcherRevision), assetRevisions));
  for (const extra of ["docs/index.html", "404.html"]) {
    if (existsSync(path(extra))) {
      writeFileSync(path(extra), versionAssets(read(path(extra)), assetRevisions));
    }
  }
}
