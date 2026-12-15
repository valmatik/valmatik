export const decimal = /^-?\d+(?:\.\d+)?$/;
const monetary = [
  'subtotal',
  'gross',
  'net',
  'payableAmount',
  'tax',
  'amount',
  'withholding',
  'payment',
  'rounding',
  'allowances',
  'charges',
  'price',
  'taxable',
];

export function difference(left, right) {
  const scale = Math.max(...[left, right].map((x) => x.split('.')[1]?.length || 0));
  function scaled(value) {
    const [whole, fraction = ''] = value.split('.');
    return BigInt(whole + fraction.padEnd(scale, '0'));
  }
  const n = scaled(left) - scaled(right);
  const digits = (n < 0n ? -n : n).toString().padStart(scale + 1, '0');
  return scale ? digits.slice(0, -scale) + '.' + digits.slice(-scale) : digits;
}

const date = /^\d{4}-?\d{2}-?\d{2}$/;

export function detect(profile, catalog, selected) {
  const { root, namespace, ids, syntax } = profile;
  const evidence = ids.join(' ').toLowerCase();
  const type =
    /applicationresponse|receiptadvice|cdar|crossindustrydocumentacknowledgement|upo|potwierdzenie|^imr$|^mls$|acknowledgement|status/i.test(
      root,
    )
      ? 'lifecycle_status'
      : /flux10|reporting|ereport/i.test(root)
        ? 'e_reporting'
        : root === 'DespatchAdvice'
          ? 'despatch'
          : root === 'CreditNote' || ids.includes('381')
            ? 'credit_note'
            : /\b(kor\w*|384)\b/i.test(evidence)
              ? 'correction'
              : 'invoice';
  const local = [
    [/temelfatura|ticarifatura|yatirimtesvik|earsiv|eirsaliye|tr1\.2/, 'UBL-TR'],
    [/zatca|reporting:1\.0|clearance:1\.0/, 'ZATCA'],
    [/cius-fr|ctc-fr/, 'CTC-FR'],
    [/@sg-|@jp-|@eu-/, 'PINT'],
  ].find(([r]) => r.test(evidence));
  const eligible = catalog.packs.filter(
    (p) =>
      p.supportedSyntaxes.some((x) => x === syntax || x.startsWith(syntax + '-')) &&
      (!namespace || !p.detect.namespaces || p.detect.namespaces.includes(namespace)) &&
      (p.documentTypes || catalog.documentTypes).includes(type),
  );
  const explicit = eligible.find((p) =>
    p.detect.customizationIdPatterns?.some((x) => evidence.includes(x.toLowerCase())),
  );
  const generic = eligible.find((p) => p.detect.rootElements?.includes(root));
  const recommended = explicit || (!local && generic);
  const standard =
    explicit?.displayName ||
    local?.[1] ||
    { ksef_fa3: 'KSeF', fatturapa: 'FatturaPA' }[syntax] ||
    (/factur-x/.test(evidence) ? 'Factur-X' : root || syntax);
  const mismatch = explicit
    ? explicit.packId !== selected.packId
    : !eligible.includes(selected) ||
      !!local ||
      (generic && evidence.includes('urn:cen.eu:en16931:2017') && selected.packId !== generic.packId);
  return {
    standard,
    profileVersion: ids.join(' · ') || namespace,
    documentType: type,
    syntax,
    namespace,
    root,
    suggested: mismatch ? recommended?.packId || 'preview' : null,
  };
}

export function applyPolicy(report, policy, mode, profile) {
  const errors = { fatal: [], warning: [], info: [] };
  const levels = ['fatal', 'warning', 'info'];
  for (const [level, list] of Object.entries(report.errors)) {
    for (const item of list) {
      const rawSeverity = item.rawSeverity || level;
      const rule =
        mode === 'profile' &&
        item.source === 'Schematron' &&
        policy.overrides?.find(
          (o) =>
            (o.id === item.id || Object.hasOwn(o.levels || {}, item.id)) &&
            o.reason &&
            (!o.root || o.root === profile?.root) &&
            (!o.profile || o.profile === profile?.customizationId) &&
            (!o.profileContains || profile?.ids.some((x) => x.includes(o.profileContains))),
        );
      const override = rule?.levels?.[item.id] || rule?.severity;
      const effectiveSeverity = levels.includes(override) ? override : rawSeverity;
      errors[effectiveSeverity].push({
        ...item,
        flag: effectiveSeverity,
        rawSeverity,
        effectiveSeverity,
        policyReason: rule?.reason,
      });
    }
  }
  const adjusted = Object.values(errors)
    .flat()
    .some((v) => v.rawSeverity !== v.effectiveSeverity);
  const summary = Object.fromEntries(Object.entries(errors).map(([key, list]) => [key, list.length]));
  const output = { ...report };
  if (adjusted) {
    output.rawBreakdown = output.breakdown;
    delete output.breakdown;
  }
  return {
    ...output,
    errors,
    summary,
    rawSummary: report.summary,
    rawIsValid: report.isValid,
    isValid: !summary.fatal && (report.isValid || report.errors.fatal.length > 0),
    policyMode: mode,
  };
}

