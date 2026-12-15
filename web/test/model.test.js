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
test('every UI phrase covers all six locales', () => {
  const dictionary = JSON.parse(readFileSync(new URL('xray_i18n.json', base)));
  for (const row of Object.values(dictionary))
    for (const key of ['ar', 'de', 'en', 'fr', 'pl', 'tr']) assert(row[key]);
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
