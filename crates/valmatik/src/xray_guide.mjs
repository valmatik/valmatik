// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Zero-dependency Universal Semantic Field & Live XML Anchor Guide for ValMatik X-Ray.
// Shared across Browser X-Ray and Node test suites.

const GENERIC_XML_TAGS = new Set([
  'ID', 'Name', 'Amount', 'Code', 'Value', 'Description', 'Note', 'Line', 'Percent',
  'TypeCode', 'TaxAmount', 'TaxableAmount', 'BasisAmount', 'CalculatedAmount',
  'Party', 'Item', 'Price', 'Country', 'Address', 'Contact', 'TaxScheme', 'TaxCategory',
  'Invoice', 'CreditNote', 'CrossIndustryInvoice', 'SupplyChainTradeTransaction',
  'ApplicableHeaderTradeAgreement', 'ApplicableHeaderTradeSettlement', 'ApplicableHeaderTradeDelivery',
  'IncludedSupplyChainTradeLineItem', 'SpecifiedLineTradeSettlement', 'SpecifiedLineTradeAgreement',
  'DocumentCurrencyCode', 'InvoiceCurrencyCode', 'LegalMonetaryTotal', 'TaxTotal', 'TaxSubtotal',
  'InvoiceLine', 'CreditNoteLine',
]);

// UBL 2.1 aggregate elements (cac:*); all other EN 16931 UBL leaves use cbc:*.
const UBL_AGGREGATES = new Set([
  'Invoice', 'CreditNote', 'InvoicePeriod', 'OrderReference', 'BillingReference',
  'InvoiceDocumentReference', 'DespatchDocumentReference', 'ReceiptDocumentReference',
  'OriginatorDocumentReference', 'ContractDocumentReference', 'AdditionalDocumentReference',
  'ProjectReference', 'Attachment', 'ExternalReference', 'AccountingSupplierParty',
  'AccountingCustomerParty', 'PayeeParty', 'TaxRepresentativeParty', 'Party',
  'PartyIdentification', 'PartyName', 'PostalAddress', 'AddressLine', 'Country',
  'PartyTaxScheme', 'TaxScheme', 'PartyLegalEntity', 'Contact', 'Delivery',
  'DeliveryLocation', 'Address', 'DeliveryParty', 'PaymentMeans', 'CardAccount',
  'PayeeFinancialAccount', 'FinancialInstitutionBranch', 'PaymentMandate',
  'PayerFinancialAccount', 'PaymentTerms', 'AllowanceCharge', 'TaxCategory',
  'TaxTotal', 'TaxSubtotal', 'LegalMonetaryTotal', 'InvoiceLine', 'CreditNoteLine',
  'OrderLineReference', 'DocumentReference', 'Item', 'BuyersItemIdentification',
  'SellersItemIdentification', 'StandardItemIdentification', 'OriginCountry',
  'CommodityClassification', 'ClassifiedTaxCategory', 'AdditionalItemProperty', 'Price',
]);

const CII_RSM_TAGS = new Set([
  'CrossIndustryInvoice', 'ExchangedDocumentContext', 'ExchangedDocument', 'SupplyChainTradeTransaction',
]);
const CII_UDT_TAGS = new Set(['DateTimeString', 'DateString']);

/**
 * Inspect the root XML header to recover actual namespace prefixes declared in the loaded invoice.
 */
export function detectDocPrefixes(source, syntax) {
  const head = typeof source === 'string' ? source.slice(0, 4096) : '';
  const nsMap = new Map();
  for (const m of head.matchAll(/xmlns(?::([A-Za-z_][\w.-]*))?\s*=\s*["']([^"']+)["']/g)) {
    const prefix = m[1] || '';
    const uri = m[2];
    nsMap.set(uri, prefix);
  }
  if (syntax === 'cii') {
    let rsm = 'rsm';
    let ram = 'ram';
    let udt = 'udt', qdt = 'qdt';
    for (const [uri, p] of nsMap.entries()) {
      if (uri.includes('CrossIndustryInvoice')) rsm = p;
      else if (uri.includes('ReusableAggregateBusinessInformationEntity')) ram = p;
      else if (uri.includes('UnqualifiedDataType')) udt = p;
      else if (uri.includes('QualifiedDataType')) qdt = p;
    }
    return { syntax: 'cii', rsm, ram, udt, qdt };
  }
  let cbc = 'cbc';
  let cac = 'cac';
  let root = '';
  for (const [uri, p] of nsMap.entries()) {
    if (uri.includes('CommonBasicComponents')) cbc = p;
    else if (uri.includes('CommonAggregateComponents')) cac = p;
    else if (uri.includes('schema:xsd:Invoice-2') || uri.includes('schema:xsd:CreditNote-2')) root = p;
  }
  return { syntax: 'ubl', cbc, cac, root };
}