const BT_LEGACY_KEY = {
  'BT-1': 'documentNumber',
  'BT-2': 'issueDate',
  'BT-5': 'currency',
  'BT-27': 'seller',
  'BT-28': 'seller',
  'BT-31': 'sellerId',
  'BT-34': 'sellerId',
  'BT-44': 'buyer',
  'BT-45': 'buyer',
  'BT-48': 'buyerId',
  'BT-49': 'buyerId',
  'BT-63': 'representative',
  'BT-106': 'subtotal',
  'BT-107': 'allowances',
  'BT-108': 'charges',
  'BT-109': 'net',
  'BT-110': 'tax',
  'BT-112': 'gross',
  'BT-113': 'payment',
  'BT-114': 'rounding',
  'BT-115': 'payableAmount',
  'BT-116': 'taxable',
  'BT-117': 'tax',
  'BT-118': 'taxCode',
  'BT-119': 'rate',
  'BT-129': 'quantity',
  'BT-131': 'amount',
  'BT-146': 'price',
  'BT-151': 'taxCode',
  'BT-152': 'rate',
};

// Walk UTF-8 bytes once to recover CodeMirror UTF-16 spans for both the full 164-BT EN 16931 registry
// and fallback manifest fieldMappings (KSeF FA(3), FatturaPA, JSON, custom syntaxes).
function fields(source, profile, manifest, btRegistry) {
  const { nodes, syntax } = profile;
  const encoder = new TextEncoder();
  const bytes = encoder.encode(source);
  const decode = new TextDecoder();

  const useBt = Boolean(btRegistry?.terms?.length && (syntax === 'ubl' || syntax === 'cii'));
  const btByLeaf = new Map();
  const legacyByLeaf = new Map();

  if (useBt) {
    for (const term of btRegistry.terms) {
      for (const fullPath of term.paths?.[syntax] || []) {
        const leaf = fullPath.split('/').at(-1);
        if (!btByLeaf.has(leaf)) btByLeaf.set(leaf, []);
        btByLeaf.get(leaf).push({ term, fullPath });
      }
    }
  }
  for (const [key, map] of Object.entries(manifest.fieldMappings || {})) {
    for (const path of [map[syntax] || map['*'] || []].flat()) {
      const local = path.replace(/\/[\w-]+:/g, '/');
      const leaf = local.split('/').at(-1);
      if (!legacyByLeaf.has(leaf)) legacyByLeaf.set(leaf, []);
      legacyByLeaf.get(leaf).push({ key, local });
    }
  }

  // Pre-compute quick sibling/container context for AllowanceCharge (ChargeIndicator) & TaxScheme & Currency
  const chargeFlagByParent = new Map();
  const taxSchemeByParent = new Map();
  let docCurrency = '';
  if (useBt) {
    for (let i = 0; i < nodes.length; i++) {
      const [name, parent, start, len] = nodes[i];
      if (!len || len > 128) continue;
      if (name === 'DocumentCurrencyCode' || name === 'InvoiceCurrencyCode') {
        if (!docCurrency) docCurrency = decode.decode(bytes.subarray(start, start + len)).trim();
      } else if (name === 'ChargeIndicator' || name === 'Indicator') {
        const val = decode.decode(bytes.subarray(start, start + len)).trim().toLowerCase();
        const gp = name === 'Indicator' ? nodes[parent]?.[1] : parent;
        if (gp !== undefined) chargeFlagByParent.set(gp, val === 'true');
      } else if (name === 'ID' && nodes[parent]?.[0] === 'TaxScheme') {
        const gp = nodes[parent]?.[1];
        if (gp !== undefined) {
          taxSchemeByParent.set(gp, decode.decode(bytes.subarray(start, start + len)).trim().toUpperCase());
        }
      }
    }
  }

  let offset = 0;
  let pos = 0;
  let line = 1;
  let lineStart = 0;
  function point(index) {
    if (index < offset) return [pos, line, pos - lineStart + 1];
    const part = decode.decode(bytes.subarray(offset, index));
    for (let i = 0; i < part.length; i++) {
      if (part[i] === '\n') {
        line++;
        lineStart = pos + i + 1;
      }
    }
    pos += part.length;
    offset = index;
    return [pos, line, pos - lineStart + 1];
  }

  // Track XML container elements and their direct children in document order for live XSD-ordered anchor guides.
  // Cap instances per path at 8 so 2,000-line invoices stay O(N) with minimal memory.
  const containers = new Map();
  const containerByNode = new Map();
  const nodeLine = new Map();
  const nodeEndLine = new Map();
  const nodePath = new Array(nodes.length);

  const result = [];
  for (let node = 0; node < nodes.length; node++) {
    const [name, parent, start, len, scheme = '', unit = '', listId = '', mime = ''] = nodes[node];
    let path = '/' + name;
    if (parent < node && nodePath[parent]) {
      path = nodePath[parent] + '/' + name;
    } else {
      for (let p = parent, depth = 0; p < node && depth < 64; p = nodes[p][1], depth++) {
        path = '/' + nodes[p][0] + path;
      }
    }
    nodePath[node] = path;

    if (useBt) {
      let curLine = line;
      if (start > 0 && start >= offset) {
        [, curLine] = point(start);
      } else if (parent < node && nodeLine.has(parent)) {
        curLine = nodeLine.get(parent);
      }
      nodeLine.set(node, curLine);
      nodeEndLine.set(node, curLine);

      // Register container nodes (len === 0) up to 8 occurrences per path
      if (len === 0) {
        let bucket = containers.get(path);
        if (!bucket) {
          bucket = [];
          containers.set(path, bucket);
        }
        if (bucket.length < 8) {
          const entry = { node, name, path, line: curLine, endLine: curLine, children: [] };
          bucket.push(entry);
          containerByNode.set(node, entry);
        }
      }

      // Attach direct child to tracked parent container
      const pEntry = parent < node ? containerByNode.get(parent) : null;
      if (pEntry && pEntry.children.length < 96) {
        pEntry.children.push({ node, name, line: curLine, endLine: curLine });
      }
    }

    const hasBtCandidate = useBt && btByLeaf.has(name);
    const hasLegacyCandidate = legacyByLeaf.has(name) || syntax === 'json';
    if ((!len && !mime) || len > 4096 || (!hasBtCandidate && !hasLegacyCandidate)) continue;

    let group = null;
    let acContainer = null;
    let taxContainer = null;
    for (let p = parent, depth = 0; p < node && depth < 64; p = nodes[p][1], depth++) {
      const pname = nodes[p][0];
      if (manifest.lineContainers.includes(pname) && group === null) group = p;
      if ((pname === 'AllowanceCharge' || pname === 'SpecifiedTradeAllowanceCharge') && acContainer === null)
        acContainer = p;
      if ((pname === 'PartyTaxScheme' || pname === 'TaxCategory') && taxContainer === null) taxContainer = p;
    }

    const matchBt = (entry) => {
      if (entry.fullPath !== path) return false;
      const t = entry.term;
      if (t.chargeIndicator !== undefined && acContainer !== null) {
        const ind = chargeFlagByParent.get(acContainer);
        if (ind !== undefined && ind !== t.chargeIndicator) return false;
      }
      if (t.taxSchemeVat && taxContainer !== null) {
        const ts = taxSchemeByParent.get(taxContainer);
        if (ts && ts !== 'VAT') return false;
      }
      if (t.taxSchemeNotVat && taxContainer !== null) {
        const ts = taxSchemeByParent.get(taxContainer);
        if (!ts || ts === 'VAT') return false;
      }
      if (t.schemeId && scheme !== t.schemeId) return false;
      if (t.excludeSchemeId && scheme === t.excludeSchemeId) return false;
      if (t.accountingCurrencyOnly) {
        if (!unit || !docCurrency || unit === docCurrency) return false;
      } else if (t.bt === 'BT-110' && unit && docCurrency && unit !== docCurrency) {
        return false;
      }
      return true;
    };

    const btMatches = hasBtCandidate ? btByLeaf.get(name).filter(matchBt) : [];
    const primaryBt = btMatches.find((m) => !m.term.attr)?.term || null;
    const attrBt = btMatches.find((m) => m.term.attr)?.term || null;

    let legacyMapped = null;
    if (!primaryBt && !attrBt) {
      legacyMapped = legacyByLeaf
        .get(name)
        ?.find(({ local }) => (local.startsWith('//') ? path.endsWith(local.slice(1)) : path === local));
      if (!legacyMapped && syntax !== 'json') continue;
    }

    const raw = len > 0 ? decode.decode(bytes.subarray(start, start + len)) : '';
    const value = raw.trim();
    if (!value && !(attrBt && mime)) continue;
    if (value && /[<>\r\n]/.test(value)) continue;

    let from = pos;
    let to = pos;
    let sourceSpan = { line, end_line: line, lsp_utf16_col: 1, end_lsp_utf16_col: 1, byte_start: start, byte_end: start };
    if (value && start >= offset) {
      const a = start + encoder.encode(raw.slice(0, raw.indexOf(value))).length;
      const b = a + encoder.encode(value).length;
      const [f0, row, col] = point(a);
      const [t0, last, end] = point(b);
      from = f0;
      to = t0;
      sourceSpan = {
        line: row,
        end_line: last,
        lsp_utf16_col: col,
        end_lsp_utf16_col: end,
        byte_start: a,
        byte_end: b,
      };
    } else if (start >= offset) {
      const [f0, row, col] = point(start);
      from = f0;
      to = f0;
      sourceSpan = { line: row, end_line: row, lsp_utf16_col: col, end_lsp_utf16_col: col, byte_start: start, byte_end: start };
    }

    const badge =
      { '0002': 'SIREN', '0009': 'SIRET', '0088': 'GLN', VA: 'VAT' }[scheme] ||
      scheme ||
      listId ||
      (name === 'NIP'
        ? 'NIP'
        : name === 'CompanyID'
          ? profile.ids.some((x) => x.includes('@ae-'))
            ? 'TRN'
            : 'VAT'
          : '');

    if (primaryBt) {
      const key = BT_LEGACY_KEY[primaryBt.bt] || primaryBt.bt;
      result.push({
        node,
        key,
        bt: primaryBt.bt,
        bg: primaryBt.bg,
        groupId: primaryBt.group,
        labels: primaryBt.labels,
        mandatory: primaryBt.mandatory,
        value,
        kind: primaryBt.kind,
        unit,
        badge,
        path,
        group,
        attrOnly: false,
        sourceSpan,
        from,
        to,
      });
    } else if (legacyMapped || syntax === 'json') {
      const key = legacyMapped?.key || name;
      if (['__proto__', 'constructor', 'prototype'].includes(key)) continue;
      const kind = monetary.includes(key)
        ? 'money'
        : key === 'rate' || key === 'quantity'
          ? 'number'
          : key === 'issueDate' || key === 'eventDate'
            ? 'date'
            : 'text';
      result.push({
        node,
        key,
        bt: null,
        bg: null,
        groupId: null,
        labels: null,
        mandatory: false,
        value,
        kind,
        unit,
        badge,
        path,
        group,
        attrOnly: false,
        sourceSpan,
        from,
        to,
      });
    }

    // Emit attribute-bound BT (BT-130 unitCode, BT-150 unitCode, BT-125 mime/filename)
    if (attrBt) {
      const attrVal = attrBt.attr === 'unitCode' ? unit : attrBt.attr === 'mime' ? mime || '(binary)' : '';
      if (attrVal) {
        result.push({
          node,
          key: attrBt.bt,
          bt: attrBt.bt,
          bg: attrBt.bg,
          groupId: attrBt.group,
          labels: attrBt.labels,
          mandatory: attrBt.mandatory,
          value: attrVal,
          kind: attrBt.kind,
          unit: '',
          badge: attrBt.attr,
          path: path + '/@' + attrBt.attr,
          group,
          attrOnly: true,
          sourceSpan,
          from,
          to,
        });
      }
    }
    if (useBt && sourceSpan.end_line) {
      nodeEndLine.set(node, sourceSpan.end_line);
    }
  }
  // Propagate last descendant line upward so container endLine reflects its full subtree span.
  if (useBt) {
    for (let node = nodes.length - 1; node >= 1; node--) {
      const parent = nodes[node][1];
      if (parent < node) {
        const curEnd = nodeEndLine.get(node) || nodeLine.get(node) || 1;
        if (curEnd > (nodeEndLine.get(parent) || 0)) {
          nodeEndLine.set(parent, curEnd);
        }
      }
    }
    for (const entry of containerByNode.values()) {
      entry.endLine = nodeEndLine.get(entry.node) || entry.line;
      for (const ch of entry.children) {
        ch.endLine = nodeEndLine.get(ch.node) || ch.line;
      }
    }
  }
  return { cells: result, containers };
}

