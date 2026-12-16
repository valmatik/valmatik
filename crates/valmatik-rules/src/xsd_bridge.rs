//! Closed-world checks for explicitly root-anchored element paths.
//! Unsupported axes and unknown type definitions cannot establish impossibility.
use crate::{
    analysis::{Certainty, Finding},
    schematron::CompiledLayer,
    smt2,
};
use valmatik_xsd::xsd_engine::{
    CompiledXsdSchema as Schema, ComplexContentKind as Content, ElementDecl, Particle,
    ParticleKind as Kind, TypeRef,
};

#[derive(Default)]
struct Children<'a> {
    found: Vec<&'a ElementDecl>,
    open: bool,
    repeated: bool,
}

fn matches(layer: &CompiledLayer, name: &str, decl: &ElementDecl) -> bool {
    match name.split_once(':') {
        Some((p, n)) => n == decl.name && layer.ns_uris.get(p) == Some(&decl.ns),
        None => name == decl.name,
    }
}
fn supported(layer: &CompiledLayer, s: &str) -> bool {
    s.split_once(':').map_or_else(
        || smt2::simple(s),
        |(p, n)| layer.ns_uris.contains_key(p) && smt2::simple(n),
    )
}
fn visit<'a>(
    schema: &'a Schema,
    layer: &CompiledLayer,
    p: &'a Particle,
    name: &str,
    multiple: bool,
    result: &mut Children<'a>,
) {
    if p.max_occurs == Some(0) {
        return;
    }
    let multi = multiple || p.max_occurs != Some(1);
    let decl = match &p.kind {
        Kind::Any { .. } => {
            result.open = true;
            return;
        }
        Kind::Sequence(v) | Kind::Choice(v) | Kind::All(v) => {
            for child in v {
                visit(schema, layer, child, name, multi, result)
            }
            return;
        }
        Kind::ElementRef(q) => match schema.root_elements.get(q) {
            Some(d) => d,
            None => {
                result.open = true;
                return;
            }
        },
        Kind::Element(d) => d,
    };
    if matches(layer, name, decl) {
        result.repeated |= multi || !result.found.is_empty();
        result.found.push(decl);
    }
}

fn children<'a>(
    schema: &'a Schema,
    layer: &CompiledLayer,
    parent: &'a ElementDecl,
    name: &str,
) -> Children<'a> {
    let mut result = Children::default();
    let ty = match &parent.type_ref {
        TypeRef::InlineComplex(t) => Some(&**t),
        TypeRef::Named(q) => schema.complex_types.get(q),
        _ => None,
    };
    match ty.map(|t| &t.content) {
        Some(Content::Particle(p)) => visit(schema, layer, p, name, false, &mut result),
        Some(Content::Empty | Content::SimpleExtension { .. }) => {}
        _ => result.open = true,
    }
    result
}

pub fn prove(schema: &Schema, layer: &CompiledLayer) -> Vec<Finding> {
    let mut findings = vec![];
    for (pi, p) in layer.patterns.iter().enumerate() {
        for (ri, r) in p.rules.iter().enumerate() {
            let Some(path) = r.context_raw.strip_prefix('/') else {
                continue;
            };
            if !path.split('/').all(|s| supported(layer, s)) {
                continue;
            }
            let mut emit = |kind, id: String, evidence: String, open: bool| {
                findings.push(Finding {
                    pattern: pi + 1,
                    rule: ri + 1,
                    id,
                    kind,
                    context: r.context_raw.clone(),
                    evidence,
                    certainty: if open {
                        Certainty::Warning
                    } else {
                        Certainty::Proven
                    },
                })
            };
            let mut parts = path.split('/');
            let root = parts.next().unwrap();
            let mut nodes: Vec<_> = schema
                .root_elements
                .values()
                .filter(|d| matches(layer, root, d))
                .collect();
            let mut uncertain = false;
            for part in parts {
                nodes = nodes
                    .into_iter()
                    .flat_map(|d| {
                        let next = children(schema, layer, d, part);
                        uncertain |= next.open;
                        next.found
                    })
                    .collect();
                if nodes.len() > 1024 {
                    uncertain = true;
                    nodes.clear();
                    break;
                }
            }
            if nodes.is_empty() {
                emit(
                    "xsd-unreachable-context",
                    p.id.clone(),
                    r.context_raw.clone(),
                    uncertain,
                );
                continue;
            }
            for c in &r.checks {
                if c.is_report {
                    continue;
                }
                let Some((name, op, n)) = smt2::bound(&c.test_expr) else {
                    continue;
                };
                if !supported(layer, name) {
                    continue;
                }
                let mut open = uncertain;
                let mut max = 0;
                for d in &nodes {
                    let x = children(schema, layer, d, name);
                    open |= x.open;
                    if x.repeated {
                        max = i128::MAX;
                        break;
                    }
                    if !x.found.is_empty() {
                        max = 1
                    }
                }
                if (matches!(op, ">=" | "=") && n > max)
                    || (op == ">" && n >= max && max != i128::MAX)
                {
                    emit(
                        if max == 0 {
                            "xsd-unknown-element"
                        } else {
                            "xsd-cardinality"
                        },
                        c.id.clone(),
                        c.test_raw.clone(),
                        open,
                    );
                }
            }
        }
    }
    findings
}
