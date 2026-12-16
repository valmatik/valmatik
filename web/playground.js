// ValMatik X-Ray v2 Browser Workbench (CodeMirror 6 + Isolated WASM Web Worker)
// Safe DOM node creation only (textContent / createElement). Zero third-party requests. Zero uploads.
'use strict';


import { Compartment, EditorState, StateEffect, StateField } from '@codemirror/state';
import {
  EditorView,
  Decoration,
  WidgetType,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  drawSelection,
} from '@codemirror/view';
import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { xml } from '@codemirror/lang-xml';
import { HighlightStyle, syntaxHighlighting, bracketMatching } from '@codemirror/language';
import { searchKeymap, highlightSelectionMatches } from '@codemirror/search';
import { tags as t } from '@lezer/highlight';

import translations from '../crates/valmatik/src/xray_i18n.json';
import {
  canonicalDocumentView,
  editValue,
  display,
  decimal,
  difference,
} from '../crates/valmatik/src/xray_model.mjs';
import {
  extractReferencedTerms,
  resolveInsertionAnchor,
  synthesizeXmlSnippet,
} from '../crates/valmatik/src/xray_guide.mjs';
import { ensureRuleCatalog, explainViolation, categoryLabel } from './rule_explainer.js';

const SAMPLES = [
  {
    id: 'peppol-math-mismatch',
    url: '/samples/peppol-math-mismatch.xml',
    defaultPack: 'peppol-bis-3-0',
    fileName: 'peppol-math-mismatch.xml',
  },
  {
    id: 'germany-xrechnung-brde-errors',
    url: '/samples/germany-xrechnung-brde-errors.xml',
    defaultPack: 'germany-xrechnung-ubl',
    fileName: 'germany-xrechnung-brde-errors.xml',
  },
  {
    id: 'germany-xrechnung-ubl-valid',
    url: '/samples/germany-xrechnung-ubl-valid.xml',
    defaultPack: 'germany-xrechnung-ubl',
    fileName: 'germany-xrechnung-ubl-valid.xml',
  },
  {
    id: 'uae-pint-ae-invalid',
    url: '/samples/uae-pint-ae-invalid.xml',
    defaultPack: 'uae-pint-ae-2026-11',
    fileName: 'uae-pint-ae-invalid.xml',
  },
  {
    id: 'uae-pint-ae-valid',
    url: '/samples/uae-pint-ae-valid.xml',
    defaultPack: 'uae-pint-ae-2026-11',
    fileName: 'uae-pint-ae-valid.xml',
  },
  {
    id: 'peppol-valid',
    url: '/samples/peppol-valid.xml',
    defaultPack: 'peppol-bis-3-0',
    fileName: 'peppol-valid.xml',
  },
  {
    id: 'peppol-vat-mismatch',
    url: '/samples/peppol-vat-mismatch.xml',
    defaultPack: 'peppol-bis-3-0',
    fileName: 'peppol-vat-mismatch.xml',
  },
  {
    id: 'en16931-cii-sample',
    url: '/samples/en16931-cii-sample.xml',
    defaultPack: 'en16931-cii',
    fileName: 'en16931-cii-sample.xml',
  },
  {
    id: 'xray-br-co-10',
    url: '/samples/xray-br-co-10.xml',
    defaultPack: 'xray-demo',
    fileName: 'xray-br-co-10.xml',
  },
  {
    id: 'peppol-31-math',
    url: '/samples/peppol-31-math.xml',
    defaultPack: 'peppol-bis-3-1',
    fileName: 'peppol-31-math.xml',
  },
  {
    id: 'germany-xrechnung-cii',
    url: '/samples/germany-xrechnung-cii.xml',
    defaultPack: 'germany-xrechnung-cii',
    fileName: 'germany-xrechnung-cii.xml',
  },
  {
    id: 'en16931-ubl-math',
    url: '/samples/en16931-ubl-math.xml',
    defaultPack: 'en16931-ubl',
    fileName: 'en16931-ubl-math.xml',
  },
  {
    id: 'preview-invoice',
    url: '/samples/preview-invoice.json',
    defaultPack: 'preview',
    fileName: 'preview-invoice.json',
  },
];

const MAX_FILE_BYTES = 16 * 1024 * 1024;

const lightHighlight = HighlightStyle.define([
  { tag: t.angleBracket, color: '#475569' },
  { tag: t.tagName, color: '#0369a1' },
  { tag: t.attributeName, color: '#475569' },
  { tag: t.attributeValue, color: '#047857' },
  { tag: t.content, color: '#0f172a' },
  { tag: t.comment, color: '#475569', fontStyle: 'italic' },
  { tag: t.processingInstruction, color: '#b45309' },
  { tag: t.meta, color: '#b45309' },
  { tag: t.invalid, color: '#be123c' },
]);

const darkHighlight = HighlightStyle.define([
  { tag: t.angleBracket, color: '#a8b9cf' },
  { tag: t.tagName, color: '#38bdf8' },
  { tag: t.attributeName, color: '#94a3b8' },
  { tag: t.attributeValue, color: '#00d58a' },
  { tag: t.content, color: '#f1f5f9' },
  { tag: t.comment, color: '#a8b9cf', fontStyle: 'italic' },
  { tag: t.processingInstruction, color: '#f59e0b' },
  { tag: t.meta, color: '#f59e0b' },
  { tag: t.invalid, color: '#fb7185' },
]);

const lightEditorTheme = EditorView.theme(
  {
    '&': {
      backgroundColor: '#ffffff',
      color: '#0f172a',
      height: '100%',
      fontSize: '13px',
      fontFamily: '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
    },
    '.cm-scroller': {
      overflow: 'auto',
      lineHeight: '1.6',
      fontFamily: '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
    },
    '.cm-content': { padding: '12px 0', caretColor: '#047857' },
    '.cm-cursor, .cm-dropCursor': { borderLeftColor: '#047857', borderLeftWidth: '2px' },
    '.cm-gutters': {
      backgroundColor: '#f8fafc',
      color: '#475569',
      borderRight: '1px solid #e2e8f0',
      minWidth: '48px',
    },
    '.cm-activeLineGutter': { backgroundColor: '#eef2f6', color: '#0f172a', fontWeight: '600' },
    '.cm-activeLine': { backgroundColor: 'rgba(15, 23, 42, 0.035)' },
    '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': {
      backgroundColor: 'rgba(4, 120, 87, 0.16)',
    },
    '.cm-vm-fatal': {
      backgroundColor: 'rgba(190, 18, 60, 0.10)',
      borderBottom: '1.5px solid #be123c',
      borderRadius: '2px',
    },
    '.cm-vm-warn': {
      backgroundColor: 'rgba(180, 83, 9, 0.10)',
      borderBottom: '1.5px solid #b45309',
      borderRadius: '2px',
    },
    '.cm-vm-active-primary': {
      backgroundColor: 'rgba(190, 18, 60, 0.18)',
      outline: '1.5px solid #be123c',
      borderRadius: '2px',
      fontWeight: '700',
    },
    '.cm-vm-active-related': {
      backgroundColor: 'rgba(4, 120, 87, 0.18)',
      outline: '1.5px solid #047857',
      borderRadius: '2px',
      fontWeight: '700',
    },
    '.cm-vm-active-cell': {
      backgroundColor: 'rgba(3, 105, 161, 0.16)',
      outline: '1.5px solid #0369a1',
      borderRadius: '2px',
    },
    '.cm-vm-line-fault': { backgroundColor: 'rgba(190, 18, 60, 0.06)' },
    '.cm-vm-line-related': { backgroundColor: 'rgba(4, 120, 87, 0.06)' },
    '.cm-vm-line-focused': { backgroundColor: 'rgba(3, 105, 161, 0.09)' },
  },
  { dark: false },
);

const darkEditorTheme = EditorView.theme(
  {
    '&': {
      backgroundColor: '#070b10',
      color: '#f1f5f9',
      height: '100%',
      fontSize: '13px',
      fontFamily: '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
    },
    '.cm-scroller': {
      overflow: 'auto',
      lineHeight: '1.6',
      fontFamily: '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
    },
    '.cm-content': { padding: '12px 0', caretColor: '#00d58a' },
    '.cm-cursor, .cm-dropCursor': { borderLeftColor: '#00d58a', borderLeftWidth: '2px' },
    '.cm-gutters': {
      backgroundColor: '#0b1018',
      color: '#a8b9cf',
      borderRight: '1px solid #1e293b',
      minWidth: '48px',
    },
    '.cm-activeLineGutter': { backgroundColor: '#131d2d', color: '#f8fafc', fontWeight: '600' },
    '.cm-activeLine': { backgroundColor: 'rgba(148, 163, 184, 0.06)' },
    '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': {
      backgroundColor: 'rgba(0, 213, 138, 0.22)',
    },
    '.cm-vm-fatal': {
      backgroundColor: 'rgba(225, 29, 72, 0.16)',
      borderBottom: '1.5px solid #fb7185',
      borderRadius: '2px',
    },
    '.cm-vm-warn': {
      backgroundColor: 'rgba(245, 158, 11, 0.16)',
      borderBottom: '1.5px solid #fbbf24',
      borderRadius: '2px',
    },
    '.cm-vm-active-primary': {
      backgroundColor: 'rgba(225, 29, 72, 0.30)',
      outline: '1.5px solid #fb7185',
      borderRadius: '2px',
      fontWeight: '700',
    },
    '.cm-vm-active-related': {
      backgroundColor: 'rgba(0, 213, 138, 0.24)',
      outline: '1.5px solid #00d58a',
      borderRadius: '2px',
      fontWeight: '700',
    },
    '.cm-vm-active-cell': {
      backgroundColor: 'rgba(56, 189, 248, 0.22)',
      outline: '1.5px solid #38bdf8',
      borderRadius: '2px',
    },
    '.cm-vm-line-fault': { backgroundColor: 'rgba(225, 29, 72, 0.09)' },
    '.cm-vm-line-related': { backgroundColor: 'rgba(0, 213, 138, 0.08)' },
    '.cm-vm-line-focused': { backgroundColor: 'rgba(56, 189, 248, 0.11)' },
  },
  { dark: true },
);

function getThemeExtensions(mode) {
  return mode === 'dark'
    ? [darkEditorTheme, syntaxHighlighting(darkHighlight)]
    : [lightEditorTheme, syntaxHighlighting(lightHighlight)];
}

function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

const setDecorationsEffect = StateEffect.define();
const decorationsField = StateField.define({
  create() {
    return Decoration.none;
  },
  update(decos, tr) {
    if (tr.docChanged) return Decoration.none;
    for (const eff of tr.effects) {
      if (eff.is(setDecorationsEffect)) return eff.value;
    }
    return decos;
  },
  provide: (f) => EditorView.decorations.from(f),
});

function spanToRange(doc, span) {
  if (!span || !span.line || span.line < 1 || span.line > doc.lines) return null;
  const startLine = doc.line(span.line);
  const startCol = Math.max(0, (span.lsp_utf16_col || span.column || 1) - 1);
  const from = Math.min(startLine.from + startCol, startLine.to);

  const endLineNum = Math.min(doc.lines, Math.max(span.line, span.end_line || span.line));
  const endLine = doc.line(endLineNum);
  const endCol = Math.max(0, (span.end_lsp_utf16_col || span.end_column || startCol + 1) - 1);
  let to = Math.min(endLine.from + endCol, endLine.to);
  if (to <= from) to = Math.min(doc.length, Math.max(from + 1, startLine.to));
  if (from >= doc.length || to <= from) return null;
  return { from, to };
}

function flattenViolations(report) {
  if (!report || !report.errors) return [];
  const list = [];
  const pushAll = (arr, sev) => {
    if (!Array.isArray(arr)) return;
    for (const item of arr) {
      list.push({ ...item, _severity: item.effectiveSeverity || item.flag || sev });
    }
  };
  pushAll(report.errors.fatal, 'fatal');
  pushAll(report.errors.warning, 'warning');
  pushAll(report.errors.info, 'info');
  return list;
}

function buildSarif(fileName, data) {
  const violations = flattenViolations(data.report);
  const results = violations.map((v) => {
    const level = v._severity === 'warning' ? 'warning' : v._severity === 'info' ? 'note' : 'error';
    const sp = v.span || {};
    const region =
      sp.line > 0
        ? {
            startLine: sp.line,
            startColumn: sp.lsp_utf16_col || sp.column || 1,
            endLine: sp.end_line || sp.line,
            endColumn: sp.end_lsp_utf16_col || sp.end_column || 1,
            byteOffset: sp.byte_start || 0,
            byteLength: Math.max(0, (sp.byte_end || 0) - (sp.byte_start || 0)),
          }
        : undefined;
    const relatedLocations = Array.isArray(v.related_spans)
      ? v.related_spans.map((r, idx) => ({
          id: idx + 1,
          message: { text: r.decimal ? 'Contributing value ' + r.decimal : 'Related source node' },
          physicalLocation: {
            artifactLocation: { uri: fileName },
            region:
              r.span && r.span.line > 0
                ? {
                    startLine: r.span.line,
                    startColumn: r.span.lsp_utf16_col || r.span.column || 1,
                    endLine: r.span.end_line || r.span.line,
                    endColumn: r.span.end_lsp_utf16_col || r.span.end_column || 1,
                  }
                : undefined,
          },
        }))
      : [];
    return {
      ruleId: v.id || 'VALMATIK',
      level,
      message: { text: v.message || v.id || 'Validation failure' },
      locations: [{ physicalLocation: { artifactLocation: { uri: fileName }, region } }],
      properties: {
        rawSeverity: v.rawSeverity,
        effectiveSeverity: v.effectiveSeverity,
        policyReason: v.policyReason,
      },
      relatedLocations: relatedLocations.length ? relatedLocations : undefined,
    };
  });

  return {
    $schema: 'https://json.schemastore.org/sarif-2.1.0.json',
    version: '2.1.0',
    runs: [
      {
        properties: {
          packId: data.report.packId,
          policyMode: data.report.policyMode,
          scope: data.report.validationScope,
          profileMismatch: data.report.profileMismatch,
        },
        tool: {
          driver: {
            name: 'ValMatik',
            version: data.engineVersion || '1.0.0',
            informationUri: 'https://github.com/valmatik/valmatik',
          },
        },
        results,
      },
    ],
  };
}

