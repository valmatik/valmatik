//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `vm_expr.rs` — ValMatik Engine-Native Provenance-Tracking Columnar Expression Graph (`VmExpr`).
//!
//! Solves XPath's two biggest weaknesses:
//!   1. Speed: Pre-hashes all QNames `(Option<ns_hash>, local_hash)` at compile time (zero string matching at runtime)
//!      and uses `DocumentTape` O(1) sibling/subtree jumps + external `codedb` pre-indexed caches.
//!   2. Root-Cause Diagnostics (`BlameTrace`): Tracks which exact sub-element/attribute was evaluated,
//!      what actual vs expected values caused a comparison to fail, and which required tags were missing!
//!
//! Supports BOTH:
//!   - Automatic transpilation from full XPath 2.0 (official `.sch` & `.xsl` rulesets)
//!   - Direct authoring via ValMatik's native `.vmql` rule DSL!

use std::collections::HashMap;
use std::sync::Arc;

use crate::calendar::Temporal;
use valmatik_tape::decimal::VmDecimal;
use valmatik_tape::hash::{
    fnv1a_64, pint_currency_decimals, verify_australian_abn, verify_belgian_0208, verify_gs1_gln,
    verify_iso13616_iban, verify_italian_piva, verify_norwegian_mod11, verify_polish_nip_10digits,
    verify_swedish_orgnr, xpath_round_f64, xpath_round_half_to_even,
};
use valmatik_tape::tape::{DocumentTape, NO_NODE};
use valmatik_xsd::xsd_regex::CompiledRegex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemNode {
    DocRoot,
    Elem(u32),
    Attr { elem: u32, attr_idx: u32 },
}

impl ItemNode {
    #[inline]
    pub fn elem_idx(self) -> usize {
        match self {
            ItemNode::DocRoot => 0,
            ItemNode::Elem(e) => e as usize,
            ItemNode::Attr { elem, .. } => elem as usize,
        }
    }
}

#[derive(Debug, Clone)]
pub enum XItem {
    Node { doc_id: u16, node: ItemNode },
    Bool(bool, Option<u32>),
    Dec(VmDecimal, Option<u32>),
    Num(f64, Option<u32>),
    Str(String, Option<u32>),
    Temporal(Temporal, Option<u32>),
}

