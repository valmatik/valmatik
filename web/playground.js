// ValMatik Live Browser Playground (CodeMirror 6 + Isolated WASM Web Worker)
// Safe DOM node creation only (textContent / createElement). Zero third-party requests. Zero uploads.
'use strict';
import './contact.js';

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

const SAMPLES = [
  {
    id: 'peppol-math-mismatch',
    label: 'Peppol BIS 3.0: BR-CO-10 Math Mismatch (X-Ray)',
    url: '/samples/peppol-math-mismatch.xml',
    defaultPack: 'peppol-bis-3-0',
    fileName: 'peppol-math-mismatch.xml',
  },
  {
    id: 'germany-xrechnung-brde-errors',
    label: 'Germany XRechnung 3.0: BR-DE-15 + BR-DE-18 Errors',
    url: '/samples/germany-xrechnung-brde-errors.xml',
    defaultPack: 'germany-xrechnung-ubl',
    fileName: 'germany-xrechnung-brde-errors.xml',
  },
  {
    id: 'germany-xrechnung-ubl-valid',
    label: 'Germany XRechnung 3.0: Valid KoSIT UBL Invoice',
    url: '/samples/germany-xrechnung-ubl-valid.xml',
    defaultPack: 'germany-xrechnung-ubl',
    fileName: 'germany-xrechnung-ubl-valid.xml',
  },
  {
    id: 'uae-pint-ae-invalid',
    label: 'UAE PINT-AE 2026.11: Bad TRN & VAT Rate Errors',
    url: '/samples/uae-pint-ae-invalid.xml',
    defaultPack: 'uae-pint-ae-2026-11',
    fileName: 'uae-pint-ae-invalid.xml',
  },
  {
    id: 'uae-pint-ae-valid',
    label: 'UAE PINT-AE 2026.11: Valid FTA Tax Invoice',
    url: '/samples/uae-pint-ae-valid.xml',
    defaultPack: 'uae-pint-ae-2026-11',
    fileName: 'uae-pint-ae-valid.xml',
  },
  {
    id: 'peppol-valid',
    label: 'Peppol BIS 3.0: Valid Invoice (0 errors)',
    url: '/samples/peppol-valid.xml',
    defaultPack: 'peppol-bis-3-0',
    fileName: 'peppol-valid.xml',
  },
  {
    id: 'peppol-vat-mismatch',
    label: 'Peppol BIS 3.0: VAT Category Mismatch',
    url: '/samples/peppol-vat-mismatch.xml',
    defaultPack: 'peppol-bis-3-0',
    fileName: 'peppol-vat-mismatch.xml',
  },
  {
    id: 'en16931-cii-sample',
    label: 'CEN EN 16931 CII: Valid D16B Invoice',
    url: '/samples/en16931-cii-sample.xml',
    defaultPack: 'en16931-cii',
    fileName: 'en16931-cii-sample.xml',
  },
  {
    id: 'xray-br-co-10',
    label: 'X-Ray Minimal: 2-Line Sum Blame (618 B pack)',
    url: '/samples/xray-br-co-10.xml',
    defaultPack: 'xray-demo',
    fileName: 'xray-br-co-10.xml',
  },
];

const MAX_FILE_BYTES = 16 * 1024 * 1024;

// Light & Dark syntax palettes (slate + cobalt + emerald + amber + crimson; zero purple/violet)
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
      if (eff.is(setDecorationsEffect)) {
        return eff.value;
      }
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
  if (to <= from) {
    to = Math.min(doc.length, Math.max(from + 1, startLine.to));
  }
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

function initCopyButtons() {
  document.querySelectorAll('.copy-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      const text = btn.getAttribute('data-copy');
      if (!text || !navigator.clipboard) return;
      navigator.clipboard.writeText(text).then(() => {
        const prev = btn.textContent;
        btn.textContent = 'Copied';
        setTimeout(() => {
          btn.textContent = prev;
        }, 1600);
      });
    });
  });
}

