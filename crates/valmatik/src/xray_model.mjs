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

// The tape uses UTF-8 byte positions. Walk the source once to recover CodeMirror UTF-16 positions.
function fields(source, profile, manifest) {
  const { nodes, syntax } = profile,
    paths = new Map(),
    result = [];
  for (const [key, map] of Object.entries(manifest.fieldMappings)) {
    for (const path of [map[syntax] || map['*'] || []].flat()) {
      const local = path.replace(/\/[\w-]+:/g, '/');
      const leaf = local.split('/').at(-1);
      if (!paths.has(leaf)) paths.set(leaf, []);
      paths.get(leaf).push({ key, local });
    }
  }
  const encoder = new TextEncoder(),
    bytes = encoder.encode(source),
    decode = new TextDecoder();
  let offset = 0,
    pos = 0,
    line = 1,
    lineStart = 0;
  function point(index) {
    const part = decode.decode(bytes.subarray(offset, index));
    for (let i = 0; i < part.length; i++)
      if (part[i] === '\n') {
        line++;
        lineStart = pos + i + 1;
      }
    pos += part.length;
    offset = index;
    return [pos, line, pos - lineStart + 1];
  }
  for (let node = 0; node < nodes.length; node++) {
    const [name, parent, start, len, scheme, unit] = nodes[node];
    if (!len || len > 4096 || start < offset || (!paths.has(name) && syntax !== 'json')) continue;
    let path = '/' + name,
      group = null;
    for (let p = parent, depth = 0; p < node && depth < 64; p = nodes[p][1], depth++) {
      path = '/' + nodes[p][0] + path;
      if (manifest.lineContainers.includes(nodes[p][0])) group = p;
    }
    const mapped = paths
      .get(name)
      ?.find(({ local }) => (local.startsWith('//') ? path.endsWith(local.slice(1)) : path === local));
    if (!mapped && syntax !== 'json') continue;
    const key = mapped?.key || name;
    if (['__proto__', 'constructor', 'prototype'].includes(key)) continue;
    const raw = decode.decode(bytes.subarray(start, start + len));
    const value = raw.trim();
    if (!value || /[<>\r\n]/.test(value)) continue;
    const a = start + encoder.encode(raw.slice(0, raw.indexOf(value))).length,
      b = a + encoder.encode(value).length;
    const [from, row, col] = point(a),
      [to, last, end] = point(b);
    const sourceSpan = {
      line: row,
      end_line: last,
      lsp_utf16_col: col,
      end_lsp_utf16_col: end,
      byte_start: a,
      byte_end: b,
    };
    const kind = monetary.includes(key)
      ? 'money'
      : key === 'rate' || key === 'quantity'
        ? 'number'
        : key === 'issueDate' || key === 'eventDate'
          ? 'date'
          : 'text';
    const badge =
      { '0002': 'SIREN', '0009': 'SIRET', VA: 'VAT' }[scheme] ||
      scheme ||
      (name === 'NIP'
        ? 'NIP'
        : name === 'CompanyID'
          ? profile.ids.some((x) => x.includes('@ae-'))
            ? 'TRN'
            : 'VAT'
          : '');
    result.push({ node, key, value, kind, unit, badge, path, group, sourceSpan, from, to });
  }
  return result;
}

export function canonicalDocumentView(data, source, catalog, pack, mode) {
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
  const cells = profile ? fields(source, profile, manifest) : [];
  const byNode = new Map(cells.map((c) => [c.node, c]));
  const pick = (...keys) => cells.filter((c) => keys.includes(c.key));
  const currency = pick('currency')[0]?.value || '';
  const rows = new Map();
  for (const c of cells) {
    if (c.group === null) continue;
    if (!rows.has(c.group)) rows.set(c.group, { sourceSpan: c.sourceSpan });
    rows.get(c.group)[c.key] = c;
  }
  const issues = Object.values(report.errors).flat();
  const equations = issues.map((v) => {
    const rule = manifest.humanRules[v.id] || {};
    const target = byNode.get(v.node_id);
    const contributors = (v.related_spans || []).map((r) => ({
      ...r,
      value: byNode.get(r.node_id)?.value || r.decimal,
      sourceSpan: r.span,
    }));
    const expectedValue = String(v.expectedValue ?? '')
      .replace(/^==\s*/, '')
      .trim();
    const lhs = target?.value || v.actualValue;
    const fix = rule.quickFix;
    const quickFixTarget =
      fix?.safe === true &&
      fix.type === 'replace_target_with_expected' &&
      target &&
      (!fix.target || fix.target === target.key) &&
      decimal.test(target.value) &&
      decimal.test(expectedValue) &&
      !v.attr_span &&
      target.sourceSpan.byte_start === v.value_span?.byte_start &&
      target.sourceSpan.byte_end === v.value_span?.byte_end &&
      (v.id !== 'BR-CO-10' || (contributors.length && v.formulaHint))
        ? target
        : null;
    return {
      lhs,
      operator: rule.operator || '',
      rhs: contributors.map((c) => c.value),
      contributors,
      expectedValue,
      quickFixTarget,
      rule,
      unit: target?.unit || currency,
    };
  });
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
  if (['money', 'number'].includes(kind) && !decimal.test(input)) return null;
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
  if (['money', 'number'].includes(kind) && decimal.test(value)) {
    return new Intl.NumberFormat(lang, {
      minimumFractionDigits: kind === 'money' ? 2 : 0,
      maximumFractionDigits: Math.min(20, Math.max(2, value.split('.')[1]?.length || 0)),
    }).format(value);
  }
  return value;
}