impl XItem {
    pub fn origin_elem(&self) -> Option<u32> {
        match *self {
            XItem::Node { doc_id: 0, node } => Some(node.elem_idx() as u32),
            XItem::Node { .. } => None,
            XItem::Bool(_, o)
            | XItem::Dec(_, o)
            | XItem::Num(_, o)
            | XItem::Str(_, o)
            | XItem::Temporal(_, o) => o,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BlameTrace {
    pub contributors: Vec<u32>,
    pub focal_elem: Option<u32>,
    pub matched_attr: Option<String>,
    pub actual_value: Option<String>,
    pub expected_value: Option<String>,
    pub missing_paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Child,
    Descendant,
    DescendantOrSelf,
    SelfAxis,
    Parent,
    Ancestor,
    AncestorOrSelf,
    FollowingSibling,
    PrecedingSibling,
    Preceding,
    Following,
    Attribute,
}

#[derive(Debug, Clone)]
pub enum NameTest {
    Any,
    Text,
    Node,
    NsWildcard(u64),                 // `prefix:*`
    LocalOnly(u64, String),          // `*:Local` or unprefixed attribute/json
    QName(Option<u64>, u64, String), // `(ns_hash, local_hash, display_qname)`
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    GenEq,
    GenNe,
    GenLt,
    GenLe,
    GenGt,
    GenGe,
    ValEq,
    ValNe,
    ValLt,
    ValLe,
    ValGt,
    ValGe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArithOp {
    Add,
    Sub,
    Mul,
    Div,
    IDiv,
    Mod,
}

#[derive(Debug, Clone)]
pub enum CastTarget {
    Decimal,
    Integer,
    Double,
    String,
    Boolean,
    Date,
    Time,
}

#[derive(Debug, Clone)]
pub enum VmExpr {
    EmptySeq,
    ContextItem,
    Root,
    LiteralDec(VmDecimal),
    LiteralNum(f64),
    LiteralStr(String),
    Var(String),
    Seq(Vec<VmExpr>),
    Range(Box<VmExpr>, Box<VmExpr>),
    AxisStep {
        axis: Axis,
        test: NameTest,
    },
    Filter {
        base: Box<VmExpr>,
        predicates: Vec<VmExpr>,
    },
    MapSlash {
        left: Box<VmExpr>,
        right: Box<VmExpr>,
    },
    SimpleMap {
        left: Box<VmExpr>,
        right: Box<VmExpr>,
    },
    NodeIs(Box<VmExpr>, Box<VmExpr>),
    Union(Box<VmExpr>, Box<VmExpr>),
    UnaryNeg(Box<VmExpr>),
    Arith {
        op: ArithOp,
        left: Box<VmExpr>,
        right: Box<VmExpr>,
    },
    Cmp {
        op: CmpOp,
        left: Box<VmExpr>,
        right: Box<VmExpr>,
    },
    And(Box<VmExpr>, Box<VmExpr>),
    Or(Box<VmExpr>, Box<VmExpr>),
    IfThenElse {
        cond: Box<VmExpr>,
        then_br: Box<VmExpr>,
        else_br: Box<VmExpr>,
    },
    ForExpr {
        var: String,
        domain: Box<VmExpr>,
        body: Box<VmExpr>,
    },
    LetExpr {
        var: String,
        value: Box<VmExpr>,
        body: Box<VmExpr>,
    },
    Quantified {
        is_every: bool,
        var: String,
        domain: Box<VmExpr>,
        body: Box<VmExpr>,
    },
    Castable {
        expr: Box<VmExpr>,
        target: CastTarget,
    },
    Cast {
        expr: Box<VmExpr>,
        target: CastTarget,
    },
    FuncCall {
        name: String,
        args: Vec<VmExpr>,
    },
}

/// Custom `<xsl:function>` compiled to `VmExpr` (when a `.sch` defines non-builtin helper functions).
#[derive(Debug, Clone)]
pub struct UserFunction {
    pub params: Vec<String>,
    pub lets: Vec<(String, VmExpr)>,
    pub body: VmExpr,
}

#[derive(Debug)]
pub struct ExternalDoc {
    pub(crate) enumeration: HashMap<u32, HashMap<String, Vec<u32>>>,
    pub raw: Vec<u8>,
    pub tape: DocumentTape,
}

impl ExternalDoc {
    pub(crate) fn index(raw: Vec<u8>, tape: DocumentTape) -> Self {
        let mut enumeration: HashMap<u32, HashMap<String, Vec<u32>>> = HashMap::new();
        for (i, &h) in tape.local_hashes.iter().enumerate() {
            if h == fnv1a_64(b"enumeration") {
                let values = enumeration.entry(tape.parents[i]).or_default();
                let s = &tape.spans[i];
                for j in s.attr_first..s.attr_first + u32::from(s.attr_count) {
                    if tape.attrs[j as usize].local_hash == fnv1a_64(b"value") {
                        let key = tape.attr_string_value(&raw, j as usize).into_owned();
                        let ids = values.entry(key).or_default();
                        if ids.last() != Some(&(i as u32)) {
                            ids.push(i as u32)
                        }
                    }
                }
            }
        }
        Self {
            raw,
            tape,
            enumeration,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumericMode {
    /// Default 128-bit Base-10 `VmDecimal` financial precision (zero IEEE-754 f64 drift).
    #[default]
    ExactDecimal,
    /// Strict W3C XPath 2.0 `xs:untypedAtomic -> xs:double` promotion (CEN EN 16931 Issue #526 Saxon-HE bit parity).
    /// Also checks optional singleton arguments in string operations and casts.
    StrictXPath20,
}

pub struct EvalEnv<'a> {
    pub buckets: &'a valmatik_tape::simd_indexer::TagBucketIndex,
    pub epoch: Option<i64>,
    pub diagnostic: &'a mut Option<String>,
    pub main_raw: &'a [u8],
    pub main_tape: &'a DocumentTape,
    pub ext_docs: &'a HashMap<String, (u16, Arc<ExternalDoc>)>,
    pub ext_by_id: &'a Vec<Arc<ExternalDoc>>,
    pub user_funcs: &'a HashMap<String, UserFunction>,
    pub global_lets: &'a HashMap<String, Vec<XItem>>,
    pub rule_context_root: ItemNode,
    pub regex_cache: &'a mut HashMap<String, CompiledRegex>,
    pub numeric_mode: NumericMode,
}

#[derive(Clone, Copy)]
pub struct FocusCtx {
    pub doc_id: u16,
    pub item: ItemNode,
    pub pos: usize,
    pub size: usize,
    pub has_atomic_dot: bool,
}

impl<'a> EvalEnv<'a> {
    #[inline]
    fn current_focus_seq(&self, focus: FocusCtx, locals: &[(String, Vec<XItem>)]) -> Vec<XItem> {
        if focus.has_atomic_dot {
            for (k, v) in locals.iter().rev() {
                if k == "__dot__" {
                    return v.clone();
                }
            }
        }
        vec![XItem::Node {
            doc_id: focus.doc_id,
            node: focus.item,
        }]
    }

    #[inline]
    fn get_doc(&self, doc_id: u16) -> (&[u8], &DocumentTape) {
        if doc_id == 0 {
            (self.main_raw, self.main_tape)
        } else {
            let d = &self.ext_by_id[(doc_id - 1) as usize];
            (&d.raw, &d.tape)
        }
    }

    pub fn item_to_string(&self, it: &XItem) -> String {
        match it {
            XItem::Node { doc_id, node } => {
                let (raw, tape) = self.get_doc(*doc_id);
                match *node {
                    ItemNode::DocRoot => {
                        if tape.is_empty() {
                            String::new()
                        } else {
                            tape.element_string_value(raw, 0).into_owned()
                        }
                    }
                    ItemNode::Elem(idx) => {
                        tape.element_string_value(raw, idx as usize).into_owned()
                    }
                    ItemNode::Attr { attr_idx, .. } => {
                        tape.attr_string_value(raw, attr_idx as usize).into_owned()
                    }
                }
            }
            XItem::Bool(b, _) => {
                if *b {
                    "true".into()
                } else {
                    "false".into()
                }
            }
            XItem::Dec(d, _) => d.to_string(),
            XItem::Num(n, _) => format_xpath_num(*n),
            XItem::Temporal(t, _) => t.lexical(),
            XItem::Str(s, _) => s.clone(),
        }
    }

    pub fn item_to_dec(&self, it: &XItem) -> Option<VmDecimal> {
        match it {
            XItem::Dec(d, _) => Some(*d),
            XItem::Bool(b, _) => Some(if *b { VmDecimal::ONE } else { VmDecimal::ZERO }),
            XItem::Num(n, _) => VmDecimal::from_f64_lossless(*n),
            _ => VmDecimal::parse_str(self.item_to_string(it).trim()),
        }
    }

    pub fn item_to_num(&self, it: &XItem) -> f64 {
        match it {
            XItem::Dec(d, _) => d.to_f64(),
            XItem::Num(n, _) => *n,
            XItem::Bool(b, _) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            _ => {
                let s = self.item_to_string(it);
                let t = s.trim();
                if t.is_empty() {
                    f64::NAN
                } else {
                    t.parse::<f64>().unwrap_or(f64::NAN)
                }
            }
        }
    }

    pub fn ebv(&self, seq: &[XItem]) -> bool {
        if seq.is_empty() {
            return false;
        }
        match &seq[0] {
            XItem::Node { .. } => true,
            XItem::Bool(b, _) => *b,
            XItem::Dec(d, _) => !d.is_zero(),
            XItem::Num(n, _) => *n != 0.0 && !n.is_nan(),
            XItem::Temporal(..) => false,
            XItem::Str(s, _) => !s.is_empty(),
        }
    }

    pub fn item_to_xs_bool(&self, it: &XItem) -> bool {
        match it {
            XItem::Bool(b, _) => *b,
            XItem::Dec(d, _) => !d.is_zero(),
            XItem::Num(n, _) => *n != 0.0 && !n.is_nan(),
            _ => {
                let st = self.item_to_string(it);
                match st.trim() {
                    "true" | "1" => true,
                    "false" | "0" | "" => false,
                    _ => true,
                }
            }
        }
    }

    fn evaluation_error(&mut self, e: String) {
        self.diagnostic.get_or_insert(e);
    }

    /// A type error is distinct from a missing optional argument. Never include input values.
    fn oversized_argument(&mut self, operation: &str, items: &[XItem]) -> bool {
        if self.numeric_mode != NumericMode::StrictXPath20 || items.len() <= 1 {
            return false;
        }
        self.evaluation_error(format!(
            "XPTY0004: {operation} expected at most one item, got {}",
            items.len()
        ));
        true
    }

    pub fn eval(
        &mut self,
        expr: &VmExpr,
        focus: FocusCtx,
        locals: &mut Vec<(String, Vec<XItem>)>,
        mut trace: Option<&mut BlameTrace>,
    ) -> Vec<XItem> {
        match expr {
            VmExpr::EmptySeq => Vec::new(),
            VmExpr::ContextItem => self.current_focus_seq(focus, locals),
            VmExpr::Root => {
                let (_, tape) = self.get_doc(focus.doc_id);
                if tape.is_empty() {
                    Vec::new()
                } else {
                    vec![XItem::Node {
                        doc_id: focus.doc_id,
                        node: ItemNode::DocRoot,
                    }]
                }
            }
            VmExpr::LiteralDec(d) => vec![XItem::Dec(*d, None)],
            VmExpr::LiteralNum(n) => vec![XItem::Num(*n, None)],
            VmExpr::LiteralStr(s) => vec![XItem::Str(s.clone(), None)],
            VmExpr::Var(name) => {
                for (k, v) in locals.iter().rev() {
                    if k == name {
                        return v.clone();
                    }
                }
                if let Some(v) = self.global_lets.get(name) {
                    return v.clone();
                }
                Vec::new()
            }
            VmExpr::Seq(items) => {
                let mut out = Vec::new();
                for sub in items {
                    out.extend(self.eval(sub, focus, locals, trace.as_deref_mut()));
                }
                out
            }
            VmExpr::Range(a, b) => {
                let av = self.eval(a, focus, locals, None);
                let bv = self.eval(b, focus, locals, None);
                if av.is_empty() || bv.is_empty() {
                    return Vec::new();
                }
                let lo = self.item_to_num(&av[0]) as i64;
                let hi = self.item_to_num(&bv[0]) as i64;
                if lo > hi || (hi - lo) > 10_000 {
                    Vec::new()
                } else {
                    (lo..=hi)
                        .map(|x| XItem::Dec(VmDecimal::from_i64(x), None))
                        .collect()
                }
            }
            VmExpr::AxisStep { axis, test } => {
                let res = self.eval_axis_step(*axis, test, focus.doc_id, focus.item);
                if res.is_empty() {
                    if focus.doc_id == 0 {
                        if let Some(tr) = trace.as_deref_mut() {
                            if let Some(label) = test.display_name() {
                                if !tr.missing_paths.iter().any(|x| x == label)
                                    && tr.missing_paths.len() < 6
                                {
                                    tr.missing_paths.push(label.to_string());
                                }
                            }
                        }
                    }
                } else if focus.doc_id == 0 {
                    if let Some(tr) = trace.as_deref_mut() {
                        if let XItem::Node { doc_id: 0, node } = res[0] {
                            if tr.focal_elem.is_none() {
                                tr.focal_elem = Some(node.elem_idx() as u32);
                            }
                            if let ItemNode::Attr { attr_idx, .. } = node {
                                let name = String::from_utf8_lossy(
                                    self.main_tape.attr_qname(self.main_raw, attr_idx as usize),
                                )
                                .into_owned();
                                tr.matched_attr = Some(name);
                            }
                        }
                    }
                }
                res
            }
            VmExpr::Filter { base, predicates } => {
                // Exact structural specialization of enumeration[@value=$key].
                // Keep element identity and duplicate hits in document order.
                if focus.doc_id != 0
                    && trace.is_none()
                    && let ItemNode::Elem(parent) = focus.item
                    && let VmExpr::AxisStep {
                        axis: Axis::Child,
                        test: NameTest::QName(None, _, name),
                    } = base.as_ref()
                    && name == "enumeration"
                    && let [
                        VmExpr::Cmp {
                            op: CmpOp::GenEq,
                            left,
                            right,
                        },
                    ] = predicates.as_slice()
                    && matches!(left.as_ref(),VmExpr::AxisStep{axis:Axis::Attribute,test:NameTest::LocalOnly(_,a)} if a=="value")
                    && let VmExpr::Var(var) = right.as_ref()
                    && let Some(seq) = locals
                        .iter()
                        .rev()
                        .find(|(n, _)| n == var)
                        .map(|x| &x.1)
                        .or_else(|| self.global_lets.get(var))
                    && let [item @ (XItem::Node { .. } | XItem::Str(..))] = seq.as_slice()
                {
                    let doc = &self.ext_by_id[focus.doc_id as usize - 1];
                    let key = self.item_to_string(item);
                    return doc
                        .enumeration
                        .get(&parent)
                        .and_then(|db| db.get(&key))
                        .into_iter()
                        .flatten()
                        .map(|&i| XItem::Node {
                            doc_id: focus.doc_id,
                            node: ItemNode::Elem(i),
                        })
                        .collect();
                }
                let mut cur = self.eval(base, focus, locals, trace.as_deref_mut());
                for pred in predicates {
                    let sz = cur.len();
                    let mut filtered = Vec::with_capacity(sz);
                    for (idx, item) in cur.into_iter().enumerate() {
                        let (sub_focus, pushed_dot) = match &item {
                            XItem::Node { doc_id, node } => (
                                FocusCtx {
                                    doc_id: *doc_id,
                                    item: *node,
                                    pos: idx + 1,
                                    size: sz,
                                    has_atomic_dot: false,
                                },
                                false,
                            ),
                            _ => {
                                locals.push((String::from("__dot__"), vec![item.clone()]));
                                (
                                    FocusCtx {
                                        doc_id: focus.doc_id,
                                        item: focus.item,
                                        pos: idx + 1,
                                        size: sz,
                                        has_atomic_dot: true,
                                    },
                                    true,
                                )
                            }
                        };
                        let pv = self.eval(pred, sub_focus, locals, None);
                        if pushed_dot {
                            locals.pop();
                        }
                        let keep = if pv.len() == 1 {
                            match pv[0] {
                                XItem::Dec(d, _) => d == VmDecimal::from_i64((idx + 1) as i64),
                                XItem::Num(n, _) => (n - ((idx + 1) as f64)).abs() < 1e-9,
                                _ => self.ebv(&pv),
                            }
                        } else {
                            self.ebv(&pv)
                        };
                        if keep {
                            filtered.push(item);
                        }
                    }
                    cur = filtered;
                }
                cur
            }
            VmExpr::MapSlash { left, right } => {
                // Group //child[predicate] by the original parent. Predicates
                // still see sibling-local position() and last(), including [1].
                if trace.is_none()
                    && let VmExpr::MapSlash {
                        left: root,
                        right: desc,
                    } = left.as_ref()
                    && matches!(root.as_ref(), VmExpr::Root)
                    && matches!(
                        desc.as_ref(),
                        VmExpr::AxisStep {
                            axis: Axis::DescendantOrSelf,
                            test: NameTest::Node
                        }
                    )
                {
                    let base = match right.as_ref() {
                        VmExpr::Filter { base, .. } => base.as_ref(),
                        e => e,
                    };
                    if let VmExpr::AxisStep {
                        axis: Axis::Child,
                        test,
                    } = base
                        && !matches!(test, NameTest::Text)
                    {
                        if focus.doc_id == 0
                            && let NameTest::LocalOnly(lh, _) | NameTest::QName(_, lh, _) = test
                        {
                            let candidates = self.buckets.get(*lh);
                            if candidates.is_empty() {
                                return Vec::new();
                            }
                            if matches!(right.as_ref(), VmExpr::AxisStep { .. }) {
                                return candidates
                                    .iter()
                                    .copied()
                                    .filter(|&i| {
                                        self.node_matches(
                                            self.main_raw,
                                            self.main_tape,
                                            ItemNode::Elem(i),
                                            test,
                                        )
                                    })
                                    .map(|i| XItem::Node {
                                        doc_id: 0,
                                        node: ItemNode::Elem(i),
                                    })
                                    .collect();
                            }
                            let mut parents: Vec<_> = candidates
                                .iter()
                                .map(|&id| self.main_tape.parents[id as usize])
                                .collect();
                            parents.sort_unstable();
                            parents.dedup();
                            let mut out = Vec::new();
                            for p in parents {
                                let item = if p == NO_NODE {
                                    ItemNode::DocRoot
                                } else {
                                    ItemNode::Elem(p)
                                };
                                out.extend(self.eval(
                                    right,
                                    FocusCtx {
                                        item,
                                        has_atomic_dot: false,
                                        pos: 1,
                                        size: 1,
                                        doc_id: 0,
                                    },
                                    locals,
                                    None,
                                ));
                            }
                            if out.len() > 1 {
                                dedup_sort_nodes(&mut out)
                            }
                            return out;
                        }
                        if matches!(right.as_ref(), VmExpr::AxisStep { .. }) {
                            return self.eval_axis_step(
                                Axis::Descendant,
                                test,
                                focus.doc_id,
                                ItemNode::DocRoot,
                            );
                        }
                    }
                }
                // Special case: leading `/` means `Root` when left is `Root` and right is `EmptySeq`
                let lseq = self.eval(left, focus, locals, None);
                if lseq.is_empty() {
                    if focus.doc_id == 0 {
                        if let Some(tr) = trace.as_deref_mut() {
                            if let Some(path_str) = format_simple_missing_path(expr) {
                                if !tr.missing_paths.contains(&path_str)
                                    && tr.missing_paths.len() < 6
                                {
                                    tr.missing_paths.push(path_str);
                                }
                            }
                        }
                    }
                    return Vec::new();
                }
                let sz = lseq.len();
                let mut out = Vec::new();
                let mut all_nodes = true;
                for (idx, item) in lseq.into_iter().enumerate() {
                    let (sub_focus, pushed_dot) = match item {
                        XItem::Node { doc_id, node } => (
                            FocusCtx {
                                doc_id,
                                item: node,
                                pos: idx + 1,
                                size: sz,
                                has_atomic_dot: false,
                            },
                            false,
                        ),
                        other => {
                            locals.push((String::from("__dot__"), vec![other]));
                            (
                                FocusCtx {
                                    doc_id: focus.doc_id,
                                    item: focus.item,
                                    pos: idx + 1,
                                    size: sz,
                                    has_atomic_dot: true,
                                },
                                true,
                            )
                        }
                    };
                    let rseq = self.eval(right, sub_focus, locals, trace.as_deref_mut());
                    if pushed_dot {
                        locals.pop();
                    }
                    for ri in rseq {
                        if !matches!(ri, XItem::Node { .. }) {
                            all_nodes = false;
                        }
                        out.push(ri);
                    }
                }
                if all_nodes && out.len() > 1 {
                    dedup_sort_nodes(&mut out);
                }
                out
            }
            VmExpr::SimpleMap { left, right } => {
                let lseq = self.eval(left, focus, locals, None);
                if lseq.is_empty() {
                    return Vec::new();
                }
                let sz = lseq.len();
                let mut out = Vec::new();
                for (idx, item) in lseq.into_iter().enumerate() {
                    let (sub_focus, pushed_dot) = match item {
                        XItem::Node { doc_id, node } => (
                            FocusCtx {
                                doc_id,
                                item: node,
                                pos: idx + 1,
                                size: sz,
                                has_atomic_dot: false,
                            },
                            false,
                        ),
                        other => {
                            locals.push((String::from("__dot__"), vec![other]));
                            (
                                FocusCtx {
                                    doc_id: focus.doc_id,
                                    item: focus.item,
                                    pos: idx + 1,
                                    size: sz,
                                    has_atomic_dot: true,
                                },
                                true,
                            )
                        }
                    };
                    let rseq = self.eval(right, sub_focus, locals, trace.as_deref_mut());
                    if pushed_dot {
                        locals.pop();
                    }
                    out.extend(rseq);
                }
                out
            }
            VmExpr::NodeIs(a, b) => {
                let x = self.eval(a, focus, locals, None);
                let y = self.eval(b, focus, locals, None);
                match (&x[..], &y[..]) {
                    (
                        [XItem::Node { doc_id: i, node: u }],
                        [XItem::Node { doc_id: j, node: v }],
                    ) => vec![XItem::Bool(i == j && u == v, None)],
                    _ => Vec::new(),
                }
            }
            VmExpr::Union(a, b) => {
                let mut out = self.eval(a, focus, locals, trace.as_deref_mut());
                out.extend(self.eval(b, focus, locals, trace.as_deref_mut()));
                if out.iter().all(|x| matches!(x, XItem::Node { .. })) {
                    dedup_sort_nodes(&mut out);
                }
                out
            }
            VmExpr::UnaryNeg(inner) => {
                let v = self.eval(inner, focus, locals, trace);
                if v.is_empty() {
                    Vec::new()
                } else {
                    let o = v[0].origin_elem();
                    if !matches!(v[0], XItem::Num(_, _)) {
                        if let Some(d) = self.item_to_dec(&v[0]) {
                            return vec![XItem::Dec(d.neg(), o)];
                        }
                    }
                    vec![XItem::Num(-self.item_to_num(&v[0]), o)]
                }
            }
            VmExpr::Arith { op, left, right } => {
                let lv = self.eval(left, focus, locals, trace.as_deref_mut());
                let rv = self.eval(right, focus, locals, trace);
                if lv.is_empty() || rv.is_empty() {
                    return Vec::new();
                }
                let origin = lv[0].origin_elem().or_else(|| rv[0].origin_elem());
                if let (XItem::Temporal(a, _), XItem::Temporal(b, _)) = (&lv[0], &rv[0]) {
                    let result = match op {
                        ArithOp::Sub => a.difference(*b).or_else(|| a.add_duration(*b, -1)),
                        ArithOp::Add => a.add_duration(*b, 1).or_else(|| b.add_duration(*a, 1)),
                        _ => None,
                    };
                    return self.temporal_value(result, origin);
                }
                // First-class exact 128-bit Base-10 `VmDecimal` arithmetic (zero IEEE-754 f64 drift!)
                let use_dec_arith = match self.numeric_mode {
                    NumericMode::ExactDecimal => {
                        !matches!(lv[0], XItem::Num(_, _)) && !matches!(rv[0], XItem::Num(_, _))
                    }
                    NumericMode::StrictXPath20 => {
                        matches!(lv[0], XItem::Dec(_, _)) && matches!(rv[0], XItem::Dec(_, _))
                    }
                };
                if use_dec_arith {
                    if let (Some(da), Some(db)) =
                        (self.item_to_dec(&lv[0]), self.item_to_dec(&rv[0]))
                    {
                        let dec_opt = match op {
                            ArithOp::Add => da.checked_add(db),
                            ArithOp::Sub => da.checked_sub(db),
                            ArithOp::Mul => da.checked_mul(db),
                            ArithOp::Div => da.checked_div(db),
                            ArithOp::IDiv => da.checked_div(db).map(|q| {
                                if q.mantissa >= 0 {
                                    q.floor()
                                } else {
                                    q.ceiling()
                                }
                            }),
                            ArithOp::Mod => da
                                .checked_div(db)
                                .map(|q| {
                                    if q.mantissa >= 0 {
                                        q.floor()
                                    } else {
                                        q.ceiling()
                                    }
                                })
                                .and_then(|q_int| q_int.checked_mul(db))
                                .and_then(|prod| da.checked_sub(prod)),
                        };
                        if let Some(d_res) = dec_opt {
                            return vec![XItem::Dec(d_res, origin)];
                        }
                    }
                }
                let a = self.item_to_num(&lv[0]);
                let b = self.item_to_num(&rv[0]);
                let res = match op {
                    ArithOp::Add => a + b,
                    ArithOp::Sub => a - b,
                    ArithOp::Mul => a * b,
                    ArithOp::Div => a / b,
                    ArithOp::IDiv => (a / b).trunc(),
                    ArithOp::Mod => a % b,
                };
                vec![XItem::Num(res, origin)]
            }
            VmExpr::Cmp { op, left, right } => {
                let lv = self.eval(left, focus, locals, trace.as_deref_mut());
                let mut rhs=BlameTrace::default();
                let rv = self.eval(right, focus, locals,trace.as_ref().map(|_| &mut rhs));
                if matches!(
                    op,
                    CmpOp::ValEq
                        | CmpOp::ValNe
                        | CmpOp::ValLt
                        | CmpOp::ValLe
                        | CmpOp::ValGt
                        | CmpOp::ValGe
                ) && (lv.is_empty() || rv.is_empty())
                {
                    return Vec::new();
                }
                if matches!(
                    op,
                    CmpOp::ValEq
                        | CmpOp::ValNe
                        | CmpOp::ValLt
                        | CmpOp::ValLe
                        | CmpOp::ValGt
                        | CmpOp::ValGe
                ) && (lv.len() > 1 || rv.len() > 1)
                {
                    self.evaluation_error(
                        "XPTY0004: value comparison requires singleton operands".into(),
                    );
                    return vec![];
                }
                let ok = self.eval_comparison(*op, &lv, &rv);
                let origin = lv
                    .first()
                    .and_then(|x| x.origin_elem())
                    .or_else(|| rv.first().and_then(|x| x.origin_elem()));
                if !ok {
                    if let Some(tr) = trace {
                        tr.contributors.extend(rhs.contributors);
                        tr.contributors.extend(lv.iter().chain(&rv).filter_map(XItem::origin_elem));
                        if let Some(oe) = origin {
                            tr.focal_elem = Some(oe);
                        }
                        if !lv.is_empty() {
                            tr.actual_value = Some(self.item_to_string(&lv[0]));
                        }
                        if !rv.is_empty() && rv.len() <= 4 {
                            let rhs_s: Vec<String> =
                                rv.iter().map(|x| self.item_to_string(x)).collect();
                            tr.expected_value =
                                Some(format!("{} {}", op.symbol(), rhs_s.join(", ")));
                        }
                    }
                }
                vec![XItem::Bool(ok, origin)]
            }
            VmExpr::And(a, b) => {
                let av = self.eval(a, focus, locals, trace.as_deref_mut());
                if !self.ebv(&av) {
                    return vec![XItem::Bool(false, av.first().and_then(|x| x.origin_elem()))];
                }
                let bv = self.eval(b, focus, locals, trace);
                vec![XItem::Bool(
                    self.ebv(&bv),
                    bv.first().and_then(|x| x.origin_elem()),
                )]
            }
            VmExpr::Or(a, b) => {
                let mut left_trace = BlameTrace::default();
                let av = self.eval(
                    a,
                    focus,
                    locals,
                    if trace.is_some() {
                        Some(&mut left_trace)
                    } else {
                        None
                    },
                );
                if self.ebv(&av) {
                    return vec![XItem::Bool(true, None)];
                }
                let mut right_trace = BlameTrace::default();
                let bv = self.eval(
                    b,
                    focus,
                    locals,
                    if trace.is_some() {
                        Some(&mut right_trace)
                    } else {
                        None
                    },
                );
                let ok = self.ebv(&bv);
                if !ok {
                    if let Some(tr) = trace {
                        tr.contributors.extend(left_trace.contributors);
                        tr.contributors.extend(right_trace.contributors);
                        if tr.focal_elem.is_none() {
                            tr.focal_elem = left_trace.focal_elem.or(right_trace.focal_elem);
                        }
                        if tr.actual_value.is_none() {
                            tr.actual_value = left_trace.actual_value.or(right_trace.actual_value);
                        }
                        if tr.expected_value.is_none() {
                            tr.expected_value =
                                left_trace.expected_value.or(right_trace.expected_value);
                        }
                        for mp in left_trace
                            .missing_paths
                            .into_iter()
                            .chain(right_trace.missing_paths)
                        {
                            if !tr.missing_paths.contains(&mp) && tr.missing_paths.len() < 6 {
                                tr.missing_paths.push(mp);
                            }
                        }
                    }
                }
                vec![XItem::Bool(ok, None)]
            }
            VmExpr::IfThenElse {
                cond,
                then_br,
                else_br,
            } => {
                let cv = self.eval(cond, focus, locals, None);
                if self.ebv(&cv) {
                    self.eval(then_br, focus, locals, trace)
                } else {
                    self.eval(else_br, focus, locals, trace)
                }
            }
            VmExpr::ForExpr { var, domain, body } => {
                let dom = self.eval(domain, focus, locals, None);
                let mut out = Vec::new();
                for item in dom {
                    locals.push((var.clone(), vec![item]));
                    let part = self.eval(body, focus, locals, None);
                    locals.pop();
                    out.extend(part);
                }
                out
            }
            VmExpr::LetExpr { var, value, body } => {
                let val = self.eval(value, focus, locals, None);
                locals.push((var.clone(), val));
                let res = self.eval(body, focus, locals, trace);
                locals.pop();
                res
            }
            VmExpr::Quantified {
                is_every,
                var,
                domain,
                body,
            } => {
                let dom = self.eval(domain, focus, locals, trace.as_deref_mut());
                if let Some(tr)=trace.as_deref_mut(){ tr.contributors.extend(dom.iter().filter_map(XItem::origin_elem)); }
                if *is_every {
                    for item in dom {
                        locals.push((var.clone(), vec![item]));
                        let part = self.eval(body, focus, locals, trace.as_deref_mut());
                        locals.pop();
                        if !self.ebv(&part) {
                            return vec![XItem::Bool(false, None)];
                        }
                    }
                    vec![XItem::Bool(true, None)]
                } else {
                    for item in dom {
                        locals.push((var.clone(), vec![item]));
                        let part = self.eval(body, focus, locals, None);
                        locals.pop();
                        if self.ebv(&part) {
                            return vec![XItem::Bool(true, None)];
                        }
                    }
                    vec![XItem::Bool(false, None)]
                }
            }
            VmExpr::Castable {
                expr: inner,
                target,
            } => {
                let seq = self.eval(inner, focus, locals, None);
                if seq.is_empty() || (self.numeric_mode == NumericMode::StrictXPath20 && seq.len() > 1) {
                    return vec![XItem::Bool(false, None)];
                }
                let s = self.item_to_string(&seq[0]);
                let t = s.trim();
                let ok = match target {
                    CastTarget::Decimal => VmDecimal::parse_str(t).is_some(),
                    CastTarget::Double => !t.is_empty() && t.parse::<f64>().is_ok(),
                    CastTarget::Integer => !t.is_empty() && t.parse::<i64>().is_ok(),
                    CastTarget::Boolean => matches!(t, "true" | "false" | "1" | "0"),
                    CastTarget::Date => crate::calendar::date(t).is_some(),
                    CastTarget::Time => crate::calendar::valid_time(t),
                    CastTarget::String => true,
                };
                vec![XItem::Bool(ok, seq[0].origin_elem())]
            }
            VmExpr::Cast {
                expr: inner,
                target,
            } => {
                let seq = self.eval(inner, focus, locals, trace);
                if seq.is_empty() || self.oversized_argument("cast", &seq) {
                    return Vec::new();
                }
                let o = seq[0].origin_elem();
                match target {
                    CastTarget::Decimal => match self.item_to_dec(&seq[0]) {
                        Some(d) => vec![XItem::Dec(d, o)],
                        None => vec![XItem::Num(f64::NAN, o)],
                    },
                    CastTarget::Double => vec![XItem::Num(self.item_to_num(&seq[0]), o)],
                    CastTarget::Integer => match self.item_to_dec(&seq[0]) {
                        Some(d) => vec![XItem::Dec(
                            if d.mantissa >= 0 {
                                d.floor()
                            } else {
                                d.ceiling()
                            },
                            o,
                        )],
                        None => vec![XItem::Num(self.item_to_num(&seq[0]).trunc(), o)],
                    },
                    CastTarget::Boolean => vec![XItem::Bool(self.item_to_xs_bool(&seq[0]), o)],
                    CastTarget::String => vec![XItem::Str(self.item_to_string(&seq[0]), o)],
                    CastTarget::Time => vec![XItem::Str(self.item_to_string(&seq[0]), o)],
                    CastTarget::Date => self
                        .temporal_value(Temporal::parse("date", &self.item_to_string(&seq[0])), o),
                }
            }
            VmExpr::FuncCall { name, args } => self.eval_func(name, args, focus, locals, trace),
        }
    }

    fn eval_axis_step(
        &self,
        axis: Axis,
        test: &NameTest,
        doc_id: u16,
        node: ItemNode,
    ) -> Vec<XItem> {
        let (raw, tape) = self.get_doc(doc_id);
        let mut out = Vec::new();
        match axis {
            Axis::SelfAxis => {
                if self.node_matches(raw, tape, node, test) {
                    out.push(XItem::Node { doc_id, node });
                }
            }
            Axis::Parent => {
                let p = match node {
                    ItemNode::DocRoot => None,
                    ItemNode::Attr { elem, .. } => Some(ItemNode::Elem(elem)),
                    ItemNode::Elem(e) => {
                        let pv = tape.parents[e as usize];
                        if pv == NO_NODE {
                            Some(ItemNode::DocRoot)
                        } else {
                            Some(ItemNode::Elem(pv))
                        }
                    }
                };
                if let Some(pn) = p {
                    if self.node_matches(raw, tape, pn, test) {
                        out.push(XItem::Node { doc_id, node: pn });
                    }
                }
            }
            Axis::Ancestor | Axis::AncestorOrSelf => {
                if axis == Axis::AncestorOrSelf && self.node_matches(raw, tape, node, test) {
                    out.push(XItem::Node { doc_id, node });
                }
                if !matches!(node, ItemNode::DocRoot) {
                    let mut cur = match node {
                        ItemNode::DocRoot => NO_NODE,
                        ItemNode::Attr { elem, .. } => elem,
                        ItemNode::Elem(e) => tape.parents[e as usize],
                    };
                    // XPath reverse axis: collect upward (closest ancestor first for `[1]` positional index!)
                    while cur != NO_NODE {
                        let cn = ItemNode::Elem(cur);
                        if self.node_matches(raw, tape, cn, test) {
                            out.push(XItem::Node { doc_id, node: cn });
                        }
                        cur = tape.parents[cur as usize];
                    }
                    if self.node_matches(raw, tape, ItemNode::DocRoot, test) {
                        out.push(XItem::Node {
                            doc_id,
                            node: ItemNode::DocRoot,
                        });
                    }
                }
            }
            Axis::Attribute => {
                if let ItemNode::Elem(e) = node {
                    let sp = &tape.spans[e as usize];
                    let start = sp.attr_first;
                    let end = start + (sp.attr_count as u32);
                    for a_idx in start..end {
                        let an = ItemNode::Attr {
                            elem: e,
                            attr_idx: a_idx,
                        };
                        if self.node_matches(raw, tape, an, test) {
                            out.push(XItem::Node { doc_id, node: an });
                        }
                    }
                }
            }
            Axis::Child => {
                if matches!(node, ItemNode::DocRoot) {
                    if !tape.is_empty() {
                        let cn = ItemNode::Elem(0);
                        if self.node_matches(raw, tape, cn, test) {
                            out.push(XItem::Node { doc_id, node: cn });
                        }
                    }
                } else if let ItemNode::Elem(e) = node {
                    if matches!(test, NameTest::Text) {
                        if !tape.raw_text_slice(raw, e as usize).is_empty() {
                            out.push(XItem::Node {
                                doc_id,
                                node: ItemNode::Elem(e),
                            });
                        }
                        return out;
                    }
                    let mut c = tape.spans[e as usize].first_child;
                    while c != NO_NODE {
                        let cn = ItemNode::Elem(c);
                        if self.node_matches(raw, tape, cn, test) {
                            out.push(XItem::Node { doc_id, node: cn });
                        }
                        c = tape.spans[c as usize].next_sibling;
                    }
                }
            }
            Axis::Descendant | Axis::DescendantOrSelf => {
                if axis == Axis::DescendantOrSelf && self.node_matches(raw, tape, node, test) {
                    out.push(XItem::Node { doc_id, node });
                }
                if matches!(node, ItemNode::DocRoot) {
                    for idx in 0..tape.len() {
                        let cn = ItemNode::Elem(idx as u32);
                        if self.node_matches(raw, tape, cn, test) {
                            out.push(XItem::Node { doc_id, node: cn });
                        }
                    }
                } else if let ItemNode::Elem(e) = node {
                    let end = tape.spans[e as usize].subtree_end as usize;
                    for idx in (e as usize + 1)..end {
                        let cn = ItemNode::Elem(idx as u32);
                        if self.node_matches(raw, tape, cn, test) {
                            out.push(XItem::Node { doc_id, node: cn });
                        }
                    }
                }
            }
            Axis::Preceding | Axis::Following => {
                if !matches!(node, ItemNode::DocRoot) {
                    let here = node.elem_idx();
                    let mut visit = |i: usize| {
                        let n = ItemNode::Elem(i as u32);
                        if self.node_matches(raw, tape, n, test) {
                            out.push(XItem::Node { doc_id, node: n });
                        }
                    };
                    if axis == Axis::Preceding {
                        for i in (0..here).rev() {
                            if tape.spans[i].subtree_end as usize <= here {
                                visit(i);
                            }
                        }
                    } else {
                        let start = if matches!(node, ItemNode::Attr { .. }) {
                            here + 1
                        } else {
                            tape.spans[here].subtree_end as usize
                        };
                        for i in start..tape.len() {
                            visit(i)
                        }
                    }
                }
            }
            Axis::FollowingSibling => {
                if let ItemNode::Elem(e) = node {
                    let mut sib = tape.spans[e as usize].next_sibling;
                    while sib != NO_NODE {
                        let sn = ItemNode::Elem(sib);
                        if self.node_matches(raw, tape, sn, test) {
                            out.push(XItem::Node { doc_id, node: sn });
                        }
                        sib = tape.spans[sib as usize].next_sibling;
                    }
                }
            }
            Axis::PrecedingSibling => {
                if let ItemNode::Elem(e) = node {
                    let p = tape.parents[e as usize];
                    if p != NO_NODE {
                        let mut rev = Vec::new();
                        let mut sib = tape.spans[p as usize].first_child;
                        while sib != NO_NODE && sib < e {
                            let sn = ItemNode::Elem(sib);
                            if self.node_matches(raw, tape, sn, test) {
                                rev.push(XItem::Node { doc_id, node: sn });
                            }
                            sib = tape.spans[sib as usize].next_sibling;
                        }
                        rev.reverse();
                        out.extend(rev);
                    }
                }
            }
        }
        out
    }

    #[inline]
    pub fn node_matches(
        &self,
        _raw: &[u8],
        tape: &DocumentTape,
        node: ItemNode,
        test: &NameTest,
    ) -> bool {
        match (node, test) {
            (ItemNode::DocRoot, NameTest::Node) => true,
            (ItemNode::DocRoot, _) => false,
            (_, NameTest::Any | NameTest::Node | NameTest::Text) => true,
            (ItemNode::Elem(e), NameTest::NsWildcard(nh)) => tape.ns_hashes[e as usize] == *nh,
            (ItemNode::Elem(e), NameTest::LocalOnly(lh, _)) => tape.local_hashes[e as usize] == *lh,
            (ItemNode::Elem(e), NameTest::QName(ns_opt, lh, _)) => {
                if tape.local_hashes[e as usize] != *lh {
                    return false;
                }
                match ns_opt {
                    Some(nh) if *nh != 0 && tape.ns_hashes[e as usize] != 0 => {
                        tape.ns_hashes[e as usize] == *nh
                    }
                    _ => true,
                }
            }
            (ItemNode::Attr { attr_idx, .. }, NameTest::NsWildcard(nh)) => {
                tape.attrs[attr_idx as usize].ns_hash == *nh
            }
            (
                ItemNode::Attr { attr_idx, .. },
                NameTest::LocalOnly(lh, _) | NameTest::QName(_, lh, _),
            ) => tape.attrs[attr_idx as usize].local_hash == *lh,
        }
    }

    fn eval_comparison(&self, op: CmpOp, lv: &[XItem], rv: &[XItem]) -> bool {
        if lv.is_empty() || rv.is_empty() {
            return false;
        }
        for a in lv {
            for b in rv {
                let hit = self.compare_pair(op, a, b);
                if hit {
                    return true;
                }
            }
        }
        false
    }

    // F&O index-of treats untyped nodes as strings and skips incomparable pairs.
    fn index_equal(&self, a: &XItem, b: &XItem) -> bool {
        use XItem::*;
        match (a, b) {
            (Node { .. } | Str(..), Node { .. } | Str(..)) =>
                self.item_to_string(a) == self.item_to_string(b),
            (Bool(x, _), Bool(y, _)) => x == y,
            (Dec(x, _), Dec(y, _)) => x == y,
            (Num(..) | Dec(..), Num(..) | Dec(..)) => self.item_to_num(a) == self.item_to_num(b),
            (Temporal(..), Temporal(..)) => self.compare_pair(CmpOp::ValEq, a, b),
            _ => false,
        }
    }

    fn compare_pair(&self, op: CmpOp, a: &XItem, b: &XItem) -> bool {
        if let (XItem::Temporal(a, _), XItem::Temporal(b, _)) = (a, b) {
            if let Some(Temporal::Seconds(n) | Temporal::Months(n)) = a.difference(*b) {
                return match op {
                    CmpOp::GenEq | CmpOp::ValEq => n == 0,
                    CmpOp::GenNe | CmpOp::ValNe => n != 0,
                    CmpOp::GenLt | CmpOp::ValLt => n < 0,
                    CmpOp::GenLe | CmpOp::ValLe => n <= 0,
                    CmpOp::GenGt | CmpOp::ValGt => n > 0,
                    CmpOp::GenGe | CmpOp::ValGe => n >= 0,
                };
            }
            return false;
        }
        // General comparisons of two untyped nodes use string values.
        // A relational operator by itself never triggers a numeric cast.
        if matches!(a, XItem::Bool(_, _)) || matches!(b, XItem::Bool(_, _)) {
            let ba = self.item_to_xs_bool(a);
            let bb = self.item_to_xs_bool(b);
            return match op {
                CmpOp::GenEq | CmpOp::ValEq => ba == bb,
                CmpOp::GenNe | CmpOp::ValNe => ba != bb,
                _ => false,
            };
        }

        if !matches!(a, XItem::Num(_, _))
            && !matches!(b, XItem::Num(_, _))
            && (matches!(a, XItem::Dec(_, _)) || matches!(b, XItem::Dec(_, _)))
        {
            if let (Some(da), Some(db)) = (self.item_to_dec(a), self.item_to_dec(b)) {
                return match op {
                    CmpOp::GenEq | CmpOp::ValEq => da == db,
                    CmpOp::GenNe | CmpOp::ValNe => da != db,
                    CmpOp::GenLt | CmpOp::ValLt => da < db,
                    CmpOp::GenLe | CmpOp::ValLe => da <= db,
                    CmpOp::GenGt | CmpOp::ValGt => da > db,
                    CmpOp::GenGe | CmpOp::ValGe => da >= db,
                };
            }
            if matches!(a, XItem::Dec(_, _)) || matches!(b, XItem::Dec(_, _)) {
                return matches!(op, CmpOp::GenNe | CmpOp::ValNe);
            }
        }

        if matches!(a, XItem::Num(_, _)) || matches!(b, XItem::Num(_, _)) {
            let na = self.item_to_num(a);
            let nb = self.item_to_num(b);
            if !na.is_nan() && !nb.is_nan() {
                let eq = match self.numeric_mode {
                    NumericMode::ExactDecimal => (na - nb).abs() < 1e-9,
                    NumericMode::StrictXPath20 => na == nb,
                };
                return match op {
                    CmpOp::GenEq | CmpOp::ValEq => eq,
                    CmpOp::GenNe | CmpOp::ValNe => !eq,
                    CmpOp::GenLt | CmpOp::ValLt => na < nb && !eq,
                    CmpOp::GenLe | CmpOp::ValLe => na < nb || eq,
                    CmpOp::GenGt | CmpOp::ValGt => na > nb && !eq,
                    CmpOp::GenGe | CmpOp::ValGe => na > nb || eq,
                };
            }
            if matches!(a, XItem::Num(_, _)) || matches!(b, XItem::Num(_, _)) {
                return matches!(op, CmpOp::GenNe | CmpOp::ValNe);
            }
        }

        let sa = self.item_to_string(a);
        let sb = self.item_to_string(b);
        match op {
            CmpOp::GenEq | CmpOp::ValEq => sa == sb,
            CmpOp::GenNe | CmpOp::ValNe => sa != sb,
            CmpOp::GenLt | CmpOp::ValLt => sa < sb,
            CmpOp::GenLe | CmpOp::ValLe => sa <= sb,
            CmpOp::GenGt | CmpOp::ValGt => sa > sb,
            CmpOp::GenGe | CmpOp::ValGe => sa >= sb,
        }
    }

    fn temporal_value(&mut self, t: Option<Temporal>, origin: Option<u32>) -> Vec<XItem> {
        if let Some(t) = t {
            vec![XItem::Temporal(t, origin)]
        } else {
            self.evaluation_error(
                "FORG0001: invalid or unsupported calendar value or operation".into(),
            );
            Vec::new()
        }
    }

    fn eval_func(
        &mut self,
        name: &str,
        args: &[VmExpr],
        focus: FocusCtx,
        locals: &mut Vec<(String, Vec<XItem>)>,
        mut trace: Option<&mut BlameTrace>,
    ) -> Vec<XItem> {
        let local_fn = name.split(':').next_back().unwrap_or(name);
        let is_u_ns = name.starts_with("u:");

        // Built-in statutory `u:*` functions (fast native Rust implementations)
        if is_u_ns {
            match local_fn {
                "slack" if args.len() == 3 => {
                    let exp = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let mut rhs_trace = BlameTrace::default();
                    let val = self.eval(
                        &args[1],
                        focus,
                        locals,
                        if trace.is_some() {
                            Some(&mut rhs_trace)
                        } else {
                            None
                        },
                    );
                    let slk = self.eval(&args[2], focus, locals, None);
                    let orig = exp.first().and_then(|x| x.origin_elem());
                    if let (Some(de), Some(dv)) = (
                        exp.first().and_then(|x| self.item_to_dec(x)),
                        val.first().and_then(|x| self.item_to_dec(x)),
                    ) {
                        let ds = slk
                            .first()
                            .and_then(|x| self.item_to_dec(x))
                            .unwrap_or(VmDecimal::ZERO);
                        let ok = de.checked_add(ds).map(|hi| hi >= dv).unwrap_or(false)
                            && de.checked_sub(ds).map(|lo| lo <= dv).unwrap_or(false);
                        if !ok {
                            if let Some(tr) = trace {
                                tr.contributors.extend(rhs_trace.contributors);
                                tr.contributors
                                    .extend(val.iter().filter_map(XItem::origin_elem));
                                if let Some(oe) = orig {
                                    tr.focal_elem = Some(oe);
                                }
                                tr.actual_value = Some(de.to_string());
                                tr.expected_value = Some(format!("{} (±{})", dv, ds));
                            }
                        }
                        return vec![XItem::Bool(ok, orig)];
                    }
                    let e = exp.first().map(|x| self.item_to_num(x)).unwrap_or(f64::NAN);
                    let v = val.first().map(|x| self.item_to_num(x)).unwrap_or(f64::NAN);
                    let s = slk.first().map(|x| self.item_to_num(x)).unwrap_or(0.0);
                    let ok =
                        !e.is_nan() && !v.is_nan() && (e + s >= v - 1e-9) && (e - s <= v + 1e-9);
                    if !ok {
                        if let Some(tr) = trace {
                            tr.contributors.extend(rhs_trace.contributors);
                            tr.contributors
                                .extend(val.iter().filter_map(XItem::origin_elem));
                            if let Some(oe) = orig {
                                tr.focal_elem = Some(oe);
                            }
                            tr.actual_value = Some(format_xpath_num(e));
                            tr.expected_value = Some(format!(
                                "{} (±{})",
                                format_xpath_num(v),
                                format_xpath_num(s)
                            ));
                        }
                    }
                    return vec![XItem::Bool(ok, orig)];
                }
                "gln" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    let orig = av.first().and_then(|x| x.origin_elem());
                    let ok = verify_gs1_gln(s.as_bytes());
                    if !ok {
                        if let Some(tr) = trace {
                            if let Some(oe) = orig {
                                tr.focal_elem = Some(oe);
                            }
                            tr.actual_value = Some(s);
                            tr.expected_value = Some("valid GS1 Modulo-10 GLN".into());
                        }
                    }
                    return vec![XItem::Bool(ok, orig)];
                }
                "abn" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    return vec![XItem::Bool(
                        verify_australian_abn(s.as_bytes()),
                        av.first().and_then(|x| x.origin_elem()),
                    )];
                }
                "mod11" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    return vec![XItem::Bool(
                        verify_norwegian_mod11(s.as_bytes()),
                        av.first().and_then(|x| x.origin_elem()),
                    )];
                }
                "mod97-0208" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    return vec![XItem::Bool(
                        verify_belgian_0208(s.as_bytes()),
                        av.first().and_then(|x| x.origin_elem()),
                    )];
                }
                "iban" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    return vec![XItem::Bool(
                        verify_iso13616_iban(s.as_bytes()),
                        av.first().and_then(|x| x.origin_elem()),
                    )];
                }
                "nip" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    return vec![XItem::Bool(
                        verify_polish_nip_10digits(s.as_bytes(), true),
                        av.first().and_then(|x| x.origin_elem()),
                    )];
                }
                "checkSEOrgnr" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    return vec![XItem::Bool(
                        verify_swedish_orgnr(s.as_bytes()),
                        av.first().and_then(|x| x.origin_elem()),
                    )];
                }
                "checkPIVA" | "checkPIVAseIT" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    let t = s.trim();
                    let ok = if local_fn == "checkPIVAseIT" && !t.starts_with("IT") {
                        true
                    } else {
                        let body = t.strip_prefix("IT").unwrap_or(t);
                        verify_italian_piva(body.as_bytes())
                    };
                    return vec![XItem::Bool(ok, av.first().and_then(|x| x.origin_elem()))];
                }
                "checkCodiceIPA" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, None);
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    let t = s.trim();
                    let ok = (t.len() == 6 || t.len() == 7)
                        && t.chars().all(|c| c.is_ascii_alphanumeric());
                    return vec![XItem::Bool(ok, None)];
                }
                "checkCF" | "checkCF16" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, None);
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    let t = s.trim();
                    let ok = t.len() == 16
                        || (local_fn == "checkCF"
                            && t.len() == 11
                            && t.chars().all(|c| c.is_ascii_digit()));
                    return vec![XItem::Bool(ok, None)];
                }
                "currencyDecimals" | "currencyScale" if args.len() == 1 => {
                    let av = self.eval(&args[0], focus, locals, None);
                    let s = av
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    return vec![XItem::Dec(
                        VmDecimal::from_i64(pint_currency_decimals(&s) as i64),
                        None,
                    )];
                }
                "round" if args.len() == 2 => {
                    let vv = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let cv = self.eval(&args[1], focus, locals, None);
                    let decs = match cv.first() {
                        Some(XItem::Dec(d, _)) => d.to_f64() as i32,
                        Some(XItem::Num(d, _)) => *d as i32,
                        Some(other) => pint_currency_decimals(&self.item_to_string(other)),
                        None => 2,
                    };
                    let orig = vv.first().and_then(|x| x.origin_elem());
                    if let Some(dv) = vv.first().and_then(|x| self.item_to_dec(x)) {
                        let p = decs.clamp(0, 12) as u32;
                        let factor = VmDecimal::from_i64(10i64.pow(p));
                        if let Some(res) = dv
                            .checked_mul(factor)
                            .map(|x| x.xpath_round())
                            .and_then(|x| x.checked_div(factor))
                        {
                            return vec![XItem::Dec(res, orig)];
                        }
                    }
                    let n = vv.first().map(|x| self.item_to_num(x)).unwrap_or(0.0);
                    let factor = 10f64.powi(decs);
                    return vec![XItem::Num(xpath_round_f64(n * factor) / factor, orig)];
                }
                "hasAllowedDecimals" if args.len() >= 2 => {
                    let vv = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                    let cv = self.eval(&args[1], focus, locals, None);
                    let s = vv
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default();
                    let t = s.trim();
                    let max_d = match cv.first() {
                        Some(XItem::Dec(d, _)) => d.to_f64() as usize,
                        Some(XItem::Num(d, _)) => *d as usize,
                        Some(other) => pint_currency_decimals(&self.item_to_string(other)) as usize,
                        None => 2,
                    };
                    let actual_d = t.split_once('.').map(|(_, f)| f.len()).unwrap_or(0);
                    return vec![XItem::Bool(
                        actual_d <= max_d,
                        vv.first().and_then(|x| x.origin_elem()),
                    )];
                }
                _ => {}
            }
        }

        // Check custom `<xsl:function>` definitions from `.sch`
        if let Some(uf) = self.user_funcs.get(name).cloned() {
            let mut call_locals = Vec::with_capacity(uf.params.len() + uf.lets.len());
            for (idx, pname) in uf.params.iter().enumerate() {
                let val = if idx < args.len() {
                    self.eval(&args[idx], focus, locals, None)
                } else {
                    Vec::new()
                };
                call_locals.push((pname.clone(), val));
            }
            for (lname, lexpr) in &uf.lets {
                let lv = self.eval(lexpr, focus, &mut call_locals, None);
                call_locals.push((lname.clone(), lv));
            }
            return self.eval(&uf.body, focus, &mut call_locals, None);
        }

        // Standard XPath 2.0 & `xs:*` functions
        match local_fn {
            "true" => vec![XItem::Bool(true, None)],
            "false" => vec![XItem::Bool(false, None)],
            "boolean" => {
                let a = if args.is_empty() {
                    self.current_focus_seq(focus, locals)
                } else {
                    self.eval(&args[0], focus, locals, trace)
                };
                let bval = if name.starts_with("xs:") || name.starts_with("xsd:") {
                    a.first()
                        .map(|it| self.item_to_xs_bool(it))
                        .unwrap_or(false)
                } else {
                    self.ebv(&a)
                };
                vec![XItem::Bool(bval, a.first().and_then(|x| x.origin_elem()))]
            }
            "not" => {
                let a = if args.is_empty() {
                    Vec::new()
                } else {
                    self.eval(&args[0], focus, locals, None)
                };
                vec![XItem::Bool(
                    !self.ebv(&a),
                    a.first().and_then(|x| x.origin_elem()),
                )]
            }
            "exists" => {
                let a = self.eval(&args[0], focus, locals, trace);
                vec![XItem::Bool(!a.is_empty(), None)]
            }
            "empty" => {
                let a = self.eval(&args[0], focus, locals, None);
                vec![XItem::Bool(a.is_empty(), None)]
            }
            "count" => {
                let a = self.eval(&args[0], focus, locals, None);
                if let Some(tr)=trace.as_deref_mut(){ tr.contributors.extend(a.iter().filter_map(XItem::origin_elem)); }
                vec![XItem::Dec(VmDecimal::from_i64(a.len() as i64), None)]
            }
            "sum" => {
                let a = self.eval(&args[0], focus, locals, None);
                if let Some(tr)=trace.as_deref_mut(){ tr.contributors.extend(a.iter().filter_map(XItem::origin_elem)); }
                if a.is_empty() && args.len() >= 2 {
                    return self.eval(&args[1], focus, locals, trace);
                }
                let mut dec_acc = Some(VmDecimal::ZERO);
                for it in &a {
                    let force_f64 = match self.numeric_mode {
                        NumericMode::ExactDecimal => matches!(it, XItem::Num(_, _)),
                        NumericMode::StrictXPath20 => !matches!(it, XItem::Dec(_, _)),
                    };
                    if force_f64 {
                        dec_acc = None;
                        break;
                    }
                    if let (Some(cur), Some(d)) = (dec_acc, self.item_to_dec(it)) {
                        dec_acc = cur.checked_add(d);
                    } else {
                        dec_acc = None;
                        break;
                    }
                }
                if let Some(exact_sum) = dec_acc {
                    vec![XItem::Dec(exact_sum, None)]
                } else {
                    let mut acc = 0.0f64;
                    for it in &a {
                        acc += self.item_to_num(it);
                    }
                    vec![XItem::Num(acc, None)]
                }
            }
            "avg" => {
                let a = self.eval(&args[0], focus, locals, None);
                if a.is_empty() {
                    return Vec::new();
                }
                let n = VmDecimal::from_i64(a.len() as i64);
                let mut dec_acc = Some(VmDecimal::ZERO);
                for it in &a {
                    let force_f64 = match self.numeric_mode {
                        NumericMode::ExactDecimal => matches!(it, XItem::Num(_, _)),
                        NumericMode::StrictXPath20 => !matches!(it, XItem::Dec(_, _)),
                    };
                    if force_f64 {
                        dec_acc = None;
                        break;
                    }
                    if let (Some(cur), Some(d)) = (dec_acc, self.item_to_dec(it)) {
                        dec_acc = cur.checked_add(d);
                    } else {
                        dec_acc = None;
                        break;
                    }
                }
                if let Some(exact_avg) = dec_acc.and_then(|s| s.checked_div(n)) {
                    vec![XItem::Dec(exact_avg, None)]
                } else {
                    let sum: f64 = a.iter().map(|it| self.item_to_num(it)).sum();
                    vec![XItem::Num(sum / (a.len() as f64), None)]
                }
            }
            "min" | "max" => {
                let a = self.eval(&args[0], focus, locals, None);
                if a.is_empty() {
                    return Vec::new();
                }
                let is_max = local_fn == "max";
                let all_temporal = a.iter().all(|x| matches!(x, XItem::Temporal(_, _)));
                if all_temporal {
                    let mut best = a[0].clone();
                    for it in a.into_iter().skip(1) {
                        let op = if is_max { CmpOp::ValGt } else { CmpOp::ValLt };
                        if self.eval_comparison(op, std::slice::from_ref(&it), std::slice::from_ref(&best)) {
                            best = it;
                        }
                    }
                    return vec![best];
                }
                let all_str = a.iter().all(|x| matches!(x, XItem::Str(_, _)));
                if all_str {
                    let mut best = self.item_to_string(&a[0]);
                    let mut best_origin = a[0].origin_elem();
                    for it in a.iter().skip(1) {
                        let s = self.item_to_string(it);
                        if (is_max && s > best) || (!is_max && s < best) {
                            best = s;
                            best_origin = it.origin_elem();
                        }
                    }
                    return vec![XItem::Str(best, best_origin)];
                }
                let use_dec = a.iter().all(|it| {
                    let force_f64 = match self.numeric_mode {
                        NumericMode::ExactDecimal => matches!(it, XItem::Num(_, _)),
                        NumericMode::StrictXPath20 => !matches!(it, XItem::Dec(_, _)),
                    };
                    !force_f64 && self.item_to_dec(it).is_some()
                });
                if use_dec {
                    let mut best = self.item_to_dec(&a[0]).unwrap();
                    let mut best_origin = a[0].origin_elem();
                    for it in a.iter().skip(1) {
                        let d = self.item_to_dec(it).unwrap();
                        if (is_max && d > best) || (!is_max && d < best) {
                            best = d;
                            best_origin = it.origin_elem();
                        }
                    }
                    vec![XItem::Dec(best, best_origin)]
                } else {
                    let mut best = self.item_to_num(&a[0]);
                    let mut best_origin = a[0].origin_elem();
                    if best.is_nan() {
                        return vec![XItem::Num(f64::NAN, best_origin)];
                    }
                    for it in a.iter().skip(1) {
                        let v = self.item_to_num(it);
                        if v.is_nan() {
                            return vec![XItem::Num(f64::NAN, it.origin_elem())];
                        }
                        if (is_max && v > best) || (!is_max && v < best) {
                            best = v;
                            best_origin = it.origin_elem();
                        }
                    }
                    vec![XItem::Num(best, best_origin)]
                }
            }
            "abs" => {
                let a = self.eval(&args[0], focus, locals, trace);
                if a.is_empty() {
                    Vec::new()
                } else if !matches!(a[0], XItem::Num(_, _)) {
                    if let Some(d) = self.item_to_dec(&a[0]) {
                        vec![XItem::Dec(d.abs(), a[0].origin_elem())]
                    } else {
                        vec![XItem::Num(f64::NAN, a[0].origin_elem())]
                    }
                } else {
                    vec![XItem::Num(
                        self.item_to_num(&a[0]).abs(),
                        a[0].origin_elem(),
                    )]
                }
            }
            "format-number" => {
                let a = self.eval(&args[0], focus, locals, trace);
                let Some(d) = a.first().and_then(|x| self.item_to_dec(x)) else {
                    return vec![XItem::Str("NaN".into(), None)];
                };
                let text = d.round_half_to_even(2).to_string();
                let (whole, frac) = text.split_once('.').unwrap_or((&text, ""));
                vec![XItem::Str(
                    format!("{whole}.{frac:0<2}"),
                    a[0].origin_elem(),
                )]
            }
            "round" if args.len() == 2 => {
                let a = self.eval(&args[0], focus, locals, trace);
                if a.is_empty() {
                    return Vec::new();
                }
                let precision = self
                    .eval(&args[1], focus, locals, None)
                    .first()
                    .map_or(0, |x| self.item_to_num(x) as i32);
                if let XItem::Dec(mut d, o) = a[0] {
                    let places = i32::from(d.scale).saturating_sub(precision);
                    if places <= 0 {
                        return a;
                    }
                    if places > 38 {
                        return vec![XItem::Dec(VmDecimal::ZERO, o)];
                    }
                    let unit = 10_i128.pow(places as u32);
                    let rem = d.mantissa.rem_euclid(unit);
                    d.mantissa = d.mantissa.div_euclid(unit) + i128::from(rem >= unit / 2);
                    d.scale = precision.max(0) as u8;
                    if precision < 0 {
                        let Some(m) = d
                            .mantissa
                            .checked_mul(10_i128.pow(precision.unsigned_abs()))
                        else {
                            self.evaluation_error("FOAR0002: rounded decimal overflow".into());
                            return vec![];
                        };
                        d.mantissa = m
                    }
                    return vec![XItem::Dec(d.normalize(), o)];
                }
                let mult = 10_f64.powi(precision.clamp(-308, 308));
                vec![XItem::Num(
                    xpath_round_f64(self.item_to_num(&a[0]) * mult) / mult,
                    a[0].origin_elem(),
                )]
            }
            "round" => {
                let a = self.eval(&args[0], focus, locals, trace);
                if a.is_empty() {
                    Vec::new()
                } else if !matches!(a[0], XItem::Num(_, _)) {
                    if let Some(d) = self.item_to_dec(&a[0]) {
                        vec![XItem::Dec(d.xpath_round(), a[0].origin_elem())]
                    } else {
                        vec![XItem::Num(f64::NAN, a[0].origin_elem())]
                    }
                } else {
                    vec![XItem::Num(
                        xpath_round_f64(self.item_to_num(&a[0])),
                        a[0].origin_elem(),
                    )]
                }
            }
            "floor" => {
                let a = self.eval(&args[0], focus, locals, trace);
                if a.is_empty() {
                    Vec::new()
                } else if !matches!(a[0], XItem::Num(_, _)) {
                    if let Some(d) = self.item_to_dec(&a[0]) {
                        vec![XItem::Dec(d.floor(), a[0].origin_elem())]
                    } else {
                        vec![XItem::Num(f64::NAN, a[0].origin_elem())]
                    }
                } else {
                    vec![XItem::Num(
                        self.item_to_num(&a[0]).floor(),
                        a[0].origin_elem(),
                    )]
                }
            }
            "ceiling" => {
                let a = self.eval(&args[0], focus, locals, trace);
                if a.is_empty() {
                    Vec::new()
                } else if !matches!(a[0], XItem::Num(_, _)) {
                    if let Some(d) = self.item_to_dec(&a[0]) {
                        vec![XItem::Dec(d.ceiling(), a[0].origin_elem())]
                    } else {
                        vec![XItem::Num(f64::NAN, a[0].origin_elem())]
                    }
                } else {
                    vec![XItem::Num(
                        self.item_to_num(&a[0]).ceil(),
                        a[0].origin_elem(),
                    )]
                }
            }
            "round-half-to-even" => {
                let a = self.eval(&args[0], focus, locals, trace);
                if a.is_empty() {
                    return Vec::new();
                }
                let prec = if args.len() >= 2 {
                    self.eval(&args[1], focus, locals, None)
                        .first()
                        .map(|x| self.item_to_num(x) as i32)
                        .unwrap_or(0)
                } else {
                    0
                };
                if !matches!(a[0], XItem::Num(_, _)) {
                    if let Some(d) = self.item_to_dec(&a[0]) {
                        return vec![XItem::Dec(d.round_half_to_even(prec), a[0].origin_elem())];
                    }
                }
                vec![XItem::Num(
                    xpath_round_half_to_even(self.item_to_num(&a[0]), prec),
                    a[0].origin_elem(),
                )]
            }
            "decimal" | "integer" => {
                let a = if args.is_empty() {
                    self.current_focus_seq(focus, locals)
                } else {
                    self.eval(&args[0], focus, locals, trace)
                };
                if a.is_empty() {
                    Vec::new()
                } else if let Some(d) = self.item_to_dec(&a[0]) {
                    let out_d = if local_fn == "integer" {
                        if d.mantissa >= 0 {
                            d.floor()
                        } else {
                            d.ceiling()
                        }
                    } else {
                        d
                    };
                    vec![XItem::Dec(out_d, a[0].origin_elem())]
                } else {
                    vec![XItem::Num(f64::NAN, a[0].origin_elem())]
                }
            }
            "number" | "double" | "float" => {
                let a = if args.is_empty() {
                    self.current_focus_seq(focus, locals)
                } else {
                    self.eval(&args[0], focus, locals, trace)
                };
                if a.is_empty() {
                    if local_fn == "number" {
                        vec![XItem::Num(f64::NAN, None)]
                    } else {
                        Vec::new()
                    }
                } else if local_fn == "number" && !matches!(a[0], XItem::Num(_, _)) {
                    if let Some(d) = self.item_to_dec(&a[0]) {
                        vec![XItem::Dec(d, a[0].origin_elem())]
                    } else {
                        vec![XItem::Num(self.item_to_num(&a[0]), a[0].origin_elem())]
                    }
                } else {
                    vec![XItem::Num(self.item_to_num(&a[0]), a[0].origin_elem())]
                }
            }
            "date" | "dateTime" | "dayTimeDuration" | "yearMonthDuration" => {
                let a = self.eval(&args[0], focus, locals, trace);
                let Some(it) = a.first() else {
                    return Vec::new();
                };
                let value = match it {
                    XItem::Temporal(t, _) if local_fn == "date" => t.as_date(),
                    _ => Temporal::parse(local_fn, &self.item_to_string(it)),
                };
                self.temporal_value(value, it.origin_elem())
            }
            "string" | "data" => {
                let a = if args.is_empty() {
                    self.current_focus_seq(focus, locals)
                } else {
                    self.eval(&args[0], focus, locals, trace)
                };
                if local_fn == "data" && self.numeric_mode == NumericMode::StrictXPath20 {
                    // Atomization preserves cardinality and leaves atomic values unchanged.
                    return a.into_iter().map(|item| match item {
                        XItem::Node { .. } => XItem::Str(self.item_to_string(&item), item.origin_elem()),
                        atomic => atomic,
                    }).collect();
                }
                if self.oversized_argument("fn:string", &a) {
                    return Vec::new();
                }
                let o = a.first().and_then(|x| x.origin_elem());
                let s = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                vec![XItem::Str(s, o)]
            }
            "normalize-space" => {
                let a = if args.is_empty() {
                    self.current_focus_seq(focus, locals)
                } else {
                    self.eval(&args[0], focus, locals, trace)
                };
                if self.oversized_argument("fn:normalize-space", &a) {
                    return Vec::new();
                }
                let o = a.first().and_then(|x| x.origin_elem());
                let raw = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let norm = raw.split_whitespace().collect::<Vec<_>>().join(" ");
                vec![XItem::Str(norm, o)]
            }
            "string-length" => {
                let a = if args.is_empty() {
                    self.current_focus_seq(focus, locals)
                } else {
                    self.eval(&args[0], focus, locals, trace)
                };
                if self.oversized_argument("fn:string-length", &a) {
                    return Vec::new();
                }
                let s = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                vec![XItem::Dec(
                    VmDecimal::from_i64(s.chars().count() as i64),
                    a.first().and_then(|x| x.origin_elem()),
                )]
            }
            "upper-case" => {
                let a = self.eval(&args[0], focus, locals, trace);
                if self.oversized_argument("fn:upper-case", &a) {
                    return Vec::new();
                }
                let s = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                vec![XItem::Str(
                    s.to_uppercase(),
                    a.first().and_then(|x| x.origin_elem()),
                )]
            }
            "lower-case" => {
                let a = self.eval(&args[0], focus, locals, trace);
                if self.oversized_argument("fn:lower-case", &a) {
                    return Vec::new();
                }
                let s = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                vec![XItem::Str(
                    s.to_lowercase(),
                    a.first().and_then(|x| x.origin_elem()),
                )]
            }
            "contains" if args.len() >= 2 => {
                let a = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                let b = self.eval(&args[1], focus, locals, trace);
                let sa = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let sb = b
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                vec![XItem::Bool(
                    sa.contains(&sb),
                    a.first()
                        .and_then(|x| x.origin_elem())
                        .or_else(|| b.first().and_then(|x| x.origin_elem())),
                )]
            }
            "starts-with" if args.len() >= 2 => {
                let a = self.eval(&args[0], focus, locals, trace);
                let b = self.eval(&args[1], focus, locals, None);
                let sa = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let sb = b
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                vec![XItem::Bool(
                    sa.starts_with(&sb),
                    a.first().and_then(|x| x.origin_elem()),
                )]
            }
            "ends-with" if args.len() >= 2 => {
                let a = self.eval(&args[0], focus, locals, trace);
                let b = self.eval(&args[1], focus, locals, None);
                let sa = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let sb = b
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                vec![XItem::Bool(
                    sa.ends_with(&sb),
                    a.first().and_then(|x| x.origin_elem()),
                )]
            }
            "substring" if args.len() >= 2 => {
                let a = self.eval(&args[0], focus, locals, trace);
                let b = self.eval(&args[1], focus, locals, None);
                let s = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let chars: Vec<char> = s.chars().collect();
                let start_1 =
                    xpath_round_f64(b.first().map(|x| self.item_to_num(x)).unwrap_or(1.0)) as isize;
                let len_opt = if args.len() >= 3 {
                    Some(xpath_round_f64(
                        self.eval(&args[2], focus, locals, None)
                            .first()
                            .map(|x| self.item_to_num(x))
                            .unwrap_or(0.0),
                    ) as isize)
                } else {
                    None
                };
                // Exact XPath 1-based substring semantics (handles start <= 0!)
                let end_1 = match len_opt {
                    Some(l) => start_1 + l,
                    None => (chars.len() as isize) + 1,
                };
                let lo = (start_1.max(1) - 1) as usize;
                let hi = (end_1.max(1) - 1).min(chars.len() as isize) as usize;
                let res = if lo < hi && lo < chars.len() {
                    chars[lo..hi].iter().collect()
                } else {
                    String::new()
                };
                vec![XItem::Str(res, a.first().and_then(|x| x.origin_elem()))]
            }
            "substring-before" if args.len() >= 2 => {
                let a = self.eval(&args[0], focus, locals, None);
                let b = self.eval(&args[1], focus, locals, None);
                if self.oversized_argument("fn:substring-before", &a)
                    || self.oversized_argument("fn:substring-before", &b)
                {
                    return Vec::new();
                }
                let sa = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let sb = b
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let res = if sb.is_empty() {
                    String::new()
                } else {
                    sa.split_once(&sb)
                        .map(|(p, _)| p.to_string())
                        .unwrap_or_default()
                };
                vec![XItem::Str(res, None)]
            }
            "substring-after" if args.len() >= 2 => {
                let a = self.eval(&args[0], focus, locals, None);
                let b = self.eval(&args[1], focus, locals, None);
                if self.oversized_argument("fn:substring-after", &a)
                    || self.oversized_argument("fn:substring-after", &b)
                {
                    return Vec::new();
                }
                let sa = a
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let sb = b
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let res = if sb.is_empty() {
                    sa
                } else {
                    sa.split_once(&sb)
                        .map(|(_, s)| s.to_string())
                        .unwrap_or_default()
                };
                vec![XItem::Str(res, None)]
            }
            "format-integer" => {
                let number = self.eval(&args[0], focus, locals, None);
                let width = match &args[1] {
                    VmExpr::LiteralStr(s) => s.len(),
                    _ => 0,
                };
                let Some(value) = number.first() else {
                    return vec![XItem::Str(String::new(), None)];
                };
                let n = self.item_to_num(value) as i64;
                let sign = if n < 0 { "-" } else { "" };
                vec![XItem::Str(
                    format!("{sign}{:0width$}", n.unsigned_abs()),
                    value.origin_elem(),
                )]
            }
            "concat" => {
                let mut out = String::new();
                for arg in args {
                    let v = self.eval(arg, focus, locals, None);
                    if let Some(first) = v.first() {
                        out.push_str(&self.item_to_string(first));
                    }
                }
                vec![XItem::Str(out, None)]
            }
            "string-join" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, None);
                let sep = if args.len() >= 2 {
                    self.eval(&args[1], focus, locals, None)
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let parts: Vec<String> = seq.iter().map(|x| self.item_to_string(x)).collect();
                vec![XItem::Str(parts.join(&sep), None)]
            }
            "translate" if args.len() >= 3 => {
                let sv = self.eval(&args[0], focus, locals, trace);
                let mv = self.eval(&args[1], focus, locals, None);
                let tv = self.eval(&args[2], focus, locals, None);
                let s = sv
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let map_chars: Vec<char> = mv
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default()
                    .chars()
                    .collect();
                let tr_chars: Vec<char> = tv
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default()
                    .chars()
                    .collect();
                let mut out = String::with_capacity(s.len());
                for ch in s.chars() {
                    if let Some(idx) = map_chars.iter().position(|&mc| mc == ch) {
                        if idx < tr_chars.len() {
                            out.push(tr_chars[idx]);
                        }
                    } else {
                        out.push(ch);
                    }
                }
                vec![XItem::Str(out, sv.first().and_then(|x| x.origin_elem()))]
            }
            "tokenize" if args.len() == 1 => {
                let input = self.eval(&args[0], focus, locals, trace);
                let s = input
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                s.split(xml_space).filter(|t| !t.is_empty())
                    .map(|tok| XItem::Str(tok.to_string(), None))
                    .collect()
            }
            "contains-token" if args.len() == 2 => {
                let input = self.eval(&args[0], focus, locals, trace);
                let tok_seq = self.eval(&args[1], focus, locals, None);
                let raw_tok = tok_seq
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let needle = raw_tok.trim_matches(xml_space);
                let found = !needle.is_empty()
                    && !needle.contains(xml_space)
                    && input
                        .iter()
                        .any(|it| self.item_to_string(it).split(xml_space).any(|t| t == needle));
                vec![XItem::Bool(found, input.first().and_then(XItem::origin_elem))]
            }
            "tokenize" | "replace" => {
                let input = self.eval(&args[0], focus, locals, trace);
                let s = input
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let mut arg = |i: usize| {
                    args.get(i)
                        .and_then(|expr| {
                            self.eval(expr, focus, locals, None)
                                .first()
                                .map(|x| self.item_to_string(x))
                        })
                        .unwrap_or_default()
                };
                let pat = arg(1);
                let replacing = local_fn == "replace";
                let flags = arg(if replacing { 3 } else { 2 });
                let replacement = if replacing { arg(2) } else { String::new() };
                let key = format!("{flags}:::{pat}");
                if !self.regex_cache.contains_key(&key) {
                    match CompiledRegex::compile(&pat, &flags) {
                        Ok(rx) => {
                            self.regex_cache.insert(key.clone(), rx);
                        }
                        Err(e) => {
                            self.evaluation_error(e);
                            return vec![];
                        }
                    }
                }
                let rx = &self.regex_cache[&key];
                let result = if replacing {
                    rx.replace(&s, &replacement)
                        .map(|v| vec![XItem::Str(v, input.first().and_then(XItem::origin_elem))])
                } else {
                    rx.tokenize(&s).map(|parts| {
                        parts
                            .into_iter()
                            .map(|v| XItem::Str(v.to_string(), None))
                            .collect()
                    })
                };
                result.unwrap_or_else(|e| {
                    self.evaluation_error(e);
                    vec![]
                })
            }
            "current-dateTime" | "current-date" => self.temporal_value(
                self.epoch
                    .and_then(|s| Temporal::from_epoch(s, local_fn == "current-dateTime")),
                None,
            ),
            "adjust-date-to-timezone" | "adjust-dateTime-to-timezone" => {
                let v = self.eval(&args[0], focus, locals, None);
                if v.is_empty() {
                    return Vec::new();
                }
                let offset = if args.len() == 1 {
                    Some(0)
                } else {
                    let z = self.eval(&args[1], focus, locals, None);
                    match z.first() {
                        None => None,
                        Some(XItem::Temporal(Temporal::Seconds(s), _)) => Some(*s),
                        _ => return self.temporal_value(None, None),
                    }
                };
                let t = match &v[0] {
                    XItem::Temporal(t, _) => t.zone(offset),
                    _ => None,
                };
                self.temporal_value(t, v[0].origin_elem())
            }
            "matches" if args.len() >= 2 => {
                let sv = self.eval(&args[0], focus, locals, trace.as_deref_mut());
                let pv = self.eval(&args[1], focus, locals, None);
                let flags = if args.len() >= 3 {
                    self.eval(&args[2], focus, locals, None)
                        .first()
                        .map(|x| self.item_to_string(x))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let s = sv
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let pat = pv
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let key = format!("{}:::{}", flags, pat);
                if !self.regex_cache.contains_key(&key) {
                    match CompiledRegex::compile(&pat, &flags) {
                        Ok(rx) => {
                            self.regex_cache.insert(key.clone(), rx);
                        }
                        Err(e) => {
                            self.evaluation_error(e);
                            return vec![];
                        }
                    }
                }
                let ok = self
                    .regex_cache
                    .get(&key)
                    .map(|rx| rx.is_xpath_match(&s))
                    .unwrap_or(false);
                let orig = sv.first().and_then(|x| x.origin_elem());
                if !ok {
                    if let Some(tr) = trace {
                        if let Some(oe) = orig {
                            tr.focal_elem = Some(oe);
                        }
                        tr.actual_value = Some(s);
                        tr.expected_value = Some(format!("matches /{}/", pat));
                    }
                }
                vec![XItem::Bool(ok, orig)]
            }
            "local-name" | "name" => {
                let target = if args.is_empty() {
                    (!focus.has_atomic_dot).then_some((focus.doc_id, focus.item))
                } else {
                    let a = self.eval(&args[0], focus, locals, None);
                    a.first().and_then(|x| match *x {
                        XItem::Node { doc_id, node } => Some((doc_id, node)),
                        _ => None,
                    })
                };
                if let Some((did, nd)) = target {
                    let (raw, tape) = self.get_doc(did);
                    let bytes: &[u8] = match (nd, local_fn == "name") {
                        (ItemNode::DocRoot, _) => &[],
                        (ItemNode::Elem(e), false) => tape.local_name_slice(raw, e as usize),
                        (ItemNode::Elem(e), true) => tape.qname_slice(raw, e as usize),
                        (ItemNode::Attr { attr_idx, .. }, false) => {
                            tape.attr_local_name(raw, attr_idx as usize)
                        }
                        (ItemNode::Attr { attr_idx, .. }, true) => {
                            tape.attr_qname(raw, attr_idx as usize)
                        }
                    };
                    vec![XItem::Str(
                        String::from_utf8_lossy(bytes).into_owned(),
                        None,
                    )]
                } else {
                    vec![XItem::Str(String::new(), None)]
                }
            }
            "namespace-uri" => {
                let target = if args.is_empty() {
                    Some((focus.doc_id, focus.item))
                } else {
                    self.eval(&args[0], focus, locals, None)
                        .first()
                        .and_then(|x| match *x {
                            XItem::Node { doc_id, node } => Some((doc_id, node)),
                            _ => None,
                        })
                };
                let uri = if let Some((did, ItemNode::Elem(e))) = target {
                    let (_, tape) = self.get_doc(did);
                    tape.lookup_ns_uri(tape.ns_hashes[e as usize]).to_string()
                } else {
                    String::new()
                };
                vec![XItem::Str(uri, None)]
            }
            "position" => vec![XItem::Dec(VmDecimal::from_i64(focus.pos as i64), None)],
            "last" => vec![XItem::Dec(VmDecimal::from_i64(focus.size as i64), None)],
            "current" => vec![XItem::Node {
                doc_id: 0,
                node: self.rule_context_root,
            }],
            "string-to-codepoints" if !args.is_empty() => {
                let sv = self.eval(&args[0], focus, locals, None);
                let s = sv
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                s.chars()
                    .map(|c| XItem::Num((c as u32) as f64, None))
                    .collect()
            }
            "codepoints-to-string" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, None);
                let mut out = String::with_capacity(seq.len());
                for it in &seq {
                    let cp = self.item_to_num(it) as u32;
                    if let Some(ch) = char::from_u32(cp) {
                        out.push(ch);
                    }
                }
                vec![XItem::Str(out, None)]
            }
            "distinct-values" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, None);
                let mut out: Vec<XItem> = Vec::new();
                for item in seq {
                    let item = if matches!(item, XItem::Node { .. }) {
                        XItem::Str(self.item_to_string(&item), item.origin_elem())
                    } else {
                        item
                    };
                    if !out.iter().any(|prev| match (prev, &item) {
                        (XItem::Temporal(a, _), XItem::Temporal(b, _)) => matches!(
                            a.difference(*b),
                            Some(Temporal::Seconds(0) | Temporal::Months(0))
                        ),
                        (XItem::Str(a, _), XItem::Str(b, _)) => a == b,
                        (XItem::Bool(a, _), XItem::Bool(b, _)) => a == b,
                        (XItem::Dec(a, _), XItem::Dec(b, _)) => a == b,
                        (XItem::Dec(..) | XItem::Num(..), XItem::Dec(..) | XItem::Num(..)) => {
                            let (a, b) = (self.item_to_num(prev), self.item_to_num(&item));
                            a == b || a.is_nan() && b.is_nan()
                        }
                        _ => false,
                    }) {
                        out.push(item)
                    }
                }
                out
            }
            "reverse" if !args.is_empty() => {
                let mut seq = self.eval(&args[0], focus, locals, None);
                seq.reverse();
                seq
            }
            "head" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, trace);
                seq.into_iter().take(1).collect()
            }
            "tail" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, trace);
                seq.into_iter().skip(1).collect()
            }
            "has-children" => {
                let target = if args.is_empty() {
                    (!focus.has_atomic_dot).then_some((focus.doc_id, focus.item))
                } else {
                    self.eval(&args[0], focus, locals, None)
                        .first()
                        .and_then(|x| match *x {
                            XItem::Node { doc_id, node } => Some((doc_id, node)),
                            _ => None,
                        })
                };
                let ok = match target {
                    Some((did, ItemNode::DocRoot)) => !self.get_doc(did).1.is_empty(),
                    Some((did, ItemNode::Elem(e))) => {
                        let (raw, tape) = self.get_doc(did);
                        let sp = &tape.spans[e as usize];
                        sp.first_child != NO_NODE
                            || !tape.element_string_value(raw, e as usize).is_empty()
                    }
                    _ => false,
                };
                vec![XItem::Bool(ok, None)]
            }
            "subsequence" if args.len() >= 2 => {
                let seq = self.eval(&args[0], focus, locals, None);
                let start = self
                    .eval(&args[1], focus, locals, None)
                    .first()
                    .map(|x| xpath_round_f64(self.item_to_num(x)))
                    .unwrap_or(f64::NAN);
                if start.is_nan() || start == f64::INFINITY {
                    return Vec::new();
                }
                let end = if args.len() >= 3 {
                    let len = self
                        .eval(&args[2], focus, locals, None)
                        .first()
                        .map(|x| xpath_round_f64(self.item_to_num(x)))
                        .unwrap_or(f64::NAN);
                    if len.is_nan() {
                        return Vec::new();
                    }
                    Some(start + len)
                } else {
                    None
                };
                seq.into_iter()
                    .enumerate()
                    .filter(|(i, _)| {
                        let pos = (*i + 1) as f64;
                        pos >= start && end.is_none_or(|e| pos < e)
                    })
                    .map(|(_, item)| item)
                    .collect()
            }
            "index-of" if args.len() == 2 => {
                let seq = self.eval(&args[0], focus, locals, None);
                let needle = self.eval(&args[1], focus, locals, None);
                if needle.is_empty() {
                    return Vec::new();
                }
                let mut out = Vec::new();
                for (i, item) in seq.iter().enumerate() {
                    if self.index_equal(item, &needle[0]) {
                        out.push(XItem::Dec(VmDecimal::from_i64((i + 1) as i64), None));
                    }
                }
                out
            }
            "zero-or-one" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, trace);
                if seq.len() > 1 {
                    self.evaluation_error("FORG0003: zero-or-one called with a sequence containing more than one item".into());
                    Vec::new()
                } else {
                    seq
                }
            }
            "one-or-more" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, trace);
                if seq.is_empty() {
                    self.evaluation_error("FORG0004: one-or-more called with an empty sequence".into());
                    Vec::new()
                } else {
                    seq
                }
            }
            "exactly-one" if !args.is_empty() => {
                let seq = self.eval(&args[0], focus, locals, trace);
                if seq.len() != 1 {
                    self.evaluation_error("FORG0005: exactly-one called with a sequence of length != 1".into());
                    Vec::new()
                } else {
                    seq
                }
            }
            "document" if !args.is_empty() => {
                let av = self.eval(&args[0], focus, locals, None);
                let fname = av
                    .first()
                    .map(|x| self.item_to_string(x))
                    .unwrap_or_default();
                let base = fname.rsplit('/').next().unwrap_or(&fname);
                if let Some(&(doc_id, ref edoc)) = self.ext_docs.get(base) {
                    if !edoc.tape.is_empty() {
                        return vec![XItem::Node {
                            doc_id,
                            node: ItemNode::DocRoot,
                        }];
                    }
                }
                Vec::new()
            }
            _ => {
                self.evaluation_error(format!("Unsupported XPath function {name}"));
                vec![]
            }
        }
    }
}