function initThemeController(onThemeChange) {
  const html = document.documentElement;
  const toggleBtn = document.getElementById('theme-toggle');
  const toggleLabel = document.getElementById('theme-toggle-label');
  const sunIcon = document.getElementById('theme-icon-sun');
  const moonIcon = document.getElementById('theme-icon-moon');
  const brandLogo = document.getElementById('brand-logo');
  const benchChart = document.getElementById('bench-chart-img');

  function currentTheme() {
    return html.getAttribute('data-theme') === 'dark' ? 'dark' : 'light';
  }

  function applyTheme(mode, persist) {
    const isDark = mode === 'dark';
    html.setAttribute('data-theme', isDark ? 'dark' : 'light');
    if (brandLogo) {
      brandLogo.src = isDark ? '/assets/logo-dark.svg' : '/assets/logo-light.svg';
    }
    if (benchChart) {
      benchChart.src = isDark ? '/assets/saxon-benchmark-dark.svg' : '/assets/saxon-benchmark-light.svg';
    }
    if (toggleBtn) {
      toggleBtn.setAttribute('aria-pressed', isDark ? 'true' : 'false');
      toggleBtn.setAttribute('aria-label', isDark ? 'Switch to light theme' : 'Switch to dark theme');
    }
    if (toggleLabel) {
      toggleLabel.textContent = isDark ? 'Light' : 'Dark';
    }
    if (sunIcon && moonIcon) {
      sunIcon.toggleAttribute('hidden', !isDark);
      moonIcon.toggleAttribute('hidden', isDark);
    }
    if (persist) {
      try {
        localStorage.setItem('valmatik-theme', isDark ? 'dark' : 'light');
      } catch (_e) {
        // Ignore storage restrictions
      }
    }
    if (typeof onThemeChange === 'function') {
      onThemeChange(isDark ? 'dark' : 'light');
    }
  }

  applyTheme(currentTheme(), false);

  if (toggleBtn) {
    toggleBtn.addEventListener('click', () => {
      applyTheme(currentTheme() === 'dark' ? 'light' : 'dark', true);
    });
  }

  return currentTheme;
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
  files: [],
  batchId: 0,
};
let lang = navigator.language.split('-')[0],
  catalog,
  timer;
if (!translations.open[lang]) lang = 'en';
const tLabel = (k) => translations[k]?.[lang] || k;
const pack = () =>
  catalog?.packs.find((p) => p.packId === $('pack').value) || {
    packId: 'preview',
    displayName: tLabel('preview'),
  };
const panel = (name) => $('panel-' + name);
const issue = () => state.view?.issues[state.activeIndex];
const text = () => editor.state.doc.toString();
function button(cls, title, handler) {
  const b = el('button', cls, title);
  b.type = 'button';
  b.onclick = handler;
  return b;
}
function localize() {
  const section = find('playground');
  section.lang = lang;
  section.dir = lang === 'ar' ? 'rtl' : 'ltr';
  $('language').value = lang;
  for (const elem of all('[data-i]')) elem.textContent = tLabel(elem.dataset.i);
  all('button[data-mode]')[1].textContent = 'XML / ' + tLabel('developer');
  $('back').textContent = (lang === 'ar' ? '→ ' : '← ') + tLabel('back');
  $('policy').setAttribute('aria-label', tLabel('profile'));
  for (const type of ['json', 'sarif'])
    $('export-' + type).setAttribute('aria-label', tLabel('export') + ' ' + type.toUpperCase());
  if ($('pack').options.length)
    $('pack').options[$('pack').options.length - 1].textContent = tLabel('preview');
}
const worker = new Worker('/assets/validator.worker.js?v=6', { type: 'module' });
const pending = new Map();
let seq = 0;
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
};
function run(payload) {
  return new Promise((resolve, reject) => {
    const id = ++seq;
    pending.set(id, { resolve, reject });
    worker.postMessage({ type: 'validate', id, ...payload });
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
      EditorView.contentAttributes.of({ 'aria-label': 'XML / JSON', dir: 'ltr' }),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) edited();
      }),
    ],
  });
}
const editor = new EditorView({ state: createState(''), parent: $('editor') });
initCopyButtons();
initThemeController((mode) => editor.dispatch({ effects: theme.reconfigure(getThemeExtensions(mode)) }));
$('wrap').onchange = () =>
  editor.dispatch({ effects: wrapping.reconfigure($('wrap').checked ? EditorView.lineWrapping : []) });
