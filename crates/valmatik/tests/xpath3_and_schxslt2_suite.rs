//! ============================================================================
//! ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! Verifies XPath 3.0/3.1 (`queryBinding="xslt3"` / SchXslt2) expressions,
//! built-in functions, ISO Schematron abstract rules (`<extends rule="..."/>`),
//! abstract patterns (`is-a` + `<param>`), and ISO 2020 `severity` handling.

#![forbid(unsafe_code)]

use valmatik::{CompiledLayer, NumericMode, ValMatikPipeline};

const SAMPLE_INVOICE: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
         xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
         xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:ID>  inv-2026-001  </cbc:ID>
  <cbc:Note>urgent   peppol   b2b</cbc:Note>
  <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount>
    <cbc:PayableAmount currencyID="EUR">119.00</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
  <cac:InvoiceLine>
    <cbc:ID>1</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">60.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
  <cac:InvoiceLine>
    <cbc:ID>2</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">40.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
  <cac:InvoiceLine>
    <cbc:ID>3</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">0.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
</Invoice>
"#;

const XSLT3_SCHEMA: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt3">
  <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
  <ns prefix="ubl" uri="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>
  <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
  <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>

  <pattern id="xpath3-core">
    <rule context="ubl:Invoice">
      <!-- Forward reference to abstract rule declared below -->
      <extends rule="abs-currency"/>

      <!-- XPath 3.0 let := return + || string concat -->
      <assert id="X3-LET-PASS" flag="fatal"
              test="let $sum := sum(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount)),
                        $tot := xs:decimal(cac:LegalMonetaryTotal/cbc:LineExtensionAmount)
                    return $sum = $tot">
        Line sum must equal total.
      </assert>
      <assert id="X3-LET-FAIL" flag="fatal"
              test="let $sum := sum(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount))
                    return $sum = 999.00">
        Intentional let failure.
      </assert>

      <!-- XPath 3.0 || operator -->
      <assert id="X3-CONCAT-PASS" flag="fatal"
              test="(normalize-space(cbc:ID) || ':' || cbc:DocumentCurrencyCode) = 'inv-2026-001:EUR'">
        String concat operator check.
      </assert>

      <!-- XPath 3.1 => arrow operator -->
      <assert id="X3-ARROW-PASS" flag="fatal"
              test="(cbc:ID => normalize-space() => upper-case()) = 'INV-2026-001'">
        Arrow operator chain check.
      </assert>

      <!-- XPath 3.0 ! simple map operator (preserves duplicates & order on atomic values) -->
      <assert id="X3-MAP-PASS" flag="fatal"
              test="sum(cac:InvoiceLine ! (xs:decimal(cbc:LineExtensionAmount) * 2)) = 200.00">
        Simple map numeric transform.
      </assert>
      <assert id="X3-MAP-DUP" flag="fatal"
              test="count(('a', 'b', 'c') ! 'x') = 3">
        Simple map does not deduplicate atomic results.
      </assert>

      <!-- XPath 3.1 contains-token & 1-arg tokenize -->
      <assert id="X3-TOKEN-PASS" flag="fatal"
              test="contains-token(cbc:Note, 'peppol') and count(tokenize(cbc:Note)) = 3">
        Token functions check.
      </assert>
      <assert id="X3-TOKEN-FAIL" severity="warning"
              test="contains-token(cbc:Note, 'pepp')">
        Partial substring must not match contains-token.
      </assert>

      <!-- XPath 3.0 head, tail, has-children -->
      <assert id="X3-SEQ-PASS" flag="fatal"
              test="head(cac:InvoiceLine/cbc:ID) = '1' and count(tail(cac:InvoiceLine/cbc:ID)) = 2 and has-children(cac:LegalMonetaryTotal)">
        head/tail/has-children check.
      </assert>

      <!-- min, max, avg, subsequence, index-of, cardinality -->
      <assert id="X3-INDEX" test="count(index-of(('1','01',1),1)) = 1 and index-of(('1','01',1),1) = 3 and count(index-of((true(),'true'),true())) = 1 and empty(index-of(cac:InvoiceLine/cbc:ID,1)) and index-of(cac:InvoiceLine/cbc:ID,'1') = 1">Type families</assert>
      <assert id="X3-INF" test="count(subsequence((1,2),xs:double('-INF'))) = 2 and empty(subsequence((1,2),xs:double('-INF'),xs:double('INF'))) and empty(subsequence((1,2),xs:double('INF')))">Infinite bounds</assert>
      <assert id="X3-SPACE" test="count(tokenize('a&#160;b c')) = 2 and contains-token('a&#160;b c','a&#160;b') and not(contains-token('a&#160;b c','b'))">XML whitespace</assert>
      <assert id="X3-ATOMIC" test="not(('a') ! has-children())">Atomic focus</assert>
      <assert id="X3-NODE" test="cac:LegalMonetaryTotal ! has-children()">Node focus</assert>
      <assert id="X3-AGG-PASS" flag="fatal"
              test="min(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount)) = 0.00
                    and max(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount)) = 60.00
                    and round(avg((10, 20, 30))) = 20
                    and count(subsequence(cac:InvoiceLine, 2, 2)) = 2
                    and index-of(('EUR', 'USD', 'EUR'), 'EUR')[2] = 3
                    and exactly-one(cbc:DocumentCurrencyCode) = 'EUR'
                    and exists(one-or-more(cac:InvoiceLine))
                    and empty(zero-or-one(()))">
        Aggregates and sequence functions check.
      </assert>
    </rule>
  </pattern>

  <!-- ISO Schematron 2020 <rules> container declared AFTER its usage (forward ref) -->
  <rules>
    <rule abstract="true" id="abs-currency">
      <let name="cur" value="string(cbc:DocumentCurrencyCode)"/>
      <assert id="ABS-CUR-PASS" flag="fatal" test="string-length($cur) = 3">Currency must be 3 chars.</assert>
      <assert id="ABS-CUR-FAIL" severity="info" flag="fatal" role="warning" test="$cur = 'USD'">Info check for non-USD.</assert>
    </rule>
  </rules>

  <!-- Abstract pattern + concrete is-a instantiation -->
  <pattern abstract="true" id="abs-amount-check">
    <param name="ctx"/>
    <param name="elem"/>
    <param name="min" value="50.00"/>
    <rule context="$ctx">
      <assert id="ABS-PAT-CHECK" flag="fatal" test="xs:decimal($elem) &gt;= $min">
        Amount must meet minimum threshold.
      </assert>
    </rule>
  </pattern>

  <pattern id="line-amount-min" is-a="abs-amount-check">
    <param name="ctx" value="cac:LegalMonetaryTotal"/>
    <param name="elem" value="cbc:PayableAmount"/>
  </pattern>

  <pattern id="line-amount-high" is-a="abs-amount-check">
    <param name="ctx" value="cac:LegalMonetaryTotal"/>
    <param name="elem" value="cbc:PayableAmount"/>
    <param name="min" value="500.00"/>
  </pattern>
