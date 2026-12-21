// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! ValMatik v5.0.0 — 16-Byte Aligned Register/Stack Bytecode VM (`cpu.rs`).
//!
//! Lowers XPath 2.0 / Schematron `<assert>` and `<report>` expressions into a
//! flat 16-byte instruction stream (`4` instructions per 64-byte L1 cache line)
//! supporting:
//!   - O(1) `TagBucketIndex` `//tag` lookups, relative paths, `..`, `.`, `text()`,
//!     `|` unions, and iterative non-positional `[predicate]` filter loops
//!   - Existential & value string comparisons, `normalize-space`, `upper-case`,
//!     `lower-case`, `substring-after`, `substring-before`, `substring`, `concat`,
//!     `translate`, `contains`, `starts-with`, `ends-with`, `string-length`, and
//!     pre-compiled zero-ReDoS Thompson NFA `matches()`
//!   - Exact 128-bit Base-10 `VmDecimal` monetary arithmetic (`+`, `-`, `*`, `div`,
//!     `idiv`, `mod`), `xs:decimal`, `xs:integer`, `sum`, `count`, `round`,
//!     `round-half-to-even`, `floor`, `ceiling`, `abs`, `u:round`, `u:slack`,
//!     `castable as`, `if-then-else`, and `<let>` `$var` bindings.
//!
//! When a dynamic corner case requires `EvalEnv` (such as `StrictXPath20` IEEE-754
//! float mode on decimal arithmetic, external `document()` nodes in variables,
//! `NaN` string-to-decimal parse fallback, or `XPTY0004` diagnostics), `run`
//! returns `None` so `schematron.rs` delegates seamlessly to `EvalEnv` with zero
//! semantic drift.

use std::collections::HashMap;
use std::sync::Arc;

use crate::vm_expr::{
    ArithOp, Axis, CastTarget, CmpOp, ItemNode, NameTest, NumericMode, VmExpr as E, XItem,
};
use valmatik_tape::simd_indexer::TagBucketIndex;
use valmatik_tape::decimal::VmDecimal;
use valmatik_tape::hash::{
    pint_currency_decimals, verify_australian_abn, verify_belgian_0208, verify_gs1_gln,
    verify_iso13616_iban, verify_italian_piva, verify_norwegian_mod11,
};
use valmatik_tape::tape::{DocumentTape, NO_NODE};
use valmatik_xsd::xsd_regex::CompiledRegex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Op {
    Constant = 0,
    Invert,
    IfTrue,
    IfFalse,
    Jump,
    VarEbv,
    BindStart,
    BindNext,
    // Node-set navigation (`scratch.current`)
    Reset,
    Root,
    Bucket,
    VarNodes,
    PushNodes,
    SwapNodes,
    CodeMember,
    UnionNodes,
    SortDedup,
    Child,
    Attr,
    SelfStep,
    Parent,
    Descendant,
    Ancestor,
    FilterStart,
    FilterNext,
    // Direct node-set predicates
    Exists,
    TextNonEmpty,
    CountImm,
    NodeBoolCmp,
    CastablePath,
    CastableString,
    DateCmp,
    PickNode,
    PushFocus,
    PopFocus,
    Number,
    IsNan,
    CountDistinct,
    StrRemoveDots,
    RegexVar,
    // String stack (`scratch.str_pool` + `scratch.str_marks`)
    StrSeqFromPath,
    StrSeqFromVar,
    StrSeqSingletonStart,
    StrMapLoopStart,
    StrMapLoopNext,
    StrLit,
    StrFromPathFirst,
    StrFromVarFirst,
    StrTransform,
    StrSubAfter,
    StrSubBefore,
    StrSubSlice,
    StrConcat,
    StrTranslate,
    StrSeqCmp,
    StrPred2,
    StrRegexMatch,
    StrStatutory,
    // Exact 128-bit `VmDecimal` stack (`scratch.dec_stack`)
    DecLit,
    DecFromPathFirst,
    DecFromVar,
    DecCountNodes,
    DecSumNodes,
    DecSumLoopStart,
    DecSumLoopNext,
    DecStrLen,
    DecUnary,
    DecRoundPrec,
    DecURound,
    DecArith,
    DecCmp,
    DecSeqCmpPath,
    DecSeqCmpVar,
    DecUSlack,
    DecEbv,
    StrSingleNonEmpty,
    PathCmpLit,
    NormCmpLit,
    ContainsPaddedNorm,
}

#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
struct Insn {
    op: Op,
    aux: u8,
    flags: u16,
    operand: u32,
    hash: u64,
}
const _: () = assert!(std::mem::size_of::<Insn>() == 16);

// NameTest encoding in `aux`
const NT_QNAME: u8 = 0;
const NT_ANY: u8 = 1;
const NT_TEXT: u8 = 2;
const NT_NS: u8 = 3;
const NT_NODE: u8 = 4;

// String unary transforms (`Op::StrTransform` in `aux`)
const ST_NORM_SPACE: u8 = 0;
const ST_UPPER: u8 = 1;
const ST_LOWER: u8 = 2;

// String binary predicates (`Op::StrPred2` in `aux`)
const SP_CONTAINS: u8 = 0;
const SP_STARTS_WITH: u8 = 1;
const SP_ENDS_WITH: u8 = 2;

// Statutory checks (`Op::StrStatutory` in `aux`)
const SC_GLN: u8 = 0;
const SC_ABN: u8 = 1;
const SC_MOD11: u8 = 2;
const SC_MOD97_0208: u8 = 3;
const SC_IBAN: u8 = 4;
const SC_PIVA: u8 = 5;
const SC_PIVA_SE_IT: u8 = 6;
const SC_CODICE_IPA: u8 = 7;
const SC_CF: u8 = 8;
const SC_CF16: u8 = 9;
const SC_ALLOWED_DEC_STR: u8 = 10;
const SC_ALLOWED_DEC_IMM: u8 = 11;
const SC_ORGNR: u8 = 12;

// Decimal unary transforms (`Op::DecUnary` in `aux`)
const DU_NEG: u8 = 0;
const DU_ABS: u8 = 1;
const DU_ROUND: u8 = 2;
const DU_FLOOR: u8 = 3;
const DU_CEIL: u8 = 4;
const DU_TRUNC_INT: u8 = 5;

#[derive(Clone, Debug, Default)]
pub(crate) struct Program {
    code: Vec<Insn>,
    namespaces: Vec<u64>,
    strings: Vec<String>,
    decimals: Vec<VmDecimal>,
    vars: Vec<String>,
    regexes: Vec<Arc<CompiledRegex>>,
    requires_strict_interpreter: bool,
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Binding {
    Some,
    Every,
    Sum,
    Strings,
}

#[derive(Clone, Copy, Debug)]
struct LoopState {
    cand_start: usize,
    cand_end: usize,
    cursor: usize,
    out_start: usize,
    str_mark: usize,
    acc: VmDecimal,
}

#[derive(Default)]
pub(crate) struct Scratch {
    current: Vec<ItemNode>,
    next: Vec<ItemNode>,
    saved_nodes: Vec<ItemNode>,
    node_marks: Vec<usize>,
    ctx_stack: Vec<ItemNode>,
    loops: Vec<LoopState>,
    // Interned variable slot and its singleton. Unlike a path loop, a binding
    // does not change the focus of the body.
    bindings: Vec<(u32, XItem)>,
    dec_stack: Vec<Option<VmDecimal>>,
    str_pool: Vec<String>,
    str_marks: Vec<usize>,
}

pub(crate) fn expr_calls_user_func<V>(e: &E, user_funcs: &HashMap<String, V>) -> bool {
    if user_funcs.is_empty() {
        return false;
    }
    fn walk<V>(e: &E, uf: &HashMap<String, V>) -> bool {
        match e {
            E::EmptySeq
            | E::ContextItem
            | E::Root
            | E::LiteralDec(_)
            | E::LiteralNum(_)
            | E::LiteralStr(_)
            | E::Var(_)
            | E::AxisStep { .. } => false,
            E::Seq(items) => items.iter().any(|x| walk(x, uf)),
            E::Range(a, b)
            | E::MapSlash { left: a, right: b }
            | E::SimpleMap { left: a, right: b }
            | E::NodeIs(a, b)
            | E::Union(a, b)
            | E::Arith { left: a, right: b, .. }
            | E::Cmp { left: a, right: b, .. }
            | E::And(a, b)
            | E::Or(a, b) => walk(a, uf) || walk(b, uf),
            E::UnaryNeg(x) | E::Castable { expr: x, .. } | E::Cast { expr: x, .. } => walk(x, uf),
            E::Filter { base, predicates } => {
                walk(base, uf) || predicates.iter().any(|p| walk(p, uf))
            }
            E::IfThenElse {
                cond,
                then_br,
                else_br,
            } => walk(cond, uf) || walk(then_br, uf) || walk(else_br, uf),
            E::ForExpr { domain, body, .. }
            | E::Quantified { domain, body, .. }
            | E::LetExpr {
                value: domain,
                body,
                ..
            } => {
                walk(domain, uf) || walk(body, uf)
            }
            E::FuncCall { name, args } => {
                let intercepted_before_uf = match name.strip_prefix("u:") {
                    Some(l) => matches!(
                        l,
                        "slack"
                            | "gln"
                            | "abn"
                            | "mod11"
                            | "mod97-0208"
                            | "iban"
                            | "checkSEOrgnr"
                            | "checkPIVA"
                            | "checkPIVAseIT"
                            | "checkCodiceIPA"
                            | "checkCF"
                            | "checkCF16"
                            | "currencyDecimals"
                            | "currencyScale"
                            | "round"
                            | "hasAllowedDecimals"
                    ),
                    None => false,
                };
                (!intercepted_before_uf && uf.contains_key(name))
                    || args.iter().any(|a| walk(a, uf))
            }
        }
    }
    walk(e, user_funcs)
}

#[inline]
fn has_positional_predicate(e: &E) -> bool {
    match e {
        E::Filter { base, predicates } => {
            predicates.iter().any(|p| matches!(p, E::LiteralDec(_)))
                || has_positional_predicate(base)
        }
        E::Union(a, b) | E::MapSlash { left: a, right: b } => {
            has_positional_predicate(a) || has_positional_predicate(b)
        }
        _ => false,
    }
}

#[inline]
fn encode_cmp(op: CmpOp) -> u8 {
    match op {
        CmpOp::GenEq => 0,
        CmpOp::GenNe => 1,
        CmpOp::GenLt => 2,
        CmpOp::GenLe => 3,
        CmpOp::GenGt => 4,
        CmpOp::GenGe => 5,
        CmpOp::ValEq => 6,
        CmpOp::ValNe => 7,
        CmpOp::ValLt => 8,
        CmpOp::ValLe => 9,
        CmpOp::ValGt => 10,
        CmpOp::ValGe => 11,
    }
}

#[inline]
fn decode_cmp(b: u8) -> CmpOp {
    match b {
        0 => CmpOp::GenEq,
        1 => CmpOp::GenNe,
        2 => CmpOp::GenLt,
        3 => CmpOp::GenLe,
        4 => CmpOp::GenGt,
        5 => CmpOp::GenGe,
        6 => CmpOp::ValEq,
        7 => CmpOp::ValNe,
        8 => CmpOp::ValLt,
        9 => CmpOp::ValLe,
        10 => CmpOp::ValGt,
        _ => CmpOp::ValGe,
    }
}

#[inline]
fn is_val_cmp(op: CmpOp) -> bool {
    matches!(
        op,
        CmpOp::ValEq | CmpOp::ValNe | CmpOp::ValLt | CmpOp::ValLe | CmpOp::ValGt | CmpOp::ValGe
    )
}

#[inline]
fn cmp_ord(op: CmpOp, ord: std::cmp::Ordering) -> bool {
    match op {
        CmpOp::GenEq | CmpOp::ValEq => ord == std::cmp::Ordering::Equal,
        CmpOp::GenNe | CmpOp::ValNe => ord != std::cmp::Ordering::Equal,
        CmpOp::GenLt | CmpOp::ValLt => ord == std::cmp::Ordering::Less,
        CmpOp::GenLe | CmpOp::ValLe => ord != std::cmp::Ordering::Greater,
        CmpOp::GenGt | CmpOp::ValGt => ord == std::cmp::Ordering::Greater,
        CmpOp::GenGe | CmpOp::ValGe => ord != std::cmp::Ordering::Less,
    }
}

#[inline]
fn encode_arith(op: ArithOp) -> u8 {
    match op {
        ArithOp::Add => 0,
        ArithOp::Sub => 1,
        ArithOp::Mul => 2,
        ArithOp::Div => 3,
        ArithOp::IDiv => 4,
        ArithOp::Mod => 5,
    }
}

/// Checks whether `e` is statically guaranteed to yield `XItem::Dec` (when non-empty)
/// in `ExactDecimal` mode, so general comparisons trigger decimal comparison rather
/// than untyped string comparison.
fn is_statically_decimal(e: &E) -> bool {
    match e {
        E::LiteralDec(_) | E::UnaryNeg(_) | E::Arith { .. } => true,
        E::Cast {
            target: CastTarget::Decimal | CastTarget::Integer,
            ..
        } => true,
        E::IfThenElse {
            then_br, else_br, ..
        } => is_statically_decimal(then_br) && is_statically_decimal(else_br),
        E::FuncCall { name, .. } => {
            if name == "u:round" || name == "u:currencyDecimals" || name == "u:currencyScale" {
                return true;
            }
            let (prefix, local) = name.split_once(':').unwrap_or(("", name.as_str()));
            if !matches!(prefix, "" | "fn" | "xs" | "xsd") {
                return false;
            }
            matches!(
                local,
                "decimal"
                    | "number"
                    | "integer"
                    | "count"
                    | "sum"
                    | "abs"
                    | "round"
                    | "round-half-to-even"
                    | "floor"
                    | "ceiling"
                    | "string-length"
            )
        }
        _ => false,
    }
}

fn is_bool_literal_fn(e: &E) -> Option<bool> {
    if let E::FuncCall { name, args } = e
        && args.is_empty()
    {
        let (p, l) = name.split_once(':').unwrap_or(("", name.as_str()));
        if matches!(p, "" | "fn") {
            if l == "true" {
                return Some(true);
            }
            if l == "false" {
                return Some(false);
            }
        }
    }
    None
}

fn std_fn(name: &str) -> Option<&str> {
    let (p, l) = name.split_once(':').unwrap_or(("", name));
    if matches!(p, "" | "fn" | "xs" | "xsd") {
        Some(l)
    } else {
        None
    }
}

impl Program {
    pub fn compile(expr: &E) -> Option<Self> {
        let mut p = Self::default();
        p.boolean(expr, false)?;
        Some(p)
    }

