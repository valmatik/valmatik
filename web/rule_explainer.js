// ValMatik 2-Tier Universal Rule Explainer (Zero external dependencies, strict CSP)
// Tier A: Deterministic pattern engine covering structural/datatype/decimal/codelist rules in 7 locales for ANY schema.
// Tier B: Lazy-loaded per-locale rule catalogs (/packs/i18n/rules.{lang}.json) with English fallback + BT-term annotator.
'use strict';

import ui from '../crates/valmatik/src/xray_i18n.json' with { type: 'json' };

const CAT_LABELS = {
  math: { en: 'Math', tr: 'Matematik', de: 'Rechnung', fr: 'Calcul', es: 'Cálculo', pl: 'Matematyka', ar: 'حساب' },
  vat: { en: 'VAT / Tax', tr: 'KDV / Vergi', de: 'USt. / Steuer', fr: 'TVA / Taxe', es: 'IVA / Impuesto', pl: 'VAT / Podatek', ar: 'الضريبة' },
  mandatory: { en: 'Required', tr: 'Zorunlu', de: 'Pflichtfeld', fr: 'Obligatoire', es: 'Obligatorio', pl: 'Wymagane', ar: 'إلزامي' },
  id: { en: 'Identifier', tr: 'Kimlik / ID', de: 'Kennung', fr: 'Identifiant', es: 'Identificador', pl: 'Identyfikator', ar: 'معرّف' },
  payment: { en: 'Payment', tr: 'Ödeme', de: 'Zahlung', fr: 'Paiement', es: 'Pago', pl: 'Płatność', ar: 'الدفع' },
  code: { en: 'Code list', tr: 'Kod listesi', de: 'Codeliste', fr: 'Liste de codes', es: 'Lista de códigos', pl: 'Lista kodów', ar: 'قائمة رموز' },
  format: { en: 'Format', tr: 'Biçim', de: 'Format', fr: 'Format', es: 'Formato', pl: 'Format', ar: 'التنسيق' },
  profile: { en: 'Profile', tr: 'Profil', de: 'Profil', fr: 'Profil', es: 'Perfil', pl: 'Profil', ar: 'الملف' },
  schema: { en: 'Structure', tr: 'Yapı / Şema', de: 'Struktur', fr: 'Structure', es: 'Estructura', pl: 'Struktura', ar: 'البنية' },
};