export function canonicalDocumentView(data, source, catalog, pack, mode, btRegistry = null) {
  const profile = data.profile;
  const meta = profile ? detect(profile, catalog, pack) : { syntax: data.sourceKind.toLowerCase() };
  const manifest = {
    ...catalog,
    ...pack,
    fieldMappings: { ...catalog.fieldMappings, ...pack.fieldMappings },
    humanRules: { ...catalog.humanRules, ...pack.humanRules },
  };
  const policyApplicable = !pack.detect?.namespaces || pack.detect.namespaces.includes(profile?.namespace);
  const report = applyPolicy(data.report, policyApplicable ? manifest.severityPolicy : {}, mode, profile);
  report.packId = pack.packId;
  report.specVersion = pack.specVersion;
  report.profileMismatch = Boolean(meta.suggested && meta.suggested !== pack.packId);
  report.validationScope = pack.packId === 'preview' ? 'syntax' : data.layers ? 'rules' : 'syntax';

  const extracted = profile ? fields(source, profile, manifest, btRegistry) : { cells: [], containers: new Map() };
  const cells = extracted.cells;
  const containers = extracted.containers;
  const byNode = new Map();
  for (const c of cells) {
    if (!c.attrOnly && !byNode.has(c.node)) byNode.set(c.node, c);
  }
  const btByCode = new Map();
  const bgByCode = new Map();
  if (btRegistry?.terms) {
    for (const t of btRegistry.terms) btByCode.set(t.bt, t);
  }
  if (btRegistry?.bgs) {
    for (const g of btRegistry.bgs) bgByCode.set(g.bg, g);
  }
  const pick = (...keys) => cells.filter((c) => keys.includes(c.key));
  const currency = pick('currency')[0]?.value || '';
  const rows = new Map();
  for (const c of cells) {
    if (c.group === null) continue;
    if (!rows.has(c.group)) rows.set(c.group, { sourceSpan: c.sourceSpan });
    rows.get(c.group)[c.key] = c;
  }

  // Match structured Rust math proofs onto violations
  const rawProofs = Array.isArray(data.proofs) ? data.proofs : [];
  const rawIssues = Object.values(report.errors).flat();
  const matchedIssues = rawIssues.map((v) => {
    const proof =
      rawProofs.find(
        (p) =>
          p.ruleId === v.id &&
          (p.target?.nodeId === v.node_id || p.target?.line === v.line || !p.target?.nodeId),
      ) || null;
    return { ...v, proof };
  });

  // Sort: Fatal root causes first -> Fatal cascaded -> Warning -> Info
  const sevRank = { fatal: 0, warning: 2, info: 3 };
  const issues = [...matchedIssues].sort((a, b) => {
    const ra = (sevRank[a.effectiveSeverity] ?? 2) + (a.effectiveSeverity === 'fatal' && a.proof && !a.proof.rootCause ? 1 : 0);
    const rb = (sevRank[b.effectiveSeverity] ?? 2) + (b.effectiveSeverity === 'fatal' && b.proof && !b.proof.rootCause ? 1 : 0);
    if (ra !== rb) return ra - rb;
    return (a.span?.line || 0) - (b.span?.line || 0);
  });

  const equations = issues.map((v) => {
    const rule = manifest.humanRules[v.id] || {};
    const target = byNode.get(v.node_id);
    const proof = v.proof || null;
    const contributors = (v.related_spans || []).map((r) => {
      const f = byNode.get(r.node_id);
      return {
        ...r,
        bt: f?.bt || null,
        labels: f?.labels || null,
        value: f?.value || r.decimal,
        sourceSpan: r.span,
      };
    });
    const expectedValue = proof?.computed
      ? String(proof.computed)
      : String(v.expectedValue ?? '')
          .replace(/^==\s*/, '')
          .trim();
    const lhs = proof?.target?.value || target?.value || v.actualValue;
    const fix = rule.quickFix;
    const safeMathFix = Boolean(
      proof &&
        ['BT-106', 'BT-107', 'BT-108', 'BT-109', 'BT-110', 'BT-112', 'BT-115'].includes(proof.target?.bt) &&
        target &&
        !target.attrOnly &&
        decimal.test(target.value) &&
        decimal.test(expectedValue) &&
        !v.attr_span &&
        target.sourceSpan.byte_start === v.value_span?.byte_start &&
        target.sourceSpan.byte_end === v.value_span?.byte_end,
    );
    const safeRuleFix = Boolean(
      fix?.safe === true &&
        fix.type === 'replace_target_with_expected' &&
        target &&
        (!fix.target || fix.target === target.key) &&
        decimal.test(target.value) &&
        decimal.test(expectedValue) &&
        !v.attr_span &&
        target.sourceSpan.byte_start === v.value_span?.byte_start &&
        target.sourceSpan.byte_end === v.value_span?.byte_end &&
        (v.id !== 'BR-CO-10' || (contributors.length && v.formulaHint)),
    );
    return {
      lhs,
      operator: rule.operator || '',
      rhs: contributors.map((c) => c.value),
      contributors,
      expectedValue,
      proof,
      quickFixTarget: safeMathFix || safeRuleFix ? target : null,
      rule,
      unit: proof?.currency || target?.unit || currency,
    };
  });

  // Compute missing EN 16931 Business Terms (for optional "Show missing fields" toggle)
  const presentBts = new Set(cells.map((c) => c.bt).filter(Boolean));
  const missingTerms =
    btRegistry?.terms && (meta.syntax === 'ubl' || meta.syntax === 'cii')
      ? btRegistry.terms.filter((t) => !presentBts.has(t.bt) && t.paths?.[meta.syntax]?.length)
      : [];

  return {
    meta: {
      ...meta,
      envelope: data.envelope,
      syntax: data.sourceKind.startsWith('PDF')
        ? 'hybrid_pdf'
        : data.sourceKind.startsWith('VMT')
          ? 'vmt'
          : meta.syntax,
      innerSyntax: meta.syntax,
    },
    fields: cells,
    containers,
    btByCode,
    bgByCode,
    diagnosis: data.diagnosis || null,
    missingTerms,
    btGroups: btRegistry?.groups || [],
    btTotal: btRegistry?.termCount || 0,
    parties: pick('seller', 'buyer', 'sellerId', 'buyerId', 'representative'),
    totals: pick('subtotal', 'net', 'gross', 'payableAmount'),
    taxes: pick('tax', 'rate', 'taxCode', 'withholding'),
    currency,
    lines: [...rows.values()],
    events: pick('status', 'eventDate'),
    references: pick('reference'),
    equations,
    issues,
    report,
  };
}

