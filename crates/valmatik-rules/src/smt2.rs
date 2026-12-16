//! Conservative cross-layer export for an explicitly selected root context.
//! Each check must be a scalar bound on the number of direct, unqualified
//! children. Reject ambiguous dispatch or unsupported syntax instead of
//! silently dropping constraints or conflating unrelated invoice contexts.
use crate::{
    schematron::CompiledLayer,
    vm_expr::{Axis, CmpOp::*, NameTest, VmExpr as E},
};
use std::collections::BTreeSet;

pub fn simple(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
pub fn bound(e: &E) -> Option<(&str, &'static str, i128)> {
    let E::Cmp { op, left, right } = e else {
        return None;
    };
    let E::FuncCall { name, args } = left.as_ref() else {
        return None;
    };
    if name != "count" || args.len() != 1 {
        return None;
    }
    let E::AxisStep {
        axis: Axis::Child,
        test,
    } = &args[0]
    else {
        return None;
    };
    let tag = match test {
        NameTest::LocalOnly(_, s) | NameTest::QName(_, _, s) => s,
        _ => return None,
    };
    let E::LiteralDec(n) = right.as_ref() else {
        return None;
    };
    if n.scale != 0 || n.mantissa < 0 {
        return None;
    }
    let op = match op {
        GenGe | ValGe => ">=",
        GenLe | ValLe => "<=",
        GenGt | ValGt => ">",
        GenLt | ValLt => "<",
        GenEq | ValEq => "=",
        GenNe | ValNe => "distinct",
    };
    Some((tag, op, n.mantissa))
}
pub fn export(layers: &[CompiledLayer]) -> Result<String, String> {
    let mut root = None;
    let mut vars = BTreeSet::new();
    let mut body = String::new();
    for (i, l) in layers.iter().enumerate() {
        let mut count = 0;
        for (pi, p) in l.patterns.iter().enumerate() {
            if p.id == "xslt-compiled" {
                return Err("XSLT dispatch is outside the supported SMT fragment".into());
            }
            if p.rules.len() != 1 {
                return Err("Expected one rule per pattern".into());
            }
            let r = &p.rules[0];
            let tag = r.context_raw.strip_prefix('/').unwrap_or(&r.context_raw);
            if !simple(tag) || root.replace(tag).is_some_and(|prev| prev != tag) {
                return Err("Use one shared simple root context".into());
            }
            for (ci, c) in r.checks.iter().enumerate() {
                let (child, op, n) = bound(&c.test_expr)
                    .ok_or_else(|| format!("Unsupported constraint {}", c.id))?;
                if !simple(child) || !simple(&c.id) || c.is_report {
                    return Err("Expected simple named assertions".into());
                }
                vars.insert(child);
                body.push_str(&format!(
                    "(assert (! ({op} n_{child} {n}) :named L{i}_P{pi}_C{ci}_{}))\n",
                    c.id
                ));
                count += 1;
            }
        }
        if count == 0 {
            return Err("Empty layer".into());
        }
    }
    let mut out = format!(
        "; root {}\n(set-logic QF_LIA)\n(set-option :produce-unsat-cores true)\n",
        root.ok_or("Missing root")?
    );
    for v in vars {
        out.push_str(&format!(
            "(declare-const n_{v} Int)\n(assert (>= n_{v} 0))\n"
        ))
    }
    Ok(out + &body + "(check-sat)\n")
}