const TIER_A_TEMPLATES = {
  unused_ubl: {
    c: 'schema',
    en: ['Unused UBL element in EN 16931 ({tag})', 'This XML element is outside the EN 16931 core model. Remove it if the recipient rejects extra tags.'],
    tr: ['EN 16931 çekirdeğinde yer almayan UBL alanı ({tag})', 'Bu XML etiketi EN 16931 çekirdek modelinin dışındadır. Alıcı reddediyorsa kaldırın.'],
    de: ['Nicht verwendetes UBL-Element in EN 16931 ({tag})', 'Dieses XML-Element gehört nicht zum EN-16931-Kernmodell.'],
    fr: ['Élément UBL hors noyau EN 16931 ({tag})', 'Cet élément XML ne fait pas partie du modèle EN 16931.'],
    es: ['Elemento UBL no utilizado en EN 16931 ({tag})', 'Este elemento XML está fuera del modelo básico EN 16931. Elimínelo si el destinatario rechaza etiquetas adicionales.'],
    pl: ['Nieużywany element UBL w EN 16931 ({tag})', 'Ten element XML wykracza poza rdzeń modelu EN 16931.'],
    ar: ['عنصر UBL غير مستخدم في EN 16931 ({tag})', 'هذا العنصر خارج النموذج الأساسي EN 16931؛ أزِله إذا رفضه المستلم.'],
  },
  structure: {
    c: 'schema',
    en: ['XML structure or cardinality issue ({tag})', 'Check that this element appears the allowed number of times in the right parent section.'],
    tr: ['XML yapı veya tekrar sayısı hatası ({tag})', 'Bu etiketin doğru üst blok içinde izin verilen sayıda yer aldığını kontrol edin.'],
    de: ['XML-Struktur- oder Kardinalitätsfehler ({tag})', 'Prüfen Sie Position und zulässige Anzahl dieses Elements.'],
    fr: ['Erreur de structure ou cardinalité XML ({tag})', 'Vérifiez la position et le nombre autorisé d’occurrences de cet élément.'],
    es: ['Problema de estructura o cardinalidad XML ({tag})', 'Compruebe que este elemento aparece el número permitido de veces en la sección principal correcta.'],
    pl: ['Błąd struktury lub krotności XML ({tag})', 'Sprawdź położenie i dozwoloną liczbę wystąpień tego elementu.'],
    ar: ['خطأ في بنية XML أو التكرار ({tag})', 'تحقق من وجود العنصر بالعدد المسموح وفي القسم الصحيح.'],
  },
  datatype: {
    c: 'format',
    en: ['Invalid data format ({tag})', 'Check the value format (dates as YYYY-MM-DD, numbers using dot decimals, or required currency/unit attributes).'],
    tr: ['Geçersiz veri biçimi ({tag})', 'Değer biçimini kontrol edin (tarih YYYY-AA-GG, ondalık ayırıcı nokta veya zorunlu birim özniteliği).'],
    de: ['Ungültiges Datenformat ({tag})', 'Prüfen Sie das Format (Datum JJJJ-MM-TT, Punkt als Dezimaltrennzeichen oder Pflichtattribute).'],
    fr: ['Format de donnée invalide ({tag})', 'Vérifiez le format (date AAAA-MM-JJ, décimale avec point ou attributs requis).'],
    es: ['Formato de datos no válido ({tag})', 'Compruebe el formato del valor (fechas como YYYY-MM-DD, números con punto decimal o atributos obligatorios de moneda/unidad).'],
    pl: ['Nieprawidłowy format danych ({tag})', 'Sprawdź format (data RRRR-MM-DD, kropka dziesiętna lub wymagane atrybuty).'],
    ar: ['تنسيق بيانات غير صالح ({tag})', 'تحقق من التنسيق (التاريخ YYYY-MM-DD، النقطة العشرية، أو السمات المطلوبة).'],
  },
  decimal2: {
    c: 'format',
    en: ['Amount has more than 2 decimal places ({tag})', 'Round monetary amounts to at most 2 decimal places (for example, 100.00).'],
    tr: ['Tutarda 2 ondalık basamaktan fazla rakam var ({tag})', 'Parasal tutarları en fazla 2 ondalık basamağa yuvarlayın (ör. 100.00).'],
    de: ['Betrag hat mehr als 2 Nachkommastellen ({tag})', 'Runden Sie Geldbeträge auf maximal 2 Nachkommastellen (z. B. 100.00).'],
    fr: ['Montant avec plus de 2 décimales ({tag})', 'Arrondissez les montants monétaires à 2 décimales maximum (ex. 100.00).'],
    es: ['El importe tiene más de 2 decimales ({tag})', 'Redondee los importes monetarios a un máximo de 2 decimales (por ejemplo, 100.00).'],
    pl: ['Kwota ma więcej niż 2 miejsca po przecinku ({tag})', 'Zaokrąglij kwoty pieniężne maksymalnie do 2 miejsc po przecinku.'],
    ar: ['المبلغ يحتوي على أكثر من خانتين عشريتين ({tag})', 'قرّب المبالغ المالية إلى خانتين عشريتين على الأكثر (مثل 100.00).'],
  },
  codelist: {
    c: 'code',
    en: ['Invalid standard code value ({tag})', 'Replace this value with an official code from the ISO / UNCL / Peppol code list required by the rule pack.'],
    tr: ['Geçersiz standart kod değeri ({tag})', 'Bu değeri kural paketinin istediği resmi ISO / UNCL / Peppol kod listesinden bir kodla değiştirin.'],
    de: ['Ungültiger Codelistenwert ({tag})', 'Verwenden Sie einen gültigen Code aus der offiziellen ISO-/UNCL-/Peppol-Codeliste.'],
    fr: ['Code standard invalide ({tag})', 'Remplacez cette valeur par un code officiel de la liste ISO / UNCL / Peppol.'],
    es: ['Valor de código estándar no válido ({tag})', 'Sustituya este valor por un código oficial de la lista ISO / UNCL / Peppol exigida por el paquete de reglas.'],
    pl: ['Nieprawidłowy kod ze słownika ({tag})', 'Użyj oficjalnego kodu z listy ISO / UNCL / Peppol.'],
    ar: ['قيمة رمز قياسي غير صالحة ({tag})', 'استبدل هذه القيمة برمز رسمي من قائمة رموز ISO / UNCL / Peppol.'],
  },
  parser: {
    c: 'schema',
    en: ['XML syntax error — file could not be parsed', 'Fix the mismatched or malformed XML tag on the highlighted line before business rules can run.'],
    tr: ['XML sözdizimi hatası — dosya ayrıştırılamadı', 'İş kurallarının çalışabilmesi için işaretli satırdaki kapanmamış veya hatalı XML etiketini düzeltin.'],
    de: ['XML-Syntaxfehler — Datei konnte nicht gelesen werden', 'Beheben Sie das fehlerhafte XML-Tag in der markierten Zeile.'],
    fr: ['Erreur de syntaxe XML — fichier illisible', 'Corrigez la balise XML invalide sur la ligne surlignée.'],
    es: ['Error de sintaxis XML - no se pudo analizar el archivo', 'Corrija la etiqueta XML mal formada o sin coincidencia en la línea resaltada antes de ejecutar las reglas de negocio.'],
    pl: ['Błąd składni XML — nie można odczytać pliku', 'Popraw niepoprawny znacznik XML w zaznaczonej linii.'],
    ar: ['خطأ في صياغة XML — تعذّر قراءة الملف', 'أصلح وسم XML غير المتطابق في السطر المحدد أولاً.'],
  },
};

