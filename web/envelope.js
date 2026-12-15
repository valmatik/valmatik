import { Certificate, ContentInfo, SignedData } from 'pkijs';
import { fromBER } from 'asn1js';
import { SignedXml } from 'xmldsigjs';

const decode = (s) => Uint8Array.from(atob(s.trim()), (c) => c.charCodeAt(0));
const decodeText = (bytes) => new TextDecoder('utf-8', { fatal: true }).decode(bytes);
const all = (node, name) => [...node.getElementsByTagNameNS('*', name)];
const first = (node, name) => all(node, name)[0]?.textContent.trim();
const dn = (name) => name.typesAndValues.map((pair) => pair.value.valueBlock.value).join(', ');
function certificate(cert, lang, t) {
  const format = new Intl.DateTimeFormat(lang, { dateStyle: 'medium' });
  return [
    [t('subject'), dn(cert.subject)],
    [t('issuer'), dn(cert.issuer)],
    ['X.509', format.format(cert.notBefore.value) + ' – ' + format.format(cert.notAfter.value)],
  ];
}
export async function readCMS(bytes) {
  const { offset, result } = fromBER(bytes);
  if (offset !== bytes.length) throw Error('CMS');
  const content = new ContentInfo({ schema: result });
  if (content.contentType !== ContentInfo.SIGNED_DATA) throw Error('CMS SignedData');
  const signed = new SignedData({ schema: content.content });
  const source = decodeText(signed.encapContentInfo.eContent.getValue());
  const signatures = [];
  for (let signer = 0; signer < signed.signerInfos.length; signer++) {
    try {
      signatures.push(await signed.verify({ signer, checkChain: false }));
    } catch {
      signatures.push(null);
    }
  }
  return {
    source,
    security: {
      signatures,
      certificates: signed.certificates?.filter((c) => c instanceof Certificate) || [],
    },
  };
}
export function decodeQR(encoded) {
  const bytes = decode(encoded),
    result = new Map();
  for (let i = 0; i < bytes.length;) {
    const tag = bytes[i++],
      size = bytes[i++];
    if (!size || !tag || i + size > bytes.length || result.has(tag)) throw Error('TLV');
    const part = bytes.slice(i, i + size);
    i += size;
    result.set(tag, tag <= 5 ? decodeText(part) : btoa(String.fromCharCode(...part)));
  }
  return result;
}
async function verifyXML(doc, signature) {
  const refs = all(signature, 'Reference');
  if (!refs.length || refs.length > 32 || !refs.some((r) => !r.getAttribute('URI'))) return null;
  // Only in-document references and known local canonicalization transforms.
  if (
    refs.some((r) => !/^(?:#[\w.-]+)?$/.test(r.getAttribute('URI') || '')) ||
    all(signature, 'Transform').some(
      (t) => !/(enveloped-signature|xml-exc-c14n#|xml-c14n-20010315)$/.test(t.getAttribute('Algorithm')),
    ) ||
    all(signature, 'RetrievalMethod').length
  )
    return null;
  const signed = new SignedXml(doc);
  signed.LoadXml(signature);
  return signed.Verify();
}
export async function inspectEnvelope(source, file, lang, t) {
  const doc = new DOMParser().parseFromString(source, 'application/xml'),
    rows = [];
  const verdict = (x) => t(x == null ? 'unknown' : x ? 'valid' : 'invalid');
  const cms = file.security;
  if (cms) {
    cms.signatures.forEach((ok, i) =>
      rows.push(['CMS / CAdES ' + (i + 1) + ' · Digest', verdict(source === file.original ? ok : null)]),
    );
    for (const cert of cms.certificates) rows.push(...certificate(cert, lang, t));
  }
  const signatures = doc.getElementsByTagNameNS('http://www.w3.org/2000/09/xmldsig#', 'Signature');
  for (const sig of signatures) {
    const label = first(sig, 'QualifyingProperties') ? 'XAdES' : 'XMLDSig';
    let ok = null;
    try {
      ok = await verifyXML(doc, sig);
    } catch (e) {
      if (e.message.includes('Invalid digest')) ok = false;
    }
    rows.push([label + ' · Digest + SignatureValue', verdict(ok)]);
    for (const x of all(sig, 'X509Certificate')) {
      try {
        rows.push(
          ...certificate(new Certificate({ schema: fromBER(decode(x.textContent)).result }), lang, t),
        );
      } catch {
        rows.push(['X.509', t('unknown')]);
      }
    }
  }
  if (signatures.length || cms) rows.push(['PKI', t('trust')]);
  for (const ref of all(doc, 'AdditionalDocumentReference')) {
    const id = first(ref, 'ID'),
      value = first(ref, 'EmbeddedDocumentBinaryObject');
    if (!value) continue;
    if (id === 'PIH') rows.push(['PIH', value]);
    if (id === 'QR') {
      try {
        const labels = [
          '',
          t('seller'),
          'VAT',
          t('eventDate'),
          t('gross'),
          t('tax'),
          'Hash',
          'Signature',
          'Public key',
          'CA',
        ];
        for (const [tag, item] of decodeQR(value)) rows.push(['QR · ' + (labels[tag] || tag), item]);
      } catch {
        rows.push(['QR · TLV', t('invalid')]);
      }
    }
  }
  return rows;
}