impl NameTest {
    pub fn display_name(&self) -> Option<&str> {
        match self {
            NameTest::LocalOnly(_, s) | NameTest::QName(_, _, s) => Some(s.as_str()),
            _ => None,
        }
    }
}

impl CmpOp {
    fn symbol(self) -> &'static str {
        match self {
            CmpOp::GenEq | CmpOp::ValEq => "==",
            CmpOp::GenNe | CmpOp::ValNe => "!=",
            CmpOp::GenLt | CmpOp::ValLt => "<",
            CmpOp::GenLe | CmpOp::ValLe => "<=",
            CmpOp::GenGt | CmpOp::ValGt => ">",
            CmpOp::GenGe | CmpOp::ValGe => ">=",
        }
    }
}

fn format_simple_missing_path(expr: &VmExpr) -> Option<String> {
    match expr {
        VmExpr::AxisStep {
            axis: Axis::Child,
            test,
        } => test.display_name().map(|s| s.to_string()),
        VmExpr::AxisStep {
            axis: Axis::Attribute,
            test,
        } => test.display_name().map(|s| format!("@{}", s)),
        VmExpr::MapSlash { left, right } => {
            let l = format_simple_missing_path(left)?;
            let r = format_simple_missing_path(right)?;
            Some(format!("{}/{}", l, r))
        }
        _ => None,
    }
}