    #[inline]
    fn emit(&mut self, op: Op, aux: u8, flags: u16, operand: u32, hash: u64) {
        self.code.push(Insn {
            op,
            aux,
            flags,
            operand,
            hash,
        });
    }

    fn intern_ns(&mut self, ns: u64) -> u32 {
        if let Some(pos) = self.namespaces.iter().position(|&x| x == ns) {
            return pos as u32;
        }
        let idx = self.namespaces.len() as u32;
        self.namespaces.push(ns);
        idx
    }

    fn intern_str(&mut self, s: &str) -> u32 {
        if let Some(pos) = self.strings.iter().position(|x| x == s) {
            return pos as u32;
        }
        let idx = self.strings.len() as u32;
        self.strings.push(s.to_owned());
        idx
    }

    fn intern_dec(&mut self, d: VmDecimal) -> u32 {
        let idx = self.decimals.len() as u32;
        self.decimals.push(d);
        idx
    }

    fn intern_var(&mut self, v: &str) -> u32 {
        if let Some(pos) = self.vars.iter().position(|x| x == v) {
            return pos as u32;
        }
        let idx = self.vars.len() as u32;
        self.vars.push(v.to_owned());
        idx
    }

    fn encode_nametest(&mut self, test: &NameTest) -> Option<(u8, u32, u64)> {
        match test {
            NameTest::QName(ns, h, _) => Some((NT_QNAME, self.intern_ns(ns.unwrap_or(0)), *h)),
            NameTest::LocalOnly(h, _) => Some((NT_QNAME, self.intern_ns(0), *h)),
            NameTest::Any => Some((NT_ANY, 0, 0)),
            NameTest::Text => Some((NT_TEXT, 0, 0)),
            NameTest::NsWildcard(ns) => Some((NT_NS, 0, *ns)),
            NameTest::Node => Some((NT_NODE, 0, 0)),
        }
    }

    fn checkpoint(&self) -> (usize, usize, usize, usize, usize, usize, bool) {
        (
            self.code.len(),
            self.namespaces.len(),
            self.strings.len(),
            self.decimals.len(),
            self.vars.len(),
            self.regexes.len(),
            self.requires_strict_interpreter,
        )
    }

    fn restore(&mut self, cp: (usize, usize, usize, usize, usize, usize, bool)) {
        self.code.truncate(cp.0);
        self.namespaces.truncate(cp.1);
        self.strings.truncate(cp.2);
        self.decimals.truncate(cp.3);
        self.vars.truncate(cp.4);
        self.regexes.truncate(cp.5);
        self.requires_strict_interpreter = cp.6;
    }

    /// Compiles a node-producing XPath expression assuming `scratch.current` holds
    /// the starting context when relative (`Reset` is emitted before top-level relative paths).
    fn path_from_reset(&mut self, e: &E) -> Option<()> {
        // O(1) `//tag` fast path (`Root / descendant-or-self::node() / child::tag`)
        if let E::MapSlash { left, right } = e
            && let E::MapSlash {
                left: root,
                right: desc,
            } = left.as_ref()
            && matches!(root.as_ref(), E::Root)
            && matches!(
                desc.as_ref(),
                E::AxisStep {
                    axis: Axis::DescendantOrSelf,
                    test: NameTest::Node
                }
            )
        {
            if let E::AxisStep {
                axis: Axis::Child,
                test: NameTest::QName(_, lh, _) | NameTest::LocalOnly(lh, _),
            } = right.as_ref()
            {
                let ns_val = match right.as_ref() {
                    E::AxisStep {
                        test: NameTest::QName(ns, _, _),
                        ..
                    } => ns.unwrap_or(0),
                    _ => 0,
                };
                let ns_idx = self.intern_ns(ns_val);
                self.emit(Op::Bucket, 0, 0, ns_idx, *lh);
                return Some(());
            }
            // `//(tagA | tagB)` O(1) dual-bucket union fast path!
            if let E::Union(a, b) = right.as_ref()
                && let E::AxisStep {
                    axis: Axis::Child,
                    test: NameTest::QName(_, lh_a, _) | NameTest::LocalOnly(lh_a, _),
                } = a.as_ref()
                && let E::AxisStep {
                    axis: Axis::Child,
                    test: NameTest::QName(_, lh_b, _) | NameTest::LocalOnly(lh_b, _),
                } = b.as_ref()
            {
                let nsa = match a.as_ref() {
                    E::AxisStep {
                        test: NameTest::QName(ns, _, _),
                        ..
                    } => ns.unwrap_or(0),
                    _ => 0,
                };
                let nsb = match b.as_ref() {
                    E::AxisStep {
                        test: NameTest::QName(ns, _, _),
                        ..
                    } => ns.unwrap_or(0),
                    _ => 0,
                };
                let idx_a = self.intern_ns(nsa);
                let idx_b = self.intern_ns(nsb);
                self.emit(Op::Bucket, 0, 0, idx_a, *lh_a);
                self.emit(Op::PushNodes, 0, 0, 0, 0);
                self.emit(Op::Bucket, 0, 0, idx_b, *lh_b);
                self.emit(Op::UnionNodes, 0, 0, 0, 0);
                return Some(());
            }
        }

        // General `MapSlash` starting with `//...` prefix
        if let E::MapSlash { left, right } = e
            && let E::MapSlash {
                left: root,
                right: desc,
            } = left.as_ref()
            && matches!(root.as_ref(), E::Root)
            && matches!(
                desc.as_ref(),
                E::AxisStep {
                    axis: Axis::DescendantOrSelf,
                    test: NameTest::Node
                }
            )
            && let E::Filter { base, predicates } = right.as_ref()
            && !predicates.iter().any(|p| matches!(p, E::LiteralDec(_)))
            && let E::AxisStep {
                axis: Axis::Child,
                test: NameTest::QName(_, lh, _) | NameTest::LocalOnly(lh, _),
            } = base.as_ref()
        {
            let ns_val = match base.as_ref() {
                E::AxisStep {
                    test: NameTest::QName(ns, _, _),
                    ..
                } => ns.unwrap_or(0),
                _ => 0,
            };
            let ns_idx = self.intern_ns(ns_val);
            self.emit(Op::Bucket, 0, 0, ns_idx, *lh);
            self.compile_predicates(predicates)?;
            return Some(());
        }

        self.emit(Op::Reset, 0, 0, 0, 0);
        self.path_rel(e)
    }

    fn compile_predicates(&mut self, predicates: &[E]) -> Option<()> {
        for pred in predicates {
            if let E::LiteralDec(d) = pred
                && d.scale == 0 && d.mantissa > 0
            {
                let position = u32::try_from(d.mantissa).ok()?;
                self.emit(Op::PickNode, 0, 0, position - 1, 0);
                continue;
            }
            let start_idx = self.code.len();
            self.emit(Op::FilterStart, 0, 0, 0, 0);
            let body_pc = self.code.len() as u32;
            // `in_predicate = true` rejects top-level bare `$var` or numbers so
            // positional predicates like `[$i]` or `[1]` safely stay in `EvalEnv`.
            self.boolean(pred, true)?;
            self.emit(Op::FilterNext, 0, 0, body_pc, 0);
            self.code[start_idx].operand = self.code.len() as u32;
        }
        Some(())
    }

    fn path_rel(&mut self, e: &E) -> Option<()> {
        match e {
            E::ContextItem => Some(()),
            E::Root => {
                self.emit(Op::Root, 0, 0, 0, 0);
                Some(())
            }
            E::Var(v) => {
                let idx = self.intern_var(v);
                self.emit(Op::VarNodes, 0, 0, idx, 0);
                Some(())
            }
            E::Union(a, b) => {
                // Both branches start from the same sequence, even mid-path.
                self.emit(Op::PushNodes, 0, 0, 0, 0);
                self.path_rel(a)?;
                self.emit(Op::SwapNodes, 0, 0, 0, 0);
                self.path_rel(b)?;
                self.emit(Op::UnionNodes, 0, 0, 0, 0);
                Some(())
            }
            E::MapSlash { left, right } => {
                // `//tag` nested on LHS of `MapSlash` (e.g. `//cac:InvoiceLine/cbc:LineExtensionAmount`)
                if let E::MapSlash {
                    left: root,
                    right: desc,
                } = left.as_ref()
                    && matches!(root.as_ref(), E::Root)
                    && matches!(
                        desc.as_ref(),
                        E::AxisStep {
                            axis: Axis::DescendantOrSelf,
                            test: NameTest::Node
                        }
                    )
                {
                    if let E::AxisStep {
                        axis: Axis::Child,
                        test: NameTest::QName(_, lh, _) | NameTest::LocalOnly(lh, _),
                    } = right.as_ref()
                    {
                        let ns_val = match right.as_ref() {
                            E::AxisStep {
                                test: NameTest::QName(ns, _, _),
                                ..
                            } => ns.unwrap_or(0),
                            _ => 0,
                        };
                        let ns_idx = self.intern_ns(ns_val);
                        self.emit(Op::Bucket, 0, 0, ns_idx, *lh);
                        return Some(());
                    }
                    if let E::Union(a, b) = right.as_ref()
                        && let E::AxisStep {
                            axis: Axis::Child,
                            test: NameTest::QName(_, lh_a, _) | NameTest::LocalOnly(lh_a, _),
                        } = a.as_ref()
                        && let E::AxisStep {
                            axis: Axis::Child,
                            test: NameTest::QName(_, lh_b, _) | NameTest::LocalOnly(lh_b, _),
                        } = b.as_ref()
                    {
                        let nsa = match a.as_ref() {
                            E::AxisStep {
                                test: NameTest::QName(ns, _, _),
                                ..
                            } => ns.unwrap_or(0),
                            _ => 0,
                        };
                        let nsb = match b.as_ref() {
                            E::AxisStep {
                                test: NameTest::QName(ns, _, _),
                                ..
                            } => ns.unwrap_or(0),
                            _ => 0,
                        };
                        let idx_a = self.intern_ns(nsa);
                        let idx_b = self.intern_ns(nsb);
                        self.emit(Op::Bucket, 0, 0, idx_a, *lh_a);
                        self.emit(Op::PushNodes, 0, 0, 0, 0);
                        self.emit(Op::Bucket, 0, 0, idx_b, *lh_b);
                        self.emit(Op::UnionNodes, 0, 0, 0, 0);
                        return Some(());
                    }
                }
                if matches!(left.as_ref(), E::Root) && matches!(right.as_ref(), E::EmptySeq) {
                    self.emit(Op::Root, 0, 0, 0, 0);
                    return Some(());
                }
                self.path_rel(left)?;
                // Positional steps apply separately to each left-hand node (including inside unions).
                if has_positional_predicate(right) {
                    self.emit(Op::PickNode, 1, 0, 0, 0);
                }
                self.path_rel(right)?;
                self.emit(Op::SortDedup, 0, 0, 0, 0);
                Some(())
            }
            E::Filter { base, predicates } => {
                self.path_rel(base)?;
                self.compile_predicates(predicates)
            }
            E::AxisStep { axis, test } => {
                let (nt, ns_idx, h) = self.encode_nametest(test)?;
                match axis {
                    Axis::Child => self.emit(Op::Child, nt, 0, ns_idx, h),
                    Axis::Attribute => {
                        if nt == NT_TEXT || nt == NT_NODE {
                            return None;
                        }
                        self.emit(Op::Attr, nt, 0, ns_idx, h);
                    }
                    Axis::SelfAxis => self.emit(Op::SelfStep, nt, 0, ns_idx, h),
                    Axis::Parent => self.emit(Op::Parent, nt, 0, ns_idx, h),
                    Axis::Descendant => self.emit(Op::Descendant, nt, 0, ns_idx, h),
                    Axis::DescendantOrSelf => self.emit(Op::Descendant, nt, 1, ns_idx, h),
                    Axis::Ancestor => self.emit(Op::Ancestor, nt, 0, ns_idx, h),
                    Axis::AncestorOrSelf => self.emit(Op::Ancestor, nt, 1, ns_idx, h),
                    _ => return None,
                }
                Some(())
            }
            _ => None,
        }
    }