</schema>
"#;

#[test]
fn test_xpath3_operators_functions_and_abstract_schematron() {
    for mode in [NumericMode::ExactDecimal, NumericMode::StrictXPath20] {
        let layer = CompiledLayer::compile_sch_bytes(XSLT3_SCHEMA, None, "XSLT3", "xslt3").unwrap();
        let mut pipe = ValMatikPipeline::new("XSLT3 Suite").with_numeric_mode(mode);
        pipe.layers.push(layer);

        let rep = pipe.validate_bytes(SAMPLE_INVOICE).unwrap();
        let mut fatals: Vec<&str> = rep
            .violations
            .iter()
            .filter(|v| v.flag == "fatal")
            .map(|v| v.id.as_str())
            .collect();
        let mut warnings: Vec<&str> = rep
            .violations
            .iter()
            .filter(|v| v.flag == "warning")
            .map(|v| v.id.as_str())
            .collect();
        let mut infos: Vec<&str> = rep
            .violations
            .iter()
            .filter(|v| v.flag == "info")
            .map(|v| v.id.as_str())
            .collect();
        fatals.sort();
        warnings.sort();
        infos.sort();

        assert_eq!(fatals, vec!["ABS-PAT-CHECK", "X3-LET-FAIL"], "mode={mode:?}");
        assert_eq!(warnings, vec!["X3-TOKEN-FAIL"], "mode={mode:?}");
        assert_eq!(infos, vec!["ABS-CUR-FAIL"], "mode={mode:?}");
    }
}

#[test]
fn test_cyclic_abstract_rule_extends_is_rejected_cleanly() {
    let cyclic = br#"<?xml version="1.0" encoding="UTF-8"?>
<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt3">
  <pattern id="p">
    <rule abstract="true" id="a"><extends rule="b"/></rule>
    <rule abstract="true" id="b"><extends rule="a"/></rule>
    <rule context="/"><extends rule="a"/></rule>
  </pattern>
</schema>"#;
    let err = CompiledLayer::compile_sch_bytes(cyclic, None, "cyclic", "cyclic").unwrap_err();
    assert!(
        err.contains("Cyclic abstract rule"),
        "expected cycle error, got: {err}"
    );
}

