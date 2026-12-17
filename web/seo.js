const base = "https://valmatik.com/";
const git = "https://github.com/valmatik/valmatik";
const org = {
  "@type": "Organization",
  "@id": base + "#organization",
  name: "ValMatik",
  url: base,
  logo: base + "assets/logo-light.svg",
  sameAs: ["https://github.com/valmatik"],
};
const site = {
  "@type": "WebSite",
  "@id": base + "#website",
  name: "ValMatik",
  url: base,
  publisher: { "@id": org["@id"] },
};
const esc = (s) =>
  String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

export function seo(docs = false) {
  const url = docs ? base + "docs/" : base;
  const title = docs
    ? "E-invoice validation guide for UBL and CII | ValMatik"
    : "ValMatik — Zero-dependency Rust & WASM e-invoice validator (EN 16931 / Peppol)";
  const description = docs
    ? "Choose a rule pack, diagnose BR-CO-10 errors and run ValMatik X-Ray offline. See coverage for Peppol, XRechnung, EN 16931 and UAE PINT-AE."
    : "Validate UBL and CII invoices locally with ValMatik. Check EN 16931, Peppol and XRechnung rules in your browser or Rust CLI without uploading invoices.";
  const image = base + "assets/social-preview-1280x640.png?v=3";
  const entities = docs
    ? [
        {
          "@type": "TechArticle",
          headline: title,
          url,
          description,
          author: { "@id": org["@id"] },
          isPartOf: { "@id": site["@id"] },
        },
      ]
    : [
        {
          "@type": "SoftwareSourceCode",
          name: "ValMatik",
          softwareVersion: "1.1.1",
          url: base,
          codeRepository: git,
          programmingLanguage: "Rust",
          description,
          license: git + "/blob/main/LICENSE",
        },
        {
          "@type": "VideoObject",
          name: "Introducing ValMatik 1.1",
          description:
            "See how invoices stay on your own systems, how X-Ray explains an incorrect subtotal and why two GST checks were skipped in PINT-SG.",
          thumbnailUrl: base + "assets/video-poster.jpg?v=11",
          contentUrl: base + "assets/introducing-valmatik-1080p.mp4?v=11",
          uploadDate: "2026-12-16",
          duration: "PT1M30S",
        },
      ];
  return [
    "<title>" + esc(title) + "</title>",
    '<meta name="description" content="' + esc(description) + '">',
    '<link rel="canonical" href="' + esc(url) + '">',
    ...Object.entries({
      title,
      description,
      url,
      image,
      type: docs ? "article" : "website",
      site_name: "ValMatik",
    }).map(([k, v]) => '<meta property="og:' + k + '" content="' + esc(v) + '">'),
    ...Object.entries({
      title,
      description,
      image,
      card: "summary_large_image",
    }).map(([k, v]) => '<meta name="twitter:' + k + '" content="' + esc(v) + '">'),
    '<script type="application/ld+json">' +
      JSON.stringify({
        "@context": "https://schema.org",
        "@graph": [org, site, ...entities],
      }) +
      "</script>",
  ].join("\n  ");
}
export function versionAssets(html, revisions) {
  return html.replace(/\/assets\/([a-zA-Z0-9._-]+\.(?:css|js)|saxon-benchmark-(?:dark|light)\.svg)(?:\?v=[\w.-]+)?(?=")/g, (match, file) => {
    const rev = revisions[file];
    if (!rev) return match;
    if (!/^[a-f0-9]{16}$/.test(rev)) throw Error("Invalid SHA-256 revision for " + file);
    return "/assets/" + file + "?v=" + rev;
  });
}

export function versionLauncher(html, revision) {
  const launcher = /\/assets\/playground\.js(?:\?v=[\w.-]+)?(?=")/g;
  if (!/^[a-f0-9]{16}$/.test(revision) || html.match(launcher)?.length !== 1)
    throw Error("Expected one playground launcher and its SHA-256 revision");
  return html.replace(launcher, "/assets/playground.js?v=" + revision);
}

export function publish(read, write, catalog, revisions) {
  const revMap = typeof revisions === "string" ? { "playground.js": revisions } : revisions;
  const launcherRev = revMap["playground.js"];
  write(
    "index.html",
    versionAssets(versionLauncher(read("site.html"), launcherRev), revMap)
      .replace("<!-- seo -->", seo())
      .replace("<!-- workbench -->", () => read("workbench.html").trim())
      .replace("  <!-- contact -->", () => read("contact.html").trimEnd()),
  );
  const packs = catalog.packs
    .map(
      (p) =>
        "<li><strong>" +
        p.displayName +
        "</strong> · " +
        p.specVersion +
        "</li>",
    )
    .join("\n");
  write(
    "docs/index.html",
    versionAssets(read("guide.html"), revMap)
      .replace("<!-- seo -->", seo(true))
      .replace("<!-- packs -->", packs),
  );
  write(
    "robots.txt",
    "User-agent: *\nAllow: /\nDisallow: /api/\nSitemap: " +
      base +
      "sitemap.xml\n",
  );
  write(
    "sitemap.xml",
    '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">' +
      [base, base + "docs/", base + "proofs/"]
        .map((url) => "<url><loc>" + url + "</loc></url>")
        .join("") +
      "</urlset>\n",
  );
  write("llms.txt", read("llms.txt"));
}
