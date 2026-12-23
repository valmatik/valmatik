import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  canonicalDocumentView,
  detect,
  applyPolicy,
  editValue,
  display,
  difference,
} from '../../crates/valmatik/src/xray_model.mjs';
const base = new URL('../../crates/valmatik/src/', import.meta.url);
const catalog = JSON.parse(readFileSync(new URL('ui_manifest.json', base)));
const pack = (id) => catalog.packs.find((p) => p.packId === id);
const ubl = pack('peppol-bis-3-0');
const profile = {
  root: 'Invoice',
  syntax: 'ubl',
  namespace: ubl.detect.namespaces[0],
  ids: ['urn:peppol:billing:3.1'],
};
test('profile hints, namespace mismatch and credit notes', () => {
  assert.equal(detect(profile, catalog, ubl).suggested, 'peppol-bis-3-1');
  assert.equal(detect({ ...profile, namespace: 'urn:other' }, catalog, ubl).suggested, 'preview');
  assert.equal(detect({ ...profile, root: 'CreditNote' }, catalog, ubl).documentType, 'credit_note');
  assert.equal(detect({ ...profile, ids: ['TEMELFATURA'] }, catalog, ubl).standard, 'UBL-TR');
  assert.equal(
    detect({ ...profile, root: 'ApplicationResponse' }, catalog, ubl).documentType,
    'lifecycle_status',
  );
});
test('KoSIT scenario requires exact profile and root, never downgrades parser errors', () => {
  const policy = pack('germany-xrechnung-ubl').severityPolicy;
  const extension = policy.overrides.find((rule) => rule.reason.includes('Extension'));
  const p = { ...profile, customizationId: extension.profile };
  const report = { isValid: false, errors: { fatal: [{ id: 'BR-CO-16', source: 'Schematron' }] } };
  assert(!applyPolicy(report, policy, 'strict', p).isValid);
  assert(!applyPolicy(report, policy, 'profile', profile).isValid);
  assert(!applyPolicy(report, policy, 'profile', { ...p, root: 'CreditNote' }).isValid);
  const advisory = applyPolicy(report, policy, 'profile', p);
  assert.equal(advisory.errors.info[0].rawSeverity, 'fatal');
  assert.equal(advisory.errors.info[0].effectiveSeverity, 'info');
  assert(advisory.isValid);
  report.errors.fatal[0].source = 'Parser';
  assert(!applyPolicy(report, policy, 'profile', p).isValid);
  const warning = {
    isValid: true,
    errors: { fatal: [], warning: [{ id: 'UBL-CR-646', source: 'Schematron' }] },
  };
  assert(
    !applyPolicy(warning, policy, 'profile', { ...p, customizationId: policy.overrides[0].profile }).isValid,
  );
});
test('manifest adds new syntax fields with byte-exact Unicode edits', () => {
  const source = '<Doc>😀 ğ\n<Due>150.00</Due></Doc>';
  const start = Buffer.from(source).indexOf('150.00');
  const data = {
    sourceKind: 'XML',
    profile: {
      syntax: 'demo',
      ids: [],
      root: 'Doc',
      nodes: [
        ['Doc', 4294967295, 0, 0],
        ['Due', 0, start, 6, '', 'EUR'],
      ],
    },
    report: {
      isValid: false,
      errors: {
        fatal: [
          {
            id: 'R',
            node_id: 1,
            value_span: { byte_start: start, byte_end: start + 6 },
            expectedValue: '100.00',
          },
        ],
      },
    },
  };
  const demo = {
    packId: 'demo',
    fieldMappings: { payableAmount: { demo: '/Doc/a:Due' } },
    humanRules: { R: { quickFix: { safe: true, type: 'replace_target_with_expected' } } },
  };
  const view = canonicalDocumentView(data, source, catalog, demo, 'strict');
  const target = view.equations[0].quickFixTarget;
  assert.equal(target.sourceSpan.line, 2);
  assert.equal(target.sourceSpan.lsp_utf16_col, 6);
  assert.equal(editValue(source, target, '100.00', false).insert, '100.00');
  assert.equal(editValue(source, target, '<tag/>', false), null);
  assert.equal(editValue(source.replace('150', '160'), target, '100.00', false), null);
  data.report.errors.fatal[0].value_span.byte_start++;
  assert.equal(
    canonicalDocumentView(data, source, catalog, demo, 'strict').equations[0].quickFixTarget,
    null,
  );
});
test('strings are escaped in the target syntax and locale formatting stays separate', () => {
  assert.equal(
    editValue('<a>id</a>', { from: 3, to: 5, value: 'id' }, 'x<y & z', false).insert,
    'x&lt;y &amp; z',
  );
  assert.equal(editValue('{"a":"id"}', { from: 6, to: 8, value: 'id' }, 'x"y', true).insert, 'x\\"y');
  assert.equal(difference('10000000000000000000', '9999999999999999999.99'), '0.01');
  assert.equal(display('1500.00', 'money', 'tr'), '1.500,00');
  assert.equal(display('20261215', 'date', 'de'), '15.12.2026');
});
test('every UI phrase covers all seven locales', () => {
  const dictionary = JSON.parse(readFileSync(new URL('xray_i18n.json', base)));
  for (const row of Object.values(dictionary))
    for (const key of ['ar', 'de', 'en', 'es', 'fr', 'pl', 'tr']) assert(row[key]);
});
test('164-term EN 16931 BT registry extracts populated and missing terms including attribute BTs', () => {
  const btRegistry = JSON.parse(readFileSync(new URL('bt_registry.json', base)));
  assert.equal(btRegistry.termCount, 164);
  const source =
    '<Invoice><cbc:ID>INV-1</cbc:ID><cac:InvoiceLine><cbc:ID>1</cbc:ID><cbc:InvoicedQuantity unitCode="C62">2</cbc:InvoicedQuantity></cac:InvoiceLine></Invoice>';
  const idPos = Buffer.from(source).indexOf('INV-1');
  const lineIdPos = Buffer.from(source).indexOf('>1<') + 1;
  const qtyPos = Buffer.from(source).indexOf('>2<') + 1;
  const data = {
    sourceKind: 'XML',
    profile: {
      syntax: 'ubl',
      ids: [],
      root: 'Invoice',
      nodes: [
        ['Invoice', 4294967295, 0, 0],
        ['ID', 0, idPos, 5],
        ['InvoiceLine', 0, 0, 0],
        ['ID', 2, lineIdPos, 1],
        ['InvoicedQuantity', 2, qtyPos, 1, '', 'C62'],
      ],
    },
    report: { isValid: true, errors: { fatal: [], warning: [], info: [] } },
    proofs: [],
  };
  const view = canonicalDocumentView(data, source, catalog, ubl, 'strict', btRegistry);
  assert(view.fields.some((f) => f.bt === 'BT-1' && f.value === 'INV-1'));
  assert(view.fields.some((f) => f.bt === 'BT-129' && f.value === '2'));
  assert(view.fields.some((f) => f.bt === 'BT-130' && f.value === 'C62'));
  assert(view.missingTerms.length > 100);
  assert(view.missingTerms.some((m) => m.bt === 'BT-2' && m.mandatory));
});
test('Rust math proofs sort root causes ahead of cascaded rules and expose safe working-copy spans', () => {
  const source =
    '<Invoice><cac:LegalMonetaryTotal><cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount><cbc:TaxExclusiveAmount currencyID="EUR">150.00</cbc:TaxExclusiveAmount><cbc:PayableAmount currencyID="EUR">169.00</cbc:PayableAmount></cac:LegalMonetaryTotal></Invoice>';
  const s106 = Buffer.from(source).indexOf('100.00');
  const s109 = Buffer.from(source).indexOf('150.00');
  const s115 = Buffer.from(source).indexOf('169.00');
  const data = {
    sourceKind: 'XML',
    profile: {
      syntax: 'ubl',
      ids: [],
      root: 'Invoice',
      nodes: [
        ['Invoice', 4294967295, 0, 0],
        ['LegalMonetaryTotal', 0, 0, 0],
        ['LineExtensionAmount', 1, s106, 6, '', 'EUR'],
        ['TaxExclusiveAmount', 1, s109, 6, '', 'EUR'],
        ['PayableAmount', 1, s115, 6, '', 'EUR'],
      ],
    },
    report: {
      isValid: false,
      errors: {
        fatal: [
          {
            id: 'BR-CO-16',
            node_id: 4,
            value_span: { byte_start: s115, byte_end: s115 + 6 },
            expectedValue: '119.00',
          },
          {
            id: 'BR-CO-13',
            node_id: 3,
            value_span: { byte_start: s109, byte_end: s109 + 6 },
            expectedValue: '100.00',
          },
        ],
      },
    },
    proofs: [
      {
        violationIndex: 0,
        ruleId: 'BR-CO-16',
        formula: 'BT-115 = BT-112 - BT-113 + BT-114',
        target: { bt: 'BT-115', label: 'Amount due', value: '169.00', nodeId: 4, line: 1 },
        terms: [],
        computed: '119.00',
        delta: '+50.00',
        currency: 'EUR',
        rootCause: false,
        causedBy: ['BR-CO-13'],
        cascadesTo: [],
      },
      {
        violationIndex: 1,
        ruleId: 'BR-CO-13',
        formula: 'BT-109 = BT-106 - BT-107 + BT-108',
        target: { bt: 'BT-109', label: 'Total without VAT', value: '150.00', nodeId: 3, line: 1 },
        terms: [
          { op: '+', bt: 'BT-106', label: 'Sum of line net amounts', value: '100.00', nodeId: 2, line: 1, present: true },
          { op: '-', bt: 'BT-107', label: 'Document allowances', value: '0.00', nodeId: null, line: null, present: false },
          { op: '+', bt: 'BT-108', label: 'Document charges', value: '0.00', nodeId: null, line: null, present: false },
        ],
        computed: '100.00',
        delta: '+50.00',
        currency: 'EUR',
        rootCause: true,
        causedBy: [],
        cascadesTo: ['BR-CO-16'],
      },
    ],
  };
  const view = canonicalDocumentView(data, source, catalog, ubl, 'strict');
  assert.equal(view.issues[0].id, 'BR-CO-13');
  assert.equal(view.equations[0].proof.ruleId, 'BR-CO-13');
  assert.equal(view.equations[0].proof.rootCause, true);
  assert.deepEqual(view.equations[0].proof.cascadesTo, ['BR-CO-16']);
  assert.equal(view.issues[1].id, 'BR-CO-16');
  assert.equal(view.equations[1].proof.rootCause, false);
  assert.equal(view.equations[0].quickFixTarget.value, '150.00');
  assert.equal(view.equations[0].expectedValue, '100.00');
});