const cache = new Map();
const inflight = new Map();

export function categoryLabel(cat, lang) {
  return CAT_LABELS[cat]?.[lang] || CAT_LABELS[cat]?.en || cat;
}

export async function ensureRuleCatalog(lang) {
  const targets = lang && lang !== 'en' ? ['en', lang] : ['en'];
  await Promise.all(
    targets.map((code) => {
      if (cache.has(code)) return Promise.resolve();
      if (inflight.has(code)) return inflight.get(code);
      const p = fetch(`/packs/i18n/rules.${code}.json?v=3`)
        .then((response) => response.ok ? response.json() : null)
        .then((data) => {
          if (data && Object.keys(data).length >= 2794 &&
              Object.values(data).every((row) => typeof row?.t === 'string' && row.t.trim() &&
                typeof row.h === 'string' && row.h.trim())) cache.set(code, data);
        })
        // Keep English and pattern fallbacks usable, but allow the next selection to retry.
        .catch(() => {})
        .finally(() => inflight.delete(code));
      inflight.set(code, p);
      return p;
    }),
  );
}

function tierAExplain(violation, lang) {
  const id = String(violation.id || '').toUpperCase();
  const rawTag = String(violation.matchedTag || violation.focalXpath || '')
    .split('/')
    .pop()
    ?.replace(/\[[^\]]+\]/g, '') || 'XML';
  const tag = rawTag.replace(/^[\w-]+:/, '') || 'XML';

  let key = null;
  if (violation.source === 'Parser') key = 'parser';
  else if (id.startsWith('UBL-CR-')) key = 'unused_ubl';
  else if (id.startsWith('BR-DEC-') || id.startsWith('BR-FR-DEC-')) key = 'decimal2';
  else if (id.startsWith('BR-CL-') || id.includes('-CL0') || id.includes('-CL1') || id.includes('-CL2')) key = 'codelist';
  else if (id.startsWith('CII-DT-') || id.startsWith('UBL-DT-')) key = 'datatype';
  else if (id.startsWith('CII-SR-') || id.startsWith('UBL-SR-') || id.startsWith('FX-SCH-') || violation.source === 'XSD')
    key = 'structure';

  if (!key) return null;
  const tpl = TIER_A_TEMPLATES[key];
  const pair = tpl[lang] || tpl.en;
  return {
    category: tpl.c,
    title: pair[0].replace('{tag}', tag),
    hint: pair[1].replace('{tag}', tag),
    source: 'pattern',
  };
}

function cleanOfficialMessage(msg) {
  return String(msg || '')
    .replace(/^\[[^\]]+\]\s*[-:]?\s*/, '')
    .replace(/\s+/g, ' ')
    .trim();
}

/**
 * Returns { category, title, hint, officialText } for ANY validation violation across ANY schema.
 */
export function explainViolation(violation, lang, btLabelsByCode) {
  const officialText = cleanOfficialMessage(violation.message);
  const id = String(violation.id || '');
  const idLower = id.toLowerCase();

  // 1. Check Tier-B localized catalog first, then English catalog
  const locCat = lang && lang !== 'en' ? cache.get(lang) : null;
  const enCat = cache.get('en') || null;
  const entry =
    locCat?.[id] ||
    locCat?.[idLower] ||
    enCat?.[id] ||
    enCat?.[idLower] ||
    null;

  if (entry) {
    return {
      category: entry.c || 'mandatory',
      title: entry.t,
      hint: entry.h,
      officialText,
      source: locCat?.[id] || locCat?.[idLower] ? 'catalog-localized' : 'catalog-en',
    };
  }

  // 2. Check Tier-A deterministic pattern engine for uncatalogued rules and network failures
  const pat = tierAExplain(violation, lang);
  if (pat) {
    return { ...pat, officialText };
  }

  // 3. Universal fallback for custom or unrecognized schemas — enrich BT-nn tokens with human labels
  const btCodes = [...new Set(officialText.match(/\bBT-\d+\b/g) || [])];
  const btSummary = btCodes
    .slice(0, 3)
    .map((code) => {
      const lbl = btLabelsByCode?.get(code);
      return lbl ? `${code} (${lbl})` : code;
    })
    .join(', ');

  const shortTitle =
    officialText.length > 118 ? officialText.slice(0, 115).replace(/\s+\S*$/, '') + '…' : officialText || id;

  return {
    category: 'mandatory',
    title: shortTitle,
    hint: btSummary
      ? (ui.unknownTerm[lang] || ui.unknownTerm.en).replace('{terms}', () => btSummary)
      : ui.unknownRule[lang] || ui.unknownRule.en,
    officialText,
    source: 'fallback',
  };
}