fn dedup_sort_nodes(items: &mut Vec<XItem>) {
    items.sort_by_key(|it| match *it {
        XItem::Node { doc_id, node } => (doc_id, node),
        _ => (u16::MAX, ItemNode::Elem(u32::MAX)),
    });
    items.dedup_by(|a, b| match (&*a, &*b) {
        (
            XItem::Node {
                doc_id: d1,
                node: n1,
            },
            XItem::Node {
                doc_id: d2,
                node: n2,
            },
        ) => *d1 == *d2 && *n1 == *n2,
        _ => false,
    });
}

fn format_xpath_num(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let s = format!("{:.6}", n);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

// ============================================================================
// XPath 2.0 -> VmExpr Compiler (Build-Time Transpiler)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Str(String),
    Num(String),
    Var(String),
    Name(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    Slash,
    SlashSlash,
    Dot,
    DotDot,
    At,
    Comma,
    Pipe,
    PipePipe,
    Bang,
    FatArrow,
    ColonEq,
    Star,
    Plus,
    Minus,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    ColonColon,
}

fn lex_xpath(src: &str) -> Result<Vec<Tok>, String> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::with_capacity(32);

    while i < n {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // XPath 2.0 nested comments `(: ... :)`
        if b == b'(' && i + 1 < n && bytes[i + 1] == b':' {
            let mut depth = 1usize;
            i += 2;
            while i + 1 < n && depth > 0 {
                if bytes[i] == b'(' && bytes[i + 1] == b':' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b':' && bytes[i + 1] == b')' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth != 0 {
                return Err("Unclosed XPath comment".into());
            }
            continue;
        }

        match b {
            b'\'' | b'"' => {
                let q = b;
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < n {
                    if bytes[i] == q {
                        if i + 1 < n && bytes[i + 1] == q {
                            s.push(q as char);
                            i += 2;
                            continue;
                        }
                        i += 1;
                        closed = true;
                        break;
                    }
                    let ch = src[i..].chars().next().unwrap();
                    s.push(ch);
                    i += ch.len_utf8();
                }
                if !closed {
                    return Err("Unclosed XPath string literal".into());
                }
                out.push(Tok::Str(s));
            }
            b'$' => {
                i += 1;
                let start = i;
                while i < n && is_qname_char(bytes[i]) {
                    i += 1;
                }
                let raw_v = &src[start..i];
                let local_v = raw_v.split(':').next_back().unwrap_or(raw_v);
                out.push(Tok::Var(local_v.to_string()));
            }
            b'(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            b')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            b'[' => {
                out.push(Tok::LBracket);
                i += 1;
            }
            b']' => {
                out.push(Tok::RBracket);
                i += 1;
            }
            b',' => {
                out.push(Tok::Comma);
                i += 1;
            }
            b'|' => {
                if i + 1 < n && bytes[i + 1] == b'|' {
                    out.push(Tok::PipePipe);
                    i += 2;
                } else {
                    out.push(Tok::Pipe);
                    i += 1;
                }
            }
            b':' if i + 1 < n && bytes[i + 1] == b'=' => {
                out.push(Tok::ColonEq);
                i += 2;
            }
            b'@' => {
                out.push(Tok::At);
                i += 1;
            }
            b'+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            b'-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            b'*' => {
                // Check `*:LocalName` wildcard!
                if i + 2 < n && bytes[i + 1] == b':' && is_qname_start(bytes[i + 2]) {
                    i += 2;
                    let start = i;
                    while i < n && is_ncname_char(bytes[i]) {
                        i += 1;
                    }
                    out.push(Tok::Name(format!("*:{}", &src[start..i])));
                } else {
                    out.push(Tok::Star);
                    i += 1;
                }
            }
            b'/' => {
                if i + 1 < n && bytes[i + 1] == b'/' {
                    out.push(Tok::SlashSlash);
                    i += 2;
                } else {
                    out.push(Tok::Slash);
                    i += 1;
                }
            }
            b'.' => {
                if i + 1 < n && bytes[i + 1] == b'.' {
                    out.push(Tok::DotDot);
                    i += 2;
                } else if i + 1 < n && bytes[i + 1].is_ascii_digit() {
                    let start = i;
                    i += 1;
                    while i < n && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    out.push(Tok::Num(src[start..i].to_string()));
                } else {
                    out.push(Tok::Dot);
                    i += 1;
                }
            }
            b'=' => {
                if i + 1 < n && bytes[i + 1] == b'>' {
                    out.push(Tok::FatArrow);
                    i += 2;
                } else {
                    out.push(Tok::Eq);
                    i += 1;
                }
            }
            b'!' => {
                if i + 1 < n && bytes[i + 1] == b'=' {
                    out.push(Tok::Ne);
                    i += 2;
                } else {
                    out.push(Tok::Bang);
                    i += 1;
                }
            }
            b'<' => {
                if i + 1 < n && bytes[i + 1] == b'=' {
                    out.push(Tok::Le);
                    i += 2;
                } else {
                    out.push(Tok::Lt);
                    i += 1;
                }
            }
            b'>' => {
                if i + 1 < n && bytes[i + 1] == b'=' {
                    out.push(Tok::Ge);
                    i += 2;
                } else {
                    out.push(Tok::Gt);
                    i += 1;
                }
            }
            d if d.is_ascii_digit() => {
                let start = i;
                while i < n && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i < n && bytes[i] == b'.' {
                    i += 1;
                    while i < n && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                if i < n && (bytes[i] == b'e' || bytes[i] == b'E') {
                    i += 1;
                    if i < n && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    while i < n && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                out.push(Tok::Num(src[start..i].to_string()));
            }
            c if is_qname_start(c) => {
                let start = i;
                while i < n && is_ncname_char(bytes[i]) {
                    i += 1;
                }
                if i + 1 < n && bytes[i] == b':' && bytes[i + 1] == b':' {
                    let axis_name = src[start..i].to_string();
                    out.push(Tok::Name(axis_name));
                    out.push(Tok::ColonColon);
                    i += 2;
                } else if i + 1 < n && bytes[i] == b':' && bytes[i + 1] == b'*' {
                    let pfx_wild = format!("{}:*", &src[start..i]);
                    out.push(Tok::Name(pfx_wild));
                    i += 2;
                } else if i + 1 < n && bytes[i] == b':' && is_qname_start(bytes[i + 1]) {
                    i += 1;
                    while i < n && is_ncname_char(bytes[i]) {
                        i += 1;
                    }
                    out.push(Tok::Name(src[start..i].to_string()));
                } else {
                    out.push(Tok::Name(src[start..i].to_string()));
                }
            }
            _ => {
                return Err(format!("Unsupported XPath token at byte {i}: {src}"));
            }
        }
    }
    Ok(out)
}

#[inline]
fn is_qname_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

#[inline]
fn is_ncname_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') || b >= 0x80
}

#[inline]
fn is_qname_char(b: u8) -> bool {
    is_ncname_char(b) || b == b':'
}

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    ns_map: &'a HashMap<String, u64>,
}