function layout() {
  const summary = state.mode === 'summary' && !small.matches;
  const mobile = small.matches;
  $('root').dataset.layout = state.mode;
  $('root').dataset.mobile = state.mobile;
  $('editor-shell').hidden = summary || (mobile && state.mobile !== 'xml');
  $('invoice').hidden = !summary;
  find('tab-cells').hidden = summary || mobile;
  find('tab-json').hidden = summary;
  $('policy').hidden = summary;
  all('.pg-inspector')[0].hidden = mobile && state.mobile === 'xml';
  $('back').hidden = !mobile || state.mobile !== 'xml';
  $('xray-bar').hidden = !issue() || (mobile && state.mobile !== 'diagnostics');
  for (const b of all('button[data-mode]'))
    b.setAttribute('aria-pressed', String(state.mode === b.dataset.mode));
  for (const b of all('[data-view]')) b.setAttribute('aria-pressed', String(state.mobile === b.dataset.view));
  for (const b of all('[data-tab]')) {
    const selected = b.dataset.tab === state.tab;

    b.setAttribute('aria-pressed', String(selected));
    panel(b.dataset.tab).hidden = !selected;
  }
  editor.requestMeasure();
}
function selectTab(tab) {
  state.tab = tab;
  state.mobile = tab === 'cells' ? 'cells' : tab === 'xml' ? 'xml' : 'diagnostics';
  if (tab === 'xml') state.tab = 'diagnostics';
  layout();
}
for (const b of all('[data-tab],[data-view]')) b.onclick = () => selectTab(b.dataset.tab || b.dataset.view);
for (const b of all('button[data-mode]'))
  b.onclick = () => {
    state.mode = b.dataset.mode;
    selectTab('diagnostics');
    renderFields();
    if (state.mode === 'developer' && issue()) focusSpan(issue().span, false);
  };
small.onchange = () => {
  selectTab('diagnostics');
  renderFields();
};
$('back').onclick = () => {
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
  const message =
    mismatch && phase === 'valid'
      ? tLabel('mismatch')
      : ok && preview
        ? (phase === 'invalid' ? tLabel('invalid') + ' · ' : '') + tLabel('preview')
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
  $('diag-count').textContent = view?.issues.length || 0;
  $('cell-count').textContent = view?.fields.length || 0;
  all('[data-view]')[0].textContent = tLabel('diagnostics') + ' (' + $('diag-count').textContent + ')';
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
        current.specVersion,
        tLabel('effective') + ' ' + (current.effectiveFrom || '—'),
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
  for (const n of all('.pg-panel,#pg-xray-bar,#pg-drift')) n.replaceChildren();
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
  state.file = f;
  editor.setState(createState(f.current ?? f.original));
  if (!text().trim()) return invalidate('empty');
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
  const view = canonicalDocumentView(result.data, result.source, catalog, pack(), $('policy').value);
  if (result.source !== text()) {
    for (const field of view.fields) {
      const r = spanToRange(editor.state.doc, field.sourceSpan);
      if (r) Object.assign(field, r);
    }
  }
  const parse = !result.data.profile || view.issues.some((v) => v.source === 'Parser');
  state.lastResult = result;
  state.view = view;
  state.activeIndex = view.issues.length ? 0 : -1;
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
        '⚠ ' +
          tLabel('mismatch') +
          ' · ' +
          view.meta.standard +
          ' · ' +
          tLabel('pack') +
          ' ' +
          pack().displayName,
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
    focusNote();
    if (scroll) focusSpan(issue().span, false);
  }
  if (!parse) showEnvelope(rev, scroll);
}
async function loadSample() {
  const sample = SAMPLES.find((s) => s.id === $('sample').value);
  if (!sample) return;
  clearBatch();
  const rev = startLoad();
  try {
    const r = await fetch(sample.url);
    if (!r.ok) throw Error('HTTP ' + r.status);
    const f = await readFile(new File([await r.blob()], sample.fileName));
    if (rev !== state.revision) return;
    $('pack').value = sample.defaultPack;
    await loadFile(f, rev);
  } catch (e) {
    loadError(rev, e);
  }
}

