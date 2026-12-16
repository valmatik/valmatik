// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Link XPath calls after parsing all declarations, including forward references.
use crate::{
    schematron::{CompiledLayer, ContextBranch, MsgSegment},
    vm_expr::{Axis, CastTarget, UserFunction, VmExpr as E},
};
use std::collections::HashMap;

pub fn walk<'a>(root: &'a E, mut visit: impl FnMut(&'a E)) {
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        visit(e);
        children(e, &mut stack);
    }
}

fn children<'a>(e: &'a E, stack: &mut Vec<&'a E>) {
    match e {
        E::Seq(items) | E::FuncCall { args: items, .. } => stack.extend(items.iter().rev()),
        E::NodeIs(a, b)
        | E::Range(a, b)
        | E::And(a, b)
        | E::Or(a, b)
        | E::Union(a, b)
        | E::MapSlash { left: a, right: b }
        | E::SimpleMap { left: a, right: b }
        | E::Arith {
            left: a, right: b, ..
        }
        | E::Cmp {
            left: a, right: b, ..
        }
        | E::Quantified {
            domain: a, body: b, ..
        }
        | E::ForExpr {
            domain: a, body: b, ..
        }
        | E::LetExpr {
            value: a, body: b, ..
        } => {
            stack.push(b);
            stack.push(a)
        }
        E::Filter { base, predicates } => {
            stack.extend(predicates.iter().rev());
            stack.push(base)
        }
        E::UnaryNeg(a) | E::Castable { expr: a, .. } | E::Cast { expr: a, .. } => stack.push(a),
        E::IfThenElse {
            cond,
            then_br,
            else_br,
        } => {
            stack.push(else_br);
            stack.push(then_br);
            stack.push(cond)
        }
        E::EmptySeq
        | E::ContextItem
        | E::Root
        | E::LiteralDec(_)
        | E::LiteralNum(_)
        | E::LiteralStr(_)
        | E::Var(_)
        | E::AxisStep { .. } => {}
    }
}
fn builtin(name: &str, n: usize) -> bool {
    if let Some(local) = name.strip_prefix("u:") {
        return match local {
            "slack" => n == 3,
            "round" | "hasAllowedDecimals" => n == 2,
            "gln" | "abn" | "mod11" | "mod97-0208" | "iban" | "nip" | "checkSEOrgnr"
            | "checkPIVA" | "checkPIVAseIT" | "checkCodiceIPA" | "checkCF" | "checkCF16"
            | "currencyDecimals" | "currencyScale" => n == 1,
            _ => false,
        };
    }
    if let Some(local) = name
        .strip_prefix("xs:")
        .or_else(|| name.strip_prefix("xsd:"))
    {
        return n == 1
            && matches!(
                local,
                "decimal"
                    | "integer"
                    | "double"
                    | "float"
                    | "string"
                    | "dateTime"
                    | "date"
                    | "boolean"
                    | "dayTimeDuration"
                    | "yearMonthDuration"
            );
    }
    match name.strip_prefix("fn:").unwrap_or(name) {
        "true" | "false" | "position" | "last" | "current" | "current-dateTime"
        | "current-date" => n == 0,
        "local-name" | "name" | "namespace-uri" | "normalize-space" | "string-length"
        | "string" | "data" | "number" | "has-children" => n <= 1,
        "boolean"
        | "not"
        | "exists"
        | "empty"
        | "count"
        | "abs"
        | "floor"
        | "ceiling"
        | "upper-case"
        | "lower-case"
        | "string-to-codepoints"
        | "codepoints-to-string"
        | "distinct-values"
        | "reverse"
        | "head"
        | "tail"
        | "min"
        | "max"
        | "avg"
        | "zero-or-one"
        | "one-or-more"
        | "exactly-one"
        | "document" => n == 1,
        "format-number" => n == 2,
        "round"
        | "adjust-date-to-timezone"
        | "adjust-dateTime-to-timezone"
        | "round-half-to-even"
        | "string-join"
        | "sum" => (1..=2).contains(&n),
        "contains" | "starts-with" | "ends-with" | "substring-after" | "substring-before"
        | "format-integer" | "contains-token" | "index-of" => n == 2,
        "substring" | "matches" | "subsequence" => (2..=3).contains(&n),
        "tokenize" => (1..=3).contains(&n),
        "replace" => (3..=4).contains(&n),
        "translate" => n == 3,
        "concat" => n >= 2,
        _ => false,
    }
}
pub(crate) fn link(root: &E, defs: &HashMap<String, UserFunction>) -> Result<(), String> {
    let mut error = None;
    walk(root, |e| {
        if let E::FuncCall { name, args } = e {
            if !builtin(name, args.len())
                && !defs.get(name).is_some_and(|f| f.params.len() == args.len())
            {
                error = Some(format!(
                    "XPST0017: unsupported XPath function {name}#{}",
                    args.len()
                ))
            }
            let local = name.strip_prefix("fn:").unwrap_or(name);
            if matches!(local, "replace" | "tokenize" | "matches")
                && let Some(E::LiteralStr(pattern)) = args.get(1)
            {
                let flags = match args.get(if local == "replace" { 3 } else { 2 }) {
                    Some(E::LiteralStr(flags)) => flags,
                    None => "",
                    _ => return,
                };
                let result = valmatik_xsd::xsd_regex::CompiledRegex::compile(pattern, flags)
                    .and_then(|rx| {
                        if local != "matches" {
                            rx.check_separator()?
                        }
                        if local == "replace"
                            && let Some(E::LiteralStr(replacement)) = args.get(2)
                        {
                            rx.replace("", replacement)?;
                        }
                        Ok(())
                    });
                if let Err(e) = result {
                    error = Some(format!("{local}({pattern}): {e}"))
                }
            }
            if local == "format-number"
                && !matches!(args.get(1),Some(E::LiteralStr(s)) if s=="#.00")
            {
                error = Some("Unsupported format-number picture".into());
            }
            if name.trim_start_matches("fn:") == "format-integer"
                && !matches!(args.get(1),Some(E::LiteralStr(s)) if !s.is_empty()&&s.len()<=64&&s.bytes().all(|b|b==b'0'||b==b'1'))
            {
                error = Some("Unsupported format-integer picture".into())
            }
        }
    });
    error.map_or(Ok(()), Err)
}
impl CompiledLayer {
    pub(crate) fn link_calls(&self) -> Result<(), String> {
        let check = |e: &E| {
            link(e, &self.user_funcs)?;
            let mut error = None;
            walk(e, |expr| {
                if let E::FuncCall { name, args } = expr
                    && name == "document"
                {
                    match args.first() {
                        Some(E::LiteralStr(s))
                            if self
                                .ext_docs
                                .contains_key(s.rsplit('/').next().unwrap_or(s)) => {}
                        Some(E::LiteralStr(s)) => {
                            error = Some(format!("FODC0002: unresolved document {s}"))
                        }
                        _ => error = Some("Unsupported dynamic document URI".to_owned()),
                    }
                }
            });
            error.map_or(Ok(()), Err)
        };
        for (_, _, e) in &self.global_lets {
            check(e)?
        }
        for f in self.user_funcs.values() {
            for (_, e) in &f.lets {
                check(e)?
            }
            check(&f.body)?
        }
        for p in &self.patterns {
            for (_, _, e) in &p.lets {
                check(e)?
            }
            for r in &p.rules {
                for b in &r.branches {
                    if let ContextBranch::Expr { expr, .. } = b {
                        check(expr)?
                    }
                }
                for (_, _, e) in &r.lets {
                    check(e)?
                }
                for c in &r.checks {
                    check(&c.test_expr).map_err(|e| format!("{}: {e}", c.id))?;
                    for m in &c.message_tpl {
                        if let MsgSegment::ValueOf(e) | MsgSegment::NodeName(Some(e)) = m {
                            check(e)?
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Certainty {
    Proven,
    Warning,
}
#[derive(Debug)]
pub struct Finding {
    pub certainty: Certainty,
    pub pattern: usize,
    pub rule: usize,
    pub id: String,
    pub kind: &'static str,
    pub context: String,
    pub evidence: String,
}
fn raw(b: &ContextBranch) -> &str {
    match b {
        ContextBranch::DocRootOnly => "/",
        ContextBranch::Expr { raw, .. } => raw,
    }
}
fn covers(a: &str, b: &str, layer: &CompiledLayer) -> bool {
    if a == b {
        return true;
    }
    fn steps<'a>(
        path: &'a str,
        layer: &'a CompiledLayer,
    ) -> Option<Vec<(&'a str, &'a str, &'a str)>> {
        path.strip_prefix('/')
            .unwrap_or(path)
            .split('/')
            .map(|step| {
                let (tag, pred) = step.split_once('[').unwrap_or((step, ""));
                if tag.is_empty()
                    || !tag
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
                {
                    return None;
                }
                let (uri, name) = match tag.split_once(':') {
                    Some((p, n)) => (layer.ns_uris.get(p)?.as_str(), n),
                    None => ("", tag),
                };
                if !pred.is_empty() {
                    let attr = pred.strip_prefix('@')?.strip_suffix(']')?;
                    let key = attr.split_once('=').map_or(attr, |x| x.0);
                    if key.is_empty()
                        || !key
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                    {
                        return None;
                    }
                    if let Some((_, v)) = attr.split_once('=') {
                        let value = v.strip_prefix('\'')?.strip_suffix('\'')?;
                        if value.contains('\'') {
                            return None;
                        }
                    }
                }
                Some((uri, name, pred))
            })
            .collect()
    }
    let (Some(x), Some(y)) = (steps(a, layer), steps(b, layer)) else {
        return false;
    };
    if x.len() > y.len() || (a.starts_with('/') && (!b.starts_with('/') || x.len() != y.len())) {
        return false;
    }
    x.iter()
        .zip(&y[y.len() - x.len()..])
        .all(|((u, n, p), (v, m, q))| {
            u == v
                && n == m
                && (p.is_empty()
                    || p == q
                    || (p.ends_with(']')
                        && q.split_once('=')
                            .is_some_and(|(attr, _)| Some(attr) == p.strip_suffix(']'))))
        })
}

// Constant truth whenever evaluation succeeds. A general XPath comparison
// always produces one boolean item, including on empty input.
fn constant(e: &E) -> Option<bool> {
    use crate::vm_expr::CmpOp::*;
    match e {
        E::Or(a, b) => match (constant(a), constant(b)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), x) => x,
            _ => None,
        },
        E::And(a, b) => match (constant(a), constant(b)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), x) => x,
            _ => None,
        },
        E::Cmp { left, right, op } => {
            let E::FuncCall { name, args } = left.as_ref() else {
                return None;
            };
            if name != "count" || args.len() != 1 {
                return None;
            }
            let E::LiteralDec(k) = right.as_ref() else {
                return None;
            };
            if k.scale != 0 {
                return None;
            }
            let one = matches!(
                args[0],
                E::Cmp {
                    op: GenEq | GenNe | GenLt | GenLe | GenGt | GenGe,
                    ..
                }
            );
            let n = k.mantissa;
            let min = i128::from(one);
            match op {
                GenGe | ValGe | GenLt | ValLt => count_bound(min, n, matches!(op, GenGe | ValGe)),
                GenGt | ValGt | GenLe | ValLe => {
                    count_bound(min, n.checked_add(1)?, matches!(op, GenGt | ValGt))
                }
                GenEq | ValEq if one || n < 0 => Some(min == n),
                GenNe | ValNe if one || n < 0 => Some(min != n),
                _ => None,
            }
        }
        _ => None,
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Decimal,
    Node,
    Other,
}

#[derive(Default)]
struct Scope<'a> {
    vars: Vec<(&'a str, Kind)>,
    dot: Option<Kind>,
}

impl Scope<'_> {
    fn lookup(&self, name: &str) -> Option<Kind> {
        self.vars
            .iter()
            .rev()
            .find(|(n, _)| *n == name)
            .map(|(_, k)| *k)
    }
}

// Visit initializers before introducing their bindings. A map changes the
// focus only on the right, whereas for/let/quantifiers preserve it.
fn analyze<'a>(
    e: &'a E,
    scope: &mut Scope<'a>,
    visit: &mut impl FnMut(&E, &Scope, &[Kind]),
) -> Kind {
    use Kind::*;
    if !matches!(e, E::Arith { .. } | E::Cmp { .. }) {
        visit(e, scope, &[]);
    }
    match e {
        E::LetExpr {
            var,
            value: domain,
            body,
        }
        | E::ForExpr { var, domain, body }
        | E::Quantified {
            var, domain, body, ..
        } => {
            let kind = analyze(domain, scope, visit);
            scope.vars.push((var, kind));
            let result = analyze(body, scope, visit);
            scope.vars.pop();
            if matches!(e, E::Quantified { .. }) {
                Other
            } else {
                result
            }
        }
        E::SimpleMap { left, right } | E::MapSlash { left, right } => {
            let kind = analyze(left, scope, visit);
            let saved = scope.dot.replace(kind);
            let result = analyze(right, scope, visit);
            scope.dot = saved;
            result
        }
        E::Filter { base, predicates } => {
            let kind = analyze(base, scope, visit);
            let saved = scope.dot.replace(kind);
            for p in predicates {
                analyze(p, scope, visit);
            }
            scope.dot = saved;
            kind
        }
        E::Cmp { left, right, .. } | E::Arith { left, right, .. } => {
            let pair = [analyze(left, scope, visit), analyze(right, scope, visit)];
            visit(e, scope, &pair);
            Other
        }
        E::Var(name) => scope.lookup(name).unwrap_or(Other),
        E::ContextItem => scope.dot.unwrap_or(Node),
        E::AxisStep { .. } | E::Root => Node,
        _ => {
            let mut args = Vec::new();
            children(e, &mut args);
            for a in args {
                analyze(a, scope, visit);
            }
            match e {
                E::Cast {
                    target: CastTarget::Decimal,
                    ..
                } => Decimal,
                E::FuncCall { name, .. } if name == "xs:decimal" || name == "xsd:decimal" => {
                    Decimal
                }
                E::Union(..) => Node,
                _ => Other,
            }
        }
    }
}
/// Evidence refers to the compiled layer. Risk signals are not proof of a wrong invoice decision.
pub fn prove(layer: &CompiledLayer) -> Vec<Finding> {
    let mut out = vec![];
    for (pi, p) in layer.patterns.iter().enumerate() {
        for (ri, r) in p.rules.iter().enumerate() {
            let mut emit = |kind, id: String, evidence: String| {
                out.push(Finding {
                    certainty: match kind {
                        // XSLT templates can differ by priority and mode.
                        "covered-context" if p.id == "xslt-compiled" => Certainty::Warning,
                        "covered-context" | "constant-true" | "constant-false" => Certainty::Proven,
                        _ => Certainty::Warning,
                    },
                    pattern: pi + 1,
                    rule: ri + 1,
                    kind,
                    id,
                    context: r.context_raw.clone(),
                    evidence,
                })
            };
            if !r.branches.is_empty() {
                let witnesses: Option<Vec<_>> = r
                    .branches
                    .iter()
                    .map(|b| {
                        p.rules[..ri]
                            .iter()
                            .position(|prev| {
                                prev.branches.iter().any(|a| covers(raw(a), raw(b), layer))
                            })
                            .map(|n| n + 1)
                    })
                    .collect();
                if let Some(w) = witnesses {
                    emit(
                        "covered-context",
                        r.checks
                            .iter()
                            .map(|c| c.id.as_str())
                            .collect::<Vec<_>>()
                            .join(","),
                        format!("Earlier rules by branch {w:?}"),
                    )
                }
            }
            for c in &r.checks {
                if let Some(value) = constant(&c.test_expr) {
                    emit(
                        if value {
                            "constant-true"
                        } else {
                            "constant-false"
                        },
                        c.id.clone(),
                        c.test_raw.clone(),
                    );
                }
            }
            for (id, src, e) in r
                .checks
                .iter()
                .map(|c| (&c.id, &c.test_raw, &c.test_expr))
                .chain(r.lets.iter().map(|(n, s, e)| (n, s, e)))
            {
                let (mut numeric, mut scan) = (false, false);
                analyze(
                    e,
                    &mut Scope::default(),
                    &mut |term, _, operands| match term {
                        E::Arith { .. } | E::Cmp { .. }
                            if matches!(
                                operands,
                                [Kind::Decimal, Kind::Node] | [Kind::Node, Kind::Decimal]
                            ) =>
                        {
                            numeric = true
                        }
                        E::AxisStep {
                            axis:
                                Axis::FollowingSibling
                                | Axis::PrecedingSibling
                                | Axis::DescendantOrSelf
                                | Axis::Descendant,
                            ..
                        } => scan = true,
                        _ => {}
                    },
                );
                if numeric {
                    emit("promotion-risk", id.clone(), src.clone())
                }
                if scan && r.context_raw.to_ascii_lowercase().contains("line") {
                    emit("repeated-scan-risk", id.clone(), src.clone())
                }
            }
        }
    }
    out
}

/// None means the pattern may read arbitrary text. Names are over-approximated
/// without namespaces, so collisions only increase the number of rechecks.
pub fn text_dependencies(layer: &CompiledLayer) -> Vec<Option<Vec<u64>>> {
    use crate::vm_expr::NameTest;
    layer
        .patterns
        .iter()
        .map(|p| {
            let mut keys = Vec::new();
            let mut unknown = false;
            let mut scan = |e: &E| {
                analyze(e, &mut Scope::default(), &mut |term, scope, _| match term {
                    E::AxisStep {
                        axis: Axis::Child | Axis::Descendant,
                        test: NameTest::LocalOnly(h, _) | NameTest::QName(_, h, _),
                    } => keys.push(*h),
                    E::AxisStep {
                        axis: Axis::Attribute,
                        ..
                    } => {}
                    E::Var(n) if scope.lookup(n).is_some() => {}
                    E::ContextItem if scope.dot.is_some() => {}
                    E::AxisStep { .. } | E::Var(_) | E::ContextItem | E::Root => unknown = true,
                    E::FuncCall { name, args }
                        if layer.user_funcs.contains_key(name)
                            || args.is_empty()
                                && scope.dot.is_none()
                                && !matches!(
                                    name.as_str(),
                                    "true" | "false" | "last" | "position"
                                ) =>
                    {
                        unknown = true
                    }
                    _ => {}
                })
            };
            for (_, _, e) in layer.global_lets.iter().chain(&p.lets) {
                scan(e);
            }
            for r in &p.rules {
                // All contexts must be direct pure paths. Predicates may read any text.
                if r.branches.iter().any(|b| {
                    !matches!(
                        b,
                        ContextBranch::Expr { slot: Some(_), .. } | ContextBranch::DocRootOnly
                    )
                }) {
                    return None;
                }
                for (_, _, e) in &r.lets {
                    scan(e);
                }
                for c in &r.checks {
                    scan(&c.test_expr);
                }
            }
            keys.sort_unstable();
            keys.dedup();
            (!unknown).then_some(keys)
        })
        .collect()
}

/// Statically extracts sorted, deduplicated XML element and attribute local names referenced
/// by each Schematron check ID (assert/report test + referenced `<let>` bindings + rule context).
/// Enables schema-agnostic Constraint Dependency Graph (CDG) analysis for any Schematron ruleset.
pub fn rule_field_deps(layer: &CompiledLayer) -> HashMap<String, Vec<String>> {
    use crate::vm_expr::NameTest;
    use std::collections::BTreeSet;

    fn collect_expr(e: &E, tags: &mut BTreeSet<String>, vars: &mut BTreeSet<String>) {
        walk(e, |node| match node {
            E::AxisStep {
                axis,
                test: NameTest::LocalOnly(_, name) | NameTest::QName(_, _, name),
            } => {
                // Always store unprefixed local names so generic container filtering
                // and cross-syntax field matching work uniformly across UBL and CII.
                let local = name.split_once(':').map_or(name.as_str(), |(_, l)| l);
                if *axis == Axis::Attribute {
                    tags.insert(format!("@{local}"));
                } else {
                    tags.insert(local.to_string());
                }
            }
            E::Var(v) => {
                vars.insert(v.clone());
            }
            _ => {}
        });
    }

    let global_map: HashMap<&str, &E> = layer
        .global_lets
        .iter()
        .map(|(n, _, e)| (n.as_str(), e))
        .collect();

    let mut out: HashMap<String, BTreeSet<String>> = HashMap::new();
    for p in &layer.patterns {
        let pat_map: HashMap<&str, &E> = p.lets.iter().map(|(n, _, e)| (n.as_str(), e)).collect();
        for r in &p.rules {
            let rule_map: HashMap<&str, &E> =
                r.lets.iter().map(|(n, _, e)| (n.as_str(), e)).collect();
            let mut ctx_tags = BTreeSet::new();
            let mut ctx_vars = BTreeSet::new();
            for b in &r.branches {
                if let ContextBranch::Expr { expr, .. } = b {
                    collect_expr(expr, &mut ctx_tags, &mut ctx_vars);
                }
            }
            for c in &r.checks {
                let mut tags = ctx_tags.clone();
                let mut vars = ctx_vars.clone();
                collect_expr(&c.test_expr, &mut tags, &mut vars);
                // Resolve up to 2 hops of referenced `<let>` variables (rule -> pattern -> global)
                let mut seen_vars = BTreeSet::new();
                for _ in 0..2 {
                    let pending: Vec<String> = vars
                        .iter()
                        .filter(|v| !seen_vars.contains(*v))
                        .cloned()
                        .collect();
                    if pending.is_empty() {
                        break;
                    }
                    for v in pending {
                        seen_vars.insert(v.clone());
                        if let Some(expr) = rule_map
                            .get(v.as_str())
                            .or_else(|| pat_map.get(v.as_str()))
                            .or_else(|| global_map.get(v.as_str()))
                        {
                            collect_expr(expr, &mut tags, &mut vars);
                        }
                    }
                }
                let entry = out.entry(c.id.clone()).or_default();
                entry.extend(tags);
            }
        }
    }

    out.into_iter()
        .map(|(id, set)| (id, set.into_iter().collect()))
        .collect()
}

#[test]
fn scoped_dependencies_and_promotion() {
    let layer = |test: &str| {
        let schema = format!(
            r#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
          <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
          <pattern><rule context="Invoice"><assert id="test" test="{test}">test</assert></rule></pattern>
        </schema>"#
        );
        CompiledLayer::compile_sch_bytes(schema.as_bytes(), None, "test", "test").unwrap()
    };
    for test in [
        "let $x := Line return $x ! string(.)",
        "for $x in Line return $x ! .",
        "every $x in Line satisfies (some $x in $x satisfies exists($x))",
    ] {
        assert_eq!(
            text_dependencies(&layer(test))[0].as_ref().unwrap().len(),
            1,
            "{test}"
        );
    }
    for test in [
        "let $x := $x return $x",
        "(Line ! .), .",
        "(for $x in Line return $x), $x",
    ] {
        assert!(text_dependencies(&layer(test))[0].is_none(), "{test}");
    }
    for (test, risk) in [
        ("let $d := xs:decimal(1) return $d = (Line ! .)", true),
        (
            "let $d := xs:decimal(1) return $d = (Line ! xs:decimal(.))",
            false,
        ),
        (
            "let $d := xs:decimal(1) return (let $d := Line return $d = Line)",
            false,
        ),
    ] {
        assert_eq!(
            prove(&layer(test))
                .iter()
                .any(|f| f.kind == "promotion-risk"),
            risk,
            "{test}"
        );
    }
}

/// Decide count(X) >= k or count(X) < k from a guaranteed nonnegative lower bound.
fn count_bound(min: i128, k: i128, ge: bool) -> Option<bool> {
    if min >= k { Some(ge) } else { None }
}

#[cfg(kani)]
#[kani::proof]
fn count_bound_sound() {
    let min = kani::any::<u8>() as i128;
    let n = min + kani::any::<u8>() as i128;
    let k = kani::any::<i16>() as i128;
    let ge = kani::any::<bool>();
    if let Some(v) = count_bound(min, k, ge) {
        assert_eq!(v, if ge { n >= k } else { n < k });
    }
}