pub fn compile_xpath_to_vm_expr(
    src: &str,
    ns_map: &HashMap<String, u64>,
) -> Result<VmExpr, String> {
    let expr = parse_xpath(src, ns_map)?;
    crate::analysis::link(&expr, &HashMap::new())?;
    Ok(expr)
}

pub(crate) fn parse_xpath(src: &str, ns_map: &HashMap<String, u64>) -> Result<VmExpr, String> {
    let toks = lex_xpath(src)?;
    if toks.is_empty() {
        return Err("Empty XPath expression".into());
    }
    let mut p = Parser {
        toks,
        pos: 0,
        ns_map,
    };
    let e = p.parse_expr()?;
    if let Some(t) = p.peek() {
        return Err(format!("Unexpected trailing token {t:?} in {src}"));
    }
    Ok(e)
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn peek_n(&self, offset: usize) -> Option<&Tok> {
        self.toks.get(self.pos + offset)
    }

    fn next(&mut self) -> Option<Tok> {
        if self.pos < self.toks.len() {
            let t = self.toks[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if let Some(Tok::Name(s)) = self.peek() {
            // Only treat as binary/control keyword if NOT immediately followed by `(` when `if`/`for` excluded
            if s == kw {
                self.pos += 1;
                return true;
            }
        }
        false
    }

    fn is_kw_op(&self, kw: &str) -> bool {
        if let Some(Tok::Name(s)) = self.peek() {
            if s == kw {
                // Ensure it's not a child element step like `or` followed by nothing? In XPath 2.0 binary position, `or`, `and`, `div`, `mod`, `to`, `eq` are always operators!
                return true;
            }
        }
        false
    }

    fn parse_expr(&mut self) -> Result<VmExpr, String> {
        let first = self.parse_single()?;
        if self.peek() == Some(&Tok::Comma) {
            let mut items = vec![first];
            while self.peek() == Some(&Tok::Comma) {
                self.pos += 1;
                items.push(self.parse_single()?);
            }
            Ok(VmExpr::Seq(items))
        } else {
            Ok(first)
        }
    }

    fn parse_single(&mut self) -> Result<VmExpr, String> {
        // `if (...) then ... else ...`
        if matches!(self.peek(), Some(Tok::Name(s)) if s == "if")
            && self.peek_n(1) == Some(&Tok::LParen)
        {
            self.pos += 2; // skip `if (`
            let cond = self.parse_expr()?;
            if self.peek() == Some(&Tok::RParen) {
                self.pos += 1;
            } else {
                return Err("Missing XPath closing delimiter".into());
            }
            if !self.eat_kw("then") {
                return Err("Expected XPath keyword then".into());
            }
            let then_br = self.parse_single()?;
            if !self.eat_kw("else") {
                return Err("Expected XPath keyword else".into());
            }
            let else_br = self.parse_single()?;
            return Ok(VmExpr::IfThenElse {
                cond: Box::new(cond),
                then_br: Box::new(then_br),
                else_br: Box::new(else_br),
            });
        }

        // `let $v := E1 [, $v2 := E2] return Body` (XPath 3.0)
        if matches!(self.peek(), Some(Tok::Name(s)) if s == "let")
            && matches!(self.peek_n(1), Some(Tok::Var(_)))
        {
            self.pos += 1;
            let mut bindings = Vec::new();
            loop {
                let Some(Tok::Var(v)) = self.next() else {
                    return Err("Expected variable name after let".into());
                };
                if self.peek() != Some(&Tok::ColonEq) {
                    return Err("Expected XPath ':=' in let binding".into());
                }
                self.pos += 1;
                let val = self.parse_single()?;
                bindings.push((v, val));
                if self.peek() == Some(&Tok::Comma) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if !self.eat_kw("return") {
                return Err("Expected XPath keyword return".into());
            }
            let mut body = self.parse_single()?;
            for (v, val) in bindings.into_iter().rev() {
                body = VmExpr::LetExpr {
                    var: v,
                    value: Box::new(val),
                    body: Box::new(body),
                };
            }
            return Ok(body);
        }

        // `for $v in E1 [, $v2 in E2] return Body`
        if matches!(self.peek(), Some(Tok::Name(s)) if s == "for")
            && matches!(self.peek_n(1), Some(Tok::Var(_)))
        {
            self.pos += 1;
            let mut bindings = Vec::new();
            loop {
                let Some(Tok::Var(v)) = self.next() else {
                    break;
                };
                if !self.eat_kw("in") {
                    return Err("Expected XPath keyword in".into());
                }
                let dom = self.parse_single()?;
                bindings.push((v, dom));
                if self.peek() == Some(&Tok::Comma) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if !self.eat_kw("return") {
                return Err("Expected XPath keyword return".into());
            }
            let mut body = self.parse_single()?;
            for (v, dom) in bindings.into_iter().rev() {
                body = VmExpr::ForExpr {
                    var: v,
                    domain: Box::new(dom),
                    body: Box::new(body),
                };
            }
            return Ok(body);
        }

        // `some / every $v in E1 satisfies Body`
        if matches!(self.peek(), Some(Tok::Name(s)) if s == "some" || s == "every")
            && matches!(self.peek_n(1), Some(Tok::Var(_)))
        {
            let is_every = matches!(self.next(), Some(Tok::Name(s)) if s == "every");
            let mut bindings = Vec::new();
            loop {
                let Some(Tok::Var(v)) = self.next() else {
                    break;
                };
                if !self.eat_kw("in") {
                    return Err("Expected XPath keyword in".into());
                }
                let dom = self.parse_single()?;
                bindings.push((v, dom));
                if self.peek() == Some(&Tok::Comma) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if !self.eat_kw("satisfies") {
                return Err("Expected XPath keyword satisfies".into());
            }
            let mut body = self.parse_single()?;
            for (v, dom) in bindings.into_iter().rev() {
                body = VmExpr::Quantified {
                    is_every,
                    var: v,
                    domain: Box::new(dom),
                    body: Box::new(body),
                };
            }
            return Ok(body);
        }

        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<VmExpr, String> {
        let mut left = self.parse_and()?;
        while self.is_kw_op("or") {
            self.pos += 1;
            let right = self.parse_and()?;
            left = VmExpr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<VmExpr, String> {
        let mut left = self.parse_cmp()?;
        while self.is_kw_op("and") {
            self.pos += 1;
            let right = self.parse_cmp()?;
            left = VmExpr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<VmExpr, String> {
        let left = self.parse_concat()?;
        if self.is_kw_op("is") {
            self.pos += 1;
            return Ok(VmExpr::NodeIs(
                Box::new(left),
                Box::new(self.parse_concat()?),
            ));
        }
        let op = match self.peek() {
            Some(Tok::Eq) => Some(CmpOp::GenEq),
            Some(Tok::Ne) => Some(CmpOp::GenNe),
            Some(Tok::Lt) => Some(CmpOp::GenLt),
            Some(Tok::Le) => Some(CmpOp::GenLe),
            Some(Tok::Gt) => Some(CmpOp::GenGt),
            Some(Tok::Ge) => Some(CmpOp::GenGe),
            Some(Tok::Name(s)) => match s.as_str() {
                "eq" => Some(CmpOp::ValEq),
                "ne" => Some(CmpOp::ValNe),
                "lt" => Some(CmpOp::ValLt),
                "le" => Some(CmpOp::ValLe),
                "gt" => Some(CmpOp::ValGt),
                "ge" => Some(CmpOp::ValGe),
                _ => None,
            },
            _ => None,
        };
        if let Some(cop) = op {
            self.pos += 1;
            let right = self.parse_concat()?;
            Ok(VmExpr::Cmp {
                op: cop,
                left: Box::new(left),
                right: Box::new(right),
            })
        } else {
            Ok(left)
        }
    }

    fn parse_concat(&mut self) -> Result<VmExpr, String> {
        let first = self.parse_range()?;
        if self.peek() != Some(&Tok::PipePipe) {
            return Ok(first);
        }
        let mut args = vec![first];
        while self.peek() == Some(&Tok::PipePipe) {
            self.pos += 1;
            args.push(self.parse_range()?);
        }
        Ok(VmExpr::FuncCall {
            name: String::from("concat"),
            args,
        })
    }

    fn parse_range(&mut self) -> Result<VmExpr, String> {
        let left = self.parse_add()?;
        if self.is_kw_op("to") {
            self.pos += 1;
            let right = self.parse_add()?;
            Ok(VmExpr::Range(Box::new(left), Box::new(right)))
        } else {
            Ok(left)
        }
    }

    fn parse_add(&mut self) -> Result<VmExpr, String> {
        let mut left = self.parse_mul()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.pos += 1;
                    let r = self.parse_mul()?;
                    left = VmExpr::Arith {
                        op: ArithOp::Add,
                        left: Box::new(left),
                        right: Box::new(r),
                    };
                }
                Some(Tok::Minus) => {
                    self.pos += 1;
                    let r = self.parse_mul()?;
                    left = VmExpr::Arith {
                        op: ArithOp::Sub,
                        left: Box::new(left),
                        right: Box::new(r),
                    };
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<VmExpr, String> {
        let mut left = self.parse_union()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => Some(ArithOp::Mul),
                Some(Tok::Name(s)) if s == "div" => Some(ArithOp::Div),
                Some(Tok::Name(s)) if s == "idiv" => Some(ArithOp::IDiv),
                Some(Tok::Name(s)) if s == "mod" => Some(ArithOp::Mod),
                _ => None,
            };
            if let Some(aop) = op {
                self.pos += 1;
                let r = self.parse_union()?;
                left = VmExpr::Arith {
                    op: aop,
                    left: Box::new(left),
                    right: Box::new(r),
                };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_union(&mut self) -> Result<VmExpr, String> {
        let mut left = self.parse_cast()?;
        while self.peek() == Some(&Tok::Pipe) || self.is_kw_op("union") {
            self.pos += 1;
            let r = self.parse_cast()?;
            left = VmExpr::Union(Box::new(left), Box::new(r));
        }
        Ok(left)
    }

    fn parse_cast(&mut self) -> Result<VmExpr, String> {
        let mut expr = self.parse_arrow()?;
        loop {
            if self.is_kw_op("castable")
                && matches!(self.peek_n(1), Some(Tok::Name(s)) if s == "as")
            {
                self.pos += 2;
                let target = self.parse_type_name()?;
                if self.peek() == Some(&Tok::Name("?".into())) {
                    self.pos += 1;
                }
                expr = VmExpr::Castable {
                    expr: Box::new(expr),
                    target,
                };
            } else if self.is_kw_op("cast")
                && matches!(self.peek_n(1), Some(Tok::Name(s)) if s == "as")
            {
                self.pos += 2;
                let target = self.parse_type_name()?;
                expr = VmExpr::Cast {
                    expr: Box::new(expr),
                    target,
                };
            } else if self.is_kw_op("instance")
                && matches!(self.peek_n(1), Some(Tok::Name(s)) if s == "of")
            {
                self.pos += 2;
                let target = self.parse_type_name()?;
                expr = VmExpr::Castable {
                    expr: Box::new(expr),
                    target,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_type_name(&mut self) -> Result<CastTarget, String> {
        let tname = match self.next() {
            Some(Tok::Name(s)) => s,
            _ => String::from("string"),
        };
        let local = tname.split(':').next_back().unwrap_or(&tname);
        Ok(match local {
            "decimal" => CastTarget::Decimal,
            "integer" | "int" | "long" => CastTarget::Integer,
            "double" | "float" => CastTarget::Double,
            "boolean" => CastTarget::Boolean,
            "date" => CastTarget::Date,
            "time" => CastTarget::Time,
            "string" => CastTarget::String,
            _ => return Err(format!("Unsupported cast target {tname}")),
        })
    }

    fn parse_arrow(&mut self) -> Result<VmExpr, String> {
        let mut expr = self.parse_unary()?;
        while self.peek() == Some(&Tok::FatArrow) {
            self.pos += 1;
            let Some(Tok::Name(name)) = self.next() else {
                return Err("Expected function name after XPath '=>'".into());
            };
            if self.peek() != Some(&Tok::LParen) {
                return Err(format!("Expected '(' after arrow target {name}"));
            }
            self.pos += 1;
            let mut args = vec![expr];
            if self.peek() != Some(&Tok::RParen) {
                loop {
                    args.push(self.parse_single()?);
                    if self.peek() == Some(&Tok::Comma) {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
            }
            if self.peek() != Some(&Tok::RParen) {
                return Err("Missing ')' in XPath arrow call".into());
            }
            self.pos += 1;
            expr = VmExpr::FuncCall { name, args };
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<VmExpr, String> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.pos += 1;
                Ok(VmExpr::UnaryNeg(Box::new(self.parse_unary()?)))
            }
            Some(Tok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_simple_map(),
        }
    }

    fn parse_simple_map(&mut self) -> Result<VmExpr, String> {
        let mut cur = self.parse_path()?;
        while self.peek() == Some(&Tok::Bang) {
            self.pos += 1;
            let rhs = self.parse_path()?;
            cur = VmExpr::SimpleMap {
                left: Box::new(cur),
                right: Box::new(rhs),
            };
        }
        Ok(cur)
    }

    fn parse_path(&mut self) -> Result<VmExpr, String> {
        let mut cur = match self.peek() {
            Some(Tok::Slash) => {
                self.pos += 1;
                if self.can_start_step() {
                    let first_step = self.parse_step()?;
                    VmExpr::MapSlash {
                        left: Box::new(VmExpr::Root),
                        right: Box::new(first_step),
                    }
                } else {
                    VmExpr::Root
                }
            }
            Some(Tok::SlashSlash) => {
                self.pos += 1;
                let step = self.parse_step()?;
                VmExpr::MapSlash {
                    left: Box::new(VmExpr::MapSlash {
                        left: Box::new(VmExpr::Root),
                        right: Box::new(VmExpr::AxisStep {
                            axis: Axis::DescendantOrSelf,
                            test: NameTest::Node,
                        }),
                    }),
                    right: Box::new(step),
                }
            }
            _ => self.parse_step()?,
        };

        loop {
            match self.peek() {
                Some(Tok::Slash) => {
                    self.pos += 1;
                    let rhs = self.parse_step()?;
                    cur = VmExpr::MapSlash {
                        left: Box::new(cur),
                        right: Box::new(rhs),
                    };
                }
                Some(Tok::SlashSlash) => {
                    self.pos += 1;
                    let rhs = self.parse_step()?;
                    let desc = VmExpr::MapSlash {
                        left: Box::new(cur),
                        right: Box::new(VmExpr::AxisStep {
                            axis: Axis::DescendantOrSelf,
                            test: NameTest::Node,
                        }),
                    };
                    cur = VmExpr::MapSlash {
                        left: Box::new(desc),
                        right: Box::new(rhs),
                    };
                }
                _ => break,
            }
        }
        Ok(cur)
    }

    fn can_start_step(&self) -> bool {
        matches!(
            self.peek(),
            Some(
                Tok::Name(_)
                    | Tok::Star
                    | Tok::At
                    | Tok::Dot
                    | Tok::DotDot
                    | Tok::LParen
                    | Tok::Var(_)
                    | Tok::Str(_)
                    | Tok::Num(_)
            )
        )
    }

    fn parse_step(&mut self) -> Result<VmExpr, String> {
        let base = match self.peek().cloned() {
            Some(Tok::Dot) => {
                self.pos += 1;
                VmExpr::ContextItem
            }
            Some(Tok::DotDot) => {
                self.pos += 1;
                VmExpr::AxisStep {
                    axis: Axis::Parent,
                    test: NameTest::Node,
                }
            }
            Some(Tok::At) => {
                self.pos += 1;
                let nt = self.parse_nametest(true)?;
                VmExpr::AxisStep {
                    axis: Axis::Attribute,
                    test: nt,
                }
            }
            Some(Tok::Star) => {
                self.pos += 1;
                VmExpr::AxisStep {
                    axis: Axis::Child,
                    test: NameTest::Any,
                }
            }
            Some(Tok::Str(s)) => {
                self.pos += 1;
                VmExpr::LiteralStr(s)
            }
            Some(Tok::Num(ns)) => {
                self.pos += 1;
                if let Some(d) = VmDecimal::parse_str(&ns) {
                    VmExpr::LiteralDec(d)
                } else {
                    VmExpr::LiteralNum(ns.parse::<f64>().unwrap_or(0.0))
                }
            }
            Some(Tok::Var(v)) => {
                self.pos += 1;
                VmExpr::Var(v)
            }
            Some(Tok::LParen) => {
                self.pos += 1;
                if self.peek() == Some(&Tok::RParen) {
                    self.pos += 1;
                    VmExpr::EmptySeq
                } else {
                    let inner = self.parse_expr()?;
                    if self.peek() == Some(&Tok::RParen) {
                        self.pos += 1;
                    } else {
                        return Err("Missing XPath closing delimiter".into());
                    }
                    inner
                }
            }
            Some(Tok::Name(name)) => {
                if self.peek_n(1) == Some(&Tok::ColonColon) {
                    self.pos += 2;
                    let axis = match name.as_str() {
                        "child" => Axis::Child,
                        "descendant" => Axis::Descendant,
                        "descendant-or-self" => Axis::DescendantOrSelf,
                        "self" => Axis::SelfAxis,
                        "parent" => Axis::Parent,
                        "ancestor" => Axis::Ancestor,
                        "ancestor-or-self" => Axis::AncestorOrSelf,
                        "following-sibling" => Axis::FollowingSibling,
                        "preceding" => Axis::Preceding,
                        "following" => Axis::Following,
                        "preceding-sibling" => Axis::PrecedingSibling,
                        "attribute" => Axis::Attribute,
                        _ => return Err(format!("XPST0010: unsupported XPath axis {name}")),
                    };
                    let nt = self.parse_nametest(axis == Axis::Attribute)?;
                    VmExpr::AxisStep { axis, test: nt }
                } else if self.peek_n(1) == Some(&Tok::LParen) {
                    self.pos += 2; // consume `name (`
                    if matches!(name.as_str(), "text" | "node" | "element")
                        && self.peek() == Some(&Tok::RParen)
                    {
                        self.pos += 1;
                        let nt = if name == "text" {
                            NameTest::Text
                        } else {
                            NameTest::Node
                        };
                        VmExpr::AxisStep {
                            axis: Axis::Child,
                            test: nt,
                        }
                    } else {
                        let mut args = Vec::new();
                        if self.peek() != Some(&Tok::RParen) {
                            loop {
                                args.push(self.parse_single()?);
                                if self.peek() == Some(&Tok::Comma) {
                                    self.pos += 1;
                                } else {
                                    break;
                                }
                            }
                        }
                        if self.peek() == Some(&Tok::RParen) {
                            self.pos += 1;
                        } else {
                            return Err("Missing XPath closing delimiter".into());
                        }
                        VmExpr::FuncCall { name, args }
                    }
                } else {
                    let nt = self.parse_nametest(false)?;
                    VmExpr::AxisStep {
                        axis: Axis::Child,
                        test: nt,
                    }
                }
            }
            other => return Err(format!("Unexpected XPath token: {:?}", other)),
        };

        // Trailing predicates `[p1][p2]`
        if self.peek() == Some(&Tok::LBracket) {
            let mut preds = Vec::new();
            while self.peek() == Some(&Tok::LBracket) {
                self.pos += 1;
                let p = self.parse_expr()?;
                if self.peek() == Some(&Tok::RBracket) {
                    self.pos += 1;
                } else {
                    return Err("Missing XPath closing delimiter".into());
                }
                preds.push(p);
            }
            Ok(VmExpr::Filter {
                base: Box::new(base),
                predicates: preds,
            })
        } else {
            Ok(base)
        }
    }

    fn parse_nametest(&mut self, is_attr: bool) -> Result<NameTest, String> {
        match self.next() {
            Some(Tok::Star) => Ok(NameTest::Any),
            Some(Tok::Name(s)) => {
                if (s == "text" || s == "node") && self.peek() == Some(&Tok::LParen) {
                    self.pos += 1;
                    if self.peek() == Some(&Tok::RParen) {
                        self.pos += 1;
                    } else {
                        return Err("Missing XPath closing delimiter".into());
                    }
                    return Ok(if s == "text" {
                        NameTest::Text
                    } else {
                        NameTest::Node
                    });
                }
                if let Some(local) = s.strip_prefix("*:") {
                    return Ok(NameTest::LocalOnly(
                        fnv1a_64(local.as_bytes()),
                        local.to_string(),
                    ));
                }
                if let Some(pfx) = s.strip_suffix(":*") {
                    let nh = self.ns_map.get(pfx).copied().unwrap_or(0);
                    return Ok(NameTest::NsWildcard(nh));
                }
                if let Some((pfx, local)) = s.split_once(':') {
                    let nh = self.ns_map.get(pfx).copied();
                    Ok(NameTest::QName(nh, fnv1a_64(local.as_bytes()), s))
                } else if is_attr {
                    Ok(NameTest::LocalOnly(fnv1a_64(s.as_bytes()), s))
                } else {
                    Ok(NameTest::QName(None, fnv1a_64(s.as_bytes()), s))
                }
            }
            other => Err(format!("Expected XML NameTest, got {:?}", other)),
        }
    }
}

fn xml_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

#[test]
fn form_feed_is_not_xml_space() {
    assert!(!xml_space('\u{c}'));
    assert!(!xml_space('\u{a0}'));
    assert!(" \t\r\n".chars().all(xml_space));
}
