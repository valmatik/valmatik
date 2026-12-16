use valmatik_rules::{
    analysis::{Certainty, prove},
    schematron::CompiledLayer,
    xsd_bridge,
};
use valmatik_xsd::xsd_engine::CompiledXsdSchema;
fn layer(rules: &str) -> CompiledLayer {
    let doc = format!(
        r#"<schema xmlns="http://purl.oclc.org/dsdl/schematron"><ns prefix="a" uri="urn:test"/><ns prefix="b" uri="urn:test"/><ns prefix="c" uri="urn:other"/><pattern id="P">{rules}</pattern></schema>"#
    );
    CompiledLayer::compile_sch_bytes(doc.as_bytes(), None, "test", "test").unwrap()
}
#[test]
fn aliases_and_union() {
    let l = layer(
        r#"<rule context="a:Line[@kind] | Item"><assert id="A" test="true()">A</assert></rule>
 <rule context="/Invoice/b:Line[@kind='x'] | Item"><assert id="B" test="true()">B</assert></rule>
 <rule context="/Invoice/c:Line[@kind='x'] | Item"><assert id="C" test="true()">C</assert></rule>
 <rule context="/Invoice/b:Line"><assert id="D" test="true()">D</assert></rule>"#,
    );
    assert_eq!(
        prove(&l).iter().map(|f| f.id.clone()).collect::<Vec<_>>(),
        ["B"]
    );
}
#[test]
fn general_and_value_comparison() {
    let l = layer(
        r#"<rule context="Invoice">
 <assert id="A" test="count(Line = 'x') = 1">A</assert>
 <assert id="B" test="count(Line eq 'x') = 1">B</assert>
 <assert id="C" test="count(Line) lt 0">C</assert>
 <assert id="D" test="count(Line) ge 1">D</assert>
 <assert id="E" test="not(Header) or count(Line) ge 0">E</assert></rule>"#,
    );
    assert_eq!(
        prove(&l)
            .iter()
            .filter(|f| f.certainty == Certainty::Proven)
            .map(|f| f.id.clone())
            .collect::<Vec<_>>(),
        ["A", "C", "E"]
    );
}
#[test]
fn schema_scope() {
    let l = layer(
        r#"<rule context="/Invoice">
 <assert id="A" test="count(Line) ge 2">A</assert>
 <assert id="B" test="count(Typo) ge 1">B</assert>
 <assert id="C" test="count(Line) ge 1">C</assert></rule>
 <rule context="/Invoice/Missing"><assert id="D" test="true()">D</assert></rule>"#,
    );
    for (body, certainty) in [
        (
            r#"<xs:element name="Line" type="xs:string"/>"#,
            Certainty::Proven,
        ),
        (
            r#"<xs:any processContents="lax" maxOccurs="unbounded"/>"#,
            Certainty::Warning,
        ),
    ] {
        let path = std::env::temp_dir().join(format!("vm-xsd-{}.xsd", std::process::id()));
        std::fs::write(&path,format!(r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="Invoice"><xs:complexType><xs:sequence>{body}</xs:sequence></xs:complexType></xs:element></xs:schema>"#)).unwrap();
        let s = CompiledXsdSchema::compile_from_file(&path, "test").unwrap();
        std::fs::remove_file(path).unwrap();
        let result = xsd_bridge::prove(&s, &l);
        assert!(result.iter().all(|f| f.certainty == certainty));
        if certainty == Certainty::Proven {
            assert_eq!(result.len(), 3);
        } else {
            assert!(!result.is_empty());
        }
    }
}