#[test]
fn missing_required_pattern_parameter() {
    let sch = std::str::from_utf8(XSLT3_SCHEMA).unwrap()
        .replacen(r#"<param name="elem" value="cbc:PayableAmount"/>"#, "", 1);
    let err = CompiledLayer::compile_sch_bytes(sch.as_bytes(), None, "missing", "missing").unwrap_err();
    assert!(err.contains("Missing required parameter 'elem'"), "{err}");
}

#[test]
fn node_bindings_preserve_focus_shadow_and_short_circuit() {
    let sch = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
      <pattern><rule context="Root">
        <assert id="union" test="count((X | Y | X)/C) = 2 and count(./(A | B)) = 3">union</assert>
        <assert id="a" test="every $x in Missing satisfies false()">empty</assert>
        <assert id="b" test="not(some $x in Missing satisfies true())">empty</assert>
        <assert id="c" test="some $x in A satisfies $x = B">focus</assert>
        <assert id="d" test="every $x in A satisfies (some $x in B satisfies $x = '2') and $x != '3'">shadow</assert>
        <assert id="e" test="sum(for $x in A return xs:decimal($x)) = 3">sum</assert>
        <assert id="f" test="(for $x in A return normalize-space($x)) = '1'">strings</assert>
        <assert id="g" test="every $x in A satisfies $x = '2'">negative</assert>
        <assert id="h" test="some $x in A satisfies $x = '1'">early</assert>
      </rule></pattern>
    </schema>"#;
    let layer = CompiledLayer::compile_sch_bytes(sch, None, "test", "test").unwrap();
    #[cfg(not(feature = "safe-only"))]
    assert_eq!(layer.compiled_test_count(), 9);
    let mut pipe = ValMatikPipeline::new("bindings");
    pipe.layers.push(layer);
    let report = pipe.validate_bytes(b"<Root><A>1</A><A>2</A><B>2</B><X><C/></X><Y><C/></Y></Root>").unwrap();
    assert_eq!(report.violations.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["g"]);
}

#[test]
fn lowered_dates_positions_and_mapped_predicates() {
    let schema = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
      <pattern><rule context="Root">
        <let name="rx" value="'^[A-Z]$'"/>
        <assert id="dates" test="xs:date(End) &gt; xs:date(Start) and (string(Start) castable as xs:date) and (string(Time) castable as xs:time)">dates</assert>
        <assert id="pos" test="A[2] = 'B' and count(distinct-values(A)) = 2 and matches(A[1],$rx)">names</assert>
        <assert id="nested" test="exists(Group[Key/(normalize-space(.) = 'X')])">map</assert>
        <assert id="number" test="number('42') &gt; 40 and string(number('bad')) = 'NaN'">number</assert>
        <assert id="dots" test="replace('a.b','\.','') = 'ab'">replace</assert>
        <assert id="negative" test="A[3] = 'B'">position</assert>
      </rule></pattern>
    </schema>"#;
    let layer = CompiledLayer::compile_sch_bytes(schema, None, "test", "test").unwrap();
    assert_eq!(layer.compiled_test_count(), 6);
    let mut pipe = ValMatikPipeline::new("dates");
    pipe.layers.push(layer);
    let report = pipe.validate_bytes(b"<Root><Start>2026-01-01</Start><End>2026-02-01</End><Time>09:30:00</Time><A>A</A><A>B</A><A>A</A><Group><Key>X</Key></Group></Root>").unwrap();
    assert_eq!(report.violations.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["negative"]);
}

#[test]
fn cpu_positional_bucket_union_isnan_bool_and_se_orgnr_parity() {
    let schema = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <ns prefix="u" uri="utils"/>
      <pattern><rule context="Root">
        <let name="flag" value="true()"/>
        <let name="bad" value="'abc'"/>
        <assert id="desc-first" test="count(//Item[1]) = 2">Each parent's first Item must match //Item[1]</assert>
        <assert id="union-first" test="count(Group/(Item[1] | Extra)) = 3">Positional predicate inside union must apply per Group</assert>
        <assert id="bool-nan" test="string(number($flag)) != 'NaN' and string(number($bad)) = 'NaN'">number(true()) is 1, not NaN</assert>
      </rule></pattern>
    </schema>"#;
    let layer = CompiledLayer::compile_sch_bytes(schema, None, "aud040", "aud040").unwrap();
    let mut pipe = ValMatikPipeline::new("aud040");
    pipe.layers.push(layer);
    let xml = b"<Root><Group><Item>a</Item><Item>b</Item><Extra>x</Extra></Group><Group><Item>c</Item><Item>d</Item></Group></Root>";
    let rep = pipe.validate_bytes(xml).unwrap();
    assert!(rep.is_valid && rep.violations.is_empty(), "violations: {:?}", rep.violations);

    // Verify u:checkSEOrgnr lowers cleanly to bytecode even when <xsl:function name="u:checkSEOrgnr"> is declared.
    let se_schema = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
      <ns prefix="u" uri="utils"/>
      <xsl:function name="u:checkSEOrgnr" as="xs:boolean">
        <xsl:param name="number" as="xs:string"/>
        <xsl:sequence select="false()"/>
      </xsl:function>
      <pattern><rule context="Root">
        <assert id="PEPPOL-COMMON-R049" test="u:checkSEOrgnr(ID)">SE orgnr</assert>
      </rule></pattern>
    </schema>"#;
    let se_layer = CompiledLayer::compile_sch_bytes(se_schema, None, "se", "se").unwrap();
    assert_eq!(se_layer.compiled_test_count(), 1, "u:checkSEOrgnr must lower to bytecode");
    let mut se_pipe = ValMatikPipeline::new("se");
    se_pipe.layers.push(se_layer);
    assert!(se_pipe.validate_bytes(b"<Root><ID>5560360793</ID></Root>").unwrap().is_valid);
    assert!(!se_pipe.validate_bytes(b"<Root><ID>5560360794</ID></Root>").unwrap().is_valid);
}