export function qualifyTag(localName, prefixes, parent) {
  if (prefixes.syntax === 'cii') {
    const p = CII_RSM_TAGS.has(localName)
      ? prefixes.rsm
      : CII_UDT_TAGS.has(localName)
        ? (parent === 'FormattedIssueDateTime' ? prefixes.qdt : prefixes.udt)
        : prefixes.ram;
    return p ? `${p}:${localName}` : localName;
  }
  if (localName === 'Invoice' || localName === 'CreditNote') {
    return prefixes.root ? `${prefixes.root}:${localName}` : localName;
  }
  const p = UBL_AGGREGATES.has(localName) ? prefixes.cac : prefixes.cbc;
  return p ? `${p}:${localName}` : localName;
}

export function formatQualifiedPath(slashPath, prefixes) {
  return slashPath
    .split('/')
    .filter(Boolean)
    .map((seg,i,parts) => qualifyTag(seg, prefixes, parts[i-1]))
    .join(' / ');
}

/**
 * Decode a known conditional trigger code (UNCL4461 payment means, UNCL1001 invoice type, UNCL5305 VAT category).
 */
export function decodeCodeHint(term, value, btRegistry, lang = 'en') {
  if (!term?.codelist || !value || !btRegistry?.codeHints) return null;
  const table = btRegistry.codeHints[term.codelist];
  if (!table) return null;
  const key = String(value).trim().toUpperCase();
  const hit = table[key] || table[String(value).trim()];
  if (!hit) return null;
  return {
    codelist: term.codelist,
    code: String(value).trim(),
    label: hit.labels?.[lang] || hit.labels?.en || '',
    requires: Array.isArray(hit.requires) ? hit.requires : [],
  };
}

function buildTagReverseIndex(btRegistry, syntax) {
  const byTag = new Map();
  if (!btRegistry) return byTag;
  const add = (tag, code) => {
    if (!tag || GENERIC_XML_TAGS.has(tag)) return;
    if (!byTag.has(tag)) byTag.set(tag, []);
    const list = byTag.get(tag);
    if (!list.includes(code)) list.push(code);
  };
  for (const bg of btRegistry.bgs || []) {
    for (const p of bg.containers?.[syntax] || []) {
      const leaf = p.split('/').at(-1);
      add(leaf, bg.bg);
    }
  }
  for (const t of btRegistry.terms || []) {
    for (const p of t.paths?.[syntax] || []) {
      const segs = p.split('/').filter(Boolean);
      add(segs.at(-1), t.bt);
      if (segs.length >= 2) {
        const parent = segs.at(-2);
        if (parent === 'PartyIdentification' && t.schemeId === 'SEPA') add('SEPA', t.bt);
      }
    }
  }
  return byTag;
}

/**
 * Extract ordered EN 16931 BT/BG references for any violation by combining:
 * 1. Explicit BT-nn / BG-nn / IBT-nn / IBG-nn mentions in message, formulaHint, and localized explanation.
 * 2. Static AST XML tag read-sets (`diagnosis.ruleTags[v.id]`) and `missing_elements` reverse-mapped to BTs/BGs.
 * 3. Present conditional trigger detection (`BT-81=59`, `BT-3=384`, `BT-118=AE`, etc.) showing why fields are required.
 */
