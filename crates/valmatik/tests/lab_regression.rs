// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
#![forbid(unsafe_code)]
use std::{collections::HashMap, path::Path};
use valmatik::*;
use valmatik_rules::{analysis::prove, vm_expr::compile_xpath_to_vm_expr};
use valmatik_tape::{
    direct::{BorrowedTape, encode_direct},
    simd_indexer::index_xml_into_tape,
};
fn layer(content: &str) -> Result<CompiledLayer, String> {
    CompiledLayer::compile_sch_bytes(
        format!("<schema><pattern>{content}</pattern></schema>").as_bytes(),
        None,
        "lab",
        "lab",
    )
}
fn check(test: &str) -> ValidationReportV2 {
    let mut pipe = ValMatikPipeline::new("lab");
    pipe.layers.push(
        layer(&format!(
            r#"<rule context="doc"><assert id="T" test="{test}">test</assert></rule>"#
        ))
        .unwrap(),
    );
    pipe.validate_xml_bytes(b"<doc><n>1</n><n>2</n></doc>")
        .unwrap()
}
#[test]
fn capture_priority_flags_empty_fields() {
    let rx = CompiledRegex::compile(r"([a-z]+)-([0-9]+)", "i").unwrap();
    assert_eq!(rx.replace("Ab-14 cd-1", "$2/$1").unwrap(), "14/Ab 1/cd");
    assert_eq!(
        CompiledRegex::compile("(a|aa)", "")
            .unwrap()
            .replace("aa", "<$1>")
            .unwrap(),
        "<a><a>"
    );
    assert_eq!(
        CompiledRegex::compile("(a)?(b)", "")
            .unwrap()
            .replace("b", r"$1\$$2")
            .unwrap(),
        "$b"
    );
    assert_eq!(
        CompiledRegex::compile("^é.+$", "s")
            .unwrap()
            .replace("é\na", "X")
            .unwrap(),
        "X"
    );
    assert_eq!(
        CompiledRegex::compile("^a", "m")
            .unwrap()
            .replace("aa\naa", "x")
            .unwrap(),
        "xa\nxa"
    );
    assert_eq!(
        CompiledRegex::compile("[,:]+", "")
            .unwrap()
            .tokenize(",ç::a,")
            .unwrap(),
        ["", "ç", "a", ""]
    );
    assert!(
        CompiledRegex::compile("x*", "")
            .unwrap()
            .tokenize("ax")
            .is_err()
    );
    assert!(check(r"replace('Aa-42','([a-z]+)-([0-9]+)','$2/$1','i') = '42/Aa'").is_valid);
    assert!(check(r"count(tokenize('a1b22c','\d+')) = 3").is_valid);
}
#[test]
fn strict_linker() {
    for src in [
        "true() or nope()",
        "bogus:count(1)",
        "following-space::x",
        "count()",
        "1 cast as xs:madeUp",
        "1 unknown",
        "tokenize('a','b*')",
        "matches('a','(')",
        "replace('a','a','$')",
    ] {
        assert!(
            compile_xpath_to_vm_expr(src, &HashMap::new()).is_err(),
            "{src}"
        );
    }
    for expr in [
        r#"<let name="x" value="unsupported()"/>"#,
        r#"<rule context="doc"><assert test="true()"><value-of select="bogus::n"/></assert></rule>"#,
        r#"<rule context="doc"><assert test="document('missing.xml')"/></rule>"#,
    ] {
        assert!(layer(expr).is_err(), "{expr}");
    }
}
#[test]
fn comparisons_and_dates() {
    for test in [
        "(1,2) = 2",
        "'10' lt '2'",
        "not('10' &gt; '2')",
        "n[2] &gt; '10'",
        "n[2] &lt; 10",
        "empty(() eq 1)",
        "count(distinct-values((1,1.0,'1',true(),true())))=3",
        "not('1900-02-29' castable as xs:date)",
        "'2000-02-29' castable as xs:date",
        "not('24:00:01' castable as xs:time)",
        "xs:date('2024-03-01') - xs:date('2024-02-28') = xs:dayTimeDuration('P2D')",
        "xs:date('2024-01-31') + xs:yearMonthDuration('P1M') = xs:date('2024-02-29')",
        "xs:date('2024-01-01') - xs:dayTimeDuration('PT1H') = xs:date('2023-12-31')",
        "xs:dateTime('2024-01-02T03:00:00+03:00') eq xs:dateTime('2024-01-02T00:00:00Z')",
        "n[2]/preceding::n[1] = 1",
        "n[1]/following::n[1] = 2",
        "n[1] is n[1]",
    ] {
        let r = check(test);
        assert!(r.is_valid, "{test} {:?}", r.violations)
    }
    assert!(
        check("(1,2) eq 2")
            .violations
            .iter()
            .any(|v| v.id == "XPTY0004")
    );
}
#[test]
fn claim_order_and_scope() {
    let rules = r#"<rule context="n"><assert id="A" test="false()"/></rule>
 <rule context="doc/n"><assert id="B" test="false()"/></rule></pattern><pattern>
 <rule context="n[1]"><assert id="C" test="false()"/></rule>"#;
    let l = layer(rules).unwrap();
    let f = prove(&l);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].id, "B");
    let mut p = ValMatikPipeline::new("lab");
    p.layers.push(l);
    let r = p
        .validate_xml_bytes(b"<doc><n/><n/><doc><n/></doc></doc>")
        .unwrap();
    assert_eq!(
        r.violations
            .iter()
            .map(|v| v.id.as_str())
            .collect::<Vec<_>>(),
        ["A", "A", "A", "C", "C"]
    );
}
#[test]
fn xsd_catalog_and_facets() {
    let dir = std::env::temp_dir().join(format!("valmatik-{}-lab", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.xsd");
    let other = dir.join("type.xsd");
    let schema = |body: &str| {
        format!(
            r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:d="urn:d">{body}</xs:schema>"#
        )
    };
    std::fs::write(&main,schema(r#"<xs:import namespace="urn:d" schemaLocation="urn:test"/><xs:element name="a" type="d:Small"/>"#)).unwrap();
    std::fs::write(&other,r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" targetNamespace="urn:d"><xs:simpleType name="Small"><xs:restriction base="xs:string"><xs:maxLength value="3"/></xs:restriction></xs:simpleType></xs:schema>"#).unwrap();
    assert!(CompiledXsdSchema::compile_from_file(&main, "test").is_err());
    let x = CompiledXsdSchema::compile_with_catalog(
        &main,
        "test",
        &HashMap::from([("urn:test".into(), other)]),
    )
    .unwrap();
    let mut p = ValMatikPipeline::new("test");
    p.xsd_schemas.push(x);
    assert!(!p.validate_xml_bytes(b"<a>large</a>").unwrap().is_valid);
    assert!(p.validate_xml_bytes(b"<a>abc</a>").unwrap().is_valid);
    for facet in [
        r#"bad value="1""#,
        r#"length value="n""#,
        r#"pattern value="(""#,
        r#"whiteSpace value="nothing""#,
        r#"assertion test="false()""#,
    ] {
        std::fs::write(&main,schema(&format!(r#"<xs:simpleType name="T"><xs:restriction base="xs:string"><xs:{facet}/></xs:restriction></xs:simpleType>"#))).unwrap();
        assert!(
            CompiledXsdSchema::compile_from_file(&main, "test").is_err(),
            "{facet}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap()
}
#[test]
fn borrowed_and_xml_scan() {
    let mut tape = DocumentTape::with_capacity(16);
    for k in [0, 1, 15, 16, 30, 31, 32, 33, 63, 64, 65, 100] {
        let xml = format!("<a><b>{}ç&amp;☀</b><c/></a>", "v".repeat(k));
        index_xml_into_tape(xml.as_bytes(), &mut tape).unwrap();
        let d = encode_direct(xml.as_bytes(), &tape).unwrap();
        let b = BorrowedTape::open(&d).unwrap();
        assert_eq!(b.len(), 3);
        assert_eq!(b.parent(2), Some(0));
        assert_eq!(b.text(1), Some(tape.raw_text_slice(xml.as_bytes(), 1)));
        for bad in [
            "\u{1}",
            "\u{1f}",
            "\u{fffe}",
            "\u{ffff}",
            "]]>",
            "&unknown;",
        ] {
            let src = format!("<a>{}{bad}</a>", " ".repeat(k));
            assert!(index_xml_into_tape(src.as_bytes(), &mut tape).is_err())
        }
    }
}
#[test]
fn exact_qa() {
    let mut p = ValMatikPipeline::new("qa");
    p.layers.push(layer(r#"<rule context="x"><assert id="A" test="false()"/><assert id="W" flag="warning" test="false()"/></rule>"#).unwrap());
    let mut tar = vec![0; 1024];
    let path = b"test/MULTI/X.xml";
    tar[..path.len()].copy_from_slice(path);
    tar[124..126].copy_from_slice(b"20");
    tar[512..528].copy_from_slice(b"<d><x/><x/></d> ");
    let csv = "\u{feff}file;result;error_ids_or_parser_code;warnings_or_info;comment\nMULTI/X.xml;FAIL;A | B;W;\"a;b\"";
    let r = qa_runner::try_run_qa_profile_tar("x", &p, &tar, csv, None).unwrap();
    assert_eq!(r.exact, 0);
    assert_eq!(r.warnings_exact, 1);
    assert_eq!(r.matrix[&("error".into(), "A".into())], [1, 0, 0]);
    assert_eq!(r.matrix[&("error".into(), "B".into())], [0, 0, 1]);
    assert!(
        qa_runner::try_run_qa_profile_tar("x", &p, &tar, &csv.replace("X.xml", "Z.xml"), None)
            .is_err()
    );
}

#[test]
fn pack_preserves_source_dependencies_and_claims() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules");
    let files = [
        "CEN-EN16931-UBL.sch",
        "PEPPOL-EN16931-UBL-2026-05.sch",
    ];
    let entries = files.map(|f| (f.to_owned(), f.to_owned(), root.join(f)));
    let bytes = encode_sch_pack(&entries).unwrap();
    assert!(bytes.starts_with(b"VMTPv410"));
    let decoded = decode_vmpack(&bytes).unwrap();
    assert_eq!(decoded.len(), 2);
    for (layer, (_, _, path)) in decoded.iter().zip(&entries) {
        let orig = CompiledLayer::compile_sch_file(path, "original", "sch").unwrap();
        assert_eq!(orig.patterns.len(), layer.patterns.len());
        assert_eq!(orig.ext_docs.len(), layer.ext_docs.len());
        assert_eq!(orig.user_funcs.len(), layer.user_funcs.len());
    }
}
#[test]
fn edit_changes_and_recovery() {
    let mut p = ValMatikPipeline::new("lab");
    p.add_vmql_str(
        r#"rule A [fatal] on doc { assert number(n) > 0 -> "positive"; }
 rule B [fatal] on doc { assert m = 'ok' -> "wrong"; }"#,
        "test",
        "test",
    )
    .unwrap();
    let (mut session, first) =
        incremental::XmlSession::start(&p, b"<doc><n>1</n><m>ok</m></doc>").unwrap();
    assert!(first.is_valid);
    for (value, n) in [("2", 1), ("0", 1), ("3", 2)] {
        let (answer, count) = session.edit(8..9, value.as_bytes()).unwrap();
        let full = p.validate_xml_bytes(session.xml()).unwrap();
        assert_eq!(count, n);
        assert_eq!(answer.is_valid, full.is_valid);
        assert_eq!(answer.violations.len(), full.violations.len());
    }
    let original = session.xml().to_vec();
    assert!(session.edit(8..9, b"<").is_err());
    assert_eq!(session.xml(), original);
    let (answer, count) = session.edit(5..5, b"<n>0</n>").unwrap();
    assert_eq!(count, 2);
    assert_eq!(
        answer.is_valid,
        p.validate_xml_bytes(session.xml()).unwrap().is_valid
    );
}

#[test]
fn bytecode_and_parser_diagnostics() {
    let l = layer(
        r#"<rule context="doc">
 <assert id="1" test="exists(n) and count(n) = 2 and normalize-space(n) != ''"/>
 <assert id="2" test="empty(m) or not(exists(n))"/>
 <assert id="3" test="count(n/@id) = 1"/>
 <assert id="4" test="count(n) = 3"/>
 </rule>"#,
    )
    .unwrap();
    assert_eq!(l.compiled_test_count(), 4);
    let mut p = ValMatikPipeline::new("lab");
    p.layers.push(l);
    let r = p
        .validate_xml_bytes(b"<doc><n id='x'>ok</n><n/></doc>")
        .unwrap();
    assert_eq!(
        r.violations
            .iter()
            .map(|v| v.id.as_str())
            .collect::<Vec<_>>(),
        ["4"]
    );
    assert_eq!(
        p.validate_xml_bytes_coded(b"<x></y>").unwrap_err().0,
        "ERR_TAG_NAME_MISMATCH"
    );
    assert_eq!(
        p.validate_xml_bytes_coded(b"<x>&unknown;</x>")
            .unwrap_err()
            .0,
        "ERR_UNDECLARED_ENTITY"
    );
}

#[test]
fn strict_schema_references_and_instances() {
    let file = std::env::temp_dir().join(format!("valmatik-types-{}.xsd", std::process::id()));
    let compile = |body: &str| {
        std::fs::write(&file,format!(r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:t="urn:test" targetNamespace="urn:test" elementFormDefault="qualified">{body}</xs:schema>"#)).unwrap();
        CompiledXsdSchema::compile_from_file(&file, "test")
    };
    for ty in ["t:NotFound", "xs:unknown", "unknown:Name"] {
        assert!(compile(&format!(r#"<xs:element name="r" type="{ty}"/>"#)).is_err());
    }
    for occurs in ["-1", "-", "bad"] {
        assert!(compile(&format!(r#"<xs:element name="r"><xs:complexType><xs:sequence><xs:element name="n" minOccurs="{occurs}"/></xs:sequence></xs:complexType></xs:element>"#)).is_err());
    }
    let schema=compile(r#"<xs:element name="r" type="t:Numbers"/><xs:complexType name="Numbers"><xs:sequence><xs:element name="n" type="xs:byte"/></xs:sequence></xs:complexType>"#).unwrap();
    let mut p = ValMatikPipeline::new("lab");
    p.xsd_schemas.push(schema);
    assert!(
        p.validate_xml_bytes(br#"<r xmlns="urn:test"><n>127</n></r>"#)
            .unwrap()
            .is_valid
    );
    for bad in [
        r#"<r><n>1</n></r>"#,
        r#"<r xmlns="urn:test"><n xmlns="">1</n></r>"#,
        r#"<r xmlns="urn:test"><n>+</n></r>"#,
        r#"<r xmlns="urn:test"><n>128</n></r>"#,
        r#"<r xmlns="urn:test"><n extra="x">1</n></r>"#,
        r#"<r xmlns="urn:test" extra="x"><n>1</n></r>"#,
        r#"<r xmlns="urn:test"><n>1<child/></n></r>"#,
    ] {
        assert!(
            !p.validate_xml_bytes(bad.as_bytes()).unwrap().is_valid,
            "{bad}"
        );
    }
    std::fs::remove_file(file).unwrap();
}
#[test]
fn syntax_categories() {
    for (input, code) in [
        ("<a><b", "ERR_TAG_NOT_FINISHED"),
        ("<a k=unquoted/>", "ERR_GT_REQUIRED"),
        ("<a> & </a>", "ERR_NAME_REQUIRED"),
        ("<a>&abc</a>", "ERR_ENTITYREF_SEMICOL_MISSING"),
    ] {
        assert_eq!(
            index_xml_into_tape(input.as_bytes(), &mut DocumentTape::with_capacity(4))
                .unwrap_err()
                .code(),
            code
        );
    }
}

#[test]
fn schema_derivation_and_qa_catalog_export() {
    let f = std::env::temp_dir().join(format!("valmatik-facets-{}.xsd", std::process::id()));
    let make = |src: &str| {
        std::fs::write(&f,format!(r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" targetNamespace="urn:d" xmlns:d="urn:d" elementFormDefault="qualified">{src}</xs:schema>"#)).unwrap();
        CompiledXsdSchema::compile_from_file(&f, "test")
    };
    assert!(make(r#"<xs:simpleType name="A"><xs:restriction base="d:B"/></xs:simpleType><xs:simpleType name="B"><xs:restriction base="d:A"/></xs:simpleType>"#).is_err());
    assert!(make(r#"<xs:complexType name="T"><xs:simpleContent><xs:restriction base="d:Q"><xs:pattern value="a"/></xs:restriction></xs:simpleContent></xs:complexType>"#).unwrap_err().contains("facet"));
    let schema=make(r###"
      <xs:simpleType name="Key"><xs:restriction base="xs:string"><xs:minLength value="2"/><xs:pattern value="[A-Z]+"/></xs:restriction></xs:simpleType>
      <xs:complexType name="Base"><xs:simpleContent><xs:extension base="xs:base64Binary"><xs:attribute name="unit" type="xs:string"/></xs:extension></xs:simpleContent></xs:complexType>
      <xs:complexType name="Code"><xs:simpleContent><xs:restriction base="d:Base"><xs:attribute name="unit" type="xs:string" use="required"/></xs:restriction></xs:simpleContent></xs:complexType>
      <xs:complexType name="Container"><xs:sequence><xs:element name="k" type="xs:string"/><xs:element name="image" type="d:Code"/><xs:any namespace="##other" processContents="lax" minOccurs="0"/></xs:sequence></xs:complexType>
      <xs:complexType name="Extra"><xs:complexContent><xs:extension base="d:Container"><xs:attribute name="count" type="xs:int" use="required"/></xs:extension></xs:complexContent></xs:complexType>
      <xs:element name="r" type="d:Container"/>"###).unwrap();
    let mut p = ValMatikPipeline::new("lab");
    p.xsd_schemas.push(schema);
    let xml = r#"<r xmlns="urn:d" xmlns:t="urn:d" xmlns:i="http://www.w3.org/2001/XMLSchema-instance" i:type="t:Extra" count="2"><k i:type="t:Key">AB</k><image unit="a">TQ==</image><ext xmlns="urn:other"/></r>"#;
    assert!(p.validate_xml_bytes(xml.as_bytes()).unwrap().is_valid);
    for bad in [
        xml.replace(" count=\"2\"", ""),
        xml.replace(" unit=\"a\"", ""),
        xml.replace("TQ==", "TR=="),
        xml.replace("t:Key", "t:Base"),
        xml.replace("t:Key", "unbound:Key"),
        xml.replace("urn:other", "urn:d"),
    ] {
        assert!(
            !p.validate_xml_bytes(bad.as_bytes()).unwrap().is_valid,
            "{bad}"
        );
    }
    let bad = xml.replace(">AB<", ">1<");
    let mut ids = p
        .validate_xml_qa_catalog(bad.as_bytes(), true)
        .unwrap()
        .violations
        .into_iter()
        .map(|v| v.id)
        .collect::<Vec<_>>();
    ids.sort();
    assert_eq!(
        ids,
        [
            "SCHEMAV_CVC_MINLENGTH_VALID@/*/*[1]",
            "SCHEMAV_CVC_PATTERN_VALID@/*/*[1]"
        ]
    );
    std::fs::remove_file(f).unwrap();
}

#[test]
fn anonymous_export_preserves_native_identity() {
    let mut pipe = ValMatikPipeline::new("test");
    pipe.layers.push(layer(r#"<rule context="a"><assert test="false()">[R] mandatory</assert><report id="explicit" test="true()">[X] info</report></rule>"#).unwrap());
    let raw = pipe.validate_xml_bytes(b"<a/>").unwrap();
    assert_eq!(raw.violations[0].id, "");
    let exported = pipe.validate_xml_qa_catalog(b"<a/>", false).unwrap();
    assert_eq!(exported.violations[0].id, "R-e9c470");
    assert_eq!(exported.violations[1].id, "explicit");
}

#[test]
fn xpath_regex_scalar_case_mappings() {
    assert!(check("matches('Ğ','ğ','i')").is_valid);
    assert!(check("matches('ğ','[Ğ]','i')").is_valid);
    assert!(check("not(matches('é','[^À-Ö]','i'))").is_valid);
    assert!(check("not(matches('Ğ','ğ'))").is_valid);
}