export function editValue(source, field, input, json) {
  const { from, to, kind, value } = field;
  if (source.slice(from, to) !== value || !input.trim() || /[\x00-\x1f]/.test(input)) return null;
  if (['money', 'number', 'percent'].includes(kind) && !decimal.test(input)) return null;
  if (kind === 'date') {
    const iso = input.replace(/^(\d{4})(\d\d)(\d\d)$/, '$1-$2-$3');
    if (
      !date.test(input) ||
      !Number.isFinite(Date.parse(iso)) ||
      new Date(iso).toISOString().slice(0, 10) !== iso
    )
      return null;
    if (value.length === 8) input = iso.replaceAll('-', '');
  }
  if (json) {
    const insert = source[from - 1] === '"' ? JSON.stringify(input).slice(1, -1) : input;
    if (source[from - 1] !== '"' && !decimal.test(input)) return null;
    try {
      JSON.parse(source.slice(0, from) + insert + source.slice(to));
    } catch {
      return null;
    }
    return { from, to, insert };
  }
  if (/[<&]/.test(value) || source.slice(from - 9, from) === '<![CDATA[') return null;
  return { from, to, insert: input.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;') };
}

export function display(value, kind, lang) {
  if (kind === 'date' && date.test(value)) {
    const d = new Date(value.replace(/^(\d{4})(\d\d)(\d\d)$/, '$1-$2-$3'));
    if (Number.isFinite(+d)) return new Intl.DateTimeFormat(lang, { timeZone: 'UTC' }).format(d);
  }
  if (['money', 'number', 'percent'].includes(kind) && decimal.test(value)) {
    return new Intl.NumberFormat(lang, {
      minimumFractionDigits: kind === 'money' ? 2 : 0,
      maximumFractionDigits: Math.min(20, Math.max(2, value.split('.')[1]?.length || 0)),
    }).format(value);
  }
  return value;
}