export function extractReferencedTerms(violation, explanation, view, btRegistry, lang = 'en') {
  if (!violation || !btRegistry) return { codes: [], triggers: [], primaryMissing: null };
  const syntax = view?.meta?.innerSyntax || view?.meta?.syntax || 'ubl';
  if (syntax !== 'ubl' && syntax !== 'cii') return { codes: [], triggers: [], primaryMissing: null };

  const validCode = (code) => view.btByCode?.has(code) || view.bgByCode?.has(code);
  const ordered = [];
  const pushCode = (raw) => {
    const code = raw.toUpperCase().replace(/^I(B[TG]-)/, '$1');
    if (validCode(code) && !ordered.includes(code)) ordered.push(code);
  };

  // 1. Explicit BT/BG extraction from text fields
  const texts = [
    violation.message,
    violation.formulaHint,
    explanation?.title,
    explanation?.how,
    explanation?.why,
  ].filter(Boolean);
  for (const txt of texts) {
    for (const m of String(txt).matchAll(/\bI?(B[TG]-\d{1,3})\b/gi)) {
      pushCode(m[1]);
    }
  }

  // 2. Reverse-map missing_elements + Rust static AST ruleTags (works even when messages omit BT codes!)
  const reverseIdx = buildTagReverseIndex(btRegistry, syntax);
  const extraTags = [
    ...(Array.isArray(violation.missing_elements) ? violation.missing_elements : []),
    ...(Array.isArray(view.diagnosis?.ruleTags?.[violation.id]) ? view.diagnosis.ruleTags[violation.id] : []),
  ];
  for (const rawTag of extraTags) {
    const clean = String(rawTag).replace(/^@/, '').split(':').at(-1);
    const hits = reverseIdx.get(clean);
    if (hits && hits.length <= 3) {
      for (const code of hits) pushCode(code);
    }
  }
  // If PaymentMandate or CreditorReferenceID or SEPA is mentioned in ruleTags/formulaHint, surface BT-90 + BG-19
  const hintBlob = (violation.formulaHint || '') + ' ' + extraTags.join(' ');
  if (/SEPA|PaymentMandate|CreditorReferenceID|DirectDebitMandateID/i.test(hintBlob)) {
    for (const c of ['BG-19', 'BT-89', 'BT-90', 'BT-91']) pushCode(c);
  }
  if (/PayeeFinancialAccount|PayeePartyCreditorFinancialAccount/i.test(hintBlob)) {
    for (const c of ['BG-17', 'BT-84']) pushCode(c);
  }
  if (/TaxExemptionReason|ExemptionReason/i.test(hintBlob)) {
    for (const c of ['BT-120', 'BT-121']) pushCode(c);
  }
  if (/BillingReference|InvoiceReferencedDocument/i.test(hintBlob)) {
    for (const c of ['BG-3', 'BT-25']) pushCode(c);
  }

  // Expand BG members only if BG itself is referenced and < 6 codes so far
  for (const code of [...ordered]) {
    if (code.startsWith('BG-') && ordered.length < 6) {
      const bg = view.bgByCode?.get(code);
      if (bg && bg.members.length <= 4) {
        for (const m of bg.members) pushCode(m);
      }
    }
  }

  // 3. Detect active conditional triggers among present fields (BT-81, BT-3, BT-118, BT-151)
  const presentByBt = new Map();
  for (const f of view.fields || []) {
    if (!f.bt) continue;
    if (!presentByBt.has(f.bt)) presentByBt.set(f.bt, []);
    presentByBt.get(f.bt).push(f);
  }

  const triggers = [];
  for (const triggerBt of ['BT-81', 'BT-3', 'BT-118', 'BT-151']) {
    const term = view.btByCode?.get(triggerBt);
    const matches = presentByBt.get(triggerBt) || [];
    for (const f of matches) {
      const hint = decodeCodeHint(term, f.value, btRegistry, lang);
      if (!hint || !hint.requires.length) continue;
      const overlaps =
        ordered.includes(triggerBt) ||
        hint.requires.some((req) => ordered.includes(req)) ||
        (triggerBt === 'BT-81' && /payment|mandate|debit|iban|sepa|bg-1[6789]|bt-8[1-9]|bt-9[01]/i.test(texts.join(' '))) ||
        (triggerBt === 'BT-3' && /preceding|correct|credit|bg-3|bt-25/i.test(texts.join(' '))) ||
        ((triggerBt === 'BT-118' || triggerBt === 'BT-151') && /exempt|reverse|vat|bt-12[01]|bt-48/i.test(texts.join(' ')));
      if (overlaps) {
        if (!ordered.includes(triggerBt)) ordered.unshift(triggerBt);
        for (const req of hint.requires) {
          if (ordered.length < 10) pushCode(req);
        }
        triggers.push({
          bt: triggerBt,
          value: f.value,
          line: f.sourceSpan?.line || null,
          node: f.node,
          hint,
        });
        break;
      }
    }
  }

  const capped = ordered.slice(0, 8);
  const isPresent = (code) => {
    if (code.startsWith('BT-')) return presentByBt.has(code);
    const bg = view.bgByCode?.get(code);
    if (!bg) return false;
    const containerHit = (bg.containers?.[syntax] || []).some((p) => view.containers?.has(p));
    return containerHit || bg.members.some((m) => presentByBt.has(m));
  };
  const primaryMissing = capped.find((c) => !isPresent(c)) || null;

  return { codes: capped, triggers, primaryMissing };
}

