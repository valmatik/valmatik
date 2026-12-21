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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certainty {
    Proven,
    Warning,
}

impl Certainty {
    pub const fn as_str(self) -> &'static str {
        match self {
            Certainty::Proven => "proven",
            Certainty::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriageTrack {
    /// Runtime crash (`FORX0002`, `XPTY0004`) or live validation bypass — coordinated disclosure first.
    SecurityRuntime,
    /// Specification defect (ISO/IEC 19757-3 shadowing, vacuous truth, leaf predicate) — upstream issue/PR.
    SpecDefect,
    /// Non-blocking cardinality, performance or type-coercion advisory.
    AdvisoryRisk,
}

impl TriageTrack {
    pub const fn as_str(self) -> &'static str {
        match self {
            TriageTrack::SecurityRuntime => "coordinated-disclosure",
            TriageTrack::SpecDefect => "spec-defect",
            TriageTrack::AdvisoryRisk => "advisory-risk",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub certainty: Certainty,
    pub triage: TriageTrack,
    pub pattern: usize,
    pub rule: usize,
    pub id: String,
    pub kind: &'static str,
    pub context: String,
    pub evidence: String,
}

#[derive(Debug, Clone)]
pub struct ProofObligation {
    pub name: &'static str,
    pub triage: TriageTrack,
    pub proved_clean: bool,
    pub proven_violations: usize,
    pub warning_violations: usize,
}

#[derive(Debug, Clone)]
pub struct LeanRuleEntry {
    pub pattern: usize,
    pub rule: usize,
    pub branches: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ProofCertificate {
    pub schema: String,
    pub patterns: usize,
    pub rules: usize,
    pub checks: usize,
    pub obligations: Vec<ProofObligation>,
    pub findings: Vec<Finding>,
    pub lean_rules: Vec<LeanRuleEntry>,
}

fn lean_escape_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl ProofCertificate {
    pub fn has_proven_violations(&self) -> bool {
        self.obligations.iter().any(|o| o.proven_violations > 0)
    }

    pub fn all_proven_obligations_clean(&self) -> bool {
        self.obligations.iter().all(|o| o.proved_clean)
    }

    pub fn overall_verdict(&self) -> &'static str {
        if self.has_proven_violations() {
            "DEFECTS_PROVEN"
        } else if self.all_proven_obligations_clean() {
            "PROVED_CLEAN"
        } else {
            "REVIEW_REQUIRED"
        }
    }

    pub fn to_json(&self) -> String {
        use crate::schematron::json_escape as esc;
        let obs: Vec<String> = self
            .obligations
            .iter()
            .map(|o| {
                format!(
                    r#"{{"obligation":"{}","triage":"{}","verdict":"{}","provenViolations":{},"warningViolations":{}}}"#,
                    o.name,
                    o.triage.as_str(),
                    if o.proven_violations > 0 {
                        "COUNTEREXAMPLE_FOUND"
                    } else if o.proved_clean {
                        "PROVED_CLEAN"
                    } else {
                        "REVIEW_REQUIRED"
                    },
                    o.proven_violations,
                    o.warning_violations
                )
            })
            .collect();
        let fnds: Vec<String> = self
            .findings
            .iter()
            .map(|f| {
                format!(
                    r#"{{"certainty":"{}","triage":"{}","pattern":{},"rule":{},"kind":"{}","id":"{}","context":"{}","evidence":"{}"}}"#,
                    f.certainty.as_str(),
                    f.triage.as_str(),
                    f.pattern,
                    f.rule,
                    f.kind,
                    esc(&f.id),
                    esc(&f.context),
                    esc(&f.evidence)
                )
            })
            .collect();
        format!(
            r#"{{"schemaVersion":"1.0","schema":"{}","patterns":{},"rules":{},"checks":{},"overallVerdict":"{}","obligations":[{}],"findings":[{}]}}"#,
            esc(&self.schema),
            self.patterns,
            self.rules,
            self.checks,
            self.overall_verdict(),
            obs.join(","),
            fnds.join(",")
        )
    }

    /// Emit a self-contained Lean 4 certificate whose kernel independently checks
    /// ISO/IEC 19757-3 §6.5 exact/duplicate rule shadowing over the extracted rule table
    /// (`by decide`), paired with the engine's static soundness attestation summary.
    pub fn to_lean4(&self) -> String {
        let mut s = String::new();
        s.push_str("-- Auto-generated by ValMatik Formal Schematron Soundness Prover\n");
        s.push_str("-- Verify independently with: lean <this-file>.lean\n\n");
        s.push_str("namespace ValMatik.SchematronCert\n\n");
        s.push_str("structure RuleContext where\n");
        s.push_str("  pattern : Nat\n");
        s.push_str("  rule : Nat\n");
        s.push_str("  branches : List String\n");
        s.push_str("  deriving DecidableEq, Repr\n\n");
        s.push_str("structure Obligation where\n");
        s.push_str("  name : String\n");
        s.push_str("  triage : String\n");
        s.push_str("  provenViolations : Nat\n");
        s.push_str("  warningViolations : Nat\n");
        s.push_str("  deriving DecidableEq, Repr\n\n");
        s.push_str("def Obligation.isClean (o : Obligation) : Bool :=\n");
        s.push_str("  o.provenViolations == 0 && o.warningViolations == 0\n\n");
        s.push_str("def branchCoveredBy (prev curr : String) : Bool :=\n");
        s.push_str("  prev == curr\n\n");
        s.push_str("def ruleShadowedInPattern (earlier : List RuleContext) (r : RuleContext) : Bool :=\n");
        s.push_str("  !r.branches.isEmpty &&\n");
        s.push_str("    r.branches.all fun b =>\n");
        s.push_str("      earlier.any fun p =>\n");
        s.push_str("        p.pattern == r.pattern && p.branches.any (fun a => branchCoveredBy a b)\n\n");
        s.push_str("def countKernelShadowed : List RuleContext -> List RuleContext -> Nat\n");
        s.push_str("  | _, [] => 0\n");
        s.push_str("  | seen, r :: rest =>\n");
        s.push_str("      (if ruleShadowedInPattern seen r then 1 else 0) + countKernelShadowed (r :: seen) rest\n\n");
        s.push_str(&format!(
            "def schemaName : String := {}\n",
            lean_escape_str(&self.schema)
        ));
        s.push_str(&format!("def patternCount : Nat := {}\n", self.patterns));
        s.push_str(&format!("def ruleCount : Nat := {}\n", self.rules));
        s.push_str(&format!("def checkCount : Nat := {}\n\n", self.checks));
        s.push_str("def ruleTable : List RuleContext := [\n");
        for r in &self.lean_rules {
            let brs: Vec<String> = r.branches.iter().map(|b| lean_escape_str(b)).collect();
            s.push_str(&format!(
                "  {{ pattern := {}, rule := {}, branches := [{}] }},\n",
                r.pattern,
                r.rule,
                brs.join(", ")
            ));
        }
        s.push_str("]\n\n");
        s.push_str("def obligations : List Obligation := [\n");
        for o in &self.obligations {
            s.push_str(&format!(
                "  {{ name := {}, triage := {}, provenViolations := {}, warningViolations := {} }},\n",
                lean_escape_str(o.name),
                lean_escape_str(o.triage.as_str()),
                o.proven_violations,
                o.warning_violations
            ));
        }
        s.push_str("]\n\n");
        s.push_str("def allProvenObligationsClean : Bool :=\n");
        s.push_str("  obligations.all Obligation.isClean\n\n");
        if self.all_proven_obligations_clean() {
            s.push_str("theorem kernel_zero_duplicate_context_shadowing :\n");
            s.push_str("    countKernelShadowed [] ruleTable = 0 := by\n");
            s.push_str("  decide\n\n");
            s.push_str("theorem schematron_soundness_attestation_clean :\n");
            s.push_str("    allProvenObligationsClean = true := by\n");
            s.push_str("  decide\n");
        } else if self.has_proven_violations() {
            let total_proven: usize = self.obligations.iter().map(|o| o.proven_violations).sum();
            s.push_str("theorem schematron_defects_proven :\n");
            s.push_str(&format!(
                "    (obligations.foldl (fun acc o => acc + o.provenViolations) 0) = {} :=\n",
                total_proven
            ));
            s.push_str("  by decide\n");
        } else {
            s.push_str("theorem schematron_review_required :\n");
            s.push_str("    (obligations.any fun o => o.warningViolations != 0) = true := by\n");
            s.push_str("  decide\n");
        }
        s.push_str("\nend ValMatik.SchematronCert\n");
        s
    }
}

fn raw(b: &ContextBranch) -> &str {
    match b {
        ContextBranch::DocRootOnly => "/",
        ContextBranch::Expr { raw, .. } => raw,
    }
}

fn strip_predicates(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    let mut in_sq = false;
    let mut in_dq = false;
    for ch in s.chars() {
        if ch == '\'' && !in_dq {
            in_sq = !in_sq;
            if depth == 0 {
                out.push(ch);
            }
        } else if ch == '"' && !in_sq {
            in_dq = !in_dq;
            if depth == 0 {
                out.push(ch);
            }
        } else if !in_sq && !in_dq {
            if ch == '[' {
                depth += 1;
            } else if ch == ']' {
                depth = depth.saturating_sub(1);
            } else if depth == 0 && !ch.is_whitespace() {
                out.push(ch);
            }
        } else if depth == 0 {
            out.push(ch);
        }
    }
    out
}

/// Strip whitespace only OUTSIDE string literals so `'a b'` never collides with `'ab'`.
fn compact_outside_quotes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_sq = false;
    let mut in_dq = false;
    for ch in s.chars() {
        if ch == '\'' && !in_dq {
            in_sq = !in_sq;
            out.push(ch);
        } else if ch == '"' && !in_sq {
            in_dq = !in_dq;
            out.push(ch);
        } else if in_sq || in_dq || !ch.is_whitespace() {
            out.push(ch);
        }
    }
    out
}

fn covers(a: &str, b: &str) -> bool {
    let a_compact = compact_outside_quotes(a);
    let b_compact = compact_outside_quotes(b);
    if a_compact.is_empty() || b_compact.is_empty() {
        return false;
    }
    if a_compact == b_compact {
        return true;
    }
    // Relative path `ubl:Invoice` covers root-anchored `/ubl:Invoice`.
    if !a_compact.starts_with('/') && b_compact.starts_with('/') && a_compact == &b_compact[1..] {
        return true;
    }
    // Prove unpredicated plain path covers predicated or suffix-matching path.
    let plain = |s: &str| {
        let trimmed = s.strip_prefix('/').unwrap_or(s);
        !trimmed.is_empty()
            && trimmed.split('/').all(|t| {
                !t.is_empty()
                    && t.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
            })
    };
    if !plain(&a_compact) {
        return false;
    }
    let b_base = strip_predicates(&b_compact);
    if !plain(&b_base) {
        return false;
    }
    if a_compact == b_base {
        return true;
    }
    if !a_compact.starts_with('/') {
        let tail = b_base.strip_prefix('/').unwrap_or(&b_base);
        return tail == a_compact
            || tail
                .strip_suffix(a_compact.as_str())
                .is_some_and(|s| s.ends_with('/'));
    }
    false
}

/// Returns `Some(true)` if an XPath expression is algebraically always true,
/// `Some(false)` if always false (e.g., `count(A = B) = 1`, `count(X) >= 0`, `true()`).
fn constant_truth(e: &E) -> Option<(bool, &'static str)> {
    use crate::vm_expr::CmpOp::*;
    match e {
        E::FuncCall { name, args } if args.is_empty() && name == "true" => {
            Some((true, "constant-true"))
        }
        E::Or(a, b) => match (constant_truth(a), constant_truth(b)) {
            (Some((true, k)), _) | (_, Some((true, k))) => Some((true, k)),
            (Some((false, _)), x) => x,
            _ => None,
        },
        E::And(a, b) => match (constant_truth(a), constant_truth(b)) {
            (Some((false, k)), _) | (_, Some((false, k))) => Some((false, k)),
            (Some((true, _)), x) => x,
            _ => None,
        },
        E::Cmp { left, right, op } => {
            let E::FuncCall { name, args } = left.as_ref() else {
                return None;
            };
            if name.strip_prefix("fn:").unwrap_or(name) != "count" || args.len() != 1 {
                return None;
            }
            let E::LiteralDec(k) = right.as_ref() else {
                return None;
            };
            if k.scale != 0 {
                return None;
            }
            let arg_is_bool_cmp = matches!(
                args[0],
                E::Cmp {
                    op: GenEq | GenNe | GenLt | GenLe | GenGt | GenGe,
                    ..
                }
            );
            let n = k.mantissa;
            if arg_is_bool_cmp {
                // In XPath 2.0, a general comparison always returns a single xs:boolean -> count(...) == 1.
                let val = match op {
                    GenEq | ValEq => 1 == n,
                    GenNe | ValNe => 1 != n,
                    GenGe | ValGe => 1 >= n,
                    GenGt | ValGt => 1 > n,
                    GenLe | ValLe => 1 <= n,
                    GenLt | ValLt => 1 < n,
                };
                return Some((val, "count-boolean-tautology"));
            }
            match op {
                GenGe | ValGe if n <= 0 => Some((true, "constant-true")),
                GenLt | ValLt if n <= 0 => Some((false, "constant-false")),
                GenEq | ValEq if n < 0 => Some((false, "constant-false")),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Checks if an expression reads untrusted XML document data (for `FORX0002` taint analysis).
fn expr_reads_xml(e: &E, tainted_vars: &HashMap<&str, bool>) -> bool {
    let mut reads = false;
    walk(e, |node| match node {
        E::AxisStep { .. } | E::ContextItem => reads = true,
        E::Var(v) if tainted_vars.get(v.as_str()).copied().unwrap_or(false) => reads = true,
        _ => {}
    });
    reads
}

/// Returns `Some(qname)` if the expression evaluates to an OASIS UBL leaf element (`cbc:*`).
fn leaf_basic_qname(e: &E) -> Option<&str> {
    use crate::vm_expr::NameTest;
    match e {
        E::AxisStep {
            axis: Axis::Child | Axis::Descendant,
            test: NameTest::QName(_, _, qname) | NameTest::LocalOnly(_, qname),
        } if qname.starts_with("cbc:") => Some(qname.as_str()),
        E::MapSlash { right, .. } | E::SimpleMap { right, .. } => leaf_basic_qname(right),
        _ => None,
    }
}

/// Returns `Some(child_qname)` if `pred` contains a relative child step (`Axis::Child`)
/// evaluated directly against the predicate focus (not anchored at `/` or `$var/...` or `../`).
fn predicate_relative_child_step(pred: &E) -> Option<String> {
    use crate::vm_expr::NameTest;
    match pred {
        E::AxisStep {
            axis: Axis::Child,
            test: NameTest::QName(_, _, q) | NameTest::LocalOnly(_, q),
        } => Some(q.clone()),
        E::MapSlash { left, .. } | E::SimpleMap { left, .. } => {
            // Only the left-most step of a path is evaluated against the predicate's focus.
            predicate_relative_child_step(left)
        }
        E::And(a, b)
        | E::Or(a, b)
        | E::Cmp {
            left: a, right: b, ..
        }
        | E::Arith {
            left: a, right: b, ..
        }
        | E::Union(a, b) => {
            predicate_relative_child_step(a).or_else(|| predicate_relative_child_step(b))
        }
        E::FuncCall { args, .. } | E::Seq(args) => {
            args.iter().find_map(predicate_relative_child_step)
        }
        E::Filter { base, .. } => predicate_relative_child_step(base),
        E::UnaryNeg(a) | E::Cast { expr: a, .. } | E::Castable { expr: a, .. } => {
            predicate_relative_child_step(a)
        }
        E::IfThenElse {
            cond,
            then_br,
            else_br,
        } => predicate_relative_child_step(cond)
            .or_else(|| predicate_relative_child_step(then_br))
            .or_else(|| predicate_relative_child_step(else_br)),
        _ => None,
    }
}

fn is_singleton_xpath_fn(name: &str) -> bool {
    let local = name.strip_prefix("fn:").unwrap_or(name);
    matches!(
        local,
        "normalize-space"
            | "string-length"
            | "substring"
            | "substring-after"
            | "substring-before"
            | "upper-case"
            | "lower-case"
            | "translate"
            | "matches"
            | "replace"
            | "tokenize"
            | "starts-with"
            | "ends-with"
            | "contains"
            | "number"
            | "xs:decimal"
            | "xsd:decimal"
            | "xs:integer"
            | "xsd:integer"
            | "xs:date"
            | "xsd:date"
    )
}

/// A repeatable UBL step is a hint. Profiles and predicates may narrow the result.
fn is_known_unbounded_ubl_step(qname: &str) -> bool {
    matches!(
        qname,
        "cac:PartyName"
            | "cac:PartyTaxScheme"
            | "cac:PartyIdentification"
            | "cac:TaxTotal"
            | "cac:TaxSubtotal"
            | "cac:AllowanceCharge"
            | "cac:AdditionalDocumentReference"
            | "cac:PaymentMeans"
            | "cbc:PaymentID"
            | "cbc:Note"
            | "cbc:AllowanceChargeReason"
            | "cac:InvoiceLine"
            | "cac:CreditNoteLine"
    )
}

/// Returns `Some(step_qname)` if a singleton function argument traverses a known unbounded UBL path
/// without a positional `[1]` filter.
fn unbounded_path_in_arg(e: &E) -> Option<String> {
    use crate::vm_expr::NameTest;
    match e {
        E::AxisStep {
            axis: Axis::Child | Axis::Descendant,
            test: NameTest::QName(_, _, q) | NameTest::LocalOnly(_, q),
        } if is_known_unbounded_ubl_step(q) => Some(q.clone()),
        E::MapSlash { left, right } => {
            unbounded_path_in_arg(left).or_else(|| unbounded_path_in_arg(right))
        }
        E::Filter { base, predicates } => {
            // A numeric positional predicate like `[1]` narrows cardinality to 0..1.
            let has_pos_narrow = predicates
                .iter()
                .any(|p| matches!(p, E::LiteralDec(d) if d.scale == 0 && d.mantissa >= 1));
            if has_pos_narrow {
                None
            } else {
                unbounded_path_in_arg(base)
            }
        }
        _ => None,
    }
}

/// Checks if an expression contains a valid singleton guard (`count(X) = 0|1`, `<= 1`, `< 2`).
fn has_valid_cardinality_guard(e: &E, step_qname: &str) -> bool {
    use crate::vm_expr::{CmpOp::*, NameTest};
    let mut guarded = false;
    walk(e, |node| {
        if let E::Cmp { left, right, op } = node
            && let E::FuncCall { name, args } = left.as_ref()
            && name.strip_prefix("fn:").unwrap_or(name) == "count"
            && args.len() == 1
            && !matches!(args[0], E::Cmp { .. })
            && let E::LiteralDec(d) = right.as_ref()
            && d.scale == 0
        {
            let enforces_singleton = match op {
                GenEq | ValEq => d.mantissa == 0 || d.mantissa == 1,
                GenLe | ValLe => d.mantissa <= 1,
                GenLt | ValLt => d.mantissa <= 2,
                _ => false,
            };
            if enforces_singleton {
                walk(&args[0], |inner| {
                    if let E::AxisStep {
                        test: NameTest::QName(_, _, q) | NameTest::LocalOnly(_, q),
                        ..
                    } = inner
                        && q == step_qname
                    {
                        guarded = true;
                    }
                });
            }
        }
    });
    guarded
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
/// Separate static Schematron findings from advisory warnings that need review.
pub fn prove(layer: &CompiledLayer) -> Vec<Finding> {
    let mut out = vec![];
    // Collect global `<let>` taint map (true if bound expression reads XML document nodes).
    let mut global_taint: HashMap<&str, bool> = HashMap::new();
    for (name, _, expr) in &layer.global_lets {
        let t = expr_reads_xml(expr, &global_taint);
        global_taint.insert(name.as_str(), t);
    }

    for (pi, p) in layer.patterns.iter().enumerate() {
        let mut pat_taint = global_taint.clone();
        for (name, _, expr) in &p.lets {
            let t = expr_reads_xml(expr, &pat_taint);
            pat_taint.insert(name.as_str(), t);
        }
        for (ri, r) in p.rules.iter().enumerate() {
            let mut rule_taint = pat_taint.clone();
            for (name, _, expr) in &r.lets {
                let t = expr_reads_xml(expr, &rule_taint);
                rule_taint.insert(name.as_str(), t);
            }
            let mut emit = |certainty: Certainty,
                            triage: TriageTrack,
                            kind: &'static str,
                            id: String,
                            evidence: String| {
                out.push(Finding {
                    certainty,
                    triage,
                    pattern: pi + 1,
                    rule: ri + 1,
                    kind,
                    id,
                    context: r.context_raw.clone(),
                    evidence,
                })
            };

            // 1. ISO/IEC 19757-3 §6.5 rule shadowing (SpecDefect, Proven)
            if !r.branches.is_empty() && !r.checks.is_empty() {
                let witnesses: Option<Vec<_>> = r
                    .branches
                    .iter()
                    .map(|b| {
                        p.rules[..ri]
                            .iter()
                            .position(|prev| prev.branches.iter().any(|a| covers(raw(a), raw(b))))
                            .map(|n| n + 1)
                    })
                    .collect();
                if let Some(w) = witnesses {
                    emit(
                        if p.id == "xslt-compiled" {
                            Certainty::Warning
                        } else {
                            Certainty::Proven
                        },
                        TriageTrack::SpecDefect,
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

            // Per-assertion formal soundness passes
            for c in &r.checks {
                // 2. Sub-expression formal checks (FORX0002 dynamic regex, count(A=B) guard bug, vacuous leaf predicate)
                let mut has_count_bool_bug = false;
                let mut emitted_leaf_pred = false;
                walk(&c.test_expr, |node| {
                    if let E::FuncCall { name, args } = node {
                        let local = name.strip_prefix("fn:").unwrap_or(name);
                        if local == "count"
                            && args.len() == 1
                            && matches!(
                                args[0],
                                E::Cmp {
                                    op: crate::vm_expr::CmpOp::GenEq
                                        | crate::vm_expr::CmpOp::GenNe
                                        | crate::vm_expr::CmpOp::GenLt
                                        | crate::vm_expr::CmpOp::GenLe
                                        | crate::vm_expr::CmpOp::GenGt
                                        | crate::vm_expr::CmpOp::GenGe,
                                    ..
                                }
                            )
                        {
                            has_count_bool_bug = true;
                        }
                        // 3. FORX0002 dynamic regex injection (SecurityRuntime, Proven)
                        if matches!(local, "matches" | "replace" | "tokenize")
                            && let Some(pat_arg) = args.get(1)
                            && expr_reads_xml(pat_arg, &rule_taint)
                        {
                            emit(
                                Certainty::Proven,
                                TriageTrack::SecurityRuntime,
                                "forx0002-dynamic-regex",
                                c.id.clone(),
                                format!(
                                    "Untrusted XML expression passed as regex pattern to {name}(): {}",
                                    c.test_raw
                                ),
                            );
                        }
                    }
                    // 4. Vacuous leaf-predicate scope bug (`cbc:TaxAmount[@currencyID = cbc:DocumentCurrencyCode]`)
                    if !emitted_leaf_pred
                        && let E::Filter { base, predicates } = node
                        && let Some(leaf_q) = leaf_basic_qname(base)
                    {
                        for pred in predicates {
                            if let Some(child_q) = predicate_relative_child_step(pred) {
                                emitted_leaf_pred = true;
                                emit(
                                    Certainty::Proven,
                                    TriageTrack::SpecDefect,
                                    "vacuous-leaf-predicate",
                                    c.id.clone(),
                                    format!(
                                        "Relative child {child_q} inside predicate on leaf element {leaf_q} always evaluates to ()"
                                    ),
                                );
                                break;
                            }
                        }
                    }
                });

                if has_count_bool_bug {
                    emit(
                        Certainty::Proven,
                        TriageTrack::SpecDefect,
                        "count-boolean-tautology",
                        c.id.clone(),
                        format!(
                            "count(<comparison>) always yields 1 (single xs:boolean): {}",
                            c.test_raw
                        ),
                    );
                } else if let Some((val, kind)) = constant_truth(&c.test_expr) {
                    emit(
                        Certainty::Proven,
                        TriageTrack::SpecDefect,
                        kind,
                        c.id.clone(),
                        format!("Always evaluates to {val}: {}", c.test_raw),
                    );
                }

                // 5. A separate count() finding cannot establish the argument cardinality.
                let mut emitted_xpty = false;
                walk(&c.test_expr, |node| {
                    if emitted_xpty {
                        return;
                    }
                    if let E::FuncCall { name, args } = node
                        && is_singleton_xpath_fn(name)
                        && let Some(arg0) = args.first()
                        && let Some(ub_step) = unbounded_path_in_arg(arg0)
                        && !has_valid_cardinality_guard(&c.test_expr, &ub_step)
                    {
                        emitted_xpty = true;
                        emit(
                            Certainty::Warning,
                            TriageTrack::AdvisoryRisk,
                            "xpty0004-cardinality-hazard",
                            c.id.clone(),
                            format!(
                                "The path through {ub_step} may pass multiple items to {name}(). Check the profile, filters and cardinality guards."
                            ),
                        );
                    }
                });
            }

            // 6. Advisory type promotion & repeated scan risk signals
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
                    emit(
                        Certainty::Warning,
                        TriageTrack::AdvisoryRisk,
                        "promotion-risk",
                        id.clone(),
                        src.clone(),
                    )
                }
                if scan && r.context_raw.to_ascii_lowercase().contains("line") {
                    emit(
                        Certainty::Warning,
                        TriageTrack::AdvisoryRisk,
                        "repeated-scan-risk",
                        id.clone(),
                        src.clone(),
                    )
                }
            }
        }
    }
    out
}

/// Produce a formal soundness certificate over all five Schematron proof obligations.
pub fn prove_certificate(layer: &CompiledLayer, schema_name: &str) -> ProofCertificate {
    let findings = prove(layer);
    let rules: usize = layer.patterns.iter().map(|p| p.rules.len()).sum();
    let checks: usize = layer
        .patterns
        .iter()
        .flat_map(|p| &p.rules)
        .map(|r| r.checks.len())
        .sum();

    let obligation_specs: &[(&'static str, TriageTrack, &[&'static str])] = &[
        (
            "NoDynamicRegexFORX0002",
            TriageTrack::SecurityRuntime,
            &["forx0002-dynamic-regex"],
        ),
        (
            "NoCardinalityCrashXPTY0004",
            TriageTrack::AdvisoryRisk,
            &["xpty0004-cardinality-hazard"],
        ),
        (
            "ISO_19757_3_NoRuleShadowing",
            TriageTrack::SpecDefect,
            &["covered-context"],
        ),
        (
            "NoAlgebraicOrCountBooleanTautology",
            TriageTrack::SpecDefect,
            &["count-boolean-tautology", "constant-true", "constant-false"],
        ),
        (
            "NoVacuousLeafPredicate",
            TriageTrack::SpecDefect,
            &["vacuous-leaf-predicate"],
        ),
    ];

    let obligations = obligation_specs
        .iter()
        .map(|(name, triage, kinds)| {
            let proven = findings
                .iter()
                .filter(|f| kinds.contains(&f.kind) && f.certainty == Certainty::Proven)
                .count();
            let warning = findings
                .iter()
                .filter(|f| kinds.contains(&f.kind) && f.certainty == Certainty::Warning)
                .count();
            ProofObligation {
                name,
                triage: *triage,
                proved_clean: proven == 0 && warning == 0,
                proven_violations: proven,
                warning_violations: warning,
            }
        })
        .collect();

    let lean_rules: Vec<LeanRuleEntry> = layer
        .patterns
        .iter()
        .enumerate()
        .flat_map(|(pi, p)| {
            p.rules.iter().enumerate().map(move |(ri, r)| LeanRuleEntry {
                pattern: pi + 1,
                rule: ri + 1,
                branches: r
                    .branches
                    .iter()
                    .map(|b| compact_outside_quotes(raw(b)))
                    .collect(),
            })
        })
        .collect();

    ProofCertificate {
        schema: schema_name.to_owned(),
        patterns: layer.patterns.len(),
        rules,
        checks,
        obligations,
        findings,
        lean_rules,
    }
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
        let pat_map: HashMap<&str, &E> = p
            .lets
            .iter()
            .map(|(n, _, e)| (n.as_str(), e))
            .collect();
        for r in &p.rules {
            let rule_map: HashMap<&str, &E> = r
                .lets
                .iter()
                .map(|(n, _, e)| (n.as_str(), e))
                .collect();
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

#[test]
fn proves_security_and_spec_defect_classes_and_lean_cert() {
    let compile = |body: &str| {
        let schema = format!(
            r#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
          <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
          <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
          <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>
          {body}
        </schema>"#
        );
        CompiledLayer::compile_sch_bytes(schema.as_bytes(), None, "test", "test").unwrap()
    };

    // 1. Dynamic regex pattern from untrusted XML attribute -> Proven + SecurityRuntime (FORX0002)
    let rx_layer = compile(
        r#"<pattern><rule context="cbc:Amount">
            <assert id="SYNTH-RX-01" test="matches(normalize-space(//cbc:CurrencyCode), @code)">bad</assert>
        </rule></pattern>"#,
    );
    let rx_findings = prove(&rx_layer);
    assert!(rx_findings.iter().any(|f| {
        f.kind == "forx0002-dynamic-regex"
            && f.certainty == Certainty::Proven
            && f.triage == TriageTrack::SecurityRuntime
    }));

    // 2. A proven boolean count and a possible singleton mismatch remain independent.
    let count_bool = compile(
        r#"<pattern><rule context="Invoice">
            <assert id="SYNTH-CB-01" test="count(cac:AdditionalDocumentReference/cbc:DocumentTypeCode = 'ref') = 1 and normalize-space(cac:AdditionalDocumentReference/cbc:DocumentDescription) != ''">bad</assert>
        </rule></pattern>"#,
    );
    let mixed = prove_certificate(&count_bool, "mixed.sch");
    assert!(mixed.has_proven_violations());
    assert_eq!(mixed.overall_verdict(), "DEFECTS_PROVEN");
    assert!(mixed.findings.iter().any(|f| {
        f.kind == "count-boolean-tautology"
            && f.certainty == Certainty::Proven
            && f.triage == TriageTrack::SpecDefect
    }));
    assert!(mixed.findings.iter().any(|f| {
        f.kind == "xpty0004-cardinality-hazard"
            && f.certainty == Certainty::Warning
            && f.triage == TriageTrack::AdvisoryRisk
    }));
    assert!(mixed.to_lean4().contains("theorem schematron_defects_proven"));

    // 2b. Verify count(X) = 2 is NOT accepted as a valid singleton guard (AUD-096)
    let bad_guard = compile(
        r#"<pattern><rule context="Invoice">
            <assert id="SYNTH-CG-02" test="count(cac:PartyName) = 2 and normalize-space(cac:PartyName/cbc:Name) != ''">bad</assert>
        </rule></pattern>"#,
    );
    let review = prove_certificate(&bad_guard, "review.sch");
    assert!(review.findings.iter().any(|f| {
        f.kind == "xpty0004-cardinality-hazard"
            && f.certainty == Certainty::Warning
            && f.triage == TriageTrack::AdvisoryRisk
    }));
    assert!(!review.has_proven_violations());
    assert!(!review.all_proven_obligations_clean());
    assert_eq!(review.overall_verdict(), "REVIEW_REQUIRED");
    let cardinality = review
        .obligations
        .iter()
        .find(|o| o.name == "NoCardinalityCrashXPTY0004")
        .unwrap();
    assert_eq!(cardinality.triage, TriageTrack::AdvisoryRisk);
    assert_eq!(cardinality.proven_violations, 0);
    assert_eq!(cardinality.warning_violations, 1);
    assert!(!cardinality.proved_clean);
    let json = review.to_json();
    assert!(json.contains(r#""overallVerdict":"REVIEW_REQUIRED""#));
    assert!(json.contains(r#""verdict":"REVIEW_REQUIRED""#));
    assert!(!json.contains("COUNTEREXAMPLE_FOUND"));
    let lean = review.to_lean4();
    assert!(lean.contains("theorem schematron_review_required"));
    assert!(!lean.contains("theorem schematron_soundness_attestation_clean"));
    assert!(!lean.contains("theorem schematron_defects_proven"));

    // 3. Vacuous leaf-predicate scope bug (relative child inside predicate on leaf element)
    let leaf_pred = compile(
        r#"<pattern><rule context="Invoice">
            <assert id="SYNTH-LP-01" test="exists(cac:TaxTotal/cbc:TaxAmount[@currencyID = cbc:DocumentCurrencyCode])">bad</assert>
        </rule></pattern>"#,
    );
    let lp_findings = prove(&leaf_pred);
    assert!(lp_findings.iter().any(|f| {
        f.kind == "vacuous-leaf-predicate"
            && f.certainty == Certainty::Proven
            && f.triage == TriageTrack::SpecDefect
    }));

    // 4. Predicated rule shadowing within the same <pattern> (ISO/IEC 19757-3 §6.5)
    let shadow = compile(
        r#"<pattern>
            <rule context="cac:Delivery"><assert id="R1" test="exists(cbc:ActualDeliveryDate)">ok</assert></rule>
            <rule context="cac:Delivery[cbc:ActualDeliveryDate = '2026-01-01']"><assert id="R2" test="exists(cac:DeliveryLocation)">dead</assert></rule>
        </pattern>"#,
    );
    let sh_findings = prove(&shadow);
    assert!(sh_findings.iter().any(|f| {
        f.kind == "covered-context"
            && f.id == "R2"
            && f.certainty == Certainty::Proven
            && f.triage == TriageTrack::SpecDefect
    }));

    // 4b. Verify whitespace inside quoted predicates does not cause false shadowing (AUD-096)
    assert!(!covers("cac:Item[cbc:Name = 'a b']", "cac:Item[cbc:Name = 'ab']"));

    // 5. Clean schema produces kernel-checked Lean 4 rule-table certificate
    let clean = compile(
        r#"<pattern><rule context="Invoice">
            <assert id="OK-1" test="normalize-space(cbc:ID) != '' and matches(cbc:DocumentCurrencyCode, '^[A-Z]{3}$')">ok</assert>
        </rule></pattern>"#,
    );
    let cert = prove_certificate(&clean, "clean.sch");
    assert!(cert.all_proven_obligations_clean());
    assert!(!cert.has_proven_violations());
    assert_eq!(cert.overall_verdict(), "PROVED_CLEAN");
    let lean = cert.to_lean4();
    assert!(lean.contains("theorem kernel_zero_duplicate_context_shadowing"));
    assert!(lean.contains("theorem schematron_soundness_attestation_clean"));
    assert!(lean.contains("by\n  decide"));
}