function summary(i) {
  const v = state.view.issues[i],
    eq = state.view.equations[i],
    { rule, unit, lhs, expectedValue } = eq;
  if (state.phase === 'parse_error')
    return tLabel('parse_error') + ' · ' + tLabel('line') + ' ' + (v.span?.line || 1);
  const money = (s) => display(s, 'money', lang);
  const values = { found: money(lhs), expected: money(expectedValue), currency: unit };
  const template = rule[lang] || rule.en;
  if (template) return template.replace(/\{(\w+)\}/g, (_, k) => values[k] ?? '');
  const msg = rule.template ? tLabel(rule.template) : v.message?.replace(/^\[[^\]]+\]\s*-?\s*/, '') || v.id;
  if (!decimal.test(lhs) || !decimal.test(expectedValue)) return msg;
  const lineSum = eq.operator === '+' && eq.rhs.length <= 8 ? ' (' + eq.rhs.map(money).join(' + ') + ')' : '';
  const diff = difference(lhs, expectedValue);
  return (
    msg +
    ' ' +
    tLabel('found') +
    ' ' +
    values.found +
    ' ' +
    unit +
    ' · ' +
    tLabel('expected') +
    ' ' +
    values.expected +
    ' ' +
    unit +
    lineSum +
    ' · ' +
    tLabel('diff') +
    ' ' +
    money(diff) +
    ' ' +
    unit
  );
}
function applyEdit(field, value) {
  const change = editValue(text(), field, value, state.view.meta.innerSyntax === 'json');
  if (!change) {
    alertUser(tLabel('invalid') + ' · ' + tLabel(field.key));
    return false;
  }
  editor.dispatch({ changes: change });
  clearTimeout(timer);
  validate(state.revision, text(), true);
  return true;
}
function addFix(parent, i) {
  const eq = state.view.equations[i],
    rev = state.revision;
  if (
    !eq.quickFixTarget ||
    state.view.report.profileMismatch ||
    state.file?.security ||
    /<(?:[\w.-]+:)?Signature[\s>]/.test(text())
  )
    return;
  parent.append(
    button('pg-btn pg-btn-accent pg-quick-fix', tLabel('fix') + ' ' + eq.expectedValue, () => {
      if (state.revision === rev) applyEdit(eq.quickFixTarget, eq.expectedValue);
    }),
  );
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
    const card = el('article', 'pg-diag-card');
    const main = button('pg-main', '', () => activate(i));
    const head = el('span', 'pg-diag-head');
    head.append(severity(v), el('span', 'pg-rule-id', v.id));
    if (v.rawSeverity !== v.effectiveSeverity)
      head.append(el('span', '', v.rawSeverity + ' → ' + v.effectiveSeverity + ' · ' + v.policyReason));
    main.append(head, el('span', 'pg-diag-msg', summary(i)));
    const actions = el('div', 'pg-rel-row');
    if (v.span)
      actions.append(
        button('pg-jump-chip pg-jump-fault', '↗ ' + tLabel('line') + ' ' + v.span.line, () =>
          activate(i, -1, true),
        ),
      );
    state.view.equations[i].contributors.forEach((r, j) => {
      if (r.span)
        actions.append(
          button(
            'pg-jump-chip pg-jump-rel',
            '∑ ' + tLabel('contributor') + ' · ' + r.span.line + (r.value ? ' (' + r.value + ')' : ''),
            () => activate(i, j, true),
          ),
        );
    });
    addFix(actions, i);
    const detail = el('details', 'pg-technical');
    detail.append(
      el('summary', '', tLabel('details')),
      el(
        'div',
        '',
        [
          v.id,
          v.span && tLabel('line') + ' ' + v.span.line + ':' + v.span.column,
          v.formulaHint,
          v.message,
          v.focalXpath || v.prettyXpath,
          v.test,
        ]
          .filter(Boolean)
          .join('\n'),
      ),
    );
    detail.lastChild.dir = 'ltr';
    card.append(main, actions, detail);
    list.append(card);
  });
  panel('diagnostics').replaceChildren(list);
}
function renderEquation() {
  const bar = $('xray-bar'),
    v = issue();
  if (!v) return;
  const pills = el('div', 'pg-xray-pills');
  state.view.issues.forEach((item, i) => {
    const b = button('pg-xray-pill' + (item.effectiveSeverity === 'warning' ? ' is-warn' : ''), item.id, () =>
      activate(i),
    );
    pills.append(b);
  });
  const body = el('div', 'pg-xray-eq');
  bar.replaceChildren(pills, el('div', 'pg-xray-title', summary(state.activeIndex)), body);
  redrawEquation();
}
function redrawEquation() {
  const v = issue(),
    i = state.activeIndex,
    j = state.activeContributorIndex;
  if (!v) return;
  all('.pg-xray-pill').forEach((p, k) => {
    p.classList.toggle('is-active', k === i);
    p.setAttribute('aria-pressed', String(k === i));
  });
  all('.pg-diag-card').forEach((card, k) => {
    card.classList.toggle('is-active', i === k);
    card.classList.toggle('is-selected', i === k);
    card.firstChild.setAttribute('aria-pressed', String(i === k));
    [...card.querySelectorAll('.pg-jump-rel')].forEach((b, n) =>
      b.setAttribute('aria-pressed', String(k === i && j === n)),
    );
  });
  const body = all('.pg-xray-eq')[0],
    eq = state.view.equations[i];
  all('.pg-xray-title')[0].textContent = summary(i);
  if (body.dataset.index === String(i)) {
    for (const tile of all('[data-contributor]'))
      tile.classList.toggle('is-focused', Number(tile.dataset.contributor) === j);
    return;
  }
  body.dataset.index = i;
  body.replaceChildren();
  function tile(val, span, index) {
    const btn = button(
      'pg-eq-tile' + (index < 0 ? ' pg-eq-tile-bad' : '') + (index === j ? ' is-focused' : ''),
      val,
      () => activate(i, index),
    );
    btn.dataset.contributor = index;
    btn.append(el('small', '', tLabel('line') + ' ' + span.line));
    body.append(btn);
  }
  eq.contributors.forEach((r, k) => {
    if (k && eq.operator) body.append(el('span', 'pg-eq-op', eq.operator));
    if (r.span) tile(r.value || '↗', r.span, k);
  });
  if (decimal.test(eq.expectedValue)) {
    const exp = el('span', 'pg-eq-tile pg-eq-tile-computed', eq.expectedValue);
    exp.append(el('small', '', tLabel('expected')));
    body.append(exp, el('span', 'pg-eq-op', '≠'));
  }
  if (v.span && (eq.contributors.length || decimal.test(eq.expectedValue))) tile(eq.lhs || v.id, v.span, -1);
}
function focusNote() {
  const v = issue(),
    j = state.activeContributorIndex;
  const target = j < 0 ? v : v.related_spans[j];
  const desc =
    state.phase === 'parse_error'
      ? tLabel('parse_error')
      : v.id + (j < 0 ? '' : ' · ∑ ' + tLabel('contributor'));
  $('editor-focus-note').textContent =
    desc + (target.span ? ' · ' + tLabel('line') + ' ' + target.span.line : '');
}
function focusSpan(span, select) {
  const range = spanToRange(editor.state.doc, span);
  if (!range) return;
  const pgRect = document.getElementById('playground')?.getBoundingClientRect();
  const visible = Boolean(pgRect && pgRect.top < window.innerHeight && pgRect.bottom > 0);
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
  scroller.scrollTo({
    top: y - 6,
    behavior: matchMedia('(prefers-reduced-motion:reduce)').matches ? 'instant' : 'smooth',
  });
}
function activate(i, j = -1, jump = false) {
  const v = state.view.issues[i];
  Object.assign(state, { activeIndex: i, activeRuleId: v.id, activeContributorIndex: j });
  if (jump && state.mode !== 'developer') {
    state.mode = 'developer';
    renderFields();
  }
  selectTab(small.matches && jump ? 'xml' : 'diagnostics');
  redrawEquation();
  focusNote();
  decorate();
  highlightFields();
  const span = j < 0 ? v.span : v.related_spans[j].span;
  focusSpan(span, true);
  revealCard();
  if (small.matches && jump) {
    $('editor-shell').scrollIntoView({ block: 'center' });
    $('back').focus({ preventScroll: true });
  }
}
class Callout extends WidgetType {
  constructor(index, relation) {
    super();
    this.index = index;
    this.relation = relation;
  }
  toDOM() {
    const v = state.view.issues[this.index],
      rel = this.relation;
    const box = el('div', 'cm-xray-callout cm-xray-callout-' + (rel < 0 ? v.effectiveSeverity : 'related'));
    box.dir = find('playground').dir;
    if (rel < 0) {
      box.append(severity(v), el('strong', '', v.id), el('div', '', summary(this.index)));
      addFix(box, this.index);
    } else
      box.append(
        el(
          'strong',
          '',
          '∑ ' + tLabel('contributor') + ' · ' + v.id + ' · ' + (v.related_spans[rel].decimal || ''),
        ),
      );
    return box;
  }
}
function decorate(field) {
  const doc = editor.state.doc,
    marks = [];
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
      Decoration.widget({ widget: new Callout(state.activeIndex, relation), block: true, side: 1 }).range(
        line.to,
      ),
    );
  }
  state.view.issues.forEach((v, i) => {
    if (i !== state.activeIndex) mark(v.span, v.effectiveSeverity === 'fatal' ? 'cm-vm-fatal' : 'cm-vm-warn');
    else {
      mark(v.span, 'cm-vm-active-primary', -1);
      v.related_spans?.forEach((r, j) => mark(r.span, 'cm-vm-active-related', j));
    }
  });
  if (field) mark(field.sourceSpan, 'cm-vm-active-cell');
  editor.dispatch({ effects: setDecorationsEffect.of(Decoration.set(marks, true)) });
}
function highlightFields() {
  const v = issue(),
    related = new Set(v?.related_spans?.map((r) => r.node_id));
  for (const row of all('.pg-cell-row')) {
    const node = Number(row.dataset.node);
    row.classList.toggle('is-fault', node === v?.node_id);
    row.classList.toggle('is-related', related.has(node));
  }
}
function renderFields() {
  if (!state.view) return;
  const view = state.view;
  const list = el('div', 'pg-cell-list');
  const signed = !!state.file.security || /<(?:[\w.-]+:)?Signature[\s>]/.test(text());
  const grouped = state.mode === 'summary' || small.matches;
  const parties = new Set(view.parties),
    totals = new Set(view.totals),
    taxes = new Set(view.taxes);
  const groups = new Map();
  if (grouped) {
    for (const name of ['inspection', 'parties', 'totals', 'taxes', 'invoiceLines', 'auxiliary']) {
      const container = el('div', 'pg-field-group');
      container.append(el('strong', 'pg-group-heading', tLabel(name)));
      groups.set(name, container);
    }
  }
  const lifecycle = ['lifecycle_status', 'e_reporting'].includes(view.meta.documentType);
  if (lifecycle) {
    const timeline = el('ol', 'pg-timeline');
    for (const f of view.events) timeline.append(el('li', '', display(f.value, f.kind, lang)));
    list.append(
      el('strong', '', tLabel('reference') + ' · ' + view.references.map((f) => f.value).join(', ')),
      timeline,
    );
  }
  for (const field of view.fields) {
    const { key, value, badge, kind, sourceSpan, node } = field;
    if (lifecycle && ['amount', 'gross', 'subtotal', 'net', 'payableAmount'].includes(key)) continue;
    const label =
      tLabel(key.replace(/^(seller|buyer)Id$/, '$1')) +
      (badge ? ' · ' + badge : /Id$/.test(key) ? ' · ID' : '');
    const row = el('div', 'pg-cell-row');
    row.dataset.node = node;
    const jump = button('pg-field-link', label, () => {
      const summaryMode = state.mode === 'summary';
      state.mode = 'developer';
      if (summaryMode) renderFields();
      selectTab(small.matches ? 'xml' : 'cells');
      decorate(field);
      $('editor-focus-note').textContent = label + ' · ' + tLabel('line') + ' ' + sourceSpan.line;
      focusSpan(sourceSpan, true);
      if (small.matches) $('editor-shell').scrollIntoView({ block: 'center' });
    });
    jump.append(el('small', '', tLabel('line') + ' ' + sourceSpan.line));
    const tax = key === 'taxCode' ? tLabel({ '0015': 'tax', VAT: 'tax' }[value] || value) : '';
    const formatted =
      tax ||
      display(value, kind, lang) +
        (kind === 'money' ? ' ' + (field.unit || view.currency) : key === 'rate' ? ' %' : '');
    const input = el('input', 'pg-value');
    input.setAttribute('aria-label', label + ' · ' + tLabel('line') + ' ' + sourceSpan.line);
    input.dir = 'auto';
    input.value = formatted;
    input.readOnly = signed || /[<&\\]/.test(value);
    if (!input.readOnly) {
      input.onfocus = () => {
        input.value = value;
        input.select();
      };
      input.onkeydown = (e) => {
        if (e.key === 'Escape') input.value = value;
        if (['Escape', 'Enter'].includes(e.key)) input.blur();
      };
      input.onblur = () => {
        if (!input.isConnected) return;
        if (input.value !== value) applyEdit(field, input.value);
        input.value = formatted;
      };
    }
    row.append(jump, input);
    const section =
      field.group !== null
        ? 'invoiceLines'
        : parties.has(field)
          ? 'parties'
          : totals.has(field)
            ? 'totals'
            : taxes.has(field)
              ? 'taxes'
              : ['documentNumber', 'issueDate', 'currency'].includes(key)
                ? 'inspection'
                : 'auxiliary';
    (groups.get(section) || list).append(row);
  }
  for (const container of groups.values()) if (container.childElementCount > 1) list.append(container);
  if (!view.fields.length) list.append(el('p', 'pg-empty', tLabel('noFields')));
  const target = state.mode === 'summary' && !small.matches ? $('invoice') : panel('cells');
  $('invoice').replaceChildren();
  panel('cells').replaceChildren();
  target.replaceChildren(list);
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
  const buttons = [];
  for (const item of state.files) {
    if (
      $('filter').checked &&
      !['invalid', 'load_error', 'parse_error', 'mismatch', 'empty'].includes(item.phase)
    )
      continue;
    const b = button('pg-btn', item.file.name, () => openItem(item));
    b.append(el('small', '', tLabel(item.phase)));
    b.setAttribute('aria-pressed', String(state.file?.item === item));
    buttons.push(b);
  }
  $('files').replaceChildren(...buttons);
}
async function openItem(item) {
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
      const model = canonicalDocumentView(r.data, item.current ?? f.original, catalog, pack(), policy);
      phase = !r.data.profile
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
  clearBatch();
  $('sample').value = '';
  if (files.length > 50) return loadError(startLoad(), Error('Max. 50'));
  state.files = files.map((file) => ({ file, phase: 'validating' }));
  renderBatch();
  const id = state.batchId;
  await openItem(state.files[0]);
  if (id === state.batchId && files.length > 1) processBatch(id);
}
async function dropped(items, files) {
  const entries = items.map((i) => i.webkitGetAsEntry?.()).filter(Boolean);
  if (!entries.some((e) => e.isDirectory)) return openFiles(files);
  const rev = startLoad();
  clearBatch();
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
  openFiles(files);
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
    dropped([...e.dataTransfer.items], [...e.dataTransfer.files]);
  },
  true,
);
$('sample').onchange = loadSample;
$('pack').onchange = $('policy').onchange = () => {
  recheck();
  if (state.files.length > 1) {
    for (const item of state.files) item.phase = 'validating';
    renderBatch();
    processBatch(++state.batchId);
  }
};
$('language').onchange = () => {
  lang = $('language').value;
  localize();
  renderBatch();
  if (state.file) recheck();
  else status(state.phase);
};
$('reset').onclick = () => {
  editor.setState(createState(state.file.original));
  recheck();
};
function ready() {
  return state.lastResult && ['valid', 'invalid'].includes(state.phase);
}
function baseName() {
  return state.file.name.replace(/\.[^.]+$/, '');
}
$('export-json').onclick = () => {
  if (ready())
    downloadBlob(
      baseName() + '.valmatik.json',
      JSON.stringify(state.view.report, null, 2),
      'application/json',
    );
};
$('export-sarif').onclick = () => {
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
document.addEventListener('click', (e) => {
  for (const menu of all('.pg-menu'))
    if (!menu.contains(e.target) || e.target.closest('button')) menu.open = false;
});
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
    if (f.security || /<(?:[\w.-]+:)?Signature[\s>]/.test(source))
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
  const response = await fetch('/packs/ui_manifest.json?v=6');
  catalog = await response.json();
  if (catalog.schemaVersion !== '1.0') throw Error('ui_manifest');
  for (const p of catalog.packs) $('pack').add(new Option(p.displayName, p.packId));
  $('pack').add(new Option(tLabel('preview'), 'preview'));
  $('sample').add(new Option('—', ''));
  for (const s of SAMPLES) $('sample').add(new Option(s.label, s.id));
  $('sample').value = SAMPLES[0].id;
  if (!state.revision) await loadSample();
}
init().catch((e) => loadError(state.revision, e));
