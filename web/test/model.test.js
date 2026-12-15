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