function downloadBlob(fileName, content, mimeType) {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function formatBytes(n) {
  if (n < 1024) return n + ' B';
  if (n < 1024 * 1024) return (n / 1024).toFixed(1) + ' KB';
  return (n / (1024 * 1024)).toFixed(2) + ' MB';
}

const find = (id) => document.getElementById(id),
  $ = (id) => find('pg-' + id),
  all = (selector) => [...document.querySelectorAll('#playground ' + selector)];
const small = matchMedia('(max-width: 960px)');
const state = {
  phase: 'idle',
  revision: 0,
  activeRuleId: null,
  activeIndex: -1,
  activeContributorIndex: -1,
  lastResult: null,
  view: null,
  file: null,
  tab: 'diagnostics',
  mode: 'developer',
  mobile: 'diagnostics',
  xmlOrigin: null,
  files: [],
  batchId: 0,
  proofUI: new Map(),
  guideUI: new Map(),
  fieldGuideOpen: new Set(),
  fieldQuery: '',
  showMissingFields: false,
};

const languages = all('[data-lang]');
const preferred = navigator.languages?.length ? navigator.languages : [navigator.language];
let lang = preferred.map((tag) => tag.toLowerCase().split('-')[0])
    .find((code) => languages.some((b) => b.dataset.lang === code)) || 'en',
  catalog,
  btRegistry = null,
  btLabelsByCode = new Map(),
  timer;


const tLabel = (k) => translations[k]?.[lang] || translations[k]?.en || k;
const pack = () =>
  catalog?.packs.find((p) => p.packId === $('pack').value) || {
    packId: 'preview',
    displayName: tLabel('preview'),
  };
const panel = (name) => $('panel-' + name);
const issue = () => state.view?.issues[state.activeIndex];
const text = () => editor.state.doc.toString();

function rebuildBtLabels() {
  btLabelsByCode = new Map();
  if (!btRegistry?.terms) return;
  for (const term of btRegistry.terms) {
    btLabelsByCode.set(term.bt, term.labels?.[lang] || term.labels?.en || term.bt);
  }
}

function button(cls, title, handler) {
  const b = el('button', cls, title);
  b.type = 'button';
  b.onclick = handler;
  return b;
}

function localize() {
  const section = $('root');
  section.lang = lang;
  section.dir = lang === 'ar' ? 'rtl' : 'ltr';
  for (const choice of languages) {
    const selected = choice.dataset.lang === lang;
    choice.setAttribute('aria-pressed', String(selected));
    if (selected) {
      $('language').replaceChildren(...[...choice.children].map((node) => node.cloneNode(true)));
      $('language').setAttribute('aria-label', tLabel('language') + ' · ' + choice.textContent);
    }
  }
  $('languages').setAttribute('aria-label', tLabel('language'));
  for (const [selector, key] of [
    ['#pg-theme', 'theme'], ['#pg-close', 'close'], ['.pg-toolbar', 'controls'],
    ['.pg-controls', 'packSample'], ['.pg-actions', 'fileOptions'], ['#pg-modes', 'viewMode'],
    ['.pg-tablist', 'inspector'], ['#pg-export-pop', 'export'],
  ]) section.querySelector(selector).setAttribute('aria-label', tLabel(key));
  section.querySelector('.pg-toolbar').setAttribute('role', 'group');
  $('export-json').textContent = tLabel('jsonReport');
  $('sample').dir = section.dir;
  for (const option of $('sample').options) {
    if (option.value) option.textContent = tLabel(option.value);
  }
  rebuildBtLabels();
  for (const elem of all('[data-i]')) elem.textContent = tLabel(elem.dataset.i);
  $('back').textContent = (lang === 'ar' ? '→ ' : '← ') + tLabel('back');
  $('policy').setAttribute('aria-label', tLabel('profile'));
  for (const type of ['json', 'sarif'])
    $('export-' + type).setAttribute('aria-label', tLabel('export') + ' ' + type.toUpperCase());
  if ($('pack').options.length)
    $('pack').options[$('pack').options.length - 1].textContent = tLabel('preview');
}

let worker;
const pending = new Map();
let seq = 0;
function startWorker() {
  worker = new Worker('/assets/validator.worker.js?v=' + __WORKER_REVISION__, { type: 'module' });
  worker.onmessage = ({ data }) => {
    const task = pending.get(data.id);
    if (!task) return;
    pending.delete(data.id);
    if (data.type === 'error') task.reject(Error(data.message));
    else task.resolve(data);
  };
  worker.onerror = (e) => {
    for (const task of pending.values()) task.reject(Error(e.message));
    pending.clear();
    worker.terminate();
    worker = null;
  };
}
function run(payload) {
  return new Promise((resolve, reject) => {
    if (!worker) startWorker();
    const id = ++seq;
    pending.set(id, { resolve, reject });
    worker.postMessage({ type: 'validate', id, ...payload });
  });
}

function simulateEditsInWorker(edits) {
  return new Promise((resolve, reject) => {
    if (!worker) startWorker();
    const id = ++seq;
    pending.set(id, { resolve, reject });
    // Send exact WASM-aligned source (preserving CRLF if any) so byteStart/byteEnd match 1:1.
    const docText = state.lastResult?.source && state.lastResult.source.replace(/\r\n/g, '\n') === text()
      ? state.lastResult.source
      : text();
    worker.postMessage({
      type: 'simulate',
      id,
      packId: pack().packId,
      docText,
      edits,
    });
  });
}

const wrapping = new Compartment(),
  theme = new Compartment();
function createState(doc) {
  return EditorState.create({
    doc,
    extensions: [
      lineNumbers(),
      highlightActiveLine(),
      highlightActiveLineGutter(),
      drawSelection(),
      history(),
      bracketMatching(),
      highlightSelectionMatches(),
      xml(),
      wrapping.of($('wrap').checked ? EditorView.lineWrapping : []),
      theme.of(getThemeExtensions(document.documentElement.dataset.theme)),
      decorationsField,
      keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap]),
      EditorView.contentAttributes.of({ 'aria-label': 'XML / JSON', dir: 'ltr', tabindex: '0' }),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) edited();
      }),
    ],
  });
}

const editor = new EditorView({ state: createState(''), parent: $('editor') });
export function updateTheme(mode) {
  editor.dispatch({ effects: theme.reconfigure(getThemeExtensions(mode)) });
}
$('wrap').onchange = () =>
  editor.dispatch({ effects: wrapping.reconfigure($('wrap').checked ? EditorView.lineWrapping : []) });

function layout() {
  const summary = state.mode === 'summary' && !small.matches;
  const mobile = small.matches;
  $('root').dataset.layout = state.mode;
  $('root').dataset.mobile = state.mobile;
  $('editor-shell').hidden = summary || (mobile && state.mobile !== 'xml');
  $('invoice').hidden = !summary;
  find('tab-cells').hidden = summary;
  find('tab-json').hidden = summary;
  all('.pg-inspector')[0].hidden = mobile && state.mobile === 'xml';
  $('back').hidden = !mobile || state.mobile !== 'xml';
  all('[data-view="xml"]')[0].hidden = !mobile || state.mobile === 'xml';
  for (const b of all('button[data-mode]'))
    b.setAttribute('aria-pressed', String(state.mode === b.dataset.mode));
  for (const b of all('[data-view]')) b.setAttribute('aria-pressed', String(state.mobile === b.dataset.view));
  for (const b of all('[data-tab]')) {
    const selected = b.dataset.tab === state.tab;
    b.setAttribute('aria-selected', String(selected));
    b.tabIndex = selected ? 0 : -1;
    const p = panel(b.dataset.tab);
    if (selected) {
      p.hidden = false;
      p.tabIndex = 0;
    } else {
      p.hidden = ['cells', 'json'].includes(b.dataset.tab) ? 'until-found' : true;
      p.removeAttribute('tabindex');
    }
  }
  editor.requestMeasure();
}

function selectTab(tab, source = null) {
  if (tab === 'xml') {
    const origin = state.tab;
    state.xmlOrigin = { tab: origin, source, scroll: panel(origin).scrollTop };
    $('back').textContent = (lang === 'ar' ? '→ ' : '← ') +
      (origin === 'diagnostics' ? tLabel('back') : find('tab-' + origin).innerText.split('\n')[0]);
  }
  state.tab = tab;
  state.mobile = tab === 'cells' ? 'cells' : tab === 'xml' ? 'xml' : 'diagnostics';
  if (tab === 'xml') state.tab = 'diagnostics';
  layout();
}

for (const b of all('[data-tab],[data-view]')) b.onclick = () => selectTab(b.dataset.tab || b.dataset.view);
all('.pg-tablist')[0].onkeydown = (event) => {
  const tabs = all('[data-tab]:not([hidden])');
  const pos = tabs.indexOf(event.target);
  if (pos < 0) return;
  const step = lang === 'ar' ? -1 : 1;
  const next = { ArrowRight: pos + step, ArrowLeft: pos - step, Home: 0, End: tabs.length - 1 }[event.key];
  if (next === undefined) return;
  event.preventDefault();
  const tab = tabs[(next + tabs.length) % tabs.length];
  selectTab(tab.dataset.tab);
  tab.focus();
};
for (const b of all('button[data-mode]')) {
  b.onclick = () => {
    state.mode = b.dataset.mode;
    selectTab('diagnostics');
    renderFields();
    if (state.mode === 'developer' && issue()) focusSpan(issue().span, false);
  };
}
// Sync tab selection automatically if browser Find-in-Page reveals a hidden="until-found" panel
for (const name of ['cells', 'json']) {
  panel(name).addEventListener('beforematch', () => selectTab(name));
}
small.onchange = () => {
  selectTab('diagnostics');
  renderFields();
};
$('back').onclick = () => {
  const origin = state.xmlOrigin;
  if (origin && origin.tab !== 'diagnostics' && !find('tab-' + origin.tab).hidden) {
    selectTab(origin.tab);
    panel(origin.tab).scrollTop = origin.scroll;
    const target = origin.source?.isConnected ? origin.source : find('tab-' + origin.tab);
    target.focus({ preventScroll: true });
    return;
  }
  selectTab('diagnostics');
  all('.pg-diag-card.is-active .pg-main')[0]?.focus({ preventScroll: true });
  revealCard();
};

function alertUser(msg = '') {
  $('alert').hidden = !msg;
  $('alert').textContent = msg;
}

function status(phase) {
  state.phase = phase;
  $('status').dataset.state = phase;
  const view = state.view;
  const ok = ['valid', 'invalid'].includes(phase);
  const preview = pack().packId === 'preview';
  const mismatch = ok && !preview && view?.meta.suggested;
  const issueCount = view?.issues.length || 0;
  const message =
    mismatch && phase === 'valid'
      ? tLabel('mismatch')
      : ok && preview
        ? (phase === 'invalid' ? tLabel('invalid') + ' · ' : '') + tLabel('preview')
        : phase === 'invalid' && issueCount
          ? `${tLabel('invalid')} (${issueCount})`
          : tLabel(phase);
  $('verdict').className =
    'pg-verdict pg-verdict-' +
    (ok && !preview && !mismatch
      ? phase === 'valid'
        ? 'pass'
        : 'fail'
      : phase.endsWith('error')
        ? 'error'
        : 'loading');
  $('verdict').textContent = message;
  $('metrics').textContent = view ? state.lastResult.elapsedMs.toFixed(1) + ' ms' : '';
  $('type').textContent = view?.meta.documentType
    ? [tLabel(view.meta.documentType === 'invoice' ? 'summary' : view.meta.documentType), view.meta.standard]
        .filter(Boolean)
        .join(' · ')
    : '';
  $('type').title = view?.meta.profileVersion || '';
  $('diag-count').textContent = issueCount;
  $('cell-count').textContent = view?.fields.length || 0;

  for (const key of ['export-json', 'export-sarif', 'download']) $(key).disabled = !ok;
  const f = state.file;
  const modified = !!f && text() !== f.original;
  $('file-badge').textContent = f ? f.name + ' · ' + formatBytes(f.size) : '';
  $('modified').hidden = $('reset').hidden = !modified;
  $('save').hidden = !modified || !ok;
  const ext = f?.format === 'VMT' ? 'vmt' : view?.meta.syntax === 'json' ? 'json' : 'xml';
  $('save').textContent = $('download').textContent = tLabel('download') + ' · ' + ext.toUpperCase();
  $('download').setAttribute('aria-label', $('download').textContent);
  $('editor-focus-note').textContent = message;
  const current = pack(),
    today = new Date().toISOString().slice(0, 10);
  const stale = current.effectiveFrom > today || (current.effectiveUntil && current.effectiveUntil < today);
  $('pack-badge').textContent = current.specVersion
    ? [
        current.displayName,
        current.specVersion,
        current.effectiveFrom ? tLabel('effective') + ' ' + current.effectiveFrom : '',
        stale ? '⚠ ' + tLabel('expired') : current.supersededFrom <= today ? '⚠ ' + tLabel('superseded') : '',
      ]
        .filter(Boolean)
        .join(' · ')
    : '';
  if (!view || !view.issues.length)
    panel('diagnostics').replaceChildren(
      el('p', phase === 'valid' && !preview && !mismatch ? 'pg-pass-card' : 'pg-empty', message),
    );
}

