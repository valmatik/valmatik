// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
#![forbid(unsafe_code)]

use valmatik::{CompiledLayer, NumericMode, ValMatikPipeline, ValidationReportV2};

const XML: &[u8] =
    b"<doc>\n<row unit='row'><n>11</n><n>22</n></row>\n<row unit='row'><n>33</n></row>\n</doc>";

fn run(schema: &str, mode: NumericMode) -> ValidationReportV2 {
    let mut pipe = ValMatikPipeline::new("test").with_numeric_mode(mode);
    let layer = CompiledLayer::compile_sch_bytes(schema.as_bytes(), None, "test", "test").unwrap();
    pipe.layers.push(layer);
    pipe.validate_xml_bytes(XML).unwrap()
}

fn check(test: &str, mode: NumericMode) -> ValidationReportV2 {
    run(
        &format!(
            r#"<schema><pattern><rule context="row">
            <let name="values" value="n"/>
            <assert id="LIMIT" test="{test}">business message</assert>
            </rule></pattern></schema>"#
        ),
        mode,
    )
}

#[test]
fn strict_singleton_errors_are_local_and_do_not_fabricate_a_business_failure() {
    for test in [
        "normalize-space(n) != ''",
        "normalize-space(n) = '11' or normalize-space(n) = '33'",
        "normalize-space($values) != ''",
        "normalize-space(data(n)) != ''",
        "upper-case(normalize-space(n)) != ''",
        "normalize-space(lower-case(n)) != ''",
        "contains(' 11 33 ', concat(' ', normalize-space(n), ' '))",
        "string-length(n) = 2",
        "string(n) != ''",
        "substring-after(n,'x') = ''",
        "substring-before('x',n) = ''",
        "if (count(n) = 2) then normalize-space(('x','y')) = 'x' else true()",
    ] {
        let result = check(test, NumericMode::StrictXPath20);
        assert!(!result.is_valid, "{test}");
        assert_eq!(result.violations.len(), 1, "{test} {:?}", result.violations);
        let problem = &result.violations[0];
        assert_eq!(problem.id, "XPTY0004", "{test}");
        assert_eq!(problem.test, "XPath evaluation");
        assert!(problem.message.contains("LIMIT"));
        assert!(!problem.message.contains("business message"));
        assert_eq!(problem.line, 2);
        assert_eq!(problem.matched_tag, "row");
        assert!(problem.pretty_xpath.contains("row"));
    }
}

#[test]
fn valid_optional_and_sequence_operations_still_work() {
    for test in [
        "normalize-space(missing) = ''",
        "normalize-space() != ''",
        "normalize-space(n[1]) != ''",
        "if (count(n) = 1) then normalize-space(n) = '33' else true()",
        "every $item in n satisfies normalize-space($item) != ''",
        "count(data(n)) = count(n)",
        "empty(data(missing))",
        "n = '22' or n = '33'",
        "(n castable as xs:decimal) = (count(n) = 1)",
    ] {
        let result = check(test, NumericMode::StrictXPath20);
        assert!(result.is_valid, "{test} {:?}", result.violations);
    }
    let compatible = check("normalize-space(n) != ''", NumericMode::ExactDecimal);
    assert!(compatible.is_valid);
}

#[test]
fn assert_report_and_independent_rule_keep_separate_results() {
    let report = run(
        r#"<schema><pattern><rule context="row">
        <assert id="ONE" flag="warning" test="normalize-space(n) != ''"/>
        <report id="TWO" test="normalize-space(n) = ''"/>
        <assert id="OTHER" test="count(n) = 1"/>
        </rule></pattern></schema>"#,
        NumericMode::StrictXPath20,
    );
    let ids: Vec<_> = report.violations.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["XPTY0004", "XPTY0004", "OTHER"]);
    assert_eq!(report.summary.fatal, 3);
    assert!(report.violations[0].message.contains("ONE"));
    assert!(report.violations[1].message.contains("TWO"));
}

#[test]
fn equal_values_still_count_as_two_items_across_sibling_groups() {
    let report = run(
        r#"<schema><pattern><rule context="doc">
        <assert id="ALL" flag="warning" test="normalize-space(row/@unit) = 'row'"/>
        </rule></pattern></schema>"#,
        NumericMode::StrictXPath20,
    );
    assert_eq!(report.violations.len(), 1);
    assert_eq!(report.violations[0].id, "XPTY0004");
    assert!(report.violations[0].message.contains("ALL"));
}

#[test]
fn a_failed_let_never_becomes_a_missing_value() {
    for (scope, schema) in [
        (
            "global",
            r#"<schema><let name="v" value="normalize-space(doc/row/n)"/>
            <pattern><rule context="row"><assert id="BAD" test="$v != ''"/></rule></pattern></schema>"#,
        ),
        (
            "pattern",
            r#"<schema><pattern><let name="v" value="normalize-space(doc/row/n)"/>
            <rule context="row"><assert id="BAD" test="$v != ''"/></rule></pattern></schema>"#,
        ),
        (
            "rule",
            r#"<schema><pattern><rule context="row"><let name="v" value="normalize-space(n)"/>
            <assert id="BAD" test="$v != ''"/></rule></pattern></schema>"#,
        ),
    ] {
        let report = run(schema, NumericMode::StrictXPath20);
        assert_eq!(
            report.violations.len(),
            1,
            "{scope}: {:?}",
            report.violations
        );
        assert_eq!(report.violations[0].id, "XPTY0004");
        assert!(
            report.violations[0]
                .message
                .contains(&format!("{scope} let $v"))
        );
    }
}
