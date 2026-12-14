# ValMatik Wire Format Specification - `.vmt` (`VMT\x04`)
**Author:** Can Matik · **Version:** `4.0.0` (December 14, 2026) · **Status:** Open Specification (`Apache-2.0 / MIT`)

## 1. Motivation

Generic binary formats (Protocol Buffers, FlatBuffers, MessagePack, CBOR) cannot serve as drop-in wire or archival replacements for regulated financial XML/JSON (CEN EN 16931, Peppol BIS 3, XRechnung, French CTC-FR, Polish KSeF, ZATCA, ISO 20022) because they discard:
1. **Scoped XML Namespace URIs and QName Prefixes** (`xmlns`, `xmlns:cbc`, `xmlns:ram`).
2. **Attribute vs. Child-Element Distinction** (`@currencyID="EUR"` vs `<cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>`).
3. **Exact Base-10 Fractional Scale vs. Leading-Zero Identifiers** (`150.00` must preserve 2 trailing decimal places, while GS1/ICD scheme identifier `"0088"` must preserve leading zeros).
4. **Strict W3C XSD `xs:sequence` Child Ordering**.

`.vmt` (`ValMatik Tape v4`) solves all four constraints simultaneously by serializing ValMatik's cache-aligned `DocumentTape` directly into an integrity-sealed binary frame that:
- Hydrates directly into `DocumentTape` in **zero XML/JSON parse passes** for immediate W3C XSD 1.0 and ISO Schematron XPath 2.0 execution.
- Compresses typical UBL 2.1 and UN/CEFACT CII invoices by **2.5x to 3.5x**.
- Transcodes **100% losslessly** across `XML <-> VMT <-> Canonical JSON`.

## 2. Binary Frame Layout (`VMT\x04`)

| Offset | Size | Type | Description |
| :--- | :--- | :--- | :--- |
| `0x00` | `4 B` | `[u8; 4]` | Magic bytes: `0x56 0x4D 0x54 0x04` (`"VMT\x04"`) |
| `0x04` | `1 B` | `u8` | Flags: `bit 0` = Origin syntax (`0` = XML, `1` = JSON); `bit 1` = Payload compression (`0` = Raw Zero-Parse, `1` = RFC 1950 Zlib) |
| `0x05` | `3 B` | `[u8; 3]` | Specification version tuple: `[4, 0, 0]` (`v4.0.0`) |
| `0x08` | `8 B` | `u64 LE` | FNV-1a 64-bit integrity checksum computed over `payload[0..]` |
| `0x10` | `N B` | `[u8]` | Uncompressed or RFC 1950 Zlib-compressed `VmtBody` |

## 3. `VmtBody` Structure

1. **Deduplicated UTF-8 Dictionary (`dict_count: ULEB128`, followed by `[byte_len: ULEB128][utf8_bytes...]`):**
   - Stores every unique element QName, attribute QName, namespace URI, and non-numeric text token **once** per packet.
2. **Structural Header:**
   - `node_count: ULEB128` (capped at `2,000,000` for DoS safety)
   - `attr_total: ULEB128` (capped at `4,000,000`)
   - `ns_count: ULEB128` followed by `ns_count` pairs of `(ns_fnv64_hash: u64 LE, uri_dict_id: ULEB128)`.
3. **Topological Pre-Order Node Stream (`0..node_count`):**
   - `parent_plus1: ULEB128` (`0` = root `NO_NODE`, `p + 1` = topological parent index `p < idx`)
   - `qname_dict_id: ULEB128`
   - `ns_slot: ULEB128` (`0` = no namespace, `1..=ns_count` = namespace table index)
   - `attr_count: ULEB128` followed by `attr_count` tuples of `(attr_qname_dict_id: ULEB128, attr_ns_slot: ULEB128, ValueToken)`
   - `leaf_text: ValueToken`
4. **`ValueToken` Tagging:**
   - `0x00` (`VAL_EMPTY`): Empty / container node (1 byte total).
   - `0x01` (`VAL_STR_ID`): `dict_id: ULEB128` (used for strings, dates, codes, and leading-zero identifiers like `"0088"`).
   - `0x02` (`VAL_SCALED_DEC`): `frac_digits: u8 (0..=18)` + `mantissa: SLEB128_i128`. Used **only** when reconstructing `mantissa * 10^(-frac_digits)` produces a 100% byte-identical ASCII string (preserving exact trailing scale `1234.50` -> `frac=2, mantissa=123450`).

## 4. ValMatik Canonical JSON-XML Bridge

To make JSON a first-class citizen across existing XML-based statutory mandates, ValMatik maps XML constructs deterministically into idiomatic RFC 8259 JSON:
- `"$vmt": "4.0"` and `"$root": "<RootQName>"` preserve document root identity.
- `"@xmlns"` and `"@xmlns:<prefix>"` preserve namespace declarations so XPath 2.0 `namespace-uri()` and prefixed steps (`cbc:*`, `cac:*`, `ram:*`) evaluate natively on JSON buffers.
- `"@<attrName>"` maps element attributes into `DocumentTape::attrs`; `"$text"` carries leaf text when attributes are present on the same element.
- Consecutive sibling elements sharing a QName (such as `cac:InvoiceLine`) collapse into standard JSON arrays (`"cac:InvoiceLine": [ ... ]`).