function invalidate(phase, inUpdate = false) {
  const revision = ++state.revision;
  clearTimeout(timer);
  Object.assign(state, {
    lastResult: null,
    view: null,
    activeIndex: -1,
    activeRuleId: null,
    activeContributorIndex: -1,
  });
  if (!inUpdate) editor.dispatch({ effects: setDecorationsEffect.of(Decoration.none) });
  for (const n of all('.pg-panel,#pg-drift')) n.replaceChildren();
  $('drift').hidden = find('tab-security').hidden = find('tab-pdf').hidden = true;
  if (['security', 'pdf'].includes(state.tab)) state.tab = 'diagnostics';
  alertUser();
  status(phase);
  layout();
  return revision;
}

function edited() {
  const source = text();
  if (!state.file)
    state.file = {
      name: source.trimStart().startsWith('<') ? 'document.xml' : 'document.json',
      original: '',
      size: 0,
    };
  const rev = invalidate(source.trim() ? 'validating' : 'empty', true);
  if (!source.trim()) {
    if (state.file.item) {
      Object.assign(state.file.item, { phase: 'empty', current: '' });
      renderBatch();
    }
    return;
  }
  timer = setTimeout(() => validate(rev, source, false), 160);
}

function loadError(rev, error) {
  if (rev !== state.revision) return;
  invalidate('load_error');
  selectTab('diagnostics');
  alertUser(tLabel('load_error') + ' · ' + error.message);
}

function startLoad() {
  state.file = null;
  editor.setState(createState(''));
  selectTab('diagnostics');
  return invalidate('validating');
}

const normalize = (s) => s.replace(/\r\n?/g, '\n');