function getLineIndent(source, lineNumber) {
  if (!source || !lineNumber || lineNumber < 1) return '  ';
  const lines = source.split(/\r?\n/);
  const raw = lines[lineNumber - 1] || '';
  const m = raw.match(/^([ \t]*)/);
  return m ? m[1] : '  ';
}

/**
 * Resolve either a present BT/BG (returning its exact value, decoded code hint, and line)
 * or a missing BT/BG (returning the deepest existing parent container + W3C XSD-ordered sibling anchor).
 */
export function resolveInsertionAnchor(code, view, source, btRegistry, lang = 'en') {
  const syntax = view?.meta?.innerSyntax || view?.meta?.syntax || 'ubl';
  const isBg = code.startsWith('BG-');
  const entry = isBg ? view.bgByCode?.get(code) : view.btByCode?.get(code);
  if (!entry) return null;

  const prefixes = detectDocPrefixes(source, syntax);

  if (!isBg) {
    const matches = (view.fields || []).filter((f) => f.bt === code);
    if (matches.length > 0) {
      const primary = matches[0];
      return {
        status: 'present',
        kind: 'bt',
        code,
        entry,
        syntax,
        prefixes,
        matches,
        primaryMatch: primary,
        line: primary.sourceSpan?.line || 1,
        path: primary.path,
        qualifiedPath: formatQualifiedPath(primary.path, prefixes),
        codeHint: decodeCodeHint(entry, primary.value, btRegistry, lang),
      };
    }
  } else {
    const containerPaths = entry.containers?.[syntax] || [];
    const presentContainers = [];
    for (const cp of containerPaths) {
      const found = view.containers?.get(cp);
      if (found?.length) presentContainers.push(...found);
    }
    const memberMatches = (view.fields || []).filter((f) => entry.members.includes(f.bt));
    const missingMembers = entry.members.filter((m) => !memberMatches.some((f) => f.bt === m));
    if (presentContainers.length > 0 && missingMembers.length === 0) {
      const first = presentContainers[0];
      return {
        status: 'present',
        kind: 'bg',
        code,
        entry,
        syntax,
        prefixes,
        line: first.line,
        path: first.path,
        qualifiedPath: formatQualifiedPath(first.path, prefixes),
        memberMatches,
        missingMembers: [],
      };
    }
  }

  // Missing BT or BG (or incomplete BG): pick syntax-matched paths matching the loaded root element
  const rawPaths = (isBg ? entry.containers?.[syntax] : entry.paths?.[syntax]) || [];
  const rootName = view.meta?.root || (syntax === 'cii' ? 'CrossIndustryInvoice' : 'Invoice');
  const rootMatched = rawPaths.filter((p) => p.startsWith('/' + rootName + '/') || p === '/' + rootName);
  const candidates = rootMatched.length ? rootMatched : rawPaths;
  if (!candidates.length) return null;

  // Choose candidate with deepest existing container in the loaded XML.
  // For discriminated repeatable wrappers (e.g. BT-90 PartyIdentification[@schemeID='SEPA'],
  // PartyTaxScheme, AllowanceCharge), anchor in the enclosing parent so we emit a new sibling block.
  const DISCRIMINATED_WRAPPERS = new Set(['PartyIdentification', 'PartyTaxScheme', 'AllowanceCharge']);
  const needsNewWrapper =
    !isBg &&
    Boolean(entry.schemeId || entry.taxSchemeVat || entry.taxSchemeNotVat || entry.chargeIndicator !== undefined);

  let best = null;
  for (const fullPath of candidates) {
    const segs = fullPath.split('/').filter(Boolean);
    let startDepth = isBg ? segs.length : segs.length - 1;
    if (needsNewWrapper && startDepth >= 2 && DISCRIMINATED_WRAPPERS.has(segs[startDepth - 1])) {
      startDepth -= 1;
    }
    let foundParent = null;
    let foundDepth = 0;
    for (let d = startDepth; d >= 1; d--) {
      const ancPath = '/' + segs.slice(0, d).join('/');
      const list = view.containers?.get(ancPath);
      if (list && list.length > 0) {
        foundParent = list[0];
        foundDepth = d;
        break;
      }
    }
    // Slight preference for first candidate when depth ties
    if (!best || foundDepth > best.foundDepth) {
      best = { fullPath, segs, foundParent, foundDepth };
    }
  }

  const { fullPath, segs, foundParent, foundDepth } = best;
  const missingSegments = segs.slice(foundDepth);
  const parentTag = foundParent ? foundParent.name : segs[0];
  const parentPath = foundParent ? foundParent.path : '/' + segs[0];
  const parentLine = foundParent ? foundParent.line : 1;

  // Determine exact W3C XSD xs:sequence sibling position inside foundParent
  const insertTopTag = missingSegments[0] || segs.at(-1);
  const seq = btRegistry.xmlOrder?.[syntax]?.[parentTag] || [];
  const targetIdx = seq.indexOf(insertTopTag);

  let afterChild = null;
  let beforeChild = null;
  if (foundParent && foundParent.children.length > 0) {
    if (targetIdx >= 0) {
      for (const ch of foundParent.children) {
        const chIdx = seq.indexOf(ch.name);
        if (chIdx >= 0 && chIdx <= targetIdx) {
          afterChild = ch;
        } else if (chIdx > targetIdx && !beforeChild) {
          beforeChild = ch;
        }
      }
    }
    if (!afterChild && !beforeChild) {
      afterChild = foundParent.children.at(-1);
    }
  }

  const jumpLine = afterChild ? afterChild.endLine || afterChild.line : parentLine;
  const baseIndent = afterChild
    ? getLineIndent(source, afterChild.line)
    : beforeChild
      ? getLineIndent(source, beforeChild.line)
      : getLineIndent(source, parentLine) + '  ';

  const memberStatus = isBg
    ? entry.members.map((m) => ({
        bt: m,
        present: (view.fields || []).some((f) => f.bt === m),
      }))
    : [];

  return {
    status: 'missing',
    occupiedChoice: syntax === 'cii' && (
      (insertTopTag === 'DateTimeString' && foundParent?.children.some(c=>c.name==='DateTime')) ||
      (insertTopTag === 'DateString' && foundParent?.children.some(c=>c.name==='Date'))
    ),
    kind: isBg ? 'bg' : 'bt',
    code,
    entry,
    syntax,
    prefixes,
    fullPath,
    qualifiedPath: formatQualifiedPath(fullPath, prefixes),
    parentPath,
    parentTag,
    parentQualifiedTag: qualifyTag(parentTag, prefixes),
    parentLine,
    missingSegments,
    afterChild: afterChild
      ? { ...afterChild, qualifiedTag: qualifyTag(afterChild.name, prefixes) }
      : null,
    beforeChild: beforeChild
      ? { ...beforeChild, qualifiedTag: qualifyTag(beforeChild.name, prefixes) }
      : null,
    jumpLine,
    indent: baseIndent,
    memberStatus,
  };
}