test('film metadata matches the download, player, poster and captions', async () => {
  const { seo } = await import('../seo.js');
  const html = readFileSync(new URL('../site.html', import.meta.url), 'utf8');
  const head = seo();
  const video = html.match(/<source src="([^"]+\.mp4\?v=\d+)"/)[1];
  const poster = html.match(/poster="([^"]+)"/)[1];
  const version = video.split('?')[1];
  assert.ok(html.includes('href="' + video + '" download'));
  assert.ok(html.includes('introducing-valmatik-en.vtt?' + version));
  assert.ok(poster.endsWith('?' + version));
  assert.ok(head.includes('"duration":"PT1M30S"') && html.includes('90s Launch Film'));
  assert.ok(head.includes(video) && head.includes(poster));
});

test('seo escapes HTML metadata, sets softwareVersion 1.1.1, and includes /proofs/ in sitemap.xml', async () => {
  const { seo, publish } = await import('../seo.js');
  const head = seo();
  const escapedTitle =
    'ValMatik — Zero-dependency Rust &amp; WASM e-invoice validator (EN 16931 / Peppol)';
  assert.ok(head.includes(`<title>${escapedTitle}</title>`));
  assert.ok(head.includes(`<meta property="og:title" content="${escapedTitle}">`));
  assert.ok(head.includes(`<meta name="twitter:title" content="${escapedTitle}">`));
  assert.ok(!head.includes('Rust & WASM'));
  const ldMatch = head.match(/<script type="application\/ld\+json">([\s\S]+?)<\/script>/);
  assert.ok(ldMatch);
  const graph = JSON.parse(ldMatch[1])['@graph'];
  const software = graph.find((item) => item['@type'] === 'SoftwareSourceCode');
  assert.equal(software?.softwareVersion, '1.1.1');

  const written = new Map();
  const fakeRead = (name) => {
    if (name === 'site.html')
      return '<!-- seo --><!-- workbench -->  <!-- contact --><script src="/assets/playground.js"></script>';
    if (name === 'guide.html') return '<!-- seo --><!-- packs -->';
    return '';
  };
  publish(fakeRead, (name, content) => written.set(name, content), { packs: [] }, '0123456789abcdef');
  const sitemap = written.get('sitemap.xml');
  assert.ok(sitemap.includes('<loc>https://valmatik.com/</loc>'));
  assert.ok(sitemap.includes('<loc>https://valmatik.com/docs/</loc>'));
  assert.ok(sitemap.includes('<loc>https://valmatik.com/proofs/</loc>'));
});