async function readFile(file) {
  if (!file.size || file.size > MAX_FILE_BYTES) throw Error('1 B – 16 MiB');
  const format = file.name.split('.').pop().toUpperCase();
  if (!['XML', 'JSON', 'PDF', 'VMT', 'P7M'].includes(format)) throw Error(file.name);
  const bytes = new Uint8Array(await file.arrayBuffer());
  let original, security;
  if (format === 'P7M') {
    const cms = await (await import('./envelope.js')).readCMS(bytes);
    original = normalize(cms.source);
    security = cms.security;
  } else if (format === 'XML' || format === 'JSON') {
    original = normalize(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
  }
  if (original !== undefined && (!original.trim() || original.includes('\0'))) throw Error(file.name);
  return { name: file.name, size: file.size, format, original, bytes, security };
}

async function inspectFile(f, packId) {
  const result = await run({
    packId,
    format: f.format === 'P7M' ? 'XML' : f.format,
    ...(f.original === undefined ? { docBytes: f.bytes } : { docText: f.original }),
  });
  if (f.original === undefined) {
    f.envelope = result.data.envelope;
    f.original = normalize(result.source);
    if (f.original !== result.source && f.format !== 'PDF') return run({ packId, docText: f.original });
  }
  return result;
}

async function loadFile(f, rev) {
  const initialPack = $('pack').value;
  const result = await inspectFile(f, initialPack);
  if (rev !== state.revision) return;
  f.packId = $('pack').value;
  state.file = f;
  editor.setState(createState(f.current ?? f.original));
  if (!text().trim()) {
    if (f.item) { f.item.phase = 'empty'; renderBatch(); }
    return invalidate('empty');
  }
  if (text() !== f.original || initialPack !== $('pack').value) return validate(rev, text(), true);
  receive(result, rev, true);
}

async function validate(rev, source, scroll) {
  try {
    if (!source.trim()) return;
    if (new TextEncoder().encode(source).length > MAX_FILE_BYTES) throw Error('16 MiB');
    const current = state.file;
    const originalContainer = current?.envelope && source === current.original;
    const result = await run({
      packId: $('pack').value,
      ...(originalContainer ? { docBytes: current.bytes } : { docText: source }),
    });
    if (rev === state.revision) receive(result, rev, scroll);
  } catch (e) {
    loadError(rev, e);
  }
}

function recheck() {
  if (!state.file) return;
  const rev = invalidate(text().trim() ? 'validating' : 'empty');
  validate(rev, text(), true);
}

function receive(result, rev, scroll) {
  const view = canonicalDocumentView(result.data, result.source, catalog, pack(), $('policy').value, btRegistry);
  if (result.source !== text()) {
    for (const field of view.fields) {
      const r = spanToRange(editor.state.doc, field.sourceSpan);
      if (r) Object.assign(field, r);
    }
  }
  const parse = !result.data.profile || view.issues.some((v) => v.source === 'Parser');
  state.lastResult = result;
  state.view = view;
  state.proofUI.clear();
  state.guideUI.clear();
  state.fieldGuideOpen.clear();
  const root = view.equations.findIndex((eq) => eq.proof?.rootCause && eq.proof.cascadesTo?.length);
  const mathRoot = root >= 0 ? root : view.equations.findIndex((eq) => eq.proof?.rootCause);
  state.activeIndex = mathRoot >= 0 ? mathRoot : view.issues.length ? 0 : -1;
  state.activeRuleId = issue()?.id || null;
  status(parse ? 'parse_error' : view.report.isValid ? 'valid' : 'invalid');
  if (state.file.item) {
    const batchPhase =
      state.phase === 'valid'
        ? pack().packId === 'preview'
          ? 'inspectOnly'
          : view.report.profileMismatch
            ? 'mismatch'
            : 'valid'
        : state.phase;
    Object.assign(state.file.item, { phase: batchPhase, current: text() });
    renderBatch();
  }
  if (view.meta.suggested && view.meta.suggested !== pack().packId) {
    const target = catalog.packs.find((p) => p.packId === view.meta.suggested);
    $('drift').hidden = false;
    $('drift').replaceChildren(
      el(
        'span',
        '',
        '⚠ ' + tLabel('mismatch') + ' · ' + view.meta.standard + ' · ' + tLabel('pack') + ': ' + pack().displayName,
      ),
      button('pg-btn', tLabel('switch') + ' · ' + (target?.displayName || tLabel('preview')), () => {
        $('pack').value = view.meta.suggested;
        $('pack').onchange();
      }),
    );
  }
  if (result.data.profile?.truncated) alertUser('⚠ ' + tLabel('fields') + ' · 50 000 / 8 MiB');
  renderDiagnostics();
  renderFields();
  renderJSON();
  renderEquation();
  decorate();
  layout();
  if (issue()) {
    panel('diagnostics').scrollTop = 0;
    focusNote();
    if (scroll) focusSpan(issue().span, false);
  }
  if (!parse) showEnvelope(rev, scroll);
}

// The empty value represents a user document. Never replace it on pack changes.
function showDocumentName(name) {
  const selector = $('sample');
  const label = selector.labels[0];
  label.dataset.i = name ? 'source' : 'sample';
  label.textContent = tLabel(label.dataset.i);
  if (selector.options[0]) selector.options[0].textContent = name || '—';
  selector.title = name;
  if (name) selector.value = '';
}

let sampleRequest = 0;

async function loadSample() {
  const sample = SAMPLES.find((s) => s.id === $('sample').value);
  if (!sample) return;
  const request = ++sampleRequest;
  const current = state.file;
  // Keep the active document and its controls together until inspection succeeds.
  if (current) {
    $('sample').value = current.sampleId || '';
    if (current.packId) $('pack').value = current.packId;
  } else {
    $('pack').value = sample.defaultPack;
  }
  const rev = current ? state.revision : startLoad();
  const stale = () => request !== sampleRequest || rev !== state.revision;
  try {
    const r = await fetch(sample.url);
    if (stale()) return;
    if (!r.ok) throw Error('HTTP ' + r.status);
    const f = await readFile(new File([await r.blob()], sample.fileName));
    if (stale()) return;
    const result = await inspectFile(f, sample.defaultPack);
    if (stale()) return;
    clearBatch();
    showDocumentName('');
    $('sample').value = f.sampleId = sample.id;
    $('pack').value = f.packId = sample.defaultPack;
    const next = current ? startLoad() : rev;
    state.file = f;
    editor.setState(createState(f.original));
    receive(result, next, true);
  } catch (e) {
    if (stale()) return;
    if (current) alertUser(tLabel('load_error') + ' · ' + e.message);
    else loadError(rev, e);
    $('alert').append(button('pg-btn', '↻ ' + tLabel(sample.id), () => {
      $('sample').value = sample.id;
      loadSample();
    }));
  }
}

function moneyFmt(val, unit) {
  if (!val || !decimal.test(val)) return String(val || '');
  const formatted = display(val, 'money', lang);
  return unit ? `${formatted} ${unit}` : formatted;
}

function explain(i) {
  const v = state.view.issues[i];
  return explainViolation(v, lang, btLabelsByCode);
}

function applyEdit(field, value) {
  const change = editValue(text(), field, value, state.view.meta.innerSyntax === 'json');
  if (!change) {
    alertUser(tLabel('invalid') + ' · ' + (field.bt || tLabel(field.key)));
    return false;
  }
  editor.dispatch({ changes: change });
  clearTimeout(timer);
  validate(state.revision, text(), true);
  return true;
}

function isSignedXmlSource(src) {
  // Detect actual XMLDSig cryptographic signatures without false-positiving on unsigned UBL <cac:Signature> metadata.
  return /http:\/\/www\.w3\.org\/2000\/09\/xmldsig#|<(?:\w[\w.-]*:)?(?:SignedInfo|SignatureValue)[\s>]/.test(src);
}

function canApplyFix(i) {
  const eq = state.view?.equations[i];
  if (
    !eq?.quickFixTarget ||
    state.view.report.profileMismatch ||
    state.file?.security ||
    isSignedXmlSource(text())
  ) {
    return false;
  }
  return true;
}

function canApplyPlan() {
  return Boolean(
    state.view &&
      !state.view.report.profileMismatch &&
      !state.file?.security &&
      !isSignedXmlSource(text()),
  );
}

function applyMultiEdit(edits) {
  if (!canApplyPlan() || !Array.isArray(edits) || !edits.length) return false;
  const doc = editor.state.doc;
  const source = doc.toString();
  const encoder = new TextEncoder();
  const decoder = new TextDecoder('utf-8');
  let bytes = null;
  const sorted = [...edits].sort((a, b) => a.byteStart - b.byteStart);
  const changes = [];
  let prevTo = 0;
  for (const e of sorted) {
    if (/[<>&\x00-\x1f]/.test(String(e.to))) {
      alertUser(tLabel('invalid') + ' · ' + (e.bt || ''));
      return false;
    }
    let range = e.span ? spanToRange(doc, e.span) : null;
    if (!range) {
      if (!bytes) bytes = encoder.encode(source);
      if (e.byteStart < 0 || e.byteEnd > bytes.length || e.byteStart > e.byteEnd) {
        alertUser(tLabel('invalid') + ' · ' + (e.bt || ''));
        return false;
      }
      const from = decoder.decode(bytes.subarray(0, e.byteStart)).length;
      const to = from + decoder.decode(bytes.subarray(e.byteStart, e.byteEnd)).length;
      range = { from, to };
    }
    if (range.from < prevTo || range.from > range.to || range.to > source.length) {
      alertUser(tLabel('invalid') + ' · ' + (e.bt || ''));
      return false;
    }
    const slice = source.slice(range.from, range.to);
    if (slice !== e.from || /[<>&]/.test(slice)) {
      alertUser(tLabel('invalid') + ' · ' + (e.bt || ''));
      return false;
    }
    changes.push({ from: range.from, to: range.to, insert: String(e.to) });
    prevTo = range.to;
  }
  editor.dispatch({ changes });
  clearTimeout(timer);
  validate(state.revision, text(), true);
  return true;
}

function jumpToEditorLine(lineNumber, noteText, originEl = null) {
  const doc = editor.state.doc;
  const clamped = Math.max(1, Math.min(doc.lines, Number(lineNumber) || 1));
  const ln = doc.line(clamped);
  if (state.mode === 'summary') {
    state.mode = 'developer';
    renderFields();
  }
  if (small.matches) selectTab('xml', originEl);
  const visible = $('root').open && !$('editor-shell').hidden;
  editor.dispatch({
    selection: { anchor: ln.from, head: ln.to },
    ...(visible ? { effects: EditorView.scrollIntoView(ln.from, { y: 'center' }) } : {}),
  });
  if (noteText) $('editor-focus-note').textContent = noteText;
  if (small.matches) $('back').focus({ preventScroll: true });
}

function makeFixButton(i, singleImpact = null) {
  const eq = state.view.equations[i];
  const rev = state.revision;
  const targetBt = eq.proof?.target?.bt || eq.quickFixTarget?.bt || '';
  const hasRipple = Boolean(singleImpact?.impact?.verified && singleImpact.impact.introduces?.length);
  const label = targetBt
    ? `${tLabel('applyWorkingCopy')}: ${targetBt} → ${moneyFmt(eq.expectedValue, eq.unit)}`
    : `${tLabel('fix')} ${moneyFmt(eq.expectedValue, eq.unit)}`;
  const cls = hasRipple ? 'pg-btn pg-quick-fix has-ripple' : 'pg-btn pg-btn-accent pg-quick-fix';
  return button(cls, label, () => {
    if (state.revision === rev) applyEdit(eq.quickFixTarget, eq.expectedValue);
  });
}

function buildFieldGuideCard(code, view, { id = '', compact = false, onSelectCode = null } = {}) {
  const anchor = resolveInsertionAnchor(code, view, text(), btRegistry, lang);
  if (!anchor) return null;
  const { entry } = anchor;
  const card = el('div', 'pg-bt-guide' + (compact ? ' is-compact' : ''));
  if (id) card.id = id;

  const head = el('div', 'pg-bt-guide-head');
  const titleWrap = el('div', 'pg-bt-guide-title');
  titleWrap.append(
    el('code', 'pg-bt-guide-code', code),
    el('strong', '', entry.labels?.[lang] || entry.labels?.en || code),
  );
  const badges = el('div', 'pg-bt-guide-badges');
  if (entry.card) {
    badges.append(el('span', 'pg-cat-chip', `${tLabel('cardinality')}: ${entry.card}`));
  }
  badges.append(
    el(
      'span',
      'pg-guide-status ' + (anchor.status === 'present' ? 'is-present' : 'is-missing'),
      anchor.status === 'present'
        ? `✓ ${tLabel('presentInInvoice')} · ${tLabel('line')} ${anchor.line}`
        : `✕ ${tLabel('missingInInvoice')}`,
    ),
  );
  head.append(titleWrap, badges);
  card.append(head);

  const desc = entry.desc?.[lang] || entry.desc?.en || '';
  if (desc) card.append(el('p', 'pg-bt-guide-desc', desc));

  const metaParts = [];
  if (entry.bg && anchor.kind === 'bt') metaParts.push(`${entry.bg}`);
  if (entry.codelist) metaParts.push(`${tLabel('codeList')}: ${entry.codelist}`);
  if (entry.example) metaParts.push(`${tLabel('exampleValue')}: ${entry.example}`);
  if (metaParts.length) {
    card.append(el('div', 'pg-bt-guide-meta', metaParts.join(' · ')));
  }

  if (anchor.qualifiedPath) {
    const pathRow = el('div', 'pg-bt-guide-path');
    pathRow.append(el('span', 'pg-bt-guide-kicker', tLabel('whereInXml')));
    const pathCode = el('code', '', anchor.qualifiedPath);
    pathCode.dir = 'ltr';
    pathRow.append(pathCode);
    card.append(pathRow);
  }

  if (anchor.status === 'present') {
    const valRow = el('div', 'pg-bt-guide-present');
    if (anchor.kind === 'bt' && anchor.primaryMatch) {
      const valText = anchor.codeHint
        ? `${anchor.primaryMatch.value} · ${anchor.codeHint.label}`
        : anchor.primaryMatch.value;
      valRow.append(el('span', 'pg-bt-guide-val', valText));
    }
    const jumpBtn = button('pg-jump-chip pg-anchor-jump', `↗ ${tLabel('line')} ${anchor.line}`, () => {
      jumpToEditorLine(anchor.line, `${code} · ${tLabel('line')} ${anchor.line}`, jumpBtn);
    });
    valRow.append(jumpBtn);
    card.append(valRow);
  } else {
    const anchorRow = el('div', 'pg-bt-guide-anchor');
    const relText = anchor.afterChild
      ? `, ${tLabel('afterTag')} <${anchor.afterChild.qualifiedTag}> (${tLabel('line')} ${anchor.afterChild.endLine || anchor.afterChild.line})`
      : anchor.beforeChild
        ? `, ${tLabel('beforeTag')} <${anchor.beforeChild.qualifiedTag}> (${tLabel('line')} ${anchor.beforeChild.line})`
        : '';
    const anchorSummary = `${tLabel('insertInside')} <${anchor.parentQualifiedTag}> (${tLabel('line')} ${anchor.parentLine})${relText}`;
    const anchorText = el('span', 'pg-anchor-text', anchorSummary);
    anchorText.dir = 'auto';
    const jumpBtn = button('pg-jump-chip pg-anchor-jump', `↗ ${tLabel('line')} ${anchor.jumpLine}`, () => {
      jumpToEditorLine(anchor.jumpLine, `${code} · ${tLabel('line')} ${anchor.jumpLine}`, jumpBtn);
    });
    jumpBtn.setAttribute('aria-label', `${tLabel('jumpToAnchor')} · ${code} · ${tLabel('line')} ${anchor.jumpLine}`);
    anchorRow.append(anchorText, jumpBtn);
    card.append(anchorRow);

    const snippet = synthesizeXmlSnippet(anchor, view, btRegistry);
    if (snippet) {
      const snipWrap = el('div', 'pg-snippet-wrap');
      const snipBar = el('div', 'pg-snippet-bar');
      snipBar.append(el('span', 'pg-bt-guide-kicker', tLabel('xmlSnippet')));
      const live = el('span', 'pg-copy-status', '');
      live.setAttribute('role', 'status');
      live.setAttribute('aria-live', 'polite');
      let copyResetTimer = 0;
      let copyPulse = false;
      const announceCopy = (msg, isError = false) => {
        clearTimeout(copyResetTimer);
        copyPulse = !copyPulse;
        live.classList.toggle('is-error', isError);
        live.textContent = msg + (copyPulse ? '' : '\u00A0');
        copyResetTimer = setTimeout(() => {
          if (live.isConnected) {
            live.textContent = '';
            live.classList.remove('is-error');
          }
        }, 2200);
      };
      const copyBtn = button('pg-btn pg-copy-xml', `⧉ ${tLabel('copyXml')}`, async () => {
        try {
          if (!navigator.clipboard?.writeText) throw new Error('Clipboard unavailable');
          await navigator.clipboard.writeText(snippet);
          announceCopy(tLabel('copied'), false);
        } catch {
          announceCopy(tLabel('copyFailed'), true);
        }
      });
      copyBtn.setAttribute('aria-label', `${tLabel('copyXml')} · ${code}`);
      snipBar.append(live, copyBtn);
      const pre = el('pre', 'pg-xml-snippet', '');
      pre.dir = 'ltr';
      pre.append(el('code', '', snippet));
      snipWrap.append(snipBar, pre);
      card.append(snipWrap);
    }
  }

  // When inspecting a BG-nn group, show clickable pills for each member BT
  if (anchor.kind === 'bg' && entry.members?.length && onSelectCode) {
    const membersRow = el('div', 'pg-bg-members');
    membersRow.append(el('span', 'pg-bt-guide-kicker', tLabel('groupMembers')));
    for (const mCode of entry.members) {
      const present = (view.fields || []).some((f) => f.bt === mCode);
      const mLabel = btLabelsByCode.get(mCode) || mCode;
      const chip = button(
        'pg-bt-pill ' + (present ? 'is-present' : 'is-missing'),
        `${present ? '✓' : '✕'} ${mCode} · ${mLabel}`,
        () => onSelectCode(mCode),
      );
      membersRow.append(chip);
    }
    card.append(membersRow);
  }

  return card;
}

function severity(v) {
  const level = v.effectiveSeverity;
  return el(
    'span',
    'pg-sev pg-sev-' + level,
    (level === 'fatal' ? '✕ ' : level === 'warning' ? '⚠ ' : 'ⓘ ') + tLabel(level),
  );
}

function renderDiagnostics() {
  if (!issue()) return;
  const list = el('div', 'pg-diag-list');
  state.view.issues.forEach((v, i) => {
    const eq = state.view.equations[i];
    const proof = eq.proof;
    const exp = explain(i);
    const isCascaded = Boolean(proof && !proof.rootCause && proof.causedBy?.length);

    const card = el('article', 'pg-diag-card' + (isCascaded ? ' is-cascaded' : ''));
    const main = button('pg-main', '', () => {
      if (i === state.activeIndex && card.classList.contains('is-active')) {
        card.classList.remove('is-active');
        main.setAttribute('aria-expanded', 'false');
      } else activate(i);
    });
    const head = el('span', 'pg-diag-head');
    head.append(
      severity(v),
      el('span', 'pg-rule-id', v.id),
      el('span', 'pg-cat-chip', categoryLabel(exp.category, lang)),
    );
    if (proof?.rootCause && proof.cascadesTo?.length) {
      head.append(el('span', 'pg-root-badge', tLabel('rootCause')));
    }
    if (v.rawSeverity !== v.effectiveSeverity) {
      head.append(el('span', 'pg-cat-chip', `${v.rawSeverity} → ${v.effectiveSeverity}`));
    }
    main.append(head, el('span', 'pg-diag-msg', exp.title));

    if (isCascaded) {
      main.append(el('span', 'pg-cascade-note', tLabel('cascadedFrom') + ' · ' + proof.causedBy.join(', ')));
    }
    card.dataset.issue = i;
    const actions = el('div', 'pg-rel-row');
    if (v.span && !proof?.terms?.length) {
      const btPrefix = proof?.target?.bt ? `${proof.target.bt} · ` : '';
      actions.append(
        button('pg-jump-chip pg-jump-fault', `↗ ${btPrefix}${tLabel('line')} ${v.span.line}`, () =>
          activate(i, -1, true),
        ),
      );
    }
    if (!proof) eq.contributors.slice(0, 4).forEach((r, j) => {
      if (!r.span) return;
      const chipLabel = r.bt
        ? `∑ ${r.bt} · ${tLabel('line')} ${r.span.line}${r.value ? ` (${r.value})` : ''}`
        : `∑ ${tLabel('line')} ${r.span.line}${r.value ? ` (${r.value})` : ''}`;
      actions.append(button('pg-jump-chip pg-jump-rel', chipLabel, () => activate(i, j, true)));
    });

    const detail = el('details', 'pg-technical');
    detail.append(
      el('summary', '', tLabel('officialRule')),
      el(
        'div',
        '',
        [
          `${v.id} (${v.source})`,
          v.span && `${tLabel('line')} ${v.span.line}:${v.span.column}`,
          v.formulaHint,
          exp.officialText,
          v.focalXpath || v.prettyXpath,
          v.test,
        ]
          .filter(Boolean)
          .join('\n'),
      ),
    );
    detail.lastChild.dir = 'ltr';
    card.append(main, el('div', 'pg-explanation'), actions, detail);
    if (i === state.activeIndex) list.prepend(card);
    else list.append(card);
  });
  panel('diagnostics').replaceChildren(list);
}

function opSymbol(op) {
  if (op === '-') return '−';
  if (op === '*') return '×';
  if (op === '/') return '÷';
  return '+';
}

function renderEquation() {
  if (issue()) redrawEquation();
}

function redrawEquation() {
  const v = issue();
  const i = state.activeIndex;
  const j = state.activeContributorIndex;
  if (!v) return;

  all('.pg-diag-card').forEach((card) => {
    const k = Number(card.dataset.issue);
    card.classList.toggle('is-active', i === k);
    if (i !== k) card.querySelector('.pg-explanation').replaceChildren();
    card.firstChild.setAttribute('aria-expanded', String(i === k));
    [...card.querySelectorAll('.pg-jump-rel')].forEach((b, n) =>
      b.setAttribute('aria-pressed', String(k === i && j === n)),
    );
  });

  const bar = all('.pg-diag-card.is-active .pg-explanation')[0];
  const eq = state.view.equations[i];
  const proof = eq.proof;
  const exp = explain(i);

  const children = [];
  if (exp.hint) children.push(el('p', 'pg-proof-hint', exp.hint));

  // 1. Model-Based Conflict Core & Counterfactual Ripple Warning Box
  const diagnosis = state.view.diagnosis;
  const cluster = diagnosis?.clusters?.find((c) => c.ruleIds?.includes(v.id)) || null;
  const singleImpact =
    diagnosis?.singleImpacts?.find((s) => s.ruleId === v.id && s.violationIndex === v.violationIndex) ||
    diagnosis?.singleImpacts?.find((s) => s.ruleId === v.id) ||
    null;
  const hasContradictions = Boolean(cluster?.contradictions?.length >= 2);
  const hasRipple = Boolean(singleImpact?.impact?.verified && singleImpact.impact.introduces?.length > 0);
  if (hasContradictions || hasRipple) {
    const box = el('div', 'pg-conflict-box');
    const titleText = hasContradictions
      ? `⚠ ${tLabel('conflictTitle')} · ${cluster.ruleIds.join(', ')}`
      : `⚠ ${tLabel('rippleWarning')}`;
    box.append(el('div', 'pg-conflict-head', titleText));
    if (hasContradictions) {
      const factsRow = el('div', 'pg-conflict-facts');
      for (const fact of cluster.contradictions) {
        const factLabel = btLabelsByCode.get(fact.bt) || fact.label;
        const factText = `${fact.bt} ${factLabel}: ${fact.value}`;
        if (fact.line) {
          const fb = button('pg-conflict-fact', `${factText} · ${tLabel('line')} ${fact.line}`, () => {
            jumpToEditorLine(fact.line, `${fact.bt} · ${tLabel('line')} ${fact.line}`, fb);
          });
          factsRow.append(fb);
        } else {
          factsRow.append(el('span', 'pg-conflict-fact', factText));
        }
      }
      box.append(factsRow);
    }
    if (hasRipple) {
      const rippleLine = el(
        'p',
        'pg-ripple-note',
        `${singleImpact.bt} → ${singleImpact.to}: ✓ ${tLabel('resolvesRules')} ${singleImpact.impact.resolves.join(', ') || '0'} · ✕ ${tLabel('triggersRules')} ${singleImpact.impact.introduces.join(', ')}`,
      );
      box.append(rippleLine);
    }
    children.push(box);
  }

  // Signed Arithmetic Proof Flow (shows exact BT terms for <= 8 lines; scales cleanly for 2,000+ lines!)
  const COLLAPSE_TERMS = 8;
  const PAGE_SIZE = 50;
  if (proof && proof.terms?.length) {
    const contribByNode = new Map();
    eq.contributors.forEach((c, idx) => {
      if (c.node_id !== null && c.node_id !== undefined && !contribByNode.has(c.node_id)) {
        contribByNode.set(c.node_id, idx);
      }
    });
    const flow = el('div', 'pg-eq-flow');
    const isLarge = proof.terms.length > COLLAPSE_TERMS;
    const uiKey = `${i}:${proof.ruleId}`;
    let pui = state.proofUI.get(uiKey);
    if (!pui) {
      pui = {
        open: false,
        query: '',
        sort: proof.suspects?.length ? 'suspects' : 'xml',
        page: 0,
        termsRef: null,
        indexed: null,
      };
      state.proofUI.set(uiKey, pui);
    }
    const pluralKey =
      proof.target?.bt === 'BT-106'
        ? 'linesTotal'
        : proof.target?.bt === 'BT-107'
          ? 'allowancesTotal'
          : proof.target?.bt === 'BT-108'
            ? 'chargesTotal'
            : proof.target?.bt === 'BT-110'
              ? 'vatItemsTotal'
              : 'itemsTotal';
    const explorerId = `pg-line-explorer-${i}`;

    if (!isLarge) {
      proof.terms.forEach((tm, idx) => {
        if (idx > 0 || tm.op === '-') {
          flow.append(el('span', 'pg-eq-sign', opSymbol(tm.op)));
        }
        const termLabel = btLabelsByCode.get(tm.bt) || tm.label;
        const contribIdx = tm.nodeId !== null ? (contribByNode.get(tm.nodeId) ?? -1) : -1;
        const isFocused = contribIdx >= 0 && contribIdx === j;
        const cardTag = tm.present && contribIdx >= 0 ? 'button' : 'div';
        const card = el(
          cardTag,
          'pg-eq-card' + (!tm.present ? ' is-absent' : '') + (isFocused ? ' is-focused' : ''),
        );
        if (cardTag === 'button') {
          card.type = 'button';
          card.onclick = () => activate(i, contribIdx, true);
        }
        const kicker = el('span', 'pg-eq-kicker');
        kicker.append(el('code', '', tm.bt), document.createTextNode(termLabel));
        const valText =
          tm.bt === 'BT-119' || tm.bt === 'BT-129' || tm.bt === 'BT-149'
            ? tm.value
            : display(tm.value, 'money', lang);
        const footText = tm.present
          ? `${tLabel('line')} ${tm.line}${tm.detail ? ` · ${tm.detail}` : ''}`
          : tLabel('notPresent');
        card.append(kicker, el('span', 'pg-eq-val', valText), el('span', 'pg-eq-foot', footText));
        flow.append(card);
      });
    } else {
      flow.append(el('span', 'pg-eq-sign', 'Σ'));
      const sumBtn = el('button', 'pg-eq-card is-summary');
      sumBtn.type = 'button';
      sumBtn.setAttribute('aria-expanded', String(pui.open));
      if (pui.open) sumBtn.setAttribute('aria-controls', explorerId);
      sumBtn.onclick = () => {
        pui.open = !pui.open;
        redrawEquation();
        all('.pg-diag-card.is-active .pg-eq-card.is-summary')[0]?.focus({ preventScroll: true });
      };
      const countText = new Intl.NumberFormat(lang).format(proof.terms.length);
      const kicker = el('span', 'pg-eq-kicker');
      kicker.append(el('code', '', proof.terms[0].bt), document.createTextNode(`${countText} ${tLabel(pluralKey)}`));
      sumBtn.append(
        kicker,
        el('span', 'pg-eq-val', moneyFmt(proof.computed, proof.currency)),
        el('span', 'pg-eq-foot', pui.open ? `${tLabel('hideLines')} ▴` : `${tLabel('inspectLines')} ▾`),
      );
      flow.append(sumBtn);
    }

    flow.append(el('span', 'pg-eq-sign', '='));

    const expCard = el('div', 'pg-eq-card is-expected');
    expCard.append(
      el('span', 'pg-eq-kicker', tLabel('shouldBe')),
      el('span', 'pg-eq-val', moneyFmt(proof.computed, proof.currency)),
      el('span', 'pg-eq-foot', proof.formula),
    );
    flow.append(expCard, el('span', 'pg-eq-sign is-neq', '≠'));

    const actCard = el('button', 'pg-eq-card is-actual' + (j === -1 ? ' is-focused' : ''));
    actCard.type = 'button';
    actCard.onclick = () => activate(i, -1, true);
    const actKicker = el('span', 'pg-eq-kicker');
    actKicker.append(el('code', '', proof.target.bt), document.createTextNode(tLabel('yourInvoice')));
    actCard.append(
      actKicker,
      el('span', 'pg-eq-val', moneyFmt(proof.target.value, proof.currency)),
      el('span', 'pg-eq-foot', proof.target.line ? `${tLabel('line')} ${proof.target.line}` : ''),
    );
    flow.append(actCard);

    if (proof.delta && proof.delta !== '0.00') {
      flow.append(el('span', 'pg-eq-delta', `${tLabel('diff')} \u2066${proof.delta} ${proof.currency}\u2069`.trim()));
    }
    children.push(flow);

    // Large-invoice deterministic Suspect Spotlight, VAT Category Breakdown & Windowed 50-Row Explorer
    if (isLarge) {
      const suspectByTerm = new Map();
      for (const s of proof.suspects || []) {
        if (!suspectByTerm.has(s.termIndex)) suspectByTerm.set(s.termIndex, s.kind);
      }
      const suspectBadgeText = (kind) =>
        kind === 'line_fault'
          ? tLabel('suspectLineFault')
          : kind === 'exact_delta'
            ? tLabel('suspectExactDelta')
            : tLabel('suspectNegative');

      if ((proof.suspects && proof.suspects.length) || proof.roundingDrift) {
        const box = el('div', 'pg-suspects');
        box.append(el('div', 'pg-section-kicker', tLabel('suspectsTitle')));
        if (proof.roundingDrift) {
          box.append(el('p', 'pg-rounding-hint', tLabel('roundingDrift')));
        }
        for (const s of proof.suspects || []) {
          const cIdx = s.nodeId !== null ? (contribByNode.get(s.nodeId) ?? -1) : -1;
          const rowTag = cIdx >= 0 ? 'button' : 'div';
          const row = el(rowTag, 'pg-suspect-row' + (cIdx >= 0 && cIdx === j ? ' is-focused' : ''));
          if (rowTag === 'button') {
            row.type = 'button';
            row.onclick = () => activate(i, cIdx, true);
          }
          const meta = el('span', 'pg-suspect-meta');
          meta.append(
            el('span', 'pg-suspect-badge is-' + s.kind, suspectBadgeText(s.kind)),
            el('span', 'pg-suspect-label', `${s.label}${s.detail ? ` · ${s.detail}` : ''}`),
          );
          const right = el('span', 'pg-suspect-val', moneyFmt(s.value, proof.currency));
          const foot = el('span', 'pg-eq-foot', s.line ? `${tLabel('line')} ${s.line}` : '');
          row.append(meta, right, foot);
          box.append(row);
        }
        children.push(box);
      }

      if (proof.groups && proof.groups.length) {
        const gbox = el('div', 'pg-vat-groups');
        gbox.append(el('div', 'pg-section-kicker', tLabel('vatGroups')));
        const grid = el('div', 'pg-vat-grid');
        for (const g of proof.groups) {
          const chip = el('div', 'pg-vat-chip');
          chip.append(
            el('span', 'pg-vat-key', `${g.key} (${new Intl.NumberFormat(lang).format(g.count)})`),
            el('span', 'pg-vat-sum', moneyFmt(g.sum, proof.currency)),
          );
          grid.append(chip);
        }
        gbox.append(grid);
        children.push(gbox);
      }

      if (pui.open) {
        const explorer = el('div', 'pg-line-explorer');
        explorer.id = explorerId;
        const tools = el('div', 'pg-line-tools');
        const search = el('input', 'pg-line-search');
        search.type = 'search';
        search.value = pui.query;
        search.placeholder = tLabel('searchLines');
        search.setAttribute('aria-label', tLabel('searchLines'));

        const sortSel = el('select', 'pg-line-sort');
        sortSel.setAttribute('aria-label', tLabel('sortBy'));
        const sortOpts = [
          ...(suspectByTerm.size ? [['suspects', tLabel('sortSuspects')]] : []),
          ['xml', tLabel('sortXml')],
          ['amount', tLabel('sortAmount')],
          ['closest', tLabel('sortClosest')],
        ];
        for (const [val, lbl] of sortOpts) {
          const opt = el('option', '', lbl);
          opt.value = val;
          if (val === pui.sort) opt.selected = true;
          sortSel.append(opt);
        }
        tools.append(search, sortSel);

        const listBox = el('div', 'pg-line-list');
        const pager = el('div', 'pg-line-pager');
        const absDelta = Math.abs(parseFloat(String(proof.delta || '0').replace(/[^\d.-]/g, '')) || 0);
        if (pui.termsRef !== proof.terms || !pui.indexed) {
          pui.termsRef = proof.terms;
          pui.indexed = proof.terms.map((tm, idx) => ({
            tm,
            idx,
            cIdx: tm.nodeId !== null ? (contribByNode.get(tm.nodeId) ?? -1) : -1,
            num: parseFloat(tm.value) || 0,
            suspect: suspectByTerm.get(idx) || null,
            hay: `${tm.label} ${tm.detail || ''} ${tm.value} ${tm.line || ''} ${tm.bt}`.toLowerCase(),
          }));
        }
        const indexed = pui.indexed;

        const renderWindow = (syncFocusedPage = false) => {
          const qStr = pui.query.trim().toLowerCase();
          let rows = qStr ? indexed.filter((r) => r.hay.includes(qStr)) : indexed.slice();
          if (pui.sort === 'suspects') {
            const rank = (k) => (k === 'line_fault' ? 0 : k === 'exact_delta' ? 1 : k === 'negative_line' ? 2 : 3);
            rows.sort((a, b) => rank(a.suspect) - rank(b.suspect) || a.idx - b.idx);
          } else if (pui.sort === 'amount') {
            rows.sort((a, b) => Math.abs(b.num) - Math.abs(a.num) || a.idx - b.idx);
          } else if (pui.sort === 'closest') {
            rows.sort((a, b) => Math.abs(Math.abs(a.num) - absDelta) - Math.abs(Math.abs(b.num) - absDelta) || a.idx - b.idx);
          }
          const total = rows.length;
          if (syncFocusedPage && j >= 0) {
            const pos = rows.findIndex((r) => r.cIdx === j);
            if (pos >= 0) pui.page = Math.floor(pos / PAGE_SIZE);
          }
          const maxPage = Math.max(0, Math.ceil(total / PAGE_SIZE) - 1);
          if (pui.page > maxPage) pui.page = maxPage;
          const start = pui.page * PAGE_SIZE;
          const slice = rows.slice(start, start + PAGE_SIZE);

          const frag = document.createDocumentFragment();
          if (!slice.length) {
            frag.append(el('div', 'pg-line-empty', tLabel('noMatchingLines')));
          } else {
            for (const r of slice) {
              const cIdx = r.cIdx;
              const tagName = cIdx >= 0 ? 'button' : 'div';
              const item = el(tagName, 'pg-line-row' + (cIdx >= 0 && cIdx === j ? ' is-focused' : ''));
              if (tagName === 'button') {
                item.type = 'button';
                item.onclick = () => activate(i, cIdx, true);
              }
              const left = el('span', 'pg-line-meta');
              if (r.suspect) left.append(el('span', 'pg-suspect-badge is-' + r.suspect, suspectBadgeText(r.suspect)));
              left.append(document.createTextNode(`${r.tm.label}${r.tm.detail ? ` · ${r.tm.detail}` : ''}`));
              const valEl = el('span', 'pg-line-val', display(r.tm.value, 'money', lang));
              const lnEl = el('span', 'pg-eq-foot', r.tm.line ? `${tLabel('line')} ${r.tm.line}` : '');
              item.append(left, valEl, lnEl);
              frag.append(item);
            }
          }
          listBox.replaceChildren(frag);

          const prevBtn = button('pg-pager-btn', tLabel('prevPage'), () => {
            if (pui.page > 0) {
              pui.page -= 1;
              renderWindow(false);
            }
          });
          prevBtn.disabled = pui.page === 0;
          const nextBtn = button('pg-pager-btn', tLabel('nextPage'), () => {
            if (pui.page < maxPage) {
              pui.page += 1;
              renderWindow(false);
            }
          });
          nextBtn.disabled = pui.page >= maxPage;
          const nf = new Intl.NumberFormat(lang);
          const rangeText = total ? `${nf.format(start + 1)}–${nf.format(start + slice.length)} / ${nf.format(total)}` : '0 / 0';
          pager.replaceChildren(prevBtn, el('span', 'pg-pager-range', rangeText), nextBtn);
        };

        search.oninput = () => {
          pui.query = search.value;
          pui.page = 0;
          renderWindow(false);
        };
        sortSel.onchange = () => {
          pui.sort = sortSel.value;
          pui.page = 0;
          renderWindow(false);
        };
        renderWindow(true);
        explorer.append(tools, listBox, pager);
        children.push(explorer);
      }
    }
  } else if (decimal.test(eq.expectedValue) && eq.lhs) {
    // Fallback arithmetic bar for custom/unknown math rules outside EN 16931
    const flow = el('div', 'pg-eq-flow');
    if (eq.contributors.length > COLLAPSE_TERMS) {
      flow.append(el('span', 'pg-eq-sign', 'Σ'));
      const sumCard = el('div', 'pg-eq-card is-summary');
      const countText = new Intl.NumberFormat(lang).format(eq.contributors.length);
      sumCard.append(
        el('span', 'pg-eq-kicker', `${countText} ${tLabel('itemsTotal')}`),
        el('span', 'pg-eq-val', moneyFmt(eq.expectedValue, eq.unit)),
      );
      flow.append(sumCard);
    } else {
      eq.contributors.forEach((r, k) => {
        if (k > 0) flow.append(el('span', 'pg-eq-sign', eq.operator || '+'));
        const btn = el('button', 'pg-eq-card' + (k === j ? ' is-focused' : ''));
        btn.type = 'button';
        btn.onclick = () => activate(i, k, true);
        const kicker = el('span', 'pg-eq-kicker');
        if (r.bt) kicker.append(el('code', '', r.bt), document.createTextNode(btLabelsByCode.get(r.bt) || ''));
        else kicker.textContent = tLabel('contributor');
        btn.append(
          kicker,
          el('span', 'pg-eq-val', moneyFmt(r.value, eq.unit)),
          el('span', 'pg-eq-foot', r.span ? `${tLabel('line')} ${r.span.line}` : ''),
        );
        flow.append(btn);
      });
    }
    if (eq.contributors.length) flow.append(el('span', 'pg-eq-sign', '='));
    const expCard = el('div', 'pg-eq-card is-expected');
    expCard.append(
      el('span', 'pg-eq-kicker', tLabel('shouldBe')),
      el('span', 'pg-eq-val', moneyFmt(eq.expectedValue, eq.unit)),
    );
    flow.append(expCard, el('span', 'pg-eq-sign is-neq', '≠'));
    const actCard = el('button', 'pg-eq-card is-actual' + (j === -1 ? ' is-focused' : ''));
    actCard.type = 'button';
    actCard.onclick = () => activate(i, -1, true);
    actCard.append(
      el('span', 'pg-eq-kicker', tLabel('yourInvoice')),
      el('span', 'pg-eq-val', moneyFmt(eq.lhs, eq.unit)),
      el('span', 'pg-eq-foot', v.span ? `${tLabel('line')} ${v.span.line}` : ''),
    );
    flow.append(actCard);
    children.push(flow);
  }

  // 2. Verified Consistent Repair Plan (Minimal Correction Subset) + Advisory ERP Hypothesis
  const matchingPlans = cluster
    ? (diagnosis?.repairPlans || []).filter((p) => p.clusterId === cluster.id)
    : [];
  const autoPlan = matchingPlans.find((p) => p.strategy === 'auto_edits' && p.edits?.length > 1) || null;
  const advisoryPlan = matchingPlans.find((p) => p.strategy === 'advisory' && p.advisoryDeltas?.length) || null;
  if (autoPlan) {
    const planCard = el('div', 'pg-repair-plan');
    const planHead = el('div', 'pg-repair-head');
    planHead.append(el('strong', '', `${tLabel('consistentPlan')} (${autoPlan.edits.length})`));
    const badgeHost = el('span', 'pg-plan-badge-host');
    const renderPlanBadge = () => {
      badgeHost.replaceChildren();
      if (autoPlan.impact?.verified) {
        const zeroNew = !autoPlan.impact.introduces?.length;
        const textBadge = `✓ ${tLabel('resolvesRules')} ${autoPlan.impact.resolves.length} · ${
          zeroNew
            ? tLabel('zeroNewErrors')
            : `⚠ ${tLabel('triggersRules')} ${autoPlan.impact.introduces.join(', ')}`
        }`;
        badgeHost.append(el('span', 'pg-plan-badge ' + (zeroNew ? 'is-clean' : 'is-warn'), textBadge));
      } else if (canApplyPlan()) {
        const rev = state.revision;
        const simBtn = button('pg-btn pg-plan-verify', tLabel('verifyDryRun'), async () => {
          simBtn.disabled = true;
          try {
            const res = await simulateEditsInWorker(autoPlan.edits);
            if (state.revision === rev && res?.impact) {
              autoPlan.impact = res.impact;
              renderPlanBadge();
            }
          } catch (err) {
            simBtn.disabled = false;
            alertUser(err?.message || String(err));
          }
        });
        badgeHost.append(simBtn);
      }
    };
    renderPlanBadge();
    planHead.append(badgeHost);
    planCard.append(planHead);

    const editsList = el('div', 'pg-plan-edits');
    for (const ed of autoPlan.edits.slice(0, 12)) {
      const edRow = el('div', 'pg-plan-edit-row');
      const edJump = button('pg-jump-chip', `${ed.bt} · ${tLabel('line')} ${ed.line}`, () => {
        jumpToEditorLine(ed.line, `${ed.bt} · ${tLabel('line')} ${ed.line}`, edJump);
      });
      const diffVal = el(
        'span',
        'pg-plan-diff',
        `${moneyFmt(ed.from, ed.currency)} → ${moneyFmt(ed.to, ed.currency)}`,
      );
      diffVal.dir = 'ltr';
      edRow.append(edJump, diffVal);
      editsList.append(edRow);
    }
    if (autoPlan.edits.length > 12) {
      editsList.append(
        el('div', 'pg-plan-more', `+${autoPlan.edits.length - 12} ${tLabel('moreEdits')}`),
      );
    }
    planCard.append(editsList);

    if (canApplyPlan()) {
      const rev = state.revision;
      planCard.append(
        button(
          'pg-btn pg-btn-accent pg-repair-apply',
          `${tLabel('applyConsistentSet')} (${autoPlan.edits.length})`,
          () => {
            if (state.revision === rev) applyMultiEdit(autoPlan.edits);
          },
        ),
      );
    }
    children.push(planCard);
  }
  if (advisoryPlan) {
    const adv = el('details', 'pg-advisory-plan');
    adv.append(el('summary', '', tLabel('advisoryHeaderPlan')));
    const advList = el('ul', 'pg-advisory-list');
    for (const d of advisoryPlan.advisoryDeltas) {
      const lbl = btLabelsByCode.get(d.bt) || d.label;
      advList.append(el('li', '', `${d.bt} (${lbl}): ${d.value}`));
    }
    adv.append(advList);
    children.push(adv);
  }

  if (proof?.cascadesTo?.length) {
    const related = el('div', 'pg-linked');
    related.append(el('span', '', tLabel('affects')));
    for (const id of proof.cascadesTo) {
      const index = state.view.issues.findIndex((item) => item.id === id);
      if (index < 0) related.append(el('span', '', id));
      else related.append(button('pg-related', id, () => {
        activate(index);
        all('.pg-diag-card.is-active .pg-main')[0]?.focus({ preventScroll: true });
      }));
    }
    children.push(related);
  }
  if (canApplyFix(i)) children.push(makeFixButton(i, singleImpact));

  // 3. Universal Semantic BT/BG Reference Strip + Live XML Anchor & Snippet Guide
  if (btRegistry && ['ubl', 'cii'].includes(state.view.meta.innerSyntax || state.view.meta.syntax)) {
    const refs = extractReferencedTerms(v, exp, state.view, btRegistry, lang);
    if (refs.codes.length > 0) {
      const guideKey = `${i}:${v.id}`;
      const guideId = `pg-bt-guide-${i}`;
      if (!state.guideUI.has(guideKey)) {
        // Auto-expand primary missing BT/BG on non-math missing/conditional rules for instant clarity
        state.guideUI.set(guideKey, !proof?.terms?.length && refs.primaryMissing ? refs.primaryMissing : null);
      }

      if (refs.triggers.length > 0) {
        const trigRow = el('div', 'pg-trigger-row');
        trigRow.append(el('span', 'pg-bt-guide-kicker', `↳ ${tLabel('triggerRequires')}:`));
        for (const trig of refs.triggers) {
          const trigBtn = button(
            'pg-jump-chip pg-trigger-chip',
            `${trig.bt} = ${trig.value} (${trig.hint.label})${trig.line ? ` · ${tLabel('line')} ${trig.line}` : ''}`,
            () => {
              if (trig.line) jumpToEditorLine(trig.line, `${trig.bt} · ${tLabel('line')} ${trig.line}`, trigBtn);
            },
          );
          trigRow.append(trigBtn);
        }
        children.push(trigRow);
      }

      const stripHost = el('div', 'pg-guide-block');
      const strip = el('div', 'pg-bt-strip');
      strip.setAttribute('role', 'group');
      strip.setAttribute('aria-label', tLabel('fieldGuide'));
      const drawerSlot = el('div', 'pg-bt-guide-slot');

      const renderGuideDrawer = (focusCode = null) => {
        const selectedCode = state.guideUI.get(guideKey) || null;
        for (const pill of strip.querySelectorAll('.pg-bt-pill')) {
          const active = pill.dataset.code === selectedCode;
          pill.classList.toggle('is-selected', active);
          pill.setAttribute('aria-expanded', String(active));
          if (active) pill.setAttribute('aria-controls', guideId);
          else pill.removeAttribute('aria-controls');
        }
        drawerSlot.replaceChildren();
        let guideCard = null;
        if (selectedCode) {
          guideCard = buildFieldGuideCard(selectedCode, state.view, {
            id: guideId,
            onSelectCode: (nextCode) => {
              state.guideUI.set(guideKey, nextCode);
              renderGuideDrawer(nextCode);
            },
          });
          if (guideCard) drawerSlot.append(guideCard);
        }
        if (focusCode) {
          const matchPill = strip.querySelector(`.pg-bt-pill[data-code="${focusCode}"]`);
          if (matchPill) {
            matchPill.focus({ preventScroll: true });
          } else if (guideCard) {
            guideCard.tabIndex = -1;
            guideCard.focus({ preventScroll: true });
          }
        }
      };

      const presentSet = new Set(state.view.fields.map((f) => f.bt).filter(Boolean));
      for (const code of refs.codes) {
        const isPresent = code.startsWith('BT-')
          ? presentSet.has(code)
          : Boolean(
              (state.view.bgByCode?.get(code)?.members || []).every((m) => presentSet.has(m)) &&
                (state.view.bgByCode?.get(code)?.members?.length || 0) > 0,
            );
        const entry = code.startsWith('BG-') ? state.view.bgByCode?.get(code) : state.view.btByCode?.get(code);
        const label = entry?.labels?.[lang] || entry?.labels?.en || code;
        const pill = button(
          'pg-bt-pill ' + (isPresent ? 'is-present' : 'is-missing'),
          `${isPresent ? '✓' : '✕'} ${code} · ${label}`,
          () => {
            const cur = state.guideUI.get(guideKey);
            state.guideUI.set(guideKey, cur === code ? null : code);
            renderGuideDrawer(code);
          },
        );
        pill.dataset.code = code;
        pill.setAttribute('aria-expanded', 'false');
        strip.append(pill);
      }

      renderGuideDrawer();
      stripHost.append(strip, drawerSlot);
      children.push(stripHost);
    }
  }

  bar.replaceChildren(...children);
}

function focusNote() {
  const v = issue();
  const j = state.activeContributorIndex;
  const eq = state.view?.equations[state.activeIndex];
  const target = j < 0 ? v : v.related_spans[j];
  const bt = j < 0 ? eq?.proof?.target?.bt : eq?.contributors[j]?.bt;
  const desc =
    state.phase === 'parse_error'
      ? tLabel('parse_error')
      : [v.id, bt, j >= 0 ? '∑ ' + tLabel('contributor') : ''].filter(Boolean).join(' · ');
  $('editor-focus-note').textContent =
    desc + (target?.span ? ' · ' + tLabel('line') + ' ' + target.span.line : '');
}

function focusSpan(span, select) {
  const range = spanToRange(editor.state.doc, span);
  if (!range) return;
  const visible = $('root').open && !$('editor-shell').hidden;
  editor.dispatch({
    ...(select ? { selection: { anchor: range.from, head: range.to } } : {}),
    ...(visible ? { effects: EditorView.scrollIntoView(range.from, { y: 'center' }) } : {}),
  });
}

function revealCard() {
  const active = all('.pg-diag-card.is-active')[0];
  if (!active || active.offsetHeight === 0) return;
  const scroller = panel('diagnostics');
  const y = active.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
  if (y >= scroller.scrollTop && y + active.offsetHeight <= scroller.scrollTop + scroller.clientHeight) return;
  scroller.scrollTo({
    top: y - 6,
    behavior: matchMedia('(prefers-reduced-motion:reduce)').matches ? 'instant' : 'smooth',
  });
}

function activate(i, j = -1, jump = false) {
  const v = state.view.issues[i];
  const fromFlow = Boolean(document.activeElement?.closest('.pg-eq-flow'));
  const fromSuspects = Boolean(document.activeElement?.closest('.pg-suspects'));
  const fromExplorer = Boolean(document.activeElement?.closest('.pg-line-explorer'));
  Object.assign(state, { activeIndex: i, activeRuleId: v.id, activeContributorIndex: j });
  if (jump && state.mode !== 'developer') {
    state.mode = 'developer';
    renderFields();
  }
  selectTab(small.matches && jump ? 'xml' : 'diagnostics');
  redrawEquation();
  if (!small.matches) {
    if (fromFlow) all('.pg-eq-card.is-focused')[0]?.focus({ preventScroll: true });
    else if (fromSuspects) all('.pg-suspect-row.is-focused')[0]?.focus({ preventScroll: true });
    else if (fromExplorer) all('.pg-line-row.is-focused')[0]?.focus({ preventScroll: true });
  }
  all('.pg-line-row.is-focused')[0]?.scrollIntoView({ block: 'nearest' });
  focusNote();
  decorate();
  highlightFields();
  const span = j < 0 ? v.span : v.related_spans[j]?.span;
  if (span) focusSpan(span, true);
  revealCard();
  if (small.matches && jump) {
    $('back').focus({ preventScroll: true });
  }
}

// Compact 1-Line Inline Editor Badge (Eliminates triple-duplicated text blocks!)
class InlineBadge extends WidgetType {
  constructor(index, relation) {
    super();
    this.index = index;
    this.relation = relation;
  }
  toDOM() {
    const v = state.view.issues[this.index];
    const eq = state.view.equations[this.index];
    const rel = this.relation;
    const box = el(
      'div',
      'cm-xray-inline cm-xray-inline-' + (rel < 0 ? v.effectiveSeverity : 'related'),
    );
    box.dir = $('root').dir;
    if (rel < 0) {
      const exp = explain(this.index);
      box.append(severity(v), el('code', '', v.id));
      if (eq.proof) {
        const p = eq.proof;
        box.append(
          document.createTextNode(
            `${p.target.bt}: ${moneyFmt(p.target.value, p.currency)} (${tLabel('shouldBe')} ${moneyFmt(p.computed, p.currency)} · ${p.delta})`,
          ),
        );
      } else {
        box.append(document.createTextNode(exp.title));
      }
    } else {
      const c = eq.contributors[rel];
      const lbl = c?.bt ? `${c.bt} · ${btLabelsByCode.get(c.bt) || ''}` : tLabel('contributor');
      const val = c?.value ? `: ${moneyFmt(c.value, eq.unit)}` : '';
      box.append(el('code', '', '∑'), document.createTextNode(`${lbl}${val} — ${v.id}`));
    }
    return box;
  }
}

function decorate(field) {
  const doc = editor.state.doc;
  const marks = [];
  function mark(span, cls, relation) {
    const r = spanToRange(doc, span);
    if (!r) return;
    marks.push(Decoration.mark({ class: cls }).range(r.from, r.to));
    if (relation === undefined) return;
    const line = doc.line(span.line);
    marks.push(
      Decoration.line({
        class:
          relation < 0
            ? 'cm-vm-line-fault'
            : state.activeContributorIndex === relation
              ? 'cm-vm-line-focused'
              : 'cm-vm-line-related',
      }).range(line.from),
    );
    marks.push(
      Decoration.widget({ widget: new InlineBadge(state.activeIndex, relation), block: true, side: 1 }).range(
        line.to,
      ),
    );
  }
  state.view.issues.forEach((v, i) => {
    if (i !== state.activeIndex) mark(v.span, v.effectiveSeverity === 'fatal' ? 'cm-vm-fatal' : 'cm-vm-warn');
    else {
      mark(v.span, 'cm-vm-active-primary', -1);
      const rels = v.related_spans || [];
      if (rels.length <= 24) {
        rels.forEach((r, j) => mark(r.span, 'cm-vm-active-related', j));
      } else {
        const keep = new Set();
        if (state.activeContributorIndex >= 0 && state.activeContributorIndex < rels.length) {
          keep.add(state.activeContributorIndex);
        }
        const proof = state.view.equations[i]?.proof;
        if (proof?.suspects?.length) {
          const suspectNodes = new Set(proof.suspects.map((s) => s.nodeId).filter((n) => n !== null));
          for (let j = 0; j < rels.length && keep.size < 9; j++) {
            if (suspectNodes.has(rels[j].node_id)) keep.add(j);
          }
        }
        for (const j of keep) mark(rels[j].span, 'cm-vm-active-related', j);
      }
    }
  });
  if (field) mark(field.sourceSpan, 'cm-vm-active-cell');
  editor.dispatch({ effects: setDecorationsEffect.of(Decoration.set(marks, true)) });
}

function highlightFields() {
  const v = issue();
  const related = new Set(v?.related_spans?.map((r) => r.node_id));
  for (const row of all('.pg-cell-row')) {
    const node = Number(row.dataset.node);
    row.classList.toggle('is-fault', !Number.isNaN(node) && node === v?.node_id);
    row.classList.toggle('is-related', !Number.isNaN(node) && related.has(node));
  }
}

function renderFields() {
  if (!state.view) return;
  const view = state.view;
  const signed = !!state.file.security || /<(?:[\w.-]+:)?Signature[\s>]/.test(text());

  const rootWrap = el('div', '');

  // Search & Missing BTs Filter Bar
  const bar = el('div', 'pg-fields-bar');
  const search = el('input', 'pg-fields-search');
  search.type = 'search';
  search.placeholder = tLabel('searchFields');
  search.setAttribute('aria-label', search.placeholder);
  search.value = state.fieldQuery;
  search.oninput = () => {
    state.fieldQuery = search.value;
    renderFieldGroups(groupsHost, view, signed);
  };

  const metaRow = el('div', 'pg-fields-meta');
  const populatedUniqueBts = new Set(view.fields.map((f) => f.bt).filter(Boolean)).size;
  const countText = view.btTotal
    ? `${populatedUniqueBts} / ${view.btTotal} EN 16931 BTs (${view.fields.length})`
    : `${view.fields.length} ${tLabel('fields')}`;
  metaRow.append(el('span', '', countText));

  if (view.missingTerms?.length) {
    const lbl = el('label', '');
    const cb = el('input', '');
    cb.type = 'checkbox';
    cb.checked = state.showMissingFields;
    cb.onchange = () => {
      state.showMissingFields = cb.checked;
      renderFieldGroups(groupsHost, view, signed);
    };
    lbl.append(cb, el('span', '', tLabel('showMissing')));
    metaRow.append(lbl);
  }
  bar.append(search, metaRow);
  rootWrap.append(bar);

  const groupsHost = el('div', 'pg-cell-list');
  rootWrap.append(groupsHost);
  renderFieldGroups(groupsHost, view, signed);

  const target = state.mode === 'summary' && !small.matches ? $('invoice') : panel('cells');
  $('invoice').replaceChildren();
  panel('cells').replaceChildren();
  target.replaceChildren(rootWrap);

  highlightFields();
}

function renderFieldGroups(host, view, signed) {
  host.replaceChildren();
  const q = state.fieldQuery.trim().toLowerCase();
  const v = issue();
  const relatedNodes = new Set(v?.related_spans?.map((r) => r.node_id));

  const lifecycle = ['lifecycle_status', 'e_reporting'].includes(view.meta.documentType);
  if (lifecycle && view.events.length) {
    const timeline = el('ol', 'pg-timeline');
    for (const f of view.events) timeline.append(el('li', '', display(f.value, f.kind, lang)));
    host.append(
      el('strong', '', tLabel('reference') + ' · ' + view.references.map((f) => f.value).join(', ')),
      timeline,
    );
  }

  // Build ordered group buckets from btRegistry.groups (+ fallback 'other')
  const groupOrder = view.btGroups?.length
    ? view.btGroups
    : [
        { id: 'document', bg: 'BG-0..BG-3', labels: { [lang]: tLabel('inspection') } },
        { id: 'totals', bg: 'BG-22', labels: { [lang]: tLabel('totals') } },
        { id: 'vat', bg: 'BG-23', labels: { [lang]: tLabel('taxes') } },
        { id: 'seller', bg: 'BG-4..BG-6', labels: { [lang]: tLabel('seller') } },
        { id: 'buyer', bg: 'BG-7..BG-9', labels: { [lang]: tLabel('buyer') } },
        { id: 'lines', bg: 'BG-25..BG-32', labels: { [lang]: tLabel('invoiceLines') } },
        { id: 'other', bg: '', labels: { [lang]: tLabel('auxiliary') } },
      ];

  const buckets = new Map(groupOrder.map((g) => [g.id, { meta: g, present: [], missing: [] }]));
  const fallbackBucket = buckets.get('other') || buckets.get(groupOrder.at(-1).id);

  const matchQuery = (bt, label, value) => {
    if (!q) return true;
    return (
      String(bt || '').toLowerCase().includes(q) ||
      String(label || '').toLowerCase().includes(q) ||
      String(value || '').toLowerCase().includes(q)
    );
  };

  for (const field of view.fields) {
    if (lifecycle && ['amount', 'gross', 'subtotal', 'net', 'payableAmount'].includes(field.key)) continue;
    const label =
      field.labels?.[lang] ||
      field.labels?.en ||
      tLabel(field.key.replace(/^(seller|buyer)Id$/, '$1'));
    if (!matchQuery(field.bt || field.key, label, field.value)) continue;
    const gid =
      field.groupId ||
      (field.group !== null
        ? 'lines'
        : ['subtotal', 'net', 'gross', 'payableAmount', 'payment', 'rounding', 'allowances', 'charges'].includes(field.key)
          ? 'totals'
          : ['tax', 'rate', 'taxCode', 'taxable', 'withholding'].includes(field.key)
            ? 'vat'
            : field.key.startsWith('seller')
              ? 'seller'
              : field.key.startsWith('buyer')
                ? 'buyer'
                : ['documentNumber', 'issueDate', 'currency'].includes(field.key)
                  ? 'document'
                  : 'other');
    (buckets.get(gid) || fallbackBucket).present.push({ field, label });
  }

  if (state.showMissingFields && view.missingTerms?.length) {
    for (const term of view.missingTerms) {
      const label = term.labels?.[lang] || term.labels?.en || term.bt;
      if (!matchQuery(term.bt, label, '')) continue;
      (buckets.get(term.group) || fallbackBucket).missing.push({ term, label });
    }
  }

  const FIELD_BUCKET_LIMIT = 200;
  let renderedCount = 0;
  for (const bucket of buckets.values()) {
    const totalInGroup = bucket.present.length + bucket.missing.length;
    if (!totalInGroup) continue;
    renderedCount += totalInGroup;

    const details = el('details', 'pg-bg-group');
    const isHugeBucket = bucket.present.length > FIELD_BUCKET_LIMIT;
    const hasHighlight =
      !isHugeBucket &&
      bucket.present.some(({ field }) => field.node === v?.node_id || relatedNodes.has(field.node));
    details.open = Boolean(
      q || hasHighlight || ['document', 'totals', 'vat', 'seller', 'buyer'].includes(bucket.meta.id),
    );

    const sum = el('summary', '');
    const left = el('span', 'pg-bg-head-left');
    left.append(
      el('strong', '', bucket.meta.labels?.[lang] || bucket.meta.labels?.en || bucket.meta.id),
      bucket.meta.bg ? el('span', 'pg-bg-code', bucket.meta.bg) : document.createTextNode(''),
    );
    sum.append(left, el('span', 'pg-count', String(bucket.present.length)));
    details.append(sum);

    const body = el('div', 'pg-bg-body');
    const visiblePresent = isHugeBucket ? bucket.present.slice(0, FIELD_BUCKET_LIMIT) : bucket.present;
    for (const { field, label } of visiblePresent) {
      const { value, badge, kind, sourceSpan, node, bt, attrOnly } = field;
      const row = el('div', 'pg-cell-row');
      row.dataset.node = node;
      const jump = button('pg-field-link', '', () => {
        const summaryMode = state.mode === 'summary';
        state.mode = 'developer';
        if (summaryMode) renderFields();
        selectTab(small.matches ? 'xml' : 'cells', jump);
        decorate(field);
        $('editor-focus-note').textContent = `${bt ? bt + ' · ' : ''}${label} · ${tLabel('line')} ${sourceSpan.line}`;
        focusSpan(sourceSpan, true);
        if (small.matches) $('back').focus({ preventScroll: true });
      });
      const titleLine = el('span', '');
      if (bt) titleLine.append(el('span', 'pg-bt-tag', bt));
      titleLine.append(document.createTextNode(label));
      jump.append(
        titleLine,
        el('small', '', `${tLabel('line')} ${sourceSpan.line}${badge ? ` · ${badge}` : ''}`),
      );

      const tax = field.key === 'taxCode' ? tLabel({ '0015': 'tax', VAT: 'tax' }[value] || value) : '';
      const formatted =
        tax ||
        display(value, kind, lang) +
          (kind === 'money' ? ' ' + (field.unit || view.currency) : kind === 'percent' || field.key === 'rate' ? ' %' : '');
      const input = el('input', 'pg-value');
      input.setAttribute('aria-label', `${bt || ''} ${label} · ${tLabel('line')} ${sourceSpan.line}`.trim());
      input.dir = 'auto';
      input.value = formatted;
      input.readOnly = signed || attrOnly || /[<&\\]/.test(value);
      if (!input.readOnly) {
        input.onfocus = () => {
          input.value = value;
          input.select();
        };
        input.onkeydown = (e) => {
          if (e.key === 'Escape') {
            e.preventDefault();
            input.value = value;
          }
          if (['Escape', 'Enter'].includes(e.key)) input.blur();
        };
        input.onblur = () => {
          if (!input.isConnected) return;
          if (input.value !== value) applyEdit(field, input.value);
          input.value = formatted;
        };
      }
      row.append(jump, input);
      if (bt && btRegistry) {
        const openKey = `p:${node}:${bt}`;
        const slotId = `pg-fg-p-${node}-${bt}`;
        const guideSlot = el('div', 'pg-field-guide-slot');
        const infoBtn = button('pg-info-btn', 'ⓘ', () => {
          const isOpen = state.fieldGuideOpen.has(openKey);
          if (isOpen) {
            state.fieldGuideOpen.delete(openKey);
            guideSlot.replaceChildren();
            infoBtn.removeAttribute('aria-controls');
          } else {
            state.fieldGuideOpen.add(openKey);
            const gCard = buildFieldGuideCard(bt, view, { id: slotId, compact: true });
            if (gCard) {
              guideSlot.replaceChildren(gCard);
              infoBtn.setAttribute('aria-controls', slotId);
            }
          }
          infoBtn.setAttribute('aria-expanded', String(!isOpen));
        });
        infoBtn.setAttribute('aria-label', `${tLabel('fieldGuide')} · ${bt} ${label}`);
        const startOpen = state.fieldGuideOpen.has(openKey);
        infoBtn.setAttribute('aria-expanded', String(startOpen));
        row.append(infoBtn);
        body.append(row, guideSlot);
        if (startOpen) {
          const gCard = buildFieldGuideCard(bt, view, { id: slotId, compact: true });
          if (gCard) {
            guideSlot.replaceChildren(gCard);
            infoBtn.setAttribute('aria-controls', slotId);
          }
        }
      } else {
        body.append(row);
      }
    }
    if (isHugeBucket) {
      const more = new Intl.NumberFormat(lang).format(bucket.present.length - FIELD_BUCKET_LIMIT);
      body.append(el('p', 'pg-empty', `+${more} · ${tLabel('searchFields')}`));
    }

    for (const { term, label } of bucket.missing) {
      const row = el('div', 'pg-cell-row is-missing');
      const leftCol = el('div', 'pg-field-link');
      const titleLine = el('span', '');
      titleLine.append(el('span', 'pg-bt-tag', term.bt), document.createTextNode(label));
      leftCol.append(titleLine, el('small', '', term.bg));
      const pill = el(
        'span',
        'pg-missing-pill' + (term.mandatory ? ' is-req' : ''),
        term.mandatory ? tLabel('missingMandatory') : tLabel('missingOptional'),
      );
      row.append(leftCol, pill);
      if (btRegistry) {
        const openKey = `m:${term.bt}`;
        const slotId = `pg-fg-m-${term.bt}`;
        const guideSlot = el('div', 'pg-field-guide-slot');
        const infoBtn = button('pg-info-btn', 'ⓘ', () => {
          const isOpen = state.fieldGuideOpen.has(openKey);
          if (isOpen) {
            state.fieldGuideOpen.delete(openKey);
            guideSlot.replaceChildren();
            infoBtn.removeAttribute('aria-controls');
          } else {
            state.fieldGuideOpen.add(openKey);
            const gCard = buildFieldGuideCard(term.bt, view, { id: slotId, compact: true });
            if (gCard) {
              guideSlot.replaceChildren(gCard);
              infoBtn.setAttribute('aria-controls', slotId);
            }
          }
          infoBtn.setAttribute('aria-expanded', String(!isOpen));
        });
        infoBtn.setAttribute('aria-label', `${tLabel('fieldGuide')} · ${term.bt} ${label}`);
        const startOpen = state.fieldGuideOpen.has(openKey);
        infoBtn.setAttribute('aria-expanded', String(startOpen));
        row.append(infoBtn);
        body.append(row, guideSlot);
        if (startOpen) {
          const gCard = buildFieldGuideCard(term.bt, view, { id: slotId, compact: true });
          if (gCard) {
            guideSlot.replaceChildren(gCard);
            infoBtn.setAttribute('aria-controls', slotId);
          }
        }
      } else {
        body.append(row);
      }
    }

    details.append(body);
    host.append(details);
  }

  if (!renderedCount) host.append(el('p', 'pg-empty', tLabel('noFields')));
  highlightFields();
}

function renderJSON() {
  const copy = button('pg-btn', '⧉ JSON', () => navigator.clipboard.writeText(pre.textContent));
  copy.setAttribute('aria-label', tLabel('copy') + ' JSON');
  const pre = el('pre', 'pg-json-pre', JSON.stringify(state.view.report, null, 2));
  pre.dir = 'ltr';
  panel('json').replaceChildren(copy, pre);
}

function clearBatch() {
  state.batchId++;
  state.files = [];
  $('batch').hidden = true;
  $('files').replaceChildren();
}
function renderBatch() {
  $('batch').hidden = state.files.length < 2;
  if (state.files.length < 2) return;
  const count = state.files.length;
  const done = state.files.filter(item => item.phase !== 'validating').length;
  const errors = state.files.filter(item => ['invalid','load_error','parse_error','mismatch','empty'].includes(item.phase)).length;
  $('count').textContent = tLabel('checkedFiles') + ' · ' + done + ' / ' + count;
  $('progress').max = count;
  $('progress').value = done;
  $('breakdown').textContent = tLabel('attention') + ' · ' + errors;
  const active = $('files').contains(document.activeElement) ? document.activeElement.dataset.index : null;
  const buttons = [];
  for (const [index,item] of state.files.entries()) {
    if (
      $('filter').checked &&
      !['invalid', 'load_error', 'parse_error', 'mismatch', 'empty'].includes(item.phase)
    )
      continue;
    const b = button('pg-btn', '', () => openItem(item));
    b.append(el('span', '', item.file.name));
    b.title = item.file.name;
    b.dataset.index = String(index);
    b.dataset.phase = item.phase;
    b.append(el('small', '', tLabel(item.phase)));
    b.setAttribute('aria-pressed', String(state.file?.item === item));
    buttons.push(b);
  }
  if (!buttons.length && done === count) buttons.push(el('p','',tLabel('noFailures')));
  $('files').replaceChildren(...buttons);
  if (active !== null) buttons.find(b=>b.dataset.index===active)?.focus({preventScroll:true});
}
async function openItem(item) {
  showDocumentName(item.file.name);
  if (state.file?.item) state.file.item.current = text();
  const rev = startLoad();
  try {
    const f = await readFile(item.file);
    if (rev !== state.revision) return;
    f.item = item;
    f.current = item.current;
    await loadFile(f, rev);
    renderBatch();
  } catch (e) {
    item.phase = 'load_error';
    loadError(rev, e);
    renderBatch();
  }
}
async function processBatch(id) {
  const packId = $('pack').value,
    policy = $('policy').value;
  for (const item of state.files) {
    if (id !== state.batchId) return;
    if (item === state.file?.item) continue;
    let phase;
    try {
      const f = await readFile(item.file);
      if (id !== state.batchId) return;
      const r =
        item.current !== undefined
          ? await run({ packId, docText: item.current })
          : await inspectFile(f, packId);
      const model = canonicalDocumentView(r.data, item.current ?? f.original, catalog, pack(), policy, btRegistry);
      phase = !(item.current ?? f.original ?? '').trim() ? 'empty' : !r.data.profile
        ? 'parse_error'
        : !model.report.isValid
          ? 'invalid'
          : packId === 'preview'
            ? 'inspectOnly'
            : model.report.profileMismatch
              ? 'mismatch'
              : 'valid';
    } catch {
      phase = 'load_error';
    }
    if (id !== state.batchId) return;
    if (state.file?.item !== item) item.phase = phase;
    renderBatch();
  }
}
async function openFiles(files) {
  if (!files.length) return;
  if (files.length > 50) return alertUser(tLabel('dropMore'));
  clearBatch();
  $('filter').checked = false;
  state.files = files.map((file) => ({ file, phase: 'validating' }));
  renderBatch();
  const id = state.batchId;
  await openItem(state.files[0]);
  if (id === state.batchId && files.length > 1) processBatch(id);
}
let queuedOpen;
export function requestOpen(files, items = [], captured = null) {
  // DataTransfer is only readable during the drop event.
  const entries = captured ?? items.map((i) => i.webkitGetAsEntry?.()).filter(Boolean);
  if (!$('pack').value) {
    queuedOpen = () => dropped(entries, files);
    return;
  }
  return dropped(entries, files);
}
async function dropped(entries, files) {
  if (!entries.some((e) => e.isDirectory)) return openFiles(files);
  const rev = state.revision;
  const out = [];
  async function visit(entry) {
    if (rev !== state.revision || out.length > 50) return;
    if (entry.isFile) out.push(await new Promise((ok, bad) => entry.file(ok, bad)));
    else {
      const reader = entry.createReader();
      while (out.length <= 50) {
        const list = await new Promise((ok, bad) => reader.readEntries(ok, bad));
        if (!list.length) break;
        for (const child of list) await visit(child);
      }
    }
  }
  try {
    for (const e of entries) await visit(e);
    if (!out.length) throw Error(tLabel('empty'));
    if (rev === state.revision) openFiles(out);
  } catch (e) {
    loadError(rev, e);
  }
}

$('filter').onchange = renderBatch;
$('open-file').onclick = () => $('file-input').click();
$('file-input').onchange = (e) => {
  const files = [...e.target.files];
  e.target.value = '';
  requestOpen(files);
};
$('root').addEventListener(
  'dragover',
  (e) => {
    if (e.dataTransfer.types.includes('Files')) e.preventDefault();
  },
  true,
);
$('root').addEventListener(
  'drop',
  (e) => {
    if (!e.dataTransfer.files.length) return;
    e.preventDefault();
    e.stopPropagation();
    requestOpen([...e.dataTransfer.files], [...e.dataTransfer.items]);
  },
  true,
);
$('sample').onchange = loadSample;
$('pack').onchange = () => {
  const match = SAMPLES.find((sample) => sample.defaultPack === $('pack').value);
  if ($('sample').value && match) {
    if (!state.file || text() === state.file.original) {
      $('sample').value = match.id;
      return loadSample();
    }
    // Keep work on an edited sample as a local copy.
    state.file.sampleId = null;
    showDocumentName(state.file.name);
  }
  recheckDocument();
};
$('policy').onchange = recheckDocument;
function recheckDocument() {
  if (state.file) state.file.packId = $('pack').value;
  recheck();
  if (state.files.length > 1) {
    for (const item of state.files) item.phase = 'validating';
    renderBatch();
    processBatch(++state.batchId);
  }
}
for (const choice of languages) choice.onclick = async () => {
  closePop('languages');
  lang = choice.dataset.lang;
  localize();
  await ensureRuleCatalog(lang);
  renderBatch();
  status(state.phase);
  if (state.view) {
    renderDiagnostics();
    renderFields();
    renderEquation();
    decorate();
    if (issue()) focusNote();
  }
};
$('reset').onclick = () => {
  editor.setState(createState(state.file.original));
  recheck();
};

function closePop(id) {
  const pop = $(id);
  if (pop && typeof pop.hidePopover === 'function') {
    try {
      pop.hidePopover();
    } catch {
      // ignore
    }
  }
}
function ready() {
  return state.lastResult && ['valid', 'invalid'].includes(state.phase);
}
function baseName() {
  return state.file.name.replace(/\.[^.]+$/, '');
}
$('export-json').onclick = () => {
  closePop('export-pop');
  if (ready())
    downloadBlob(
      baseName() + '.valmatik.json',
      JSON.stringify(state.view.report, null, 2),
      'application/json',
    );
};
$('export-sarif').onclick = () => {
  closePop('export-pop');
  if (ready())
    downloadBlob(
      baseName() + '.sarif.json',
      JSON.stringify(
        buildSarif(state.file.name, { ...state.lastResult.data, report: state.view.report }),
        null,
        2,
      ),
      'application/sarif+json',
    );
};
$('save').onclick = $('download').onclick = async () => {
  closePop('export-pop');
  if (!ready()) return;
  const rev = state.revision;
  try {
    if (state.file.format === 'VMT') {
      const data = await run({ type: 'encode', docText: text() });
      if (rev === state.revision)
        downloadBlob(baseName() + '.edited.vmt', data.bytes, 'application/octet-stream');
    } else {
      const ext = state.view.meta.syntax === 'json' ? 'json' : 'xml';
      downloadBlob(baseName() + '.edited.' + ext, text(), 'application/' + ext);
    }
  } catch (e) {
    if (rev === state.revision) alertUser(e.message);
  }
};

async function showEnvelope(rev, initial) {
  const f = state.file,
    source = text();
  const active = () => state.revision === rev;
  try {
    if (f.format === 'PDF') {
      find('tab-pdf').hidden = false;
      if (initial) {
        state.mode = 'developer';
        selectTab('pdf');
        renderFields();
      }
      const pdf = await import('./pdf.js');
      if (active())
        await pdf.showPDF(
          { ...f, modified: source !== f.original },
          panel('pdf'),
          active,
          tLabel,
          state.view.meta,
        );
    }
    if (!active() || (!f.security && !/(?:Signature[\s>]|>\s*(?:QR|PIH)\s*<)/.test(source))) return;
    find('tab-security').hidden = false;
    if (initial) selectTab('security');
    const lib = await import('./envelope.js');
    const details = await lib.inspectEnvelope(source, f, lang, tLabel);
    if (!active()) return;
    panel('security').replaceChildren(el('strong', '', tLabel('security')));
    if (f.security || isSignedXmlSource(source))
      panel('security').append(el('p', '', tLabel('signed')));
    for (const [label, value] of details) {
      const row = el('p', '');
      row.dir = 'auto';
      row.append(el('b', '', label + ' · '), document.createTextNode(value));
      panel('security').append(row);
    }
  } catch (e) {
    if (active()) alertUser(tLabel('unknown') + ' · ' + e.message);
  }
}

async function init() {
  localize();
  const [manifestRes, btRes] = await Promise.all([
    fetch('/packs/ui_manifest.json?v=' + __UI_MANIFEST_REVISION__),
    fetch('/packs/bt_registry.json?v=' + __BT_REGISTRY_REVISION__).catch(() => null),
    ensureRuleCatalog(lang),
  ]);
  catalog = await manifestRes.json();
  if (catalog.schemaVersion !== '1.0') throw Error('ui_manifest');
  if (btRes && btRes.ok) {
    btRegistry = await btRes.json();
    rebuildBtLabels();
  }
  for (const p of catalog.packs) $('pack').add(new Option(p.displayName, p.packId));
  $('pack').add(new Option(tLabel('preview'), 'preview'));
  $('sample').add(Object.assign(new Option('—', ''), { disabled: true, hidden: true }));
  for (const s of SAMPLES) $('sample').add(new Option(tLabel(s.id), s.id));
  if (queuedOpen) {
    const open = queuedOpen;
    queuedOpen = null;
    await open();
  } else if (!state.file && !state.files.length) {
    $('sample').value = SAMPLES[0].id;
    await loadSample();
  } else {
    showDocumentName(state.file?.name || state.files[0].file.name);
  }
}

let initializing;
export function showInspector() {
  layout();
  if (!initializing) {
    $('open-file').disabled = true;
    initializing = init().then(() => { $('open-file').disabled = false; }).catch((e) => {
      initializing = null;
      loadError(state.revision, e);
    });
  } else if (issue()) {
    const j = state.activeContributorIndex;
    focusSpan(j < 0 ? issue().span : issue().related_spans[j]?.span, false);
  }
}