    /// Top-level node-sequence compiler supporting `a | b` unions as well as paths.
    fn node_seq(&mut self, e: &E) -> Option<()> {
        if let E::Union(a, b) = e {
            self.node_seq(a)?;
            self.emit(Op::PushNodes, 0, 0, 0, 0);
            self.node_seq(b)?;
            self.emit(Op::UnionNodes, 0, 0, 0, 0);
            return Some(());
        }
        self.path_from_reset(e)
    }

    /// Compiles an expression that pushes a **single** `String` onto `scratch.str_pool`
    /// (representing `eval(e).first().map(item_to_string).unwrap_or_default()`).
    fn str_first(&mut self, e: &E) -> Option<()> {
        if self.single_str_fn(e).is_some() {
            return Some(());
        }
        if let E::Var(v) = e {
            let idx = self.intern_var(v);
            self.emit(Op::StrFromVarFirst, 0, 0, idx, 0);
            return Some(());
        }
        let cp = self.checkpoint();
        if self.node_seq(e).is_some() {
            self.emit(Op::StrFromPathFirst, 0, 0, 0, 0);
            return Some(());
        }
        self.restore(cp);
        None
    }

    /// Compiles expressions guaranteed to evaluate to a 1-item `XItem::Str` sequence!
    fn single_str_fn(&mut self, e: &E) -> Option<()> {
        match e {
            E::LiteralStr(s) => {
                let idx = self.intern_str(s);
                self.emit(Op::StrLit, 0, 0, idx, 0);
                Some(())
            }
            E::Cast {
                expr,
                target: CastTarget::String,
            } => self.str_first(expr),
            E::FuncCall { name, args } => {
                let local = std_fn(name)?;
                match local {
                    "replace" if matches!(args.as_slice(), [_, E::LiteralStr(p), E::LiteralStr(r)] if p == r"\." && r.is_empty()) => {
                        self.str_first(&args[0])?;
                        self.emit(Op::StrRemoveDots, 0, 0, 0, 0);
                        Some(())
                    }
                    "string" | "data" if args.len() <= 1 => {
                        // fn:data preserves empty sequences and atomic types in strict mode.
                        self.requires_strict_interpreter |= local == "data";
                        if args.is_empty() {
                            self.str_first(&E::ContextItem)
                        } else {
                            self.str_first(&args[0])
                        }
                    }
                    "normalize-space" if args.len() <= 1 => {
                        if args.is_empty() {
                            self.str_first(&E::ContextItem)?;
                        } else {
                            self.str_first(&args[0])?;
                        }
                        self.emit(Op::StrTransform, ST_NORM_SPACE, 0, 0, 0);
                        Some(())
                    }
                    "upper-case" if args.len() == 1 => {
                        self.str_first(&args[0])?;
                        self.emit(Op::StrTransform, ST_UPPER, 0, 0, 0);
                        Some(())
                    }
                    "lower-case" if args.len() == 1 => {
                        self.str_first(&args[0])?;
                        self.emit(Op::StrTransform, ST_LOWER, 0, 0, 0);
                        Some(())
                    }
                    "substring-after" if args.len() == 2 => {
                        self.str_first(&args[0])?;
                        self.str_first(&args[1])?;
                        self.emit(Op::StrSubAfter, 0, 0, 0, 0);
                        Some(())
                    }
                    "substring-before" if args.len() == 2 => {
                        self.str_first(&args[0])?;
                        self.str_first(&args[1])?;
                        self.emit(Op::StrSubBefore, 0, 0, 0, 0);
                        Some(())
                    }
                    "substring" if args.len() == 2 || args.len() == 3 => {
                        let E::LiteralDec(start_d) = &args[1] else {
                            return None;
                        };
                        if start_d.scale != 0 {
                            return None;
                        }
                        let start_i: i16 = start_d.mantissa.try_into().ok()?;
                        let (has_len, len_i): (u8, i16) = if args.len() == 3 {
                            let E::LiteralDec(ld) = &args[2] else {
                                return None;
                            };
                            if ld.scale != 0 {
                                return None;
                            }
                            (1, ld.mantissa.try_into().ok()?)
                        } else {
                            (0, 0)
                        };
                        self.str_first(&args[0])?;
                        self.emit(
                            Op::StrSubSlice,
                            has_len,
                            len_i as u16,
                            (start_i as i32) as u32,
                            0,
                        );
                        Some(())
                    }
                    "concat" if !args.is_empty() && args.len() <= 32 => {
                        for arg in args {
                            self.str_first(arg)?;
                        }
                        self.emit(Op::StrConcat, 0, 0, args.len() as u32, 0);
                        Some(())
                    }
                    "translate" if args.len() == 3 => {
                        self.str_first(&args[0])?;
                        self.str_first(&args[1])?;
                        self.str_first(&args[2])?;
                        self.emit(Op::StrTranslate, 0, 0, 0, 0);
                        Some(())
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    // Only node domains are lowered. Unsupported bodies fall back to EvalEnv.
    fn binding(&mut self, var: &str, domain: &E, body: &E, mode: Binding) -> Option<()> {
        self.node_seq(domain)?;
        let slot = self.intern_var(var);
        let start = self.code.len();
        self.emit(Op::BindStart, mode as u8, 0, 0, u64::from(slot));
        match mode {
            Binding::Some | Binding::Every => self.boolean(body, false)?,
            Binding::Sum => self.dec(body)?,
            Binding::Strings => self.single_str_fn(body)?,
        }
        self.emit(Op::BindNext, mode as u8, 0, (start + 1) as u32, 0);
        self.code[start].operand = self.code.len() as u32;
        Some(())
    }

    /// Push a sequence of strings for existential or value comparisons.
    fn str_seq(&mut self, e: &E) -> Option<()> {
        if let E::ForExpr { var, domain, body } = e {
            return self.binding(var, domain, body, Binding::Strings);
        }
        if let E::Seq(items) = e {
            let cp_seq = self.checkpoint();
            self.emit(Op::StrSeqSingletonStart, 0, 0, 0, 0);
            let mut all_ok = true;
            for item in items {
                if self.single_str_fn(item).is_none() {
                    all_ok = false;
                    break;
                }
            }
            if all_ok {
                return Some(());
            }
            self.restore(cp_seq);
        }

        let cp = self.checkpoint();
        self.emit(Op::StrSeqSingletonStart, 0, 0, 0, 0);
        if self.single_str_fn(e).is_some() {
            return Some(());
        }
        self.restore(cp);

        if let E::Var(v) = e {
            let idx = self.intern_var(v);
            self.emit(Op::StrSeqFromVar, 0, 0, idx, 0);
            return Some(());
        }

        // `base_path / single_str_fn` (e.g. `cac:TaxScheme/normalize-space(upper-case(cbc:ID))`)
        if let E::MapSlash { left, right } = e {
            let cp_map = self.checkpoint();
            if self.node_seq(left).is_some() {
                let loop_idx = self.code.len();
                self.emit(Op::StrMapLoopStart, 0, 0, 0, 0);
                let body_pc = self.code.len() as u32;
                if self.single_str_fn(right).is_some() {
                    self.emit(Op::StrMapLoopNext, 0, 0, body_pc, 0);
                    self.code[loop_idx].operand = self.code.len() as u32;
                    return Some(());
                }
            }
            self.restore(cp_map);
        }

        let cp_node = self.checkpoint();
        if self.node_seq(e).is_some() {
            self.emit(Op::StrSeqFromPath, 0, 0, 0, 0);
            return Some(());
        }
        self.restore(cp_node);
        None
    }

    /// Compiles an expression pushing one `Option<VmDecimal>` onto `scratch.dec_stack`.
    fn dec(&mut self, e: &E) -> Option<()> {
        self.requires_strict_interpreter = true;
        match e {
            E::LiteralDec(d) => {
                let idx = self.intern_dec(*d);
                self.emit(Op::DecLit, 0, 0, idx, 0);
                Some(())
            }
            E::Var(v) => {
                let idx = self.intern_var(v);
                self.emit(Op::DecFromVar, 0, 0, idx, 0);
                Some(())
            }
            E::UnaryNeg(inner) => {
                self.dec(inner)?;
                self.emit(Op::DecUnary, DU_NEG, 0, 0, 0);
                Some(())
            }
            E::Arith { op, left, right } => {
                self.dec(left)?;
                self.dec(right)?;
                self.emit(Op::DecArith, encode_arith(*op), 0, 0, 0);
                Some(())
            }
            E::IfThenElse {
                cond,
                then_br,
                else_br,
            } => {
                self.boolean(cond, false)?;
                let j_false = self.code.len();
                self.emit(Op::IfFalse, 0, 0, 0, 0);
                self.dec(then_br)?;
                let j_end = self.code.len();
                self.emit(Op::Jump, 0, 0, 0, 0);
                self.code[j_false].operand = self.code.len() as u32;
                self.dec(else_br)?;
                self.code[j_end].operand = self.code.len() as u32;
                Some(())
            }
            E::Cast {
                expr,
                target: t @ (CastTarget::Decimal | CastTarget::Integer),
            } => {
                self.dec_cast_inner(expr)?;
                if matches!(t, CastTarget::Integer) {
                    self.emit(Op::DecUnary, DU_TRUNC_INT, 0, 0, 0);
                }
                Some(())
            }
            E::FuncCall { name, args } => {
                if name == "u:round" && args.len() == 2 {
                    self.dec(&args[0])?;
                    if let E::LiteralDec(d) = &args[1]
                        && d.scale == 0
                    {
                        let p: i16 = d.mantissa.try_into().ok()?;
                        self.emit(Op::DecURound, 1, p as u16, 0, 0);
                        return Some(());
                    }
                    self.str_first(&args[1])?;
                    self.emit(Op::DecURound, 0, 0, 0, 0);
                    return Some(());
                }
                if (name == "u:currencyDecimals" || name == "u:currencyScale") && args.len() == 1 {
                    self.str_first(&args[0])?;
                    self.emit(Op::DecURound, 2, 0, 0, 0);
                    return Some(());
                }
                let local = std_fn(name)?;
                match local {
                    "number" if args.len() <= 1 => {
                        self.str_first(args.first().unwrap_or(&E::ContextItem))?;
                        self.emit(Op::Number, 0, 0, 0, 0);
                        Some(())
                    }
                    "decimal" | "integer" if args.len() <= 1 => {
                        if args.is_empty() {
                            self.dec_cast_inner(&E::ContextItem)?;
                        } else {
                            self.dec_cast_inner(&args[0])?;
                        }
                        if local == "integer" {
                            self.emit(Op::DecUnary, DU_TRUNC_INT, 0, 0, 0);
                        }
                        Some(())
                    }
                    "count" if args.len() == 1 => {
                        if let E::FuncCall { name, args } = &args[0]
                            && std_fn(name) == Some("distinct-values") && args.len() == 1
                        {
                            self.node_seq(&args[0])?;
                            self.emit(Op::CountDistinct, 0, 0, 0, 0);
                            return Some(());
                        }
                        self.node_seq(&args[0])?;
                        self.emit(Op::DecCountNodes, 0, 0, 0, 0);
                        Some(())
                    }
                    "sum" if args.len() == 1 => {
                        let arg = &args[0];
                        if let E::ForExpr { var, domain, body } = arg {
                            return self.binding(var, domain, body, Binding::Sum);
                        }
                        let cp = self.checkpoint();
                        if self.node_seq(arg).is_some() {
                            self.emit(Op::DecSumNodes, 0, 0, 0, 0);
                            return Some(());
                        }
                        self.restore(cp);

                        if let E::MapSlash { left, right } = arg {
                            self.node_seq(left)?;
                            let loop_idx = self.code.len();
                            self.emit(Op::DecSumLoopStart, 0, 0, 0, 0);
                            let body_pc = self.code.len() as u32;
                            self.dec(right)?;
                            self.emit(Op::DecSumLoopNext, 0, 0, body_pc, 0);
                            self.code[loop_idx].operand = self.code.len() as u32;
                            return Some(());
                        }
                        None
                    }
                    "string-length" if args.len() <= 1 => {
                        if args.is_empty() {
                            self.str_first(&E::ContextItem)?;
                        } else {
                            self.str_first(&args[0])?;
                        }
                        self.emit(Op::DecStrLen, 0, 0, 0, 0);
                        Some(())
                    }
                    "abs" if args.len() == 1 => {
                        self.dec(&args[0])?;
                        self.emit(Op::DecUnary, DU_ABS, 0, 0, 0);
                        Some(())
                    }
                    "floor" if args.len() == 1 => {
                        self.dec(&args[0])?;
                        self.emit(Op::DecUnary, DU_FLOOR, 0, 0, 0);
                        Some(())
                    }
                    "ceiling" if args.len() == 1 => {
                        self.dec(&args[0])?;
                        self.emit(Op::DecUnary, DU_CEIL, 0, 0, 0);
                        Some(())
                    }
                    "round" if args.len() == 1 => {
                        self.dec(&args[0])?;
                        self.emit(Op::DecUnary, DU_ROUND, 0, 0, 0);
                        Some(())
                    }
                    "round" if args.len() == 2 => {
                        let E::LiteralDec(p) = &args[1] else {
                            return None;
                        };
                        if p.scale != 0 {
                            return None;
                        }
                        let prec: i16 = p.mantissa.try_into().ok()?;
                        self.dec(&args[0])?;
                        self.emit(Op::DecRoundPrec, 0, prec as u16, 0, 0);
                        Some(())
                    }
                    "round-half-to-even" if args.len() == 1 || args.len() == 2 => {
                        let prec: i16 = if args.len() == 2 {
                            let E::LiteralDec(p) = &args[1] else {
                                return None;
                            };
                            if p.scale != 0 {
                                return None;
                            }
                            p.mantissa.try_into().ok()?
                        } else {
                            0
                        };
                        self.dec(&args[0])?;
                        self.emit(Op::DecRoundPrec, 1, prec as u16, 0, 0);
                        Some(())
                    }
                    _ => None,
                }
            }
            _ => {
                let cp = self.checkpoint();
                if self.node_seq(e).is_some() {
                    self.emit(Op::DecFromPathFirst, 0, 0, 0, 0);
                    return Some(());
                }
                self.restore(cp);
                None
            }
        }
    }

    fn dec_cast_inner(&mut self, inner: &E) -> Option<()> {
        if is_statically_decimal(inner) {
            return self.dec(inner);
        }
        if let E::Var(v) = inner {
            let idx = self.intern_var(v);
            self.emit(Op::DecFromVar, 0, 0, idx, 0);
            return Some(());
        }
        let cp = self.checkpoint();
        if self.node_seq(inner).is_some() {
            self.emit(Op::DecFromPathFirst, 0, 0, 0, 0);
            return Some(());
        }
        self.restore(cp);
        None
    }

    fn try_compile_zero_alloc_lit_cmp(&mut self, op: CmpOp, expr: &E, lit: &str) -> Option<()> {
        // Case A: `normalize-space(path) = 'LIT'` or `normalize-space(upper-case(path)) = 'LIT'` or `upper-case(normalize-space(path)) = 'LIT'`
        if let E::FuncCall { name, args } = expr
            && args.len() <= 1
            && let Some(fn1) = std_fn(name)
            && matches!(fn1, "normalize-space" | "upper-case" | "lower-case")
        {
            let mut mode: u16 = match fn1 {
                "normalize-space" => 1,
                "upper-case" => 2,
                _ => 4,
            };
            let mut inner = args.first();
            if let Some(E::FuncCall {
                name: n2,
                args: a2,
            }) = inner
                && a2.len() <= 1
                && let Some(fn2) = std_fn(n2)
                && matches!(fn2, "normalize-space" | "upper-case" | "lower-case")
            {
                let m2: u16 = match fn2 {
                    "normalize-space" => 1,
                    "upper-case" => 2,
                    _ => 4,
                };
                // Reject conflicting upper+lower combo, handle common norm+upper / norm+lower
                if (mode & 6) == 0 || (m2 & 6) == 0 {
                    mode |= m2;
                    inner = a2.first();
                } else {
                    mode = 0;
                }
            }
            if mode != 0 {
                let cp = self.checkpoint();
                let ok = match inner {
                    None => {
                        self.emit(Op::Reset, 0, 0, 0, 0);
                        true
                    }
                    Some(arg) => self.node_seq(arg).is_some(),
                };
                if ok {
                    let s_idx = self.intern_str(lit);
                    self.emit(Op::NormCmpLit, encode_cmp(op), mode, s_idx, 0);
                    return Some(());
                }
                self.restore(cp);
            }
        }

        // Case B: direct `path (= | !=) 'LIT'` (zero String allocation over all matched nodes!)
        if !is_statically_decimal(expr) && is_bool_literal_fn(expr).is_none() {
            let cp = self.checkpoint();
            if self.node_seq(expr).is_some() {
                let s_idx = self.intern_str(lit);
                self.emit(Op::PathCmpLit, encode_cmp(op), 0, s_idx, 0);
                return Some(());
            }
            self.restore(cp);
        }
        None
    }

    fn compile_cmp(&mut self, op: CmpOp, left: &E, right: &E) -> Option<()> {
        if let (E::FuncCall { name: a, args: xs }, E::FuncCall { name: b, args: ys }) = (left, right)
            && matches!(a.as_str(), "xs:date" | "xsd:date") && a == b && xs.len() == 1 && ys.len() == 1
        {
            self.str_first(&xs[0])?;
            self.str_first(&ys[0])?;
            self.emit(Op::DateCmp, encode_cmp(op), 0, 0, 0);
            return Some(());
        }
        if let E::FuncCall { name, args } = left
            && std_fn(name) == Some("string")
            && let [E::FuncCall { name, args }] = args.as_slice()
            && std_fn(name) == Some("number") && args.len() == 1
            && matches!(right, E::LiteralStr(s) if s == "NaN")
            && matches!(op, CmpOp::GenEq | CmpOp::GenNe | CmpOp::ValEq | CmpOp::ValNe)
        {
            match &args[0] {
                E::Var(v) => {
                    let idx = self.intern_var(v);
                    self.emit(Op::IsNan, encode_cmp(op), 1, idx, 0);
                    return Some(());
                }
                E::FuncCall { name: inner, .. } if std_fn(inner) == Some("data") => {
                    return None;
                }
                arg => {
                    self.str_first(arg)?;
                    self.emit(Op::IsNan, encode_cmp(op), 0, 0, 0);
                    return Some(());
                }
            }
        }
        // 1. Fast path preserved from v4.1: `count(path) cmp INT` & `normalize-space(path) = '' / != ''`
        if let E::FuncCall { name, args } = left
            && args.len() <= 1
        {
            if std_fn(name) == Some("count")
                && args.len() == 1
                && let E::LiteralDec(n) = right
                && n.scale == 0
                && let Ok(imm) = u32::try_from(n.mantissa)
            {
                let cp = self.checkpoint();
                if self.node_seq(&args[0]).is_some() {
                    self.emit(Op::CountImm, encode_cmp(op), 0, imm, 0);
                    return Some(());
                }
                self.restore(cp);
            }
            if std_fn(name) == Some("normalize-space")
                && let E::LiteralStr(s) = right
                && s.is_empty()
                && matches!(
                    op,
                    CmpOp::GenEq | CmpOp::ValEq | CmpOp::GenNe | CmpOp::ValNe
                )
            {
                let cp = self.checkpoint();
                let ok = if let Some(arg) = args.first() {
                    self.node_seq(arg).is_some()
                } else {
                    self.emit(Op::Reset, 0, 0, 0, 0);
                    true
                };
                if ok {
                    self.emit(Op::TextNonEmpty, 0, 0, 0, 0);
                    if matches!(op, CmpOp::GenEq | CmpOp::ValEq) {
                        self.emit(Op::Invert, 0, 0, 0, 0);
                    }
                    return Some(());
                }
                self.restore(cp);
            }
        }

        // 2. Boolean comparison (`path = true()` / `path = false()` / `true() = path`)
        if matches!(
            op,
            CmpOp::GenEq | CmpOp::ValEq | CmpOp::GenNe | CmpOp::ValNe
        ) {
            if let Some(b_rhs) = is_bool_literal_fn(right) {
                let cp = self.checkpoint();
                if self.node_seq(left).is_some() {
                    self.emit(Op::NodeBoolCmp, encode_cmp(op), u16::from(b_rhs), 0, 0);
                    return Some(());
                }
                self.restore(cp);
            }
            if let Some(b_lhs) = is_bool_literal_fn(left) {
                let cp = self.checkpoint();
                if self.node_seq(right).is_some() {
                    self.emit(Op::NodeBoolCmp, encode_cmp(op), u16::from(b_lhs), 0, 0);
                    return Some(());
                }
                self.restore(cp);
            }
        }

        // 3. Decimal comparison (when at least one side is statically `XItem::Dec`)
        let l_dec = is_statically_decimal(left);
        let r_dec = is_statically_decimal(right);
        if l_dec || r_dec {
            let cp = self.checkpoint();
            if l_dec && r_dec {
                if self.dec(left).is_some() && self.dec(right).is_some() {
                    self.emit(Op::DecCmp, encode_cmp(op), 0, 0, 0);
                    return Some(());
                }
                self.restore(cp);
            } else if r_dec {
                // `left` may be a multi-node path or `$var` -> existential decimal comparison!
                if let E::Var(v) = left {
                    if self.dec(right).is_some() {
                        let idx = self.intern_var(v);
                        self.emit(Op::DecSeqCmpVar, encode_cmp(op), 0, idx, 0);
                        return Some(());
                    }
                } else if self.dec(right).is_some() && self.node_seq(left).is_some() {
                    self.emit(Op::DecSeqCmpPath, encode_cmp(op), 0, 0, 0);
                    return Some(());
                } else {
                    self.restore(cp);
                    if self.dec(left).is_some() && self.dec(right).is_some() {
                        self.emit(Op::DecCmp, encode_cmp(op), 0, 0, 0);
                        return Some(());
                    }
                }
                self.restore(cp);
            } else {
                // `l_dec` is true, `right` may be a multi-node path or `$var`
                if let E::Var(v) = right {
                    if self.dec(left).is_some() {
                        let idx = self.intern_var(v);
                        self.emit(Op::DecSeqCmpVar, encode_cmp(op), 1, idx, 0);
                        return Some(());
                    }
                } else if self.dec(left).is_some() && self.node_seq(right).is_some() {
                    self.emit(Op::DecSeqCmpPath, encode_cmp(op), 1, 0, 0);
                    return Some(());
                } else {
                    self.restore(cp);
                    if self.dec(left).is_some() && self.dec(right).is_some() {
                        self.emit(Op::DecCmp, encode_cmp(op), 0, 0, 0);
                        return Some(());
                    }
                }
                self.restore(cp);
            }
        }

        // 3b. Zero-allocation fast path for `path (= | !=) 'LITERAL'` and `normalize-space([upper-case](path)) (= | !=) 'LITERAL'`
        if matches!(
            op,
            CmpOp::GenEq | CmpOp::ValEq | CmpOp::GenNe | CmpOp::ValNe
        ) {
            if let E::LiteralStr(lit) = right {
                if let Some(()) = self.try_compile_zero_alloc_lit_cmp(op, left, lit) {
                    return Some(());
                }
            } else if let E::LiteralStr(lit) = left {
                if let Some(()) = self.try_compile_zero_alloc_lit_cmp(op, right, lit) {
                    return Some(());
                }
            }
        }

        // 4. General / Value String sequence comparison (`path = 'VAT'`, `@currencyID = $curr`, etc.)
        let cp = self.checkpoint();
        if self.str_seq(left).is_some() && self.str_seq(right).is_some() {
            self.emit(Op::StrSeqCmp, encode_cmp(op), 0, 0, 0);
            return Some(());
        }
        self.restore(cp);
        None
    }

    // Recognize a code-list membership test only in effective-boolean context.
    // Keep arbitrary document() navigation and non-string keys in EvalEnv.
    fn code_member(&mut self, e: &E) -> Option<()> {
        fn step(e: &E, axis: Axis, local: &str) -> bool {
            matches!(e, E::AxisStep { axis: a, test: NameTest::LocalOnly(_, n) | NameTest::QName(None, _, n) }
                if *a == axis && n == local)
        }
        fn filter<'a>(e: &'a E, element: &str, attribute: &str) -> Option<&'a E> {
            let E::Filter { base, predicates } = e else { return None };
            let [E::Cmp { op: CmpOp::GenEq, left, right }] = predicates.as_slice() else { return None };
            (step(base, Axis::Child, element) && step(left, Axis::Attribute, attribute))
                .then_some(right.as_ref())
        }
        let E::MapSlash { left, right } = e else { return None };
        let E::Var(var) = filter(right, "enumeration", "value")? else { return None };
        let E::MapSlash { left, right } = left.as_ref() else { return None };
        let E::LiteralDec(id) = filter(right, "cl", "id")? else { return None };
        let E::MapSlash { left, right } = left.as_ref() else { return None };
        let E::FuncCall { name, args } = left.as_ref() else { return None };
        let [E::LiteralStr(file)] = args.as_slice() else { return None };
        if name != "document" || !step(right, Axis::Child, "codedb") { return None; }
        let doc = self.intern_str(file.rsplit('/').next()?);
        let key = self.intern_var(var);
        let list = self.intern_dec(*id);
        self.emit(Op::CodeMember, 0, 0, key, (u64::from(doc) << 32) | u64::from(list));
        Some(())
    }

    fn boolean(&mut self, e: &E, in_predicate: bool) -> Option<()> {
        if matches!(e, E::MapSlash { .. }) && self.code_member(e).is_some() {
            return Some(());
        }
        match e {
            E::Quantified { is_every, var, domain, body } => {
                self.binding(var, domain, body, if *is_every { Binding::Every } else { Binding::Some })
            }
            E::And(a, b) | E::Or(a, b) => {
                self.boolean(a, false)?;
                let jump = self.code.len();
                self.emit(
                    if matches!(e, E::Or(..)) {
                        Op::IfTrue
                    } else {
                        Op::IfFalse
                    },
                    0,
                    0,
                    0,
                    0,
                );
                self.boolean(b, false)?;
                self.code[jump].operand = self.code.len() as u32;
                Some(())
            }
            E::IfThenElse {
                cond,
                then_br,
                else_br,
            } => {
                self.boolean(cond, false)?;
                let j_false = self.code.len();
                self.emit(Op::IfFalse, 0, 0, 0, 0);
                self.boolean(then_br, in_predicate)?;
                let j_end = self.code.len();
                self.emit(Op::Jump, 0, 0, 0, 0);
                self.code[j_false].operand = self.code.len() as u32;
                self.boolean(else_br, in_predicate)?;
                self.code[j_end].operand = self.code.len() as u32;
                Some(())
            }
            E::Var(v) if !in_predicate => {
                let idx = self.intern_var(v);
                self.emit(Op::VarEbv, 0, 0, idx, 0);
                Some(())
            }
            E::Castable { expr, target } => {
                let code = match target {
                    CastTarget::Decimal => 0u8,
                    CastTarget::Integer => 1,
                    CastTarget::Boolean => 2,
                    CastTarget::String => 3,
                    CastTarget::Double => 4,
                    CastTarget::Date => 5,
                    CastTarget::Time => 6,
                };
                let cp = self.checkpoint();
                if self.node_seq(expr).is_some() {
                    self.emit(Op::CastablePath, code, 0, 0, 0);
                    return Some(());
                }
                self.restore(cp);
                self.single_str_fn(expr)?;
                self.emit(Op::CastableString, code, 0, 0, 0);
                Some(())
            }
            E::MapSlash { left, right } if matches!(right.as_ref(), E::Cmp { .. }) => {
                // Multiple atomic booleans require EvalEnv cardinality handling.
                self.node_seq(left)?;
                self.emit(Op::PushFocus, 0, 0, 0, 0);
                self.boolean(right, false)?;
                self.emit(Op::PopFocus, 0, 0, 0, 0);
                Some(())
            }
            E::Cmp { op, left, right } => self.compile_cmp(*op, left, right),
            E::FuncCall { name, args } => {
                // Statutory `u:*` boolean helpers
                if let Some(u_local) = name.strip_prefix("u:") {
                    match u_local {
                        "slack" if args.len() == 3 => {
                            self.dec(&args[0])?;
                            self.dec(&args[1])?;
                            self.dec(&args[2])?;
                            self.emit(Op::DecUSlack, 0, 0, 0, 0);
                            return Some(());
                        }
                        "gln" | "abn" | "mod11" | "mod97-0208" | "iban" | "checkSEOrgnr" | "checkPIVA"
                        | "checkPIVAseIT" | "checkCodiceIPA" | "checkCF" | "checkCF16"
                            if args.len() == 1 =>
                        {
                            self.str_first(&args[0])?;
                            let code = match u_local {
                                "checkSEOrgnr" => SC_ORGNR,
                                "gln" => SC_GLN,
                                "abn" => SC_ABN,
                                "mod11" => SC_MOD11,
                                "mod97-0208" => SC_MOD97_0208,
                                "iban" => SC_IBAN,
                                "checkPIVA" => SC_PIVA,
                                "checkPIVAseIT" => SC_PIVA_SE_IT,
                                "checkCodiceIPA" => SC_CODICE_IPA,
                                "checkCF" => SC_CF,
                                _ => SC_CF16,
                            };
                            self.emit(Op::StrStatutory, code, 0, 0, 0);
                            return Some(());
                        }
                        "hasAllowedDecimals" if args.len() == 2 => {
                            self.str_first(&args[0])?;
                            if let E::LiteralDec(d) = &args[1]
                                && d.scale == 0
                                && let Ok(m) = u16::try_from(d.mantissa)
                            {
                                self.emit(Op::StrStatutory, SC_ALLOWED_DEC_IMM, m, 0, 0);
                                return Some(());
                            }
                            self.str_first(&args[1])?;
                            self.emit(Op::StrStatutory, SC_ALLOWED_DEC_STR, 0, 0, 0);
                            return Some(());
                        }
                        _ => return None,
                    }
                }

                let local = std_fn(name)?;
                match local {
                    "not" if args.len() == 1 => {
                        self.boolean(&args[0], false)?;
                        self.emit(Op::Invert, 0, 0, 0, 0);
                        Some(())
                    }
                    "exists" | "empty" if args.len() == 1 => {
                        self.node_seq(&args[0])?;
                        self.emit(Op::Exists, 0, 0, 0, 0);
                        if local == "empty" {
                            self.emit(Op::Invert, 0, 0, 0, 0);
                        }
                        Some(())
                    }
                    "true" | "false" if args.is_empty() => {
                        self.emit(Op::Constant, 0, 0, u32::from(local == "true"), 0);
                        Some(())
                    }
                    "boolean"
                        if !name.starts_with("xs:")
                            && !name.starts_with("xsd:")
                            && args.len() <= 1 =>
                    {
                        if args.is_empty() {
                            self.emit(Op::Constant, 0, 0, 1, 0);
                            return Some(());
                        }
                        let cp = self.checkpoint();
                        if self.boolean(&args[0], false).is_some() {
                            return Some(());
                        }
                        self.restore(cp);
                        if self.single_str_fn(&args[0]).is_some() {
                            self.emit(Op::StrSingleNonEmpty, 0, 0, 0, 0);
                            return Some(());
                        }
                        self.restore(cp);
                        if is_statically_decimal(&args[0]) && self.dec(&args[0]).is_some() {
                            self.emit(Op::DecEbv, 0, 0, 0, 0);
                            return Some(());
                        }
                        self.restore(cp);
                        None
                    }
                    "contains" | "starts-with" | "ends-with" if args.len() == 2 => {
                        if local == "contains"
                            && let E::LiteralStr(hay) = &args[0]
                            && let E::FuncCall {
                                name: cname,
                                args: cargs,
                            } = &args[1]
                            && std_fn(cname) == Some("concat")
                            && cargs.len() == 3
                            && matches!(&cargs[0], E::LiteralStr(s) if s == " ")
                            && matches!(&cargs[2], E::LiteralStr(s) if s == " ")
                            && let E::FuncCall {
                                name: nname,
                                args: nargs,
                            } = &cargs[1]
                            && std_fn(nname) == Some("normalize-space")
                            && nargs.len() <= 1
                        {
                            let cp = self.checkpoint();
                            let ok = match nargs.first() {
                                None => {
                                    self.emit(Op::Reset, 0, 0, 0, 0);
                                    true
                                }
                                Some(p_arg) => self.node_seq(p_arg).is_some(),
                            };
                            if ok {
                                let h_idx = self.intern_str(hay);
                                self.emit(Op::ContainsPaddedNorm, 0, 0, h_idx, 0);
                                return Some(());
                            }
                            self.restore(cp);
                        }
                        self.str_first(&args[0])?;
                        self.str_first(&args[1])?;
                        let code = match local {
                            "contains" => SP_CONTAINS,
                            "starts-with" => SP_STARTS_WITH,
                            _ => SP_ENDS_WITH,
                        };
                        self.emit(Op::StrPred2, code, 0, 0, 0);
                        Some(())
                    }
                    "matches" if args.len() == 2 || args.len() == 3 => {
                        if args.len() == 2 && let E::Var(v) = &args[1] {
                            self.str_first(&args[0])?;
                            let slot = self.intern_var(v);
                            self.emit(Op::RegexVar, 0, 0, slot, 0);
                            return Some(());
                        }
                        let E::LiteralStr(pat) = &args[1] else {
                            return None;
                        };
                        let flags_str = if args.len() == 3 {
                            let E::LiteralStr(fl) = &args[2] else {
                                return None;
                            };
                            fl.as_str()
                        } else {
                            ""
                        };
                        let rx = CompiledRegex::compile(pat, flags_str).ok()?;
                        self.str_first(&args[0])?;
                        let rx_idx = self.regexes.len() as u32;
                        self.regexes.push(Arc::new(rx));
                        self.emit(Op::StrRegexMatch, 0, 0, rx_idx, 0);
                        Some(())
                    }
                    _ => {
                        if !in_predicate && is_statically_decimal(e) {
                            let cp = self.checkpoint();
                            if self.dec(e).is_some() {
                                self.emit(Op::DecEbv, 0, 0, 0, 0);
                                return Some(());
                            }
                            self.restore(cp);
                        }
                        if !in_predicate {
                            let cp = self.checkpoint();
                            if self.single_str_fn(e).is_some() {
                                self.emit(Op::StrSingleNonEmpty, 0, 0, 0, 0);
                                return Some(());
                            }
                            self.restore(cp);
                        }
                        None
                    }
                }
            }
            _ => {
                if !in_predicate && is_statically_decimal(e) {
                    let cp = self.checkpoint();
                    if self.dec(e).is_some() {
                        self.emit(Op::DecEbv, 0, 0, 0, 0);
                        return Some(());
                    }
                    self.restore(cp);
                }
                if !in_predicate {
                    let cp = self.checkpoint();
                    if self.single_str_fn(e).is_some() {
                        self.emit(Op::StrSingleNonEmpty, 0, 0, 0, 0);
                        return Some(());
                    }
                    self.restore(cp);
                }
                self.node_seq(e)?;
                self.emit(Op::Exists, 0, 0, 0, 0);
                Some(())
            }
        }
    }

    pub fn run(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        buckets: &TagBucketIndex,
        ctx: ItemNode,
        numeric_mode: NumericMode,
        locals: &[(String, Vec<XItem>)],
        global_lets: &HashMap<String, Vec<XItem>>,
        ext_docs: &HashMap<String, (u16, Arc<crate::vm_expr::ExternalDoc>)>,
        scratch: &mut Scratch,
    ) -> Option<bool> {
        if self.requires_strict_interpreter && numeric_mode == NumericMode::StrictXPath20 {
            return None;
        }
        scratch.current.clear();
        scratch.next.clear();
        scratch.saved_nodes.clear();
        scratch.node_marks.clear();
        scratch.ctx_stack.clear();
        scratch.ctx_stack.push(ctx);
        scratch.loops.clear();
        scratch.bindings.clear();
        scratch.dec_stack.clear();
        scratch.str_pool.clear();
        scratch.str_marks.clear();

        let mut reg = false;
        let mut pc = 0usize;
        let code = &self.code;

        while pc < code.len() {
            let Insn {
                op,
                aux,
                flags,
                operand,
                hash,
            } = code[pc];
            pc += 1;
            match op {
                Op::Constant => reg = operand != 0,
                Op::Invert => reg = !reg,
                Op::IfTrue => {
                    if reg {
                        pc = operand as usize;
                    }
                }
                Op::IfFalse => {
                    if !reg {
                        pc = operand as usize;
                    }
                }
                Op::Jump => pc = operand as usize,
                Op::BindStart => {
                    if aux == Binding::Strings as u8 {
                        scratch.str_marks.push(scratch.str_pool.len());
                    }
                    if scratch.current.is_empty() {
                        if aux == Binding::Sum as u8 {
                            scratch.dec_stack.push(Some(VmDecimal::ZERO));
                        } else {
                            reg = aux == Binding::Every as u8;
                        }
                        pc = operand as usize;
                        continue;
                    }
                    let start = scratch.saved_nodes.len();
                    scratch.saved_nodes.extend_from_slice(&scratch.current);
                    let end = scratch.saved_nodes.len();
                    scratch.loops.push(LoopState {
                        cand_start: start, cand_end: end, cursor: start, out_start: end,
                        str_mark: 0, acc: VmDecimal::ZERO,
                    });
                    scratch.bindings.push((hash as u32, XItem::Node {
                        doc_id: 0, node: scratch.saved_nodes[start],
                    }));
                }
                Op::BindNext => {
                    let st = scratch.loops.last_mut()?;
                    if aux == Binding::Sum as u8 {
                        if let Some(d) = scratch.dec_stack.pop()? {
                            st.acc = st.acc.checked_add(d)?;
                        }
                    }
                    let decided = (aux == Binding::Some as u8 && reg)
                        || (aux == Binding::Every as u8 && !reg);
                    st.cursor += 1;
                    if !decided && st.cursor < st.cand_end {
                        scratch.bindings.last_mut()?.1 = XItem::Node {
                            doc_id: 0, node: scratch.saved_nodes[st.cursor],
                        };
                        pc = operand as usize;
                    } else {
                        let st = scratch.loops.pop()?;
                        scratch.bindings.pop()?;
                        scratch.saved_nodes.truncate(st.cand_start);
                        if aux == Binding::Sum as u8 {
                            scratch.dec_stack.push(Some(st.acc));
                        }
                    }
                }
                Op::VarEbv => {
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    reg = ebv_items(seq);
                }
                Op::Reset => {
                    let cur_ctx = *scratch.ctx_stack.last()?;
                    scratch.current.clear();
                    scratch.current.push(cur_ctx);
                }
                Op::Root => {
                    scratch.current.clear();
                    if !tape.is_empty() {
                        scratch.current.push(ItemNode::DocRoot);
                    }
                }
                Op::Bucket => {
                    scratch.current.clear();
                    let ns = self.namespaces[operand as usize];
                    for &elem in buckets.get(hash) {
                        let n = tape.ns_hashes[elem as usize];
                        if ns == 0 || n == 0 || ns == n {
                            scratch.current.push(ItemNode::Elem(elem));
                        }
                    }
                }
                Op::VarNodes => {
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    scratch.current.clear();
                    for it in seq {
                        match *it {
                            XItem::Node { doc_id: 0, node } => scratch.current.push(node),
                            _ => return None,
                        }
                    }
                }
                Op::PushNodes => {
                    scratch.node_marks.push(scratch.saved_nodes.len());
                    scratch.saved_nodes.extend_from_slice(&scratch.current);
                }
                Op::CodeMember => {
                    let file = &self.strings[(hash >> 32) as usize];
                    let list = self.decimals[hash as u32 as usize];
                    let (_, doc) = ext_docs.get(file)?;
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    let [item @ (XItem::Str(..) | XItem::Node { .. })] = seq else { return None };
                    let key = item_str_main_doc(raw, tape, item)?;
                    let t = &doc.tape;
                    reg = !t.is_empty() && t.local_name_slice(&doc.raw, 0) == b"codedb"
                        && doc.enumeration.iter().any(|(&parent, values)| {
                            if parent == NO_NODE || !values.contains_key(&key) { return false; }
                            let i = parent as usize;
                            if t.parents[i] != 0 || t.local_name_slice(&doc.raw, i) != b"cl" { return false; }
                            let sp = &t.spans[i];
                            (sp.attr_first..sp.attr_first + u32::from(sp.attr_count)).any(|a| {
                                t.attrs[a as usize].local_hash == valmatik_tape::hash::fnv1a_64(b"id")
                                    && VmDecimal::parse_str(t.attr_string_value(&doc.raw, a as usize).trim()) == Some(list)
                            })
                        });
                }
                Op::SwapNodes => {
                    let mark = *scratch.node_marks.last()?;
                    scratch.next.clear();
                    scratch.next.extend_from_slice(&scratch.saved_nodes[mark..]);
                    scratch.saved_nodes.truncate(mark);
                    scratch.saved_nodes.extend_from_slice(&scratch.current);
                    std::mem::swap(&mut scratch.current, &mut scratch.next);
                }
                Op::UnionNodes => {
                    let mark = scratch.node_marks.pop()?;
                    scratch
                        .current
                        .extend_from_slice(&scratch.saved_nodes[mark..]);
                    scratch.saved_nodes.truncate(mark);
                    if scratch.current.len() > 1 {
                        scratch.current.sort_unstable();
                        scratch.current.dedup();
                    }
                }
                Op::SortDedup => {
                    if scratch.current.len() > 1 {
                        scratch.current.sort_unstable();
                        scratch.current.dedup();
                    }
                }
                Op::Child => {
                    scratch.next.clear();
                    let ns = if aux == NT_QNAME {
                        self.namespaces[operand as usize]
                    } else {
                        0
                    };
                    for &item in &scratch.current {
                        match item {
                            ItemNode::DocRoot => {
                                if !tape.is_empty()
                                    && node_matches_cpu(tape, ItemNode::Elem(0), aux, ns, hash)
                                {
                                    scratch.next.push(ItemNode::Elem(0));
                                }
                            }
                            ItemNode::Elem(e) => {
                                if aux == NT_TEXT {
                                    if !tape.raw_text_slice(raw, e as usize).is_empty() {
                                        scratch.next.push(ItemNode::Elem(e));
                                    }
                                } else {
                                    let mut c = tape.spans[e as usize].first_child;
                                    while c != NO_NODE {
                                        if node_matches_cpu(tape, ItemNode::Elem(c), aux, ns, hash)
                                        {
                                            scratch.next.push(ItemNode::Elem(c));
                                        }
                                        c = tape.spans[c as usize].next_sibling;
                                    }
                                }
                            }
                            ItemNode::Attr { .. } => {}
                        }
                    }
                    std::mem::swap(&mut scratch.current, &mut scratch.next);
                }
                Op::Attr => {
                    scratch.next.clear();
                    for &item in &scratch.current {
                        if let ItemNode::Elem(elem) = item {
                            let sp = &tape.spans[elem as usize];
                            for a in sp.attr_first..sp.attr_first + u32::from(sp.attr_count) {
                                let an = ItemNode::Attr { elem, attr_idx: a };
                                if node_matches_cpu(tape, an, aux, 0, hash) {
                                    scratch.next.push(an);
                                }
                            }
                        }
                    }
                    std::mem::swap(&mut scratch.current, &mut scratch.next);
                }
                Op::SelfStep => {
                    let ns = if aux == NT_QNAME {
                        self.namespaces[operand as usize]
                    } else {
                        0
                    };
                    scratch
                        .current
                        .retain(|&item| node_matches_cpu(tape, item, aux, ns, hash));
                }
                Op::Parent => {
                    scratch.next.clear();
                    let ns = if aux == NT_QNAME {
                        self.namespaces[operand as usize]
                    } else {
                        0
                    };
                    for &item in &scratch.current {
                        let p = match item {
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
                        if let Some(pn) = p
                            && node_matches_cpu(tape, pn, aux, ns, hash)
                        {
                            scratch.next.push(pn);
                        }
                    }
                    std::mem::swap(&mut scratch.current, &mut scratch.next);
                }
                Op::Descendant => {
                    scratch.next.clear();
                    let include_self = flags != 0;
                    let ns = if aux == NT_QNAME {
                        self.namespaces[operand as usize]
                    } else {
                        0
                    };
                    for &item in &scratch.current {
                        if include_self && node_matches_cpu(tape, item, aux, ns, hash) {
                            scratch.next.push(item);
                        }
                        match item {
                            ItemNode::DocRoot => {
                                for idx in 0..tape.len() {
                                    let cn = ItemNode::Elem(idx as u32);
                                    if node_matches_cpu(tape, cn, aux, ns, hash) {
                                        scratch.next.push(cn);
                                    }
                                }
                            }
                            ItemNode::Elem(e) => {
                                let end = tape.spans[e as usize].subtree_end as usize;
                                for idx in (e as usize + 1)..end {
                                    let cn = ItemNode::Elem(idx as u32);
                                    if node_matches_cpu(tape, cn, aux, ns, hash) {
                                        scratch.next.push(cn);
                                    }
                                }
                            }
                            ItemNode::Attr { .. } => {}
                        }
                    }
                    std::mem::swap(&mut scratch.current, &mut scratch.next);
                }
                Op::Ancestor => {
                    scratch.next.clear();
                    let include_self = flags != 0;
                    let ns = if aux == NT_QNAME {
                        self.namespaces[operand as usize]
                    } else {
                        0
                    };
                    for &item in &scratch.current {
                        if include_self && node_matches_cpu(tape, item, aux, ns, hash) {
                            scratch.next.push(item);
                        }
                        if !matches!(item, ItemNode::DocRoot) {
                            let mut cur = match item {
                                ItemNode::DocRoot => NO_NODE,
                                ItemNode::Attr { elem, .. } => elem,
                                ItemNode::Elem(e) => tape.parents[e as usize],
                            };
                            while cur != NO_NODE {
                                let cn = ItemNode::Elem(cur);
                                if node_matches_cpu(tape, cn, aux, ns, hash) {
                                    scratch.next.push(cn);
                                }
                                cur = tape.parents[cur as usize];
                            }
                            if node_matches_cpu(tape, ItemNode::DocRoot, aux, ns, hash) {
                                scratch.next.push(ItemNode::DocRoot);
                            }
                        }
                    }
                    std::mem::swap(&mut scratch.current, &mut scratch.next);
                }
                Op::FilterStart => {
                    if scratch.current.is_empty() {
                        pc = operand as usize;
                    } else {
                        let cand_start = scratch.saved_nodes.len();
                        scratch.saved_nodes.extend_from_slice(&scratch.current);
                        let cand_end = scratch.saved_nodes.len();
                        let first = scratch.saved_nodes[cand_start];
                        scratch.ctx_stack.push(first);
                        scratch.loops.push(LoopState {
                            cand_start,
                            cand_end,
                            cursor: cand_start,
                            out_start: cand_end,
                            str_mark: 0,
                            acc: VmDecimal::ZERO,
                        });
                    }
                }
                Op::FilterNext => {
                    let st = scratch.loops.last_mut()?;
                    if reg {
                        let keep = scratch.saved_nodes[st.cursor];
                        scratch.saved_nodes.push(keep);
                    }
                    st.cursor += 1;
                    if st.cursor < st.cand_end {
                        let nxt = scratch.saved_nodes[st.cursor];
                        *scratch.ctx_stack.last_mut()? = nxt;
                        pc = operand as usize;
                    } else {
                        let st = scratch.loops.pop()?;
                        scratch.ctx_stack.pop();
                        scratch.current.clear();
                        scratch
                            .current
                            .extend_from_slice(&scratch.saved_nodes[st.out_start..]);
                        scratch.saved_nodes.truncate(st.cand_start);
                    }
                }
                Op::Exists => reg = !scratch.current.is_empty(),
                // A first-item shortcut loses cardinality. Let the interpreter handle
                // strict conversion, including the function name in any diagnostic.
                Op::TextNonEmpty | Op::NormCmpLit | Op::ContainsPaddedNorm
                | Op::StrFromPathFirst | Op::CastablePath
                    if numeric_mode == NumericMode::StrictXPath20 && scratch.current.len() > 1 =>
                {
                    return None;
                }
                Op::TextNonEmpty => {
                    reg = scratch
                        .current
                        .first()
                        .is_some_and(|&node| !node_str_cow(raw, tape, node).trim().is_empty());
                }
                Op::CountImm => {
                    let cmp = decode_cmp(aux);
                    reg = cmp_ord(cmp, scratch.current.len().cmp(&(operand as usize)));
                }
                Op::NodeBoolCmp => {
                    let cmp = decode_cmp(aux);
                    if is_val_cmp(cmp) && scratch.current.len() > 1 {
                        return None;
                    }
                    let target_b = flags != 0;
                    reg = false;
                    for &node in &scratch.current {
                        let nb = str_to_xs_bool(node_str_cow(raw, tape, node).trim());
                        let hit = match cmp {
                            CmpOp::GenEq | CmpOp::ValEq => nb == target_b,
                            CmpOp::GenNe | CmpOp::ValNe => nb != target_b,
                            _ => false,
                        };
                        if hit {
                            reg = true;
                            break;
                        }
                    }
                }
                Op::PushFocus => {
                    let [only] = scratch.current.as_slice() else { return None };
                    scratch.ctx_stack.push(*only);
                }
                Op::PopFocus => { scratch.ctx_stack.pop()?; }
                Op::PickNode => {
                    if aux == 1 {
                        if scratch.current.len() > 1 { return None; }
                    } else {
                        let selected = scratch.current.get(operand as usize).copied();
                        scratch.current.clear();
                        scratch.current.extend(selected);
                    }
                }
                Op::StrRemoveDots => scratch.str_pool.last_mut()?.retain(|c| c != '.'),
                Op::Number => {
                    let text = scratch.str_pool.pop()?;
                    scratch.dec_stack.push(Some(VmDecimal::parse_str(text.trim())?));
                }
                Op::IsNan => {
                    let nan = if flags == 1 {
                        let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                        match seq.first() {
                            None => true,
                            Some(XItem::Bool(..) | XItem::Dec(..)) => false,
                            Some(XItem::Num(n, _)) => n.is_nan(),
                            Some(XItem::Str(s, _)) => {
                                let t = s.trim();
                                VmDecimal::parse_str(t).is_none()
                                    && t.parse::<f64>().unwrap_or(f64::NAN).is_nan()
                            }
                            Some(XItem::Node { doc_id: 0, node }) => {
                                let cow = node_str_cow(raw, tape, *node);
                                let t = cow.trim();
                                VmDecimal::parse_str(t).is_none()
                                    && t.parse::<f64>().unwrap_or(f64::NAN).is_nan()
                            }
                            _ => return None,
                        }
                    } else {
                        let s = scratch.str_pool.pop()?;
                        let t = s.trim();
                        VmDecimal::parse_str(t).is_none()
                            && t.parse::<f64>().unwrap_or(f64::NAN).is_nan()
                    };
                    reg = matches!(decode_cmp(aux), CmpOp::GenEq | CmpOp::ValEq) == nan;
                }
                Op::CountDistinct => {
                    let values: std::collections::HashSet<_> = scratch.current.iter()
                        .map(|&n| node_str_cow(raw, tape, n)).collect();
                    scratch.dec_stack.push(Some(VmDecimal::from_i64(values.len() as i64)));
                }
                Op::RegexVar => {
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    let [XItem::Str(pattern, _)] = seq else { return None };
                    reg = CompiledRegex::compile(pattern, "").ok()?.is_xpath_match(&scratch.str_pool.pop()?);
                }
                Op::DateCmp => {
                    use crate::calendar::Temporal;
                    let b = Temporal::parse("date", &scratch.str_pool.pop()?)?;
                    let a = Temporal::parse("date", &scratch.str_pool.pop()?)?;
                    let Temporal::Seconds(delta) = a.difference(b)? else { return None };
                    reg = cmp_ord(decode_cmp(aux), delta.cmp(&0));
                }
                Op::CastablePath | Op::CastableString => {
                    let value = if op == Op::CastableString {
                        Some(std::borrow::Cow::Owned(scratch.str_pool.pop()?))
                    } else {
                        scratch.current.first().map(|&n| node_str_cow(raw, tape, n))
                    };
                    reg = value.is_some_and(|s| {
                        let t = s.trim();
                        match aux {
                            0 => VmDecimal::parse_str(t).is_some(),
                            1 => !t.is_empty() && t.parse::<i64>().is_ok(),
                            2 => matches!(t, "true" | "false" | "1" | "0"),
                            3 => true,
                            5 => crate::calendar::date(t).is_some(),
                            6 => crate::calendar::valid_time(t),
                            _ => !t.is_empty() && t.parse::<f64>().is_ok(),
                        }
                    });
                }
                // ---------------- String Stack ----------------
                Op::StrSeqSingletonStart => {
                    scratch.str_marks.push(scratch.str_pool.len());
                }
                Op::StrSeqFromPath => {
                    scratch.str_marks.push(scratch.str_pool.len());
                    for &node in &scratch.current {
                        scratch
                            .str_pool
                            .push(node_str_cow(raw, tape, node).into_owned());
                    }
                }
                Op::StrSeqFromVar => {
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    scratch.str_marks.push(scratch.str_pool.len());
                    for it in seq {
                        match it {
                            XItem::Node { doc_id: 0, node } => scratch
                                .str_pool
                                .push(node_str_cow(raw, tape, *node).into_owned()),
                            XItem::Str(s, _) => scratch.str_pool.push(s.clone()),
                            _ => return None,
                        }
                    }
                }
                Op::StrMapLoopStart => {
                    let mark = scratch.str_pool.len();
                    scratch.str_marks.push(mark);
                    if scratch.current.is_empty() {
                        pc = operand as usize;
                    } else {
                        let cand_start = scratch.saved_nodes.len();
                        scratch.saved_nodes.extend_from_slice(&scratch.current);
                        let cand_end = scratch.saved_nodes.len();
                        let first = scratch.saved_nodes[cand_start];
                        scratch.ctx_stack.push(first);
                        scratch.loops.push(LoopState {
                            cand_start,
                            cand_end,
                            cursor: cand_start,
                            out_start: cand_end,
                            str_mark: mark,
                            acc: VmDecimal::ZERO,
                        });
                    }
                }
                Op::StrMapLoopNext => {
                    let st = scratch.loops.last_mut()?;
                    let _ = st.str_mark;
                    st.cursor += 1;
                    if st.cursor < st.cand_end {
                        let nxt = scratch.saved_nodes[st.cursor];
                        *scratch.ctx_stack.last_mut()? = nxt;
                        pc = operand as usize;
                    } else {
                        let st = scratch.loops.pop()?;
                        scratch.ctx_stack.pop();
                        scratch.saved_nodes.truncate(st.cand_start);
                    }
                }
                Op::StrLit => {
                    scratch
                        .str_pool
                        .push(self.strings[operand as usize].clone());
                }
                Op::StrFromPathFirst => {
                    let s = scratch
                        .current
                        .first()
                        .map(|&n| node_str_cow(raw, tape, n).into_owned())
                        .unwrap_or_default();
                    scratch.str_pool.push(s);
                }
                Op::StrFromVarFirst => {
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    if numeric_mode == NumericMode::StrictXPath20 && seq.len() > 1 {
                        return None;
                    }
                    let s = match seq.first() {
                        None => String::new(),
                        Some(it) => item_str_main_doc(raw, tape, it)?,
                    };
                    scratch.str_pool.push(s);
                }
                Op::StrTransform => {
                    let top = scratch.str_pool.last_mut()?;
                    match aux {
                        ST_NORM_SPACE => {
                            *top = top.split_whitespace().collect::<Vec<_>>().join(" ");
                        }
                        ST_UPPER => *top = top.to_uppercase(),
                        _ => *top = top.to_lowercase(),
                    }
                }
                Op::StrSubAfter => {
                    let sb = scratch.str_pool.pop()?;
                    let sa = scratch.str_pool.pop()?;
                    let res = if sb.is_empty() {
                        sa
                    } else {
                        sa.split_once(&sb)
                            .map(|(_, s)| s.to_owned())
                            .unwrap_or_default()
                    };
                    scratch.str_pool.push(res);
                }
                Op::StrSubBefore => {
                    let sb = scratch.str_pool.pop()?;
                    let sa = scratch.str_pool.pop()?;
                    let res = if sb.is_empty() {
                        String::new()
                    } else {
                        sa.split_once(&sb)
                            .map(|(p, _)| p.to_owned())
                            .unwrap_or_default()
                    };
                    scratch.str_pool.push(res);
                }
                Op::StrSubSlice => {
                    let s = scratch.str_pool.pop()?;
                    let chars: Vec<char> = s.chars().collect();
                    let start_1 = (operand as i32) as isize;
                    let end_1 = if aux != 0 {
                        start_1 + ((flags as i16) as isize)
                    } else {
                        (chars.len() as isize) + 1
                    };
                    let lo = (start_1.max(1) - 1) as usize;
                    let hi = (end_1.max(1) - 1).min(chars.len() as isize) as usize;
                    let res = if lo < hi && lo < chars.len() {
                        chars[lo..hi].iter().collect()
                    } else {
                        String::new()
                    };
                    scratch.str_pool.push(res);
                }
                Op::StrConcat => {
                    let count = operand as usize;
                    let start = scratch.str_pool.len().checked_sub(count)?;
                    let joined: String = scratch.str_pool[start..].concat();
                    scratch.str_pool.truncate(start);
                    scratch.str_pool.push(joined);
                }
                Op::StrTranslate => {
                    let tv = scratch.str_pool.pop()?;
                    let mv = scratch.str_pool.pop()?;
                    let sv = scratch.str_pool.pop()?;
                    let map_chars: Vec<char> = mv.chars().collect();
                    let tr_chars: Vec<char> = tv.chars().collect();
                    let mut out = String::with_capacity(sv.len());
                    for ch in sv.chars() {
                        if let Some(idx) = map_chars.iter().position(|&mc| mc == ch) {
                            if idx < tr_chars.len() {
                                out.push(tr_chars[idx]);
                            }
                        } else {
                            out.push(ch);
                        }
                    }
                    scratch.str_pool.push(out);
                }
                Op::StrSeqCmp => {
                    let cmp = decode_cmp(aux);
                    let r_start = scratch.str_marks.pop()?;
                    let l_start = scratch.str_marks.pop()?;
                    let total_end = scratch.str_pool.len();
                    let l_slice = &scratch.str_pool[l_start..r_start];
                    let r_slice = &scratch.str_pool[r_start..total_end];
                    if is_val_cmp(cmp) && (l_slice.len() > 1 || r_slice.len() > 1) {
                        return None;
                    }
                    let mut hit = false;
                    'outer_s: for sa in l_slice {
                        for sb in r_slice {
                            if cmp_ord(cmp, sa.cmp(sb)) {
                                hit = true;
                                break 'outer_s;
                            }
                        }
                    }
                    reg = hit;
                    scratch.str_pool.truncate(l_start);
                }
                Op::StrPred2 => {
                    let sb = scratch.str_pool.pop()?;
                    let sa = scratch.str_pool.pop()?;
                    reg = match aux {
                        SP_CONTAINS => sa.contains(&sb),
                        SP_STARTS_WITH => sa.starts_with(&sb),
                        _ => sa.ends_with(&sb),
                    };
                }
                Op::StrRegexMatch => {
                    let s = scratch.str_pool.pop()?;
                    reg = self.regexes[operand as usize].is_xpath_match(&s);
                }
                Op::StrStatutory => {
                    match aux {
                        SC_ALLOWED_DEC_STR => {
                            let curr = scratch.str_pool.pop()?;
                            let val = scratch.str_pool.pop()?;
                            let max_d = pint_currency_decimals(&curr) as usize;
                            let actual_d = val.trim().split_once('.').map(|(_, f)| f.len()).unwrap_or(0);
                            reg = actual_d <= max_d;
                        }
                        SC_ALLOWED_DEC_IMM => {
                            let val = scratch.str_pool.pop()?;
                            let max_d = flags as usize;
                            let actual_d = val.trim().split_once('.').map(|(_, f)| f.len()).unwrap_or(0);
                            reg = actual_d <= max_d;
                        }
                        _ => {
                            let s = scratch.str_pool.pop()?;
                            let t = s.trim();
                            reg = match aux {
                                SC_ORGNR => valmatik_tape::hash::verify_swedish_orgnr(s.as_bytes()),
                                SC_GLN => verify_gs1_gln(s.as_bytes()),
                                SC_ABN => verify_australian_abn(s.as_bytes()),
                                SC_MOD11 => verify_norwegian_mod11(s.as_bytes()),
                                SC_MOD97_0208 => verify_belgian_0208(s.as_bytes()),
                                SC_IBAN => verify_iso13616_iban(s.as_bytes()),
                                SC_PIVA => {
                                    let body = t.strip_prefix("IT").unwrap_or(t);
                                    verify_italian_piva(body.as_bytes())
                                }
                                SC_PIVA_SE_IT => {
                                    if !t.starts_with("IT") {
                                        true
                                    } else {
                                        let body = t.strip_prefix("IT").unwrap_or(t);
                                        verify_italian_piva(body.as_bytes())
                                    }
                                }
                                SC_CODICE_IPA => {
                                    (t.len() == 6 || t.len() == 7)
                                        && t.chars().all(|c| c.is_ascii_alphanumeric())
                                }
                                SC_CF => {
                                    t.len() == 16
                                        || (t.len() == 11 && t.chars().all(|c| c.is_ascii_digit()))
                                }
                                _ => t.len() == 16,
                            };
                        }
                    }
                }
                Op::StrSingleNonEmpty => {
                    let s = scratch.str_pool.pop()?;
                    reg = !s.is_empty();
                }
                // ---------------- Decimal Stack ----------------
                Op::DecLit => {
                    scratch
                        .dec_stack
                        .push(Some(self.decimals[operand as usize]));
                }
                Op::DecFromPathFirst => {
                    if let Some(&first) = scratch.current.first() {
                        let s = node_str_cow(raw, tape, first);
                        let d = VmDecimal::parse_str(s.trim())?;
                        scratch.dec_stack.push(Some(d));
                    } else {
                        scratch.dec_stack.push(None);
                    }
                }
                Op::DecFromVar => {
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    if seq.is_empty() {
                        scratch.dec_stack.push(None);
                    } else if seq.len() == 1 {
                        let d = item_dec_main_doc(raw, tape, &seq[0])?;
                        scratch.dec_stack.push(Some(d));
                    } else {
                        return None;
                    }
                }
                Op::DecCountNodes => {
                    scratch
                        .dec_stack
                        .push(Some(VmDecimal::from_i64(scratch.current.len() as i64)));
                }
                Op::DecSumNodes => {
                    let mut acc = VmDecimal::ZERO;
                    for &node in &scratch.current {
                        let s = node_str_cow(raw, tape, node);
                        let d = VmDecimal::parse_str(s.trim())?;
                        acc = acc.checked_add(d)?;
                    }
                    scratch.dec_stack.push(Some(acc));
                }
                Op::DecSumLoopStart => {
                    if scratch.current.is_empty() {
                        scratch.dec_stack.push(Some(VmDecimal::ZERO));
                        pc = operand as usize;
                    } else {
                        let cand_start = scratch.saved_nodes.len();
                        scratch.saved_nodes.extend_from_slice(&scratch.current);
                        let cand_end = scratch.saved_nodes.len();
                        let first = scratch.saved_nodes[cand_start];
                        scratch.ctx_stack.push(first);
                        scratch.loops.push(LoopState {
                            cand_start,
                            cand_end,
                            cursor: cand_start,
                            out_start: cand_end,
                            str_mark: 0,
                            acc: VmDecimal::ZERO,
                        });
                    }
                }
                Op::DecSumLoopNext => {
                    let val = scratch.dec_stack.pop()?;
                    let st = scratch.loops.last_mut()?;
                    if let Some(d) = val {
                        st.acc = st.acc.checked_add(d)?;
                    }
                    st.cursor += 1;
                    if st.cursor < st.cand_end {
                        let nxt = scratch.saved_nodes[st.cursor];
                        *scratch.ctx_stack.last_mut()? = nxt;
                        pc = operand as usize;
                    } else {
                        let st = scratch.loops.pop()?;
                        scratch.ctx_stack.pop();
                        scratch.saved_nodes.truncate(st.cand_start);
                        scratch.dec_stack.push(Some(st.acc));
                    }
                }
                Op::DecStrLen => {
                    let s = scratch.str_pool.pop()?;
                    scratch
                        .dec_stack
                        .push(Some(VmDecimal::from_i64(s.chars().count() as i64)));
                }
                Op::DecUnary => {
                    let v = scratch.dec_stack.pop()?;
                    let out = v.map(|d| match aux {
                        DU_NEG => d.neg(),
                        DU_ABS => d.abs(),
                        DU_ROUND => d.xpath_round(),
                        DU_FLOOR => d.floor(),
                        DU_CEIL => d.ceiling(),
                        _ => {
                            if d.mantissa >= 0 {
                                d.floor()
                            } else {
                                d.ceiling()
                            }
                        }
                    });
                    scratch.dec_stack.push(out);
                }
                Op::DecRoundPrec => {
                    let v = scratch.dec_stack.pop()?;
                    let prec = (flags as i16) as i32;
                    let out = match v {
                        None => None,
                        Some(mut d) => {
                            if aux == 1 {
                                Some(d.round_half_to_even(prec))
                            } else {
                                let places = i32::from(d.scale).saturating_sub(prec);
                                if places <= 0 {
                                    Some(d)
                                } else if places > 38 {
                                    Some(VmDecimal::ZERO)
                                } else {
                                    let unit = 10_i128.pow(places as u32);
                                    let rem = d.mantissa.rem_euclid(unit);
                                    d.mantissa =
                                        d.mantissa.div_euclid(unit) + i128::from(rem >= unit / 2);
                                    d.scale = prec.max(0) as u8;
                                    if prec < 0 {
                                        d.mantissa = d
                                            .mantissa
                                            .checked_mul(10_i128.pow(prec.unsigned_abs()))?;
                                    }
                                    Some(d.normalize())
                                }
                            }
                        }
                    };
                    scratch.dec_stack.push(out);
                }
                Op::DecURound => {
                    if aux == 2 {
                        let curr = scratch.str_pool.pop()?;
                        scratch.dec_stack.push(Some(VmDecimal::from_i64(
                            pint_currency_decimals(&curr) as i64,
                        )));
                    } else {
                        let decs: i32 = if aux == 1 {
                            (flags as i16) as i32
                        } else {
                            let curr = scratch.str_pool.pop()?;
                            pint_currency_decimals(&curr)
                        };
                        let vv = scratch.dec_stack.pop()?;
                        let Some(dv) = vv else {
                            return None;
                        };
                        let p = decs.clamp(0, 12) as u32;
                        let factor = VmDecimal::from_i64(10i64.pow(p));
                        let res = dv
                            .checked_mul(factor)
                            .map(|x| x.xpath_round())
                            .and_then(|x| x.checked_div(factor))?;
                        scratch.dec_stack.push(Some(res));
                    }
                }
                Op::DecArith => {
                    let rb = scratch.dec_stack.pop()?;
                    let la = scratch.dec_stack.pop()?;
                    let out = match (la, rb) {
                        (None, _) | (_, None) => None,
                        (Some(da), Some(db)) => {
                            let res = match aux {
                                0 => da.checked_add(db)?,
                                1 => da.checked_sub(db)?,
                                2 => da.checked_mul(db)?,
                                3 => da.checked_div(db)?,
                                4 => {
                                    let q = da.checked_div(db)?;
                                    if q.mantissa >= 0 {
                                        q.floor()
                                    } else {
                                        q.ceiling()
                                    }
                                }
                                _ => {
                                    let q = da.checked_div(db)?;
                                    let qi = if q.mantissa >= 0 {
                                        q.floor()
                                    } else {
                                        q.ceiling()
                                    };
                                    let prod = qi.checked_mul(db)?;
                                    da.checked_sub(prod)?
                                }
                            };
                            Some(res)
                        }
                    };
                    scratch.dec_stack.push(out);
                }
                Op::DecCmp => {
                    let cmp = decode_cmp(aux);
                    let rb = scratch.dec_stack.pop()?;
                    let la = scratch.dec_stack.pop()?;
                    reg = match (la, rb) {
                        (Some(da), Some(db)) => cmp_ord(cmp, da.cmp(&db)),
                        _ => false,
                    };
                }
                Op::DecSeqCmpPath => {
                    let cmp = decode_cmp(aux);
                    let d_opt = scratch.dec_stack.pop()?;
                    if is_val_cmp(cmp) && scratch.current.len() > 1 {
                        return None;
                    }
                    let Some(d_fixed) = d_opt else {
                        reg = false;
                        continue;
                    };
                    let mut hit = false;
                    for &node in &scratch.current {
                        let s = node_str_cow(raw, tape, node);
                        let dn = VmDecimal::parse_str(s.trim())?;
                        let ord = if flags == 0 {
                            dn.cmp(&d_fixed)
                        } else {
                            d_fixed.cmp(&dn)
                        };
                        if cmp_ord(cmp, ord) {
                            hit = true;
                            break;
                        }
                    }
                    reg = hit;
                }
                Op::DecSeqCmpVar => {
                    let cmp = decode_cmp(aux);
                    let d_opt = scratch.dec_stack.pop()?;
                    let seq = lookup_var(operand, &scratch.bindings, &self.vars[operand as usize], locals, global_lets);
                    if is_val_cmp(cmp) && seq.len() > 1 {
                        return None;
                    }
                    let Some(d_fixed) = d_opt else {
                        reg = false;
                        continue;
                    };
                    let mut hit = false;
                    for it in seq {
                        let dn = item_dec_main_doc(raw, tape, it)?;
                        let ord = if flags == 0 {
                            dn.cmp(&d_fixed)
                        } else {
                            d_fixed.cmp(&dn)
                        };
                        if cmp_ord(cmp, ord) {
                            hit = true;
                            break;
                        }
                    }
                    reg = hit;
                }
                Op::DecUSlack => {
                    let slk = scratch.dec_stack.pop()?;
                    let val = scratch.dec_stack.pop()?;
                    let exp = scratch.dec_stack.pop()?;
                    let (Some(de), Some(dv)) = (exp, val) else {
                        return None;
                    };
                    let ds = slk.unwrap_or(VmDecimal::ZERO);
                    reg = de.checked_add(ds).is_some_and(|hi| hi >= dv)
                        && de.checked_sub(ds).is_some_and(|lo| lo <= dv);
                }
                Op::DecEbv => {
                    let v = scratch.dec_stack.pop()?;
                    reg = v.is_some_and(|d| !d.is_zero());
                }
                Op::PathCmpLit => {
                    let cmp = decode_cmp(aux);
                    if is_val_cmp(cmp) && scratch.current.len() > 1 {
                        return None;
                    }
                    let lit = self.strings[operand as usize].as_str();
                    let mut hit = false;
                    for &node in &scratch.current {
                        let s = node_str_cow(raw, tape, node);
                        let ok = match cmp {
                            CmpOp::GenEq | CmpOp::ValEq => s.as_ref() == lit,
                            CmpOp::GenNe | CmpOp::ValNe => s.as_ref() != lit,
                            _ => cmp_ord(cmp, s.as_ref().cmp(lit)),
                        };
                        if ok {
                            hit = true;
                            break;
                        }
                    }
                    reg = hit;
                }
                Op::NormCmpLit => {
                    let cmp = decode_cmp(aux);
                    let lit = self.strings[operand as usize].as_str();
                    let raw_first = scratch
                        .current
                        .first()
                        .map(|&n| node_str_cow(raw, tape, n))
                        .unwrap_or(std::borrow::Cow::Borrowed(""));
                    let eq = eq_transformed_str(raw_first.as_ref(), lit, flags);
                    reg = match cmp {
                        CmpOp::GenEq | CmpOp::ValEq => eq,
                        CmpOp::GenNe | CmpOp::ValNe => !eq,
                        _ => false,
                    };
                }
                Op::ContainsPaddedNorm => {
                    let hay = self.strings[operand as usize].as_str();
                    let raw_first = scratch
                        .current
                        .first()
                        .map(|&n| node_str_cow(raw, tape, n))
                        .unwrap_or(std::borrow::Cow::Borrowed(""));
                    reg = contains_padded_norm_zero_alloc(hay, raw_first.as_ref());
                }
            }
        }
        Some(reg)
    }
}

#[inline]
fn lookup_var<'a>(
    slot: u32,
    bindings: &'a [(u32, XItem)],
    name: &str,
    locals: &'a [(String, Vec<XItem>)],
    global_lets: &'a HashMap<String, Vec<XItem>>,
) -> &'a [XItem] {
    if let Some((_, item)) = bindings.iter().rev().find(|(idx, _)| *idx == slot) {
        return std::slice::from_ref(item);
    }
    for (k, v) in locals.iter().rev() {
        if k == name {
            return v.as_slice();
        }
    }
    global_lets.get(name).map_or(&[], Vec::as_slice)
}

#[inline]
fn ebv_items(seq: &[XItem]) -> bool {
    let Some(first) = seq.first() else {
        return false;
    };
    match first {
        XItem::Node { .. } => true,
        XItem::Bool(b, _) => *b,
        XItem::Dec(d, _) => !d.is_zero(),
        XItem::Num(n, _) => *n != 0.0 && !n.is_nan(),
        XItem::Temporal(..) => false,
        XItem::Str(s, _) => !s.is_empty(),
    }
}

#[inline]
fn str_to_xs_bool(trimmed: &str) -> bool {
    match trimmed {
        "true" | "1" => true,
        "false" | "0" | "" => false,
        _ => true,
    }
}

#[inline]
fn node_str_cow<'a>(raw: &'a [u8], tape: &'a DocumentTape, node: ItemNode) -> std::borrow::Cow<'a, str> {
    match node {
        ItemNode::DocRoot => {
            if tape.is_empty() {
                std::borrow::Cow::Borrowed("")
            } else {
                tape.element_string_value(raw, 0)
            }
        }
        ItemNode::Elem(idx) => tape.element_string_value(raw, idx as usize),
        ItemNode::Attr { attr_idx, .. } => tape.attr_string_value(raw, attr_idx as usize),
    }
}

#[inline]
fn item_str_main_doc(raw: &[u8], tape: &DocumentTape, it: &XItem) -> Option<String> {
    match it {
        XItem::Node { doc_id: 0, node } => Some(node_str_cow(raw, tape, *node).into_owned()),
        XItem::Node { .. } => None,
        XItem::Bool(b, _) => Some(if *b { "true".into() } else { "false".into() }),
        XItem::Dec(d, _) => Some(d.to_string()),
        XItem::Str(s, _) => Some(s.clone()),
        XItem::Num(..) | XItem::Temporal(..) => None,
    }
}

#[inline]
fn item_dec_main_doc(raw: &[u8], tape: &DocumentTape, it: &XItem) -> Option<VmDecimal> {
    match it {
        XItem::Dec(d, _) => Some(*d),
        XItem::Bool(b, _) => Some(if *b { VmDecimal::ONE } else { VmDecimal::ZERO }),
        XItem::Node { doc_id: 0, node } => VmDecimal::parse_str(node_str_cow(raw, tape, *node).trim()),
        XItem::Str(s, _) => VmDecimal::parse_str(s.trim()),
        XItem::Node { .. } | XItem::Num(..) | XItem::Temporal(..) => None,
    }
}

#[inline]
fn node_matches_cpu(tape: &DocumentTape, node: ItemNode, nt: u8, ns: u64, hash: u64) -> bool {
    match (node, nt) {
        (ItemNode::DocRoot, NT_NODE) => true,
        (ItemNode::DocRoot, _) => false,
        (_, NT_ANY | NT_NODE | NT_TEXT) => true,
        (ItemNode::Elem(e), NT_NS) => tape.ns_hashes[e as usize] == hash,
        (ItemNode::Elem(e), NT_QNAME) => {
            let j = e as usize;
            if tape.local_hashes[j] != hash {
                return false;
            }
            let n = tape.ns_hashes[j];
            ns == 0 || n == 0 || ns == n
        }
        (ItemNode::Attr { attr_idx, .. }, NT_NS) => tape.attrs[attr_idx as usize].ns_hash == hash,
        (ItemNode::Attr { attr_idx, .. }, NT_QNAME) => {
            tape.attrs[attr_idx as usize].local_hash == hash
        }
        _ => false,
    }
}

#[inline]
fn eq_transformed_str(raw_val: &str, lit: &str, mode: u16) -> bool {
    let norm = (mode & 1) != 0;
    let upper = (mode & 2) != 0;
    let lower = (mode & 4) != 0;
    if norm && !upper && !lower {
        let t = raw_val.trim_matches(char::is_whitespace);
        if !t.contains(char::is_whitespace) {
            return t == lit;
        }
        let mut rem = lit;
        for (i, w) in t.split_whitespace().enumerate() {
            if i > 0 {
                let Some(r) = rem.strip_prefix(' ') else {
                    return false;
                };
                rem = r;
            }
            let Some(r) = rem.strip_prefix(w) else {
                return false;
            };
            rem = r;
        }
        return rem.is_empty();
    }
    if norm && upper && raw_val.is_ascii() && lit.is_ascii() {
        let t = raw_val.trim_matches(|c: char| c.is_ascii_whitespace());
        if !t.bytes().any(|b| b.is_ascii_whitespace()) {
            return lit.bytes().all(|b| !b.is_ascii_lowercase()) && t.eq_ignore_ascii_case(lit);
        }
    }
    let mut s = if norm {
        raw_val.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        raw_val.to_owned()
    };
    if upper {
        s = s.to_uppercase();
    } else if lower {
        s = s.to_lowercase();
    }
    s == lit
}

#[inline]
fn contains_padded_norm_zero_alloc(haystack: &str, raw_val: &str) -> bool {
    let t = raw_val.trim_matches(char::is_whitespace);
    if t.is_empty() {
        return haystack.contains("  ");
    }
    if !t.contains(char::is_whitespace) {
        let hb = haystack.as_bytes();
        let tb = t.as_bytes();
        let need = tb.len() + 2;
        if hb.len() < need {
            return false;
        }
        let mut pos = 0;
        while let Some(rel) = haystack[pos..].find(t) {
            let idx = pos + rel;
            if idx > 0
                && hb[idx - 1] == b' '
                && idx + tb.len() < hb.len()
                && hb[idx + tb.len()] == b' '
            {
                return true;
            }
            pos = idx + 1;
            if pos + tb.len() >= hb.len() {
                break;
            }
        }
        return false;
    }
    let mut buf = String::with_capacity(t.len() + 2);
    buf.push(' ');
    for (i, w) in t.split_whitespace().enumerate() {
        if i > 0 {
            buf.push(' ');
        }
        buf.push_str(w);
    }
    buf.push(' ');
    haystack.contains(&buf)
}
