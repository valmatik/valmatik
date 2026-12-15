# ValMatik X-Ray

The Community Edition repository owns the Rust inspector, shared document model, UI manifest, offline template and browser source. The static site lives separately. The default site is the sibling directory `valmatik-site`. Set `SITE_DIR` to another prepared site directory if needed. It must contain the ValMatik landing page, base CSS, Netlify configuration, samples and the eight existing packs. The build does not publish or copy any commercial pack into the public repository.

## Rebuild and verify

Use Node 24, Python 3.11+ and stable Rust with the wasm32-unknown-unknown target. From this directory run

```sh
npm ci
npm run build
npm test
npx playwright install chromium
npm run test:browser
npm run preview
```

The preview listens on loopback port 5178 by default. The browser test starts a separate ephemeral loopback server with the site's CSP and generates its own CLI HTML, VMT and standalone WASM files under Cargo's target directory. Set `CHROME_PATH` to select an installed Chromium binary. To include local hybrid PDF, XMLDSig and CMS samples, install the optional Python test packages `pymupdf cryptography lxml`, then run `python test/envelopes.py ../../valmatik-site` before the browser suite. The temporary signing key is never written to disk.

Run `cargo test --locked --release` from the repository root for native regression tests. `python tools/protocol_check.py target/release/valmatik` exercises the CLI, LSP, prover and anonymizer. On Windows use the executable's .exe suffix and Python UTF-8 mode.

## Data flow

Every edit, file open and pack switch invalidates report state synchronously. Only the most recent revision may commit a result. A separate batch generation cancels obsolete work. Files stay in the browser, with a limit of 50 files per batch and 16 MiB per file. Original data and edited copies are held in memory. Closing the page discards them.

The Rust inspector returns the profile evidence, extracted source and a compact projection of parsed nodes. A row contains local name, parent node index, UTF-8 text offset, byte length, scheme ID and currency ID. The projection stops at 50,000 nodes or approximately 8 MiB. Validation still processes the entire document. The shared model translates byte offsets into UTF-16 editor positions and groups mapped fields by party, taxes, totals and line. Numeric corrections require a matching diagnostic value span and explicit safe policy. Amount differences use scaled integers.

## Adding a pack

The sidecar is `crates/valmatik/src/ui_manifest.json` and is copied to `/packs/ui_manifest.json`. Supply a same-origin `/packs/<packId>.vmpack` and a corresponding entry. IDs use letters, digits, underscores and hyphens. Browser mappings can be extended by deploying the updated sidecar with the pack. Rebuild the CLI for a new embedded manifest.

- Set displayName, specVersion, effectiveFrom, supportedSyntaxes, documentTypes and detect. Unknown dates stay null. effectiveUntil and supersededFrom are optional ISO dates.
- detect uses rootElements, namespaces and customizationIdPatterns. Profile patterns match literal substrings. The XML inspector distinguishes UBL, CII, KSeF and FatturaPA. Generic XML roots can be mapped using the xml syntax. PDF and VMT retain the inner syntax.
- fieldMappings accepts an absolute local-name path or a suffix beginning with two slashes. Namespace prefixes are stripped from mapping paths. Arrays supply alternatives. Arbitrary XPath expressions are unsupported. The lineContainers array identifies repeated rows.
- humanRules accepts localized strings with {found}, {expected} and {currency} placeholders, or a template key in xray_i18n.json. The optional quickFix entry uses type replace_target_with_expected, safe true and a canonical field target.
- Strict mode is the default. Profile mode applies declared severity changes only to matching Schematron findings. Raw severity, verdict, summary and policy attribution remain available in the exported report. SARIF carries the selected effective level. The offline CLI report remains read-only and strict.

The German policy tables follow the eight [KoSIT scenarios](https://github.com/itplr-kosit/validator-configuration-xrechnung/blob/v2026-08-31/scenarios.xml) and [profile identifiers](https://github.com/itplr-kosit/validator-configuration-xrechnung/blob/v2026-08-31/build.xml). The local packs contain CEN 1.3.17. The referenced configuration uses 1.3.16. Applying its severity table does not establish full KoSIT equivalence.

The Peppol 3.0 bundle includes the repository's 2026-05 file, whose embedded header identifies 3.0.20. Its R052 severity is consistent with the older rules. The manifest follows the [published release dates](https://docs.peppol.eu/poacc/billing/3.0/release-notes/) and marks the older configuration. No bundle was replaced.

## Interpretation limits

A recognized document may have no matching rules. In this case the UI offers syntax inspection and labels the scope in exports. KSeF, FatturaPA, UBL-TR, ZATCA, lifecycle and reporting views do not supply missing national validators. Rule text without a translation falls back to the pack message.

The PDF viewer renders up to 50 pages locally. It displays XMP declarations, attachment metadata and the engine's container checks. Complete PDF/A conformance and visual reconciliation are outside these checks. visualMismatch remains null. A corrected hybrid or signed document downloads as an XML copy. The original PDF or signature is never regenerated.

The envelope inspector checks supported embedded CMS signatures and local enveloped XMLDSig references, displays certificate metadata and decodes ZATCA TLV tags. It does not fetch remote references, evaluate certificate trust, check revocation or verify a previous invoice hash chain. Unsupported signature transforms remain unverified. The UI blocks automatic fixes on signed sources.


## Website, search and contact

[ValMatik](https://valmatik.com/) and the [validation guide](https://valmatik.com/docs/) are static HTML. Edit site.html and guide.html here. The build replaces both pages in the prepared site directory and renders the pack list from the shared manifest. Keep pack labels and versions in sync with deployed bundles.

seo.js builds page-specific canonical URLs, description and social metadata, JSON-LD, robots.txt and sitemap.xml. Keep the sitemap limited to public canonical pages. Use ordinary links for sections. llms.txt is a short optional directory of primary sources. Keep important answers and limitations in the public HTML. See [Google Search guidance for AI features](https://developers.google.com/search/docs/appearance/ai-features) and [sitemap guidance](https://developers.google.com/search/docs/crawling-indexing/sitemaps/build-sitemap).

Publish the prepared static directory with web/netlify/functions as the functions directory. Configure RESEND_API_KEY and CONTACT_TO in Netlify's production Functions environment. Use a sending-only key for valmatik.com. Keep secrets out of the static directory and source control. The contact form posts name, email and message to /api/contact. The function uses a fixed recipient and uses the visitor's email only as a reply address and in the message body. Local preview serves static files only. The unit test mocks Resend.

After publishing, verify the www redirect, both canonical URLs, the [sitemap](https://valmatik.com/sitemap.xml) and the film. In Search Console, check the domain property for sitemap processing and inspect the home page and guide after crawling.
