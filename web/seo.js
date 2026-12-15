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
export function seo(docs = false) {
  const url = docs ? base + "docs/" : base;
  const title = docs
    ? "E-invoice validation guide for UBL and CII | ValMatik"
    : "ValMatik | EN 16931 and Peppol e-invoice validator";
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
          url: base,
          codeRepository: git,
          programmingLanguage: "Rust",
          description,
          license: git + "/blob/main/LICENSE",
        },
        {
          "@type": "VideoObject",
          name: "Introducing ValMatik 1.0",
          description:
            "Trace a €50 discrepancy to XML line 79 with X-Ray, compare benchmark results and see which checks were skipped in official Schematron files.",
          thumbnailUrl: base + "assets/video-poster.jpg?v=3",
          contentUrl: base + "assets/introducing-valmatik-1080p.mp4?v=3",
          uploadDate: "2026-12-15",
          duration: "PT1M",
        },
      ];
  return [
    "<title>" + title + "</title>",
    '<meta name="description" content="' + description + '">',
    '<link rel="canonical" href="' + url + '">',
    ...Object.entries({
      title,
      description,
      url,
      image,
      type: docs ? "article" : "website",
      site_name: "ValMatik",
    }).map(([k, v]) => '<meta property="og:' + k + '" content="' + v + '">'),
    ...Object.entries({
      title,
      description,
      image,
      card: "summary_large_image",
    }).map(([k, v]) => '<meta name="twitter:' + k + '" content="' + v + '">'),
    '<script type="application/ld+json">' +
      JSON.stringify({
        "@context": "https://schema.org",
        "@graph": [org, site, ...entities],
      }) +
      "</script>",
  ].join("\n  ");
}
export function publish(read, write, catalog) {
  write(
    "index.html",
    read("site.html")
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
    read("guide.html")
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
      [base, base + "docs/"]
        .map((url) => "<url><loc>" + url + "</loc></url>")
        .join("") +
      "</urlset>\n",
  );
  write("llms.txt", read("llms.txt"));
}