function renderAttrs(attrsObj, currency) {
  if (!attrsObj) return '';
  return Object.entries(attrsObj)
    .map(([k, v]) => ` ${k}="${String(v).replace('{currency}', currency || 'EUR')}"`)
    .join('');
}

function formatExampleValue(term, syntax) {
  let ex = term.example || 'VALUE';
  if (syntax === 'cii' && term.kind === 'date' && /^\d{4}-\d{2}-\d{2}$/.test(ex)) {
    ex = ex.replaceAll('-', '');
  }
  return ex;
}

/**
 * Synthesize a minimal, XSD-aware, namespace-accurate XML snippet for a missing BT or BG,
 * wrapped ONLY in the missing segments relative to the user's loaded XML.
 */
export function synthesizeXmlSnippet(anchor, view, btRegistry) {
  if (!anchor || anchor.occupiedChoice || anchor.status !== 'missing') return '';
  const { syntax, prefixes, entry, missingSegments, indent } = anchor;
  const currency = view?.currency || 'EUR';
  const step = '  ';

  // Special case: Business Group (BG) snippet renders missing member terms cleanly inside the BG container
  if (anchor.kind === 'bg') {
    const membersToShow = entry.members
      .filter((m) => !(view.fields || []).some((f) => f.bt === m))
      .slice(0, 4);
    const lines = [];
    // Open missing outer segments down to the BG container
    for (let i = 0; i < missingSegments.length; i++) {
      lines.push(`${indent}${step.repeat(i)}<${qualifyTag(missingSegments[i], prefixes)}>`);
    }
    const innerPad = indent + step.repeat(missingSegments.length);
    const bgPath = anchor.fullPath;

    if (syntax === 'ubl' && (entry.bg === 'BG-20' || entry.bg === 'BG-21')) {
      lines.push(`${innerPad}<${qualifyTag('ChargeIndicator', prefixes)}>${entry.bg === 'BG-21' ? 'true' : 'false'}</${qualifyTag('ChargeIndicator', prefixes)}>`);
    }

    let renderedAny = false;
    for (const mCode of membersToShow) {
      const mTerm = view.btByCode?.get(mCode);
      if (!mTerm || mTerm.attr) continue;
      const mPaths = mTerm.paths?.[syntax] || [];
      const relPath = mPaths.find((p) => p.startsWith(bgPath + '/'));
      if (!relPath) continue;
      renderedAny = true;
      const relSegs = relPath.slice(bgPath.length + 1).split('/').filter(Boolean);
      const val = formatExampleValue(mTerm, syntax);
      const attrs = renderAttrs(mTerm.attrs?.[syntax], currency);
      if (relSegs.length === 1) {
        const qt = qualifyTag(relSegs[0], prefixes);
        lines.push(`${innerPad}<${qt}${attrs}>${val}</${qt}>`);
      } else {
        for (let k = 0; k < relSegs.length - 1; k++) {
          lines.push(`${innerPad}${step.repeat(k)}<${qualifyTag(relSegs[k], prefixes)}>`);
        }
        const leafQt = qualifyTag(relSegs.at(-1), prefixes, relSegs.at(-2) || missingSegments.at(-1));
        lines.push(`${innerPad}${step.repeat(relSegs.length - 1)}<${leafQt}${attrs}>${val}</${leafQt}>`);
        for (let k = relSegs.length - 2; k >= 0; k--) {
          lines.push(`${innerPad}${step.repeat(k)}</${qualifyTag(relSegs[k], prefixes)}>`);
        }
      }
    }
    if (!renderedAny && membersToShow.length > 0) {
      const firstTerm = view.btByCode?.get(membersToShow[0]);
      if (firstTerm) {
        lines.push(`${innerPad}<!-- Add ${membersToShow.join(', ')} -->`);
      }
    }
    // Close opened segments
    for (let i = missingSegments.length - 1; i >= 0; i--) {
      lines.push(`${indent}${step.repeat(i)}</${qualifyTag(missingSegments[i], prefixes)}>`);
    }
    return lines.join('\n');
  }

  // Single Business Term (BT)
  const val = formatExampleValue(entry, syntax);
  const attrs = renderAttrs(entry.attrs?.[syntax], currency);

  // Attribute-bound term (e.g. BT-82 @name, BT-130 @unitCode)
  if (entry.attr && missingSegments.length === 0) {
    const leafTag = qualifyTag(anchor.fullPath.split('/').at(-1), prefixes);
    return `${indent}<!-- Set ${entry.attr}="${val}" on <${leafTag}> -->`;
  }

  const segs = missingSegments.length ? missingSegments : [anchor.fullPath.split('/').at(-1)];
  const lines = [];
  for (let i = 0; i < segs.length - 1; i++) {
    const seg = segs[i];
    lines.push(`${indent}${step.repeat(i)}<${qualifyTag(seg, prefixes)}>`);
    if (syntax === 'ubl' && seg === 'AllowanceCharge' && entry.chargeIndicator !== undefined) {
      const ci = qualifyTag('ChargeIndicator', prefixes);
      lines.push(`${indent}${step.repeat(i + 1)}<${ci}>${entry.chargeIndicator ? 'true' : 'false'}</${ci}>`);
    }
  }
  const leafQt = qualifyTag(segs.at(-1), prefixes, anchor.fullPath.split("/").at(-2));
  const leafPad = indent + step.repeat(segs.length - 1);
  lines.push(`${leafPad}<${leafQt}${attrs}>${val}</${leafQt}>`);

  // Add XSD-required companion child when creating a fresh PartyTaxScheme in UBL
  if (syntax === 'ubl' && segs.includes('PartyTaxScheme')) {
    const tsPad = indent + step.repeat(segs.indexOf('PartyTaxScheme') + 1);
    const tsQt = qualifyTag('TaxScheme', prefixes);
    const idQt = qualifyTag('ID', prefixes);
    lines.push(`${tsPad}<${tsQt}><${idQt}>VAT</${idQt}></${tsQt}>`);
  }

  for (let i = segs.length - 2; i >= 0; i--) {
    lines.push(`${indent}${step.repeat(i)}</${qualifyTag(segs[i], prefixes)}>`);
  }
  return lines.join('\n');
}