test('universal field guide resolves SEPA 59, Reverse Charge AE, CreditNote 384, CII and custom prefixes', async () => {
  const {
    extractReferencedTerms,
    resolveInsertionAnchor,
    synthesizeXmlSnippet,
    detectDocPrefixes,
  } = await import('../../crates/valmatik/src/xray_guide.mjs');
  const btRegistry = JSON.parse(readFileSync(new URL('bt_registry.json', base)));
  assert.equal(btRegistry.schemaVersion, '2.0');
  assert.equal(btRegistry.bgCount, 33);

  // Case A: UBL Invoice with PaymentMeansCode=59, existing non-SEPA PartyIdentification, custom prefixes a:/b:
  const ublSource = [
    '<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:a="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:b="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">',
    '  <b:ID>INV-59</b:ID>',
    '  <b:InvoiceTypeCode>384</b:InvoiceTypeCode>',
    '  <b:DocumentCurrencyCode>EUR</b:DocumentCurrencyCode>',
    '  <b:BuyerReference>991-12345-67</b:BuyerReference>',
    '  <a:AccountingSupplierParty>',
    '    <a:Party>',
    '      <b:EndpointID schemeID="EM">seller@example.test</b:EndpointID>',
    '      <a:PartyIdentification><b:ID>SUP-1</b:ID></a:PartyIdentification>',
    '      <a:PartyLegalEntity><b:RegistrationName>Example GmbH</b:RegistrationName></a:PartyLegalEntity>',
    '    </a:Party>',
    '  </a:AccountingSupplierParty>',
    '  <a:PaymentMeans>',
    '    <b:PaymentMeansCode>59</b:PaymentMeansCode>',
    '  </a:PaymentMeans>',
    '  <a:TaxTotal>',
    '    <a:TaxSubtotal>',
    '      <a:TaxCategory><b:ID>AE</b:ID></a:TaxCategory>',
    '    </a:TaxSubtotal>',
    '  </a:TaxTotal>',
    '</Invoice>',
  ].join('\n');
  const idx = (needle) => Buffer.from(ublSource).indexOf(needle);
  const afterTag = (tag) => {
    const p = idx(tag);
    return p >= 0 ? p + Buffer.from(tag).length : 0;
  };
  const ublData = {
    sourceKind: 'XML',
    profile: {
      syntax: 'ubl',
      ids: [],
      root: 'Invoice',
      nodes: [
        ['Invoice', 4294967295, afterTag('CommonBasicComponents-2">'), 0],
        ['ID', 0, idx('INV-59'), 6],
        ['InvoiceTypeCode', 0, idx('384'), 3],
        ['DocumentCurrencyCode', 0, idx('EUR'), 3],
        ['BuyerReference', 0, idx('991-12345-67'), 12],
        ['AccountingSupplierParty', 0, afterTag('<a:AccountingSupplierParty>'), 0],
        ['Party', 5, afterTag('<a:Party>'), 0],
        ['EndpointID', 6, idx('seller@example.test'), 19, 'EM'],
        ['PartyIdentification', 6, afterTag('<a:PartyIdentification>'), 0],
        ['ID', 8, idx('SUP-1'), 5],
        ['PartyLegalEntity', 6, afterTag('<a:PartyLegalEntity>'), 0],
        ['RegistrationName', 10, idx('Example GmbH'), 12],
        ['PaymentMeans', 0, afterTag('<a:PaymentMeans>'), 0],
        ['PaymentMeansCode', 12, idx('59'), 2],
        ['TaxTotal', 0, afterTag('<a:TaxTotal>'), 0],
        ['TaxSubtotal', 14, afterTag('<a:TaxSubtotal>'), 0],
        ['TaxCategory', 15, afterTag('<a:TaxCategory>'), 0],
        ['ID', 16, idx('>AE<') + 1, 2],
      ],
    },
    report: { isValid: false, errors: { fatal: [], warning: [], info: [] } },
    proofs: [],
    diagnosis: {
      clusters: [],
      singleImpacts: [],
      repairPlans: [],
      ruleTags: {
        'CUSTOM-NO-BT-RULE': ['BillingReference', 'InvoiceTypeCode'],
      },
    },
  };
  const ublView = canonicalDocumentView(ublData, ublSource, catalog, ubl, 'strict', btRegistry);
  const prefixes = detectDocPrefixes(ublSource, 'ubl');
  assert.equal(prefixes.cac, 'a');
  assert.equal(prefixes.cbc, 'b');

  // PaymentMeans 59 extraction + trigger decoding + BT-90 sibling anchor inside Party (not inside existing PartyIdentification!)
  const sepaRefs = extractReferencedTerms(
    { id: 'BR-DE-30', message: 'When BT-81 is 59, BG-19 (BT-89, BT-90, BT-91) must be provided.' },
    null,
    ublView,
    btRegistry,
    'tr',
  );
  assert(sepaRefs.codes.includes('BT-81'));
  assert(sepaRefs.codes.includes('BT-90'));
  assert.equal(sepaRefs.triggers[0].bt, 'BT-81');
  assert.equal(sepaRefs.triggers[0].value, '59');
  assert.equal(sepaRefs.triggers[0].hint.label, 'SEPA otomatik ödeme');
  assert.equal(sepaRefs.primaryMissing, 'BG-19');

  const bt90Anchor = resolveInsertionAnchor('BT-90', ublView, ublSource, btRegistry, 'en');
  assert.equal(bt90Anchor.status, 'missing');
  assert.equal(bt90Anchor.parentTag, 'Party');
  assert.equal(bt90Anchor.parentLine, 7);
  assert.equal(bt90Anchor.afterChild.name, 'PartyIdentification');
  const bt90Xml = synthesizeXmlSnippet(bt90Anchor, ublView, btRegistry);
  assert(bt90Xml.includes('<a:PartyIdentification>'));
  assert(bt90Xml.includes('<b:ID schemeID="SEPA">DE98ZZZ09999999999</b:ID>'));

  // BG-19 anchor inside existing PaymentMeans right after PaymentMeansCode
  const bg19Anchor = resolveInsertionAnchor('BG-19', ublView, ublSource, btRegistry, 'en');
  assert.equal(bg19Anchor.status, 'missing');
  assert.equal(bg19Anchor.parentTag, 'PaymentMeans');
  assert.equal(bg19Anchor.afterChild.name, 'PaymentMeansCode');
  const bg19Xml = synthesizeXmlSnippet(bg19Anchor, ublView, btRegistry);
  assert(bg19Xml.includes('<a:PaymentMandate>'));
  assert(bg19Xml.includes('<a:PayerFinancialAccount>'));

  // VAT Category AE -> BT-120 inside existing TaxCategory right after ID
  const aeRefs = extractReferencedTerms(
    { id: 'BR-AE-10', message: 'A VAT breakdown with VAT category code AE shall have a VAT exemption reason (BT-120 or BT-121).' },
    null,
    ublView,
    btRegistry,
    'en',
  );
  assert.equal(aeRefs.triggers[0].bt, 'BT-118');
  assert.equal(aeRefs.triggers[0].value, 'AE');
  const bt120Anchor = resolveInsertionAnchor('BT-120', ublView, ublSource, btRegistry, 'en');
  assert.equal(bt120Anchor.parentTag, 'TaxCategory');
  assert.equal(bt120Anchor.afterChild.name, 'ID');
  assert(synthesizeXmlSnippet(bt120Anchor, ublView, btRegistry).includes('<b:TaxExemptionReason>'));

  // Custom rule with ZERO BT mentions in message -> resolved via Rust AST diagnosis.ruleTags + trigger BT-3=384!
  const customRefs = extractReferencedTerms(
    { id: 'CUSTOM-NO-BT-RULE', message: 'Corrected invoice must cite original bill.' },
    null,
    ublView,
    btRegistry,
    'en',
  );
  assert(customRefs.codes.includes('BG-3'));
  assert(customRefs.codes.includes('BT-25'));
  assert.equal(customRefs.triggers[0].bt, 'BT-3');
  const bt25Anchor = resolveInsertionAnchor('BT-25', ublView, ublSource, btRegistry, 'en');
  assert.equal(bt25Anchor.parentTag, 'Invoice');
  assert.equal(bt25Anchor.afterChild.name, 'BuyerReference');
  assert(synthesizeXmlSnippet(bt25Anchor, ublView, btRegistry).includes('<a:BillingReference>'));

  // Case B: UN/CEFACT CII D16B BT-90 -> CreditorReferenceID as first child of ApplicableHeaderTradeSettlement
  const ciiSource = [
    '<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">',
    '  <rsm:SupplyChainTradeTransaction>',
    '    <ram:ApplicableHeaderTradeSettlement>',
    '      <ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>',
    '    </ram:ApplicableHeaderTradeSettlement>',
    '  </rsm:SupplyChainTradeTransaction>',
    '</rsm:CrossIndustryInvoice>',
  ].join('\n');
  const ciiIdx = (needle) => Buffer.from(ciiSource).indexOf(needle);
  const ciiAfter = (tag) => ciiIdx(tag) + Buffer.from(tag).length;
  const ciiData = {
    sourceKind: 'XML',
    profile: {
      syntax: 'cii',
      ids: [],
      root: 'CrossIndustryInvoice',
      nodes: [
        ['CrossIndustryInvoice', 4294967295, ciiAfter(':100">'), 0],
        ['SupplyChainTradeTransaction', 0, ciiAfter('<rsm:SupplyChainTradeTransaction>'), 0],
        ['ApplicableHeaderTradeSettlement', 1, ciiAfter('<ram:ApplicableHeaderTradeSettlement>'), 0],
        ['InvoiceCurrencyCode', 2, ciiIdx('EUR'), 3],
      ],
    },
    report: { isValid: true, errors: { fatal: [], warning: [], info: [] } },
    proofs: [],
  };
  const ciiView = canonicalDocumentView(ciiData, ciiSource, catalog, pack('en16931-cii'), 'strict', btRegistry);
  const ciiBt90 = resolveInsertionAnchor('BT-90', ciiView, ciiSource, btRegistry, 'en');
  assert.equal(ciiBt90.parentTag, 'ApplicableHeaderTradeSettlement');
  assert.equal(ciiBt90.beforeChild.name, 'InvoiceCurrencyCode');
  assert(synthesizeXmlSnippet(ciiBt90, ciiView, btRegistry).includes('<ram:CreditorReferenceID>DE98ZZZ09999999999</ram:CreditorReferenceID>'));
});
