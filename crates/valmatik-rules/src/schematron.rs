//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `schematron.rs` — Multi-Layer ISO Schematron (`.sch` & `.xsl`) + Native **`VM-QL` (`.vmql`)**
//! Columnar Rule Compiler, Transpiler, and Provenance-Aware Diagnostic Runner.
//!
//! Capabilities:
//! 1. Compiles official unabridged ISO Schematron `.sch` files (including `<include href="..."/>`,
//!    `<let>`, `<xsl:function>`, `<value-of select="..."/>`, `<name/>`, `document('..._codedb.xml')`,
//!    and first-matching-rule-per-pattern semantics) directly to `VmExpr` graphs.
//! 2. Compiles pre-transformed XSLT Schematron `.xsl` / `.xslt` files (e.g. Saudi ZATCA 3.4.6).
//! 3. Compiles & transpiles ValMatik's engine-native **`VM-QL` (`.vmql`)** DSL — a compact,
//!    type-checked, namespace-boilerplate-free rule language designed specifically for ValMatik Studio
//!    and enterprise ERP/SAP customization, with automatic `.sch -> .vmql` conversion!
//! 4. Produces `ValidationReportV2` & `RichViolation` JSON 100% compatible with `valmatik.com` UI
//!    (Screenshots 1–3) PLUS sub-element `BlameTrace` (`line`, `end_line`, `column`, `focal_xpath`,
//!    `matched_tag`, `xml_snippet`, `actual_value`, `expected_value`, `missing_elements`, `formula_hint`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use super::vm_expr::{
    BlameTrace, EvalEnv, ExternalDoc, FocusCtx, ItemNode, NumericMode, UserFunction, VmExpr, XItem,
    parse_xpath as compile_xpath_to_vm_expr,
};
use valmatik_tape::hash::fnv1a_64;
use valmatik_tape::simd_indexer::{TagBucketIndex, index_xml_into_tape};
use valmatik_tape::tape::{DocumentTape, NO_NODE};
pub use valmatik_xsd::RichViolation;
use valmatik_xsd::xsd_regex::CompiledRegex;

#[derive(Debug, Clone)]
pub enum MsgSegment {
    Lit(String),
    ValueOf(VmExpr),
    NodeName(Option<VmExpr>),
}

#[derive(Debug, Clone)]
pub struct CompiledCheck {
    program: Option<crate::cpu::Program>,
    pub is_report: bool, // false = `<assert>` (fires when false), true = `<report>` (fires when true)
    pub id: String,
    pub flag: String, // "fatal" | "warning" | "info"
    pub test_raw: String,
    pub test_expr: VmExpr,
    pub message_tpl: Vec<MsgSegment>,
    pub custom_formula: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ContextBranch {
    DocRootOnly,
    Expr {
        raw: String,
        expr: VmExpr,
        /// Optional anchor local-name hash of the target element for O(1) `TagBucketIndex` rule skipping!
        leaf_local_hash: Option<u64>,
        slot: Option<usize>,
    },
}

#[derive(Debug, Clone)]
pub struct CompiledRule {
    pub context_raw: String,
    pub branches: Vec<ContextBranch>,
    pub lets: Vec<(String, String, VmExpr)>,
    pub checks: Vec<CompiledCheck>,
}

#[derive(Debug, Clone)]
pub struct CompiledPattern {
    pub id: String,
    pub lets: Vec<(String, String, VmExpr)>,
    pub rules: Vec<CompiledRule>,
}

#[derive(Debug, Clone)]
pub struct CompiledLayer {
    path_vm: crate::path_vm::PathVm,
    pub(crate) includes: std::collections::BTreeMap<String, Vec<u8>>,
    pub source_label: String, // e.g. "CEN (EN16931 1.3.16)"
    pub layer_key: String,    // e.g. "cen", "peppol", "national"
    pub ns_map: HashMap<String, u64>,
    pub global_lets: Vec<(String, String, VmExpr)>,
    pub user_funcs: HashMap<String, UserFunction>,
    pub patterns: Vec<CompiledPattern>,
    pub ext_docs: HashMap<String, (u16, Arc<ExternalDoc>)>,
    pub ext_by_id: Vec<Arc<ExternalDoc>>,
}

#[derive(Debug, Clone, Default)]
pub struct SeverityCounts {
    pub fatal: usize,
    pub warning: usize,
    pub info: usize,
}

#[derive(Debug, Clone)]
pub struct ValidationReportV2 {
    pub is_valid: bool,
    pub ruleset_label: String,
    pub elapsed_us: f64,
    pub node_count: usize,
    pub summary: SeverityCounts,
    pub breakdown: Vec<(String, SeverityCounts)>,
    pub violations: Vec<RichViolation>,
}

impl ValidationReportV2 {
    pub fn from_violations(
        ruleset_label: impl Into<String>,
        layer_keys: &[String],
        violations: Vec<RichViolation>,
        node_count: usize,
        elapsed_us: f64,
    ) -> Self {
        let mut summary = SeverityCounts::default();
        let mut bmap: Vec<(String, SeverityCounts)> = layer_keys
            .iter()
            .map(|k| (k.clone(), SeverityCounts::default()))
            .collect();

        for v in &violations {
            match v.flag.as_str() {
                "warning" => summary.warning += 1,
                "info" => summary.info += 1,
                _ => summary.fatal += 1,
            }
            if let Some((_, sc)) = bmap.iter_mut().find(|(k, _)| k == &v.layer_key) {
                match v.flag.as_str() {
                    "warning" => sc.warning += 1,
                    "info" => sc.info += 1,
                    _ => sc.fatal += 1,
                }
            } else {
                let mut sc = SeverityCounts::default();
                match v.flag.as_str() {
                    "warning" => sc.warning += 1,
                    "info" => sc.info += 1,
                    _ => sc.fatal += 1,
                }
                bmap.push((v.layer_key.clone(), sc));
            }
        }

        Self {
            is_valid: summary.fatal == 0,
            ruleset_label: ruleset_label.into(),
            elapsed_us,
            node_count,
            summary,
            breakdown: bmap,
            violations,
        }
    }

    /// Serializes directly to ValMatik Studio-compatible JSON (`isValid`, `summary`, `breakdown`, `errors` with `BlameTrace` fields!).
    pub fn to_valmatik_json(&self) -> String {
        let mut out = String::with_capacity(1024 + self.violations.len() * 512);
        out.push_str("{\n");
        out.push_str(&format!("  \"isValid\": {},\n", self.is_valid));
        out.push_str(&format!(
            "  \"rulesetLabel\": \"{}\",\n",
            json_escape(&self.ruleset_label)
        ));
        out.push_str(&format!(
            "  \"engine\": \"valmatik v{} (by Can Matik)\",\n  \"author\": \"Can Matik\",\n",env!("CARGO_PKG_VERSION")
        ));
        out.push_str(&format!("  \"elapsedMicros\": {:.2},\n", self.elapsed_us));
        out.push_str(&format!("  \"nodeCount\": {},\n", self.node_count));
        out.push_str(&format!(
            "  \"summary\": {{ \"fatal\": {}, \"warning\": {}, \"info\": {} }},\n",
            self.summary.fatal, self.summary.warning, self.summary.info
        ));

        out.push_str("  \"breakdown\": {");
        for (i, (k, sc)) in self.breakdown.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                " \"{}\": {{ \"fatal\": {}, \"warning\": {}, \"info\": {} }}",
                json_escape(k),
                sc.fatal,
                sc.warning,
                sc.info
            ));
        }
        out.push_str(" },\n");

        out.push_str("  \"errors\": {\n");
        for (g_idx, group_flag) in ["fatal", "warning", "info"].iter().enumerate() {
            out.push_str(&format!("    \"{}\": [", group_flag));
            let items: Vec<&RichViolation> = self
                .violations
                .iter()
                .filter(|v| v.flag == *group_flag)
                .collect();
            for (vi, v) in items.iter().enumerate() {
                if vi > 0 {
                    out.push(',');
                }
                out.push_str("\n      {\n");
                out.push_str(&v.spans.fields_json()); out.push_str(",\n");
                out.push_str(&format!(
                    "        \"source\": \"{}\",\n",
                    json_escape(&v.source)
                ));
                out.push_str(&format!("        \"id\": \"{}\",\n", json_escape(&v.id)));
                out.push_str(&format!(
                    "        \"flag\": \"{0}\", \"rawSeverity\": \"{0}\", \"effectiveSeverity\": \"{0}\",\n",
                    json_escape(&v.flag)
                ));
                out.push_str(&format!(
                    "        \"location\": \"{}\",\n",
                    json_escape(&v.location)
                ));
                out.push_str(&format!(
                    "        \"prettyXpath\": \"{}\",\n",
                    json_escape(&v.pretty_xpath)
                ));
                out.push_str(&format!(
                    "        \"focalXpath\": \"{}\",\n",
                    json_escape(&v.focal_xpath)
                ));
                out.push_str(&format!(
                    "        \"test\": \"{}\",\n",
                    json_escape(&v.test)
                ));
                out.push_str(&format!(
                    "        \"message\": \"{}\",\n",
                    json_escape(&v.message)
                ));
                out.push_str(&format!("        \"line\": {},\n", v.line));
                out.push_str(&format!("        \"endLine\": {},\n", v.end_line));
                out.push_str(&format!("        \"column\": {},\n", v.column));
                out.push_str(&format!(
                    "        \"matchedTag\": \"{}\",\n",
                    json_escape(&v.matched_tag)
                ));
                out.push_str(&format!(
                    "        \"xmlSnippet\": \"{}\",\n",
                    json_escape(&v.xml_snippet)
                ));
                out.push_str(&format!(
                    "        \"actualValue\": {},\n",
                    opt_json_str(&v.actual_value)
                ));
                out.push_str(&format!(
                    "        \"expectedValue\": {},\n",
                    opt_json_str(&v.expected_value)
                ));
                out.push_str(&format!(
                    "        \"formulaHint\": {},\n",
                    opt_json_str(&v.formula_hint)
                ));
                out.push_str("        \"missingElements\": [");
                for (mi, me) in v.missing_elements.iter().enumerate() {
                    if mi > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format!("\"{}\"", json_escape(me)));
                }
                out.push_str("]\n      }");
            }
            if !items.is_empty() {
                out.push_str("\n    ");
            }
            out.push(']');
            if g_idx < 2 {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  }\n}\n");
        out
    }
}

pub fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn opt_json_str(opt: &Option<String>) -> String {
    match opt {
        Some(s) => format!("\"{}\"", json_escape(s)),
        None => String::from("null"),
    }
}

impl CompiledLayer {
    pub fn compiled_test_count(&self) -> usize {
        self.patterns
            .iter()
            .flat_map(|p| &p.rules)
            .flat_map(|r| &r.checks)
            .filter(|c| c.program.is_some())
            .count()
    }

    fn prepare_paths(&mut self) {
        for check in self
            .patterns
            .iter_mut()
            .flat_map(|p| &mut p.rules)
            .flat_map(|r| &mut r.checks)
        {
            if !crate::cpu::expr_calls_user_func(&check.test_expr, &self.user_funcs) {
                check.program = crate::cpu::Program::compile(&check.test_expr);
            }
        }
        for branch in self
            .patterns
            .iter_mut()
            .flat_map(|p| &mut p.rules)
            .flat_map(|r| &mut r.branches)
        {
            if let ContextBranch::Expr { expr, slot, .. } = branch {
                *slot = self.path_vm.intern(expr);
            }
        }
    }

    /// Compiles an official ISO Schematron `.sch` file (including `<include>` and external `codedb.xml` dictionaries).
    pub fn compile_sch_file(
        path: &Path,
        source_label: impl Into<String>,
        layer_key: impl Into<String>,
    ) -> Result<Self, String> {
        let raw = std::fs::read(path)
            .map_err(|e| format!("Failed reading Schematron '{}': {}", path.display(), e))?;
        let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
        Self::compile_sch_bytes(&raw, Some(base_dir), source_label, layer_key)
    }

    pub fn compile_sch_bytes(
        raw: &[u8],
        base_dir: Option<&Path>,
        source_label: impl Into<String>,
        layer_key: impl Into<String>,
    ) -> Result<Self, String> {
        Self::compile_resources(
            raw,
            base_dir,
            source_label.into(),
            layer_key.into(),
            Default::default(),
            vec![],
        )
    }

    pub(crate) fn compile_resources(
        raw: &[u8],
        base_dir: Option<&Path>,
        source_label: String,
        layer_key: String,
        includes: std::collections::BTreeMap<String, Vec<u8>>,
        docs: Vec<(String, Vec<u8>)>,
    ) -> Result<Self, String> {
        let mut tape = DocumentTape::with_capacity(raw.len() / 36 + 64);
        index_xml_into_tape(raw, &mut tape)
            .map_err(|e| format!("Schematron XML syntax error: {}", e.message))?;
        if tape.is_empty() {
            return Err("Empty Schematron document".into());
        }

        let mut layer = CompiledLayer {
            path_vm: Default::default(),
            includes: Default::default(),
            source_label: source_label.into(),
            layer_key: layer_key.into(),
            ns_map: HashMap::new(),
            global_lets: Vec::new(),
            user_funcs: HashMap::new(),
            patterns: Vec::new(),
            ext_docs: HashMap::new(),
            ext_by_id: Vec::new(),
        };

        layer.includes = includes;
        for (name, bytes) in docs {
            let mut data = DocumentTape::with_capacity(bytes.len() / 36 + 32);
            index_xml_into_tape(&bytes, &mut data)
                .map_err(|e| format!("Code list {name}: {}", e.message))?;
            let id = u16::try_from(layer.ext_by_id.len() + 1).map_err(|_| "Too many code lists")?;
            let shared = Arc::new(ExternalDoc::index(bytes, data));
            layer.ext_by_id.push(shared.clone());
            layer.ext_docs.insert(name, (id, shared));
        }
        // Pre-seed standard XPath/XSD prefixes
        layer
            .ns_map
            .insert("xs".into(), fnv1a_64(b"http://www.w3.org/2001/XMLSchema"));
        layer
            .ns_map
            .insert("xsd".into(), fnv1a_64(b"http://www.w3.org/2001/XMLSchema"));
        layer.ns_map.insert(
            "fn".into(),
            fnv1a_64(b"http://www.w3.org/2005/xpath-functions"),
        );

        // 1. Collect xmlns attributes on root element AND `<ns prefix="..." uri="..."/>` children first
        collect_ns_declarations(raw, &tape, 0, &mut layer.ns_map);

        // 2. Scan raw text for `document('...xml')` references and pre-index external code databases!
        if let Some(dir) = base_dir {
            preload_external_documents(raw, dir, &mut layer);
        }

        // 3. Parse top-level children of `<schema>` (or `<xsl:stylesheet>`)
        let root_local = String::from_utf8_lossy(tape.local_name_slice(raw, 0)).into_owned();
        if root_local == "stylesheet" || root_local == "transform" {
            parse_xslt_stylesheet_node(raw, &tape, 0, &mut layer)?;
        } else {
            let mut state = SchematronParseState::default();
            parse_schema_children(raw, &tape, 0, base_dir, &mut layer, &mut state, 0)?;
            materialize_patterns(&state, &mut layer)?;
        }

        layer.link_calls()?;
        layer.prepare_paths();
        Ok(layer)
    }

    /// Compiles ValMatik's engine-native **`VM-QL` (`.vmql`)** DSL directly into a `CompiledLayer`!
    ///
    /// Syntax example:
    /// ```text
    /// namespace cbc = "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2";
    /// namespace cac = "urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2";
    /// let $currency = /*/cbc:DocumentCurrencyCode;
    ///
    /// rule BR-CO-10 [fatal] on cac:LegalMonetaryTotal {
    ///   assert xs:decimal(cbc:LineExtensionAmount) = round(sum(//(cac:InvoiceLine|cac:CreditNoteLine)/xs:decimal(cbc:LineExtensionAmount)) * 100) div 100
    ///     -> "[BR-CO-10]-Sum of Invoice line net amount (BT-106) = Σ Invoice line net amount (BT-131).";
    ///   explain "Σ (InvoiceLine / LineExtensionAmount) = LegalMonetaryTotal / LineExtensionAmount";
    /// }
    /// ```
    pub fn compile_vmql_str(
        src: &str,
        source_label: impl Into<String>,
        layer_key: impl Into<String>,
    ) -> Result<Self, String> {
        let mut layer = CompiledLayer {
            path_vm: Default::default(),
            includes: Default::default(),
            source_label: source_label.into(),
            layer_key: layer_key.into(),
            ns_map: HashMap::new(),
            global_lets: Vec::new(),
            user_funcs: HashMap::new(),
            patterns: Vec::new(),
            ext_docs: HashMap::new(),
            ext_by_id: Vec::new(),
        };
        layer
            .ns_map
            .insert("xs".into(), fnv1a_64(b"http://www.w3.org/2001/XMLSchema"));
        parse_vmql_into_layer(src, &mut layer)?;
        layer.link_calls()?;
        layer.prepare_paths();
        Ok(layer)
    }

    /// Transpiles any compiled `.sch` layer into clean, readable **ValMatik `VM-QL` (`.vmql`)** source code!
    pub fn transpile_to_vmql(&self, raw_ns_uris: &[(String, String)]) -> String {
        let mut out = String::with_capacity(8192);
        out.push_str(&format!(
            "// Auto-transpiled to ValMatik VM-QL v3.0 (Engine & DSL by Can Matik) from: {}\n",
            self.source_label
        ));
        out.push_str(&format!("// Layer key: {}\n\n", self.layer_key));
        for (pfx, uri) in raw_ns_uris {
            out.push_str(&format!("namespace {} = \"{}\";\n", pfx, uri));
        }
        if !raw_ns_uris.is_empty() {
            out.push('\n');
        }
        for (gname, graw, _) in &self.global_lets {
            out.push_str(&format!("let ${} = {};\n", gname, normalize_ws(graw)));
        }
        if !self.global_lets.is_empty() {
            out.push('\n');
        }
        for (pat_idx, pat) in self.patterns.iter().enumerate() {
            out.push_str(&format!(
                "// === Pattern {}: {} ===\n",
                pat_idx + 1,
                if pat.id.is_empty() {
                    "default"
                } else {
                    &pat.id
                }
            ));
            for (r_idx, rule) in pat.rules.iter().enumerate() {
                for (c_idx, chk) in rule.checks.iter().enumerate() {
                    let rid = if chk.id.is_empty() {
                        format!("RULE_{}_{}_{}", pat_idx + 1, r_idx + 1, c_idx + 1)
                    } else {
                        chk.id.clone()
                    };
                    out.push_str(&format!(
                        "rule {} [{}] on {} {{\n",
                        rid,
                        chk.flag,
                        rule.context_raw.trim()
                    ));
                    for (pname, praw, _) in &pat.lets {
                        out.push_str(&format!("  let ${} = {};\n", pname, normalize_ws(praw)));
                    }
                    for (rname, rraw, _) in &rule.lets {
                        out.push_str(&format!("  let ${} = {};\n", rname, normalize_ws(rraw)));
                    }
                    let kw = if chk.is_report { "forbid" } else { "assert" };
                    let msg_preview: String = chk
                        .message_tpl
                        .iter()
                        .map(|seg| match seg {
                            MsgSegment::Lit(s) => s.clone(),
                            MsgSegment::ValueOf(_) => String::from("{value}"),
                            MsgSegment::NodeName(_) => String::from("{name}"),
                        })
                        .collect();
                    out.push_str(&format!(
                        "  {} {}\n    -> \"{}\";\n",
                        kw,
                        chk.test_raw.trim(),
                        json_escape(msg_preview.trim())
                    ));
                    if let Some(fh) = infer_formula_hint(&rid, &chk.test_raw, &chk.custom_formula) {
                        out.push_str(&format!("  explain \"{}\";\n", json_escape(&fh)));
                    }
                    out.push_str("}\n\n");
                }
            }
        }
        out
    }

    /// Evaluates this compiled layer against an already-indexed `DocumentTape` + `TagBucketIndex`,
    /// appending rich root-cause violations into `out_violations`.
    pub fn evaluate_into(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        buckets: &TagBucketIndex,
        regex_cache: &mut HashMap<String, CompiledRegex>,
        out_violations: &mut Vec<RichViolation>,
    ) {
        self.evaluate_into_with_mode(
            raw,
            tape,
            buckets,
            regex_cache,
            NumericMode::ExactDecimal,
            out_violations,
        );
    }

    pub fn evaluate_into_with_mode(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        buckets: &TagBucketIndex,
        regex_cache: &mut HashMap<String, CompiledRegex>,
        numeric_mode: NumericMode,
        out_violations: &mut Vec<RichViolation>,
    ) {
        self.evaluate_patterns(
            raw,
            tape,
            buckets,
            regex_cache,
            numeric_mode,
            out_violations,
            None,
        );
    }

    /// Evaluate selected patterns when an incremental session has already proven
    /// all skipped patterns clean. The mask must correspond to this exact layer.
    pub fn evaluate_patterns(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        buckets: &TagBucketIndex,
        regex_cache: &mut HashMap<String, CompiledRegex>,
        numeric_mode: NumericMode,
        out_violations: &mut Vec<RichViolation>,
        enabled: Option<&[bool]>,
    ) {
        if tape.is_empty() {
            return;
        }

        #[cfg(not(target_arch = "wasm32"))]
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs() as i64);
        #[cfg(target_arch = "wasm32")]
        let epoch = None;
        let mut diagnostic = None;
        let mut line_index: Option<valmatik_xsd::location::LineIndex> = None;
        // Consume errors at their own evaluation boundary. A failed test has no
        // boolean result, and a failed binding is not an empty sequence.
        let evaluation_failure = |message: String, at: ItemNode, detail: String,
                                  index: &mut Option<valmatik_xsd::location::LineIndex>| {
            let elem = at.elem_idx();
            let (location, pretty_xpath) = tape.build_svrl_and_pretty_xpath(raw, elem);
            let li = index.get_or_insert_with(|| valmatik_xsd::location::LineIndex::build(raw));
            let (line, end_line, column, xml_snippet) = li.locate_details(raw, tape, elem);
            RichViolation {
                spans: valmatik_xsd::Locations::capture_with_index(raw, tape, elem, None, &[], false, li),
                source: self.source_label.clone(),
                layer_key: self.layer_key.clone(),
                id: message.split(':').next().unwrap_or("XPATH").into(),
                flag: "fatal".into(),
                location,
                focal_xpath: pretty_xpath.clone(),
                pretty_xpath,
                test: "XPath evaluation".into(),
                message: format!("{message} ({detail})"),
                line,
                end_line,
                column,
                matched_tag: String::from_utf8_lossy(tape.qname_slice(raw, elem)).into_owned(),
                xml_snippet,
                actual_value: None,
                expected_value: None,
                missing_elements: vec![],
                formula_hint: None,
            }
        };
        // 1. Evaluate global `<let>` variables sequentially against `DocRoot`
        let mut global_lets_map: HashMap<String, Vec<XItem>> =
            HashMap::with_capacity(self.global_lets.len());
        let root_focus = FocusCtx {
            doc_id: 0,
            item: ItemNode::DocRoot,
            pos: 1,
            size: 1,
            has_atomic_dot: false,
        };

        for (gname, _, gexpr) in &self.global_lets {
            let mut empty_locals = Vec::new();
            let val = {
                let mut env = EvalEnv {
                    buckets,
                    epoch,
                    diagnostic: &mut diagnostic,
                    main_raw: raw,
                    main_tape: tape,
                    ext_docs: &self.ext_docs,
                    ext_by_id: &self.ext_by_id,
                    user_funcs: &self.user_funcs,
                    global_lets: &global_lets_map,
                    rule_context_root: ItemNode::DocRoot,
                    regex_cache,
                    numeric_mode,
                };
                env.eval(gexpr, root_focus, &mut empty_locals, None)
            };
            if let Some(error) = diagnostic.take() {
                out_violations.push(evaluation_failure(
                    error, ItemNode::DocRoot, format!("global let ${gname}"), &mut line_index,
                ));
                return;
            }
            global_lets_map.insert(gname.clone(), val);
        }

        // 2. Execute each `<pattern>` with ISO/IEC 19757-3 first-matching-rule-per-pattern semantics!
        let mut scratch = crate::cpu::Scratch::default();
        let path_hits = self.path_vm.run(tape);
        let mut matched_elems = vec![false; tape.len() + 1]; // `0..tape.len()` = Elem, `tape.len()` = DocRoot
        let mut matched_attrs: HashSet<(u32, u32)> = HashSet::new();
        'patterns: for (index, pat) in self.patterns.iter().enumerate() {
            if enabled.is_some_and(|mask| mask.get(index) == Some(&false)) {
                continue;
            }
            matched_elems.fill(false);
            matched_attrs.clear();

            // Pattern-level `<let>` bindings
            let mut pat_locals: Vec<(String, Vec<XItem>)> = Vec::with_capacity(pat.lets.len() + 8);
            for (pname, _, pexpr) in &pat.lets {
                let mut env = EvalEnv {
                    buckets,
                    epoch,
                    diagnostic: &mut diagnostic,
                    main_raw: raw,
                    main_tape: tape,
                    ext_docs: &self.ext_docs,
                    ext_by_id: &self.ext_by_id,
                    user_funcs: &self.user_funcs,
                    global_lets: &global_lets_map,
                    rule_context_root: ItemNode::DocRoot,
                    regex_cache,
                    numeric_mode,
                };
                let v = env.eval(pexpr, root_focus, &mut pat_locals, None);
                if let Some(error) = diagnostic.take() {
                    out_violations.push(evaluation_failure(
                        error, ItemNode::DocRoot, format!("pattern let ${pname}"), &mut line_index,
                    ));
                    continue 'patterns;
                }
                pat_locals.push((pname.clone(), v));
            }
            let pat_locals_base_len = pat_locals.len();

            for rule in &pat.rules {
                // Quick O(1) TagBucket pre-check across branches!
                let mut candidate_nodes: Vec<ItemNode> = Vec::new();
                for br in &rule.branches {
                    match br {
                        ContextBranch::DocRootOnly => {
                            candidate_nodes.push(ItemNode::DocRoot);
                        }
                        ContextBranch::Expr {
                            slot: Some(slot), ..
                        } => path_hits.append(*slot, &mut candidate_nodes),
                        ContextBranch::Expr {
                            expr,
                            leaf_local_hash,
                            ..
                        } => {
                            if let Some(lh) = leaf_local_hash {
                                if buckets.get(*lh).is_empty() {
                                    // O(1) instant skip: zero elements with this local tag exist in the XML!
                                    continue;
                                }
                            }
                            let mut env = EvalEnv {
                                buckets,
                                epoch,
                                diagnostic: &mut diagnostic,
                                main_raw: raw,
                                main_tape: tape,
                                ext_docs: &self.ext_docs,
                                ext_by_id: &self.ext_by_id,
                                user_funcs: &self.user_funcs,
                                global_lets: &global_lets_map,
                                rule_context_root: ItemNode::DocRoot,
                                regex_cache,
                                numeric_mode,
                            };
                            pat_locals.truncate(pat_locals_base_len);
                            let seq = env.eval(expr, root_focus, &mut pat_locals, None);
                            if let Some(error) = diagnostic.take() {
                                out_violations.push(evaluation_failure(
                                    error, ItemNode::DocRoot, format!("context {}", rule.context_raw),
                                    &mut line_index,
                                ));
                                // First-match semantics depend on this candidate set.
                                continue 'patterns;
                            }
                            for it in seq {
                                if let XItem::Node { doc_id: 0, node } = it {
                                    candidate_nodes.push(node);
                                }
                            }
                        }
                    }
                }

                if candidate_nodes.is_empty() {
                    continue;
                }
                if rule.branches.len() > 1 {
                    candidate_nodes.sort();
                    candidate_nodes.dedup();
                }

                let total_candidates = candidate_nodes.len();
                'contexts: for (c_pos, ctx_node) in candidate_nodes.into_iter().enumerate() {
                    // Enforce ISO Schematron first-matching-rule-per-pattern!
                    let already_claimed = match ctx_node {
                        ItemNode::Elem(e) => {
                            let prev = matched_elems[e as usize];
                            matched_elems[e as usize] = true;
                            prev
                        }
                        ItemNode::DocRoot => {
                            let idx = tape.len();
                            let prev = matched_elems[idx];
                            matched_elems[idx] = true;
                            prev
                        }
                        ItemNode::Attr { elem, attr_idx } => {
                            !matched_attrs.insert((elem, attr_idx))
                        }
                    };
                    if already_claimed {
                        continue;
                    }

                    pat_locals.truncate(pat_locals_base_len);
                    let ctx_focus = FocusCtx {
                        doc_id: 0,
                        item: ctx_node,
                        pos: c_pos + 1,
                        size: total_candidates,
                        has_atomic_dot: false,
                    };

                    // Evaluate rule-level `<let>` bindings at `ctx_focus`
                    for (rname, _, rexpr) in &rule.lets {
                        let mut env = EvalEnv {
                            buckets,
                            epoch,
                            diagnostic: &mut diagnostic,
                            main_raw: raw,
                            main_tape: tape,
                            ext_docs: &self.ext_docs,
                            ext_by_id: &self.ext_by_id,
                            user_funcs: &self.user_funcs,
                            global_lets: &global_lets_map,
                            rule_context_root: ctx_node,
                            regex_cache,
                            numeric_mode,
                        };
                        let v = env.eval(rexpr, ctx_focus, &mut pat_locals, None);
                        if let Some(error) = diagnostic.take() {
                            out_violations.push(evaluation_failure(
                                error, ctx_node, format!("rule let ${rname}"), &mut line_index,
                            ));
                            continue 'contexts;
                        }
                        pat_locals.push((rname.clone(), v));
                    }

                    // Run all `<assert>` and `<report>` checks on `ctx_node`
                    for chk in &rule.checks {
                        // Fast path: evaluate WITHOUT `BlameTrace` allocation first!
                        let passed_ebv = if let Some(fast) = chk.program.as_ref().and_then(|program| {
                            program.run(
                                raw,
                                tape,
                                buckets,
                                ctx_node,
                                numeric_mode,
                                &pat_locals,
                                &global_lets_map,
                                &self.ext_docs,
                                &mut scratch,
                            )
                        }) {
                            fast
                        } else {
                            let mut env = EvalEnv {
                                buckets,
                                epoch,
                                diagnostic: &mut diagnostic,
                                main_raw: raw,
                                main_tape: tape,
                                ext_docs: &self.ext_docs,
                                ext_by_id: &self.ext_by_id,
                                user_funcs: &self.user_funcs,
                                global_lets: &global_lets_map,
                                rule_context_root: ctx_node,
                                regex_cache,
                                numeric_mode,
                            };
                            let res = env.eval(&chk.test_expr, ctx_focus, &mut pat_locals, None);
                            env.ebv(&res)
                        };

                        if let Some(error) = diagnostic.take() {
                            out_violations.push(evaluation_failure(
                                error, ctx_node, format!("rule {}", chk.id), &mut line_index,
                            ));
                            continue;
                        }
                        let triggered = if chk.is_report {
                            passed_ebv
                        } else {
                            !passed_ebv
                        };
                        if !triggered {
                            continue;
                        }

                        // Violation triggered! Re-evaluate ONLY this failing expression with `BlameTrace` enabled
                        // to extract exact root-cause sub-element, actual vs expected values, and missing tags!
                        let mut trace = BlameTrace::default();
                        let rendered_msg = {
                            let mut env = EvalEnv {
                                buckets,
                                epoch,
                                diagnostic: &mut diagnostic,
                                main_raw: raw,
                                main_tape: tape,
                                ext_docs: &self.ext_docs,
                                ext_by_id: &self.ext_by_id,
                                user_funcs: &self.user_funcs,
                                global_lets: &global_lets_map,
                                rule_context_root: ctx_node,
                                regex_cache,
                                numeric_mode,
                            };
                            let _ = env.eval(
                                &chk.test_expr,
                                ctx_focus,
                                &mut pat_locals,
                                Some(&mut trace),
                            );
                            render_message_tpl(
                                &mut env,
                                &chk.message_tpl,
                                ctx_focus,
                                &mut pat_locals,
                            )
                        };

                        if let Some(error) = diagnostic.take() {
                            out_violations.push(evaluation_failure(
                                error, ctx_node, format!("diagnostic for {}", chk.id), &mut line_index,
                            ));
                        }
                        let ctx_elem_idx = ctx_node.elem_idx();
                        let (svrl_loc, pretty_loc) =
                            tape.build_svrl_and_pretty_xpath(raw, ctx_elem_idx);

                        // Only origins on the primary tape qualify, including ancestors and sibling branches.
                        let focal_idx = trace.focal_elem.map(|f|f as usize).filter(|&i|i<tape.len()).unwrap_or(ctx_elem_idx);
                        let (_, focal_pretty) = tape.build_svrl_and_pretty_xpath(raw, focal_idx);
                        let li = line_index.get_or_insert_with(|| valmatik_xsd::location::LineIndex::build(raw));
                        let (line, end_line, column, snippet) =
                            li.locate_details(raw, tape, focal_idx);
                        let mut matched_tag =
                            String::from_utf8_lossy(tape.qname_slice(raw, focal_idx)).into_owned();
                        if let ItemNode::Attr { attr_idx, .. } = ctx_node {
                            let aname =
                                String::from_utf8_lossy(tape.attr_qname(raw, attr_idx as usize));
                            matched_tag = format!("{} @{}", matched_tag, aname);
                        } else if let Some(ref ma) = trace.matched_attr {
                            matched_tag = format!("{} @{}", matched_tag, ma);
                        }

                        trace.missing_paths.dedup();
                        let formula_hint =
                            infer_formula_hint(&chk.id, &chk.test_raw, &chk.custom_formula);

                        let spans = valmatik_xsd::Locations::capture_with_index(
                            raw,
                            tape,
                            focal_idx,
                            matched_tag.split_once(" @").map(|p| p.1),
                            &trace.contributors,
                            !trace.missing_paths.is_empty(),
                            li,
                        );
                        out_violations.push(RichViolation {
                            spans,
                            source: self.source_label.clone(),
                            layer_key: self.layer_key.clone(),
                            id: chk.id.clone(),
                            flag: chk.flag.clone(),
                            location: svrl_loc,
                            pretty_xpath: pretty_loc,
                            focal_xpath: focal_pretty,
                            test: normalize_ws(&chk.test_raw),
                            message: rendered_msg,
                            line,
                            end_line,
                            column,
                            matched_tag,
                            xml_snippet: snippet,
                            actual_value: trace.actual_value,
                            expected_value: trace.expected_value,
                            missing_elements: trace.missing_paths,
                            formula_hint,
                        });
                    }
                }
            }
        }
    }
}

fn infer_formula_hint(id: &str, test_raw: &str, custom: &Option<String>) -> Option<String> {
    if let Some(c) = custom {
        return Some(c.clone());
    }
    let up = id.to_ascii_uppercase();
    if up.contains("BR-CO-10") || up.contains("IBR-CO-10") {
        Some("Sum of Lines Verification: Σ (InvoiceLine / LineExtensionAmount) = LegalMonetaryTotal / LineExtensionAmount".into())
    } else if up.contains("BR-CO-11") || up.contains("IBR-CO-11") {
        Some("Allowances Verification: Σ (Document-level Allowance / Amount) = LegalMonetaryTotal / AllowanceTotalAmount".into())
    } else if up.contains("BR-CO-12") || up.contains("IBR-CO-12") {
        Some("Charges Verification: Σ (Document-level Charge / Amount) = LegalMonetaryTotal / ChargeTotalAmount".into())
    } else if up.contains("BR-CO-13") || up.contains("IBR-CO-13") {
        Some("Tax Exclusive Total Verification: LineExtensionAmount - AllowanceTotalAmount + ChargeTotalAmount = TaxExclusiveAmount".into())
    } else if up.contains("BR-CO-14") || up.contains("IBR-CO-14") {
        Some(
            "VAT Breakdown Sum Verification: Σ (TaxSubtotal / TaxAmount) = TaxTotal / TaxAmount"
                .into(),
        )
    } else if up.contains("BR-CO-15") || up.contains("IBR-CO-15") {
        Some("Tax Inclusive Total Verification: TaxExclusiveAmount (BT-109) + TaxAmount (BT-110) = TaxInclusiveAmount (BT-112)".into())
    } else if up.contains("BR-CO-16") || up.contains("IBR-CO-16") {
        Some("Payable Amount Verification: TaxInclusiveAmount (BT-112) - PrepaidAmount (BT-113) + PayableRoundingAmount (BT-114) = PayableAmount (BT-115)".into())
    } else if test_raw.contains("sum(") {
        Some(format!(
            "Columnar Aggregation Check: {}",
            normalize_ws(test_raw)
        ))
    } else {
        None
    }
}

fn render_message_tpl(
    env: &mut EvalEnv<'_>,
    tpl: &[MsgSegment],
    focus: FocusCtx,
    locals: &mut Vec<(String, Vec<XItem>)>,
) -> String {
    let mut raw_msg = String::new();
    for seg in tpl {
        match seg {
            MsgSegment::Lit(s) => raw_msg.push_str(s),
            MsgSegment::ValueOf(expr) => {
                let seq = env.eval(expr, focus, locals, None);
                for (i, it) in seq.iter().enumerate() {
                    if i > 0 {
                        raw_msg.push(' ');
                    }
                    raw_msg.push_str(&env.item_to_string(it));
                }
            }
            MsgSegment::NodeName(opt_path) => {
                let target = if let Some(pexpr) = opt_path {
                    env.eval(pexpr, focus, locals, None)
                        .first()
                        .and_then(|x| match *x {
                            XItem::Node { doc_id, node } => Some((doc_id, node)),
                            _ => None,
                        })
                } else {
                    Some((focus.doc_id, focus.item))
                };
                if let Some((0, ItemNode::Elem(e))) = target {
                    raw_msg.push_str(&String::from_utf8_lossy(
                        env.main_tape.qname_slice(env.main_raw, e as usize),
                    ));
                }
            }
        }
    }
    normalize_ws(&raw_msg)
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn collect_ns_declarations(
    raw: &[u8],
    tape: &DocumentTape,
    root_idx: usize,
    ns_map: &mut HashMap<String, u64>,
) {
    let sp = &tape.spans[root_idx];
    let mut end = raw.len();
    let mut idx = sp.byte_pos as usize;
    let mut in_q = 0u8;
    while idx < raw.len() {
        let b = raw[idx];
        if in_q != 0 {
            if b == in_q {
                in_q = 0;
            }
        } else if b == b'"' || b == b'\'' {
            in_q = b;
        } else if b == b'>' {
            end = idx;
            break;
        }
        idx += 1;
    }
    let tag_s = String::from_utf8_lossy(&raw[sp.byte_pos as usize..end]);
    for tok in tag_s.split_whitespace().skip(1) {
        if let Some(rest) = tok.strip_prefix("xmlns:") {
            if let Some((pfx, qv)) = rest.split_once('=') {
                let uri = qv.trim_matches(|c| c == '"' || c == '\'' || c == '/');
                ns_map.insert(pfx.to_string(), fnv1a_64(uri.as_bytes()));
            }
        }
    }
    let mut c = tape.spans[root_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        if tape.local_name_slice(raw, ci) == b"ns" {
            let pfx = get_attr(raw, tape, ci, "prefix").unwrap_or_default();
            let uri = get_attr(raw, tape, ci, "uri").unwrap_or_default();
            if !pfx.is_empty() && !uri.is_empty() {
                ns_map.insert(pfx, fnv1a_64(uri.as_bytes()));
            }
        }
        c = tape.spans[ci].next_sibling;
    }
}

fn preload_external_documents(raw: &[u8], base_dir: &Path, layer: &mut CompiledLayer) {
    let text = valmatik_tape::tape::decode_xml_entities(raw);
    let mut pos = 0;
    while let Some(idx) = text[pos..].find("document(") {
        let start = pos + idx + "document(".len();
        pos = start;
        let rest = text[start..].trim_start();
        let quote = match rest.chars().next() {
            Some(q @ ('\'' | '"')) => q,
            _ => continue,
        };
        if let Some(end_q) = rest[1..].find(quote) {
            let rel = &rest[1..1 + end_q];
            let base_name = rel.rsplit('/').next().unwrap_or(rel).to_string();
            if !base_name.is_empty() && !layer.ext_docs.contains_key(&base_name) {
                let candidate1 = base_dir.join(rel);
                let candidate2 = base_dir.join(&base_name);
                let found = if candidate1.exists() {
                    Some(candidate1)
                } else if candidate2.exists() {
                    Some(candidate2)
                } else {
                    // Fuzzy profile-aware codedb lookup (e.g. `Factur-X_1.09_EN16931_codedb.xml` -> `FACTUR-X_EN16931_codedb.xml`)
                    let up = base_name.to_ascii_uppercase();
                    let prof = ["BASIC-WL", "EXTENDED", "EN16931", "MINIMUM", "BASIC"]
                        .iter()
                        .find(|&&kw| up.contains(kw))
                        .copied();
                    let mut matched_p = None;
                    if let (true, Some(kw)) = (up.contains("CODEDB"), prof) {
                        if let Ok(rd) = std::fs::read_dir(base_dir) {
                            for ent in rd.flatten() {
                                let nm = ent.file_name().to_string_lossy().to_ascii_uppercase();
                                if nm.contains("CODEDB") && nm.contains(kw) {
                                    matched_p = Some(ent.path());
                                    break;
                                }
                            }
                        }
                    }
                    matched_p
                };
                if let Some(fp) = found {
                    if let Ok(eraw) = std::fs::read(&fp) {
                        let mut etape = DocumentTape::with_capacity(eraw.len() / 36 + 32);
                        if index_xml_into_tape(&eraw, &mut etape).is_ok() {
                            let doc_id = (layer.ext_by_id.len() + 1) as u16;
                            let rc = Arc::new(ExternalDoc::index(eraw, etape));
                            layer.ext_by_id.push(rc.clone());
                            layer.ext_docs.insert(base_name, (doc_id, rc));
                        }
                    }
                }
            }
        }
    }
}

fn get_attr(raw: &[u8], tape: &DocumentTape, elem_idx: usize, attr_local: &str) -> Option<String> {
    tape.get_attr_by_local_hash(elem_idx, fnv1a_64(attr_local.as_bytes()))
        .map(|ai| tape.attr_string_value(raw, ai).into_owned())
}

#[derive(Debug, Clone)]
enum RawMsgSegment {
    Lit(String),
    ValueOf(String),
    NodeName(Option<String>),
}

#[derive(Debug, Clone)]
enum RawRuleItem {
    Let(String, String),
    Extends(String),
    Check {
        is_report: bool,
        id: String,
        flag: String,
        test_raw: String,
        msg_segs: Vec<RawMsgSegment>,
    },
}

#[derive(Debug, Clone)]
struct RawRuleTemplate {
    context_raw: String,
    items: Vec<RawRuleItem>,
}

#[derive(Debug, Clone)]
struct RawPatternTemplate {
    declarations: Vec<(String, Option<String>)>,
    id: String,
    lets: Vec<(String, String)>,
    rules: Vec<RawRuleTemplate>,
}

#[derive(Debug, Clone)]
enum PendingPattern {
    Concrete(RawPatternTemplate),
    Instantiate {
        id: String,
        is_a: String,
        params: Vec<(String, String)>,
    },
}

#[derive(Debug, Default)]
struct SchematronParseState {
    abstract_rules: HashMap<String, RawRuleTemplate>,
    abstract_patterns: HashMap<String, RawPatternTemplate>,
    pending_patterns: Vec<PendingPattern>,
}

fn subst_params(input: &str, params: &[(String, String)]) -> String {
    if params.is_empty() || !input.contains('$') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < n {
        // Skip complete XPath literals (including doubled quotes) and nested comments.
        if matches!(bytes[i], b'\'' | b'"') || bytes[i..].starts_with(b"(:") {
            let begin = i;
            if bytes[i] == b'(' {
                let mut depth = 1;
                i += 2;
                while i < n && depth > 0 {
                    if bytes[i..].starts_with(b"(:") {
                        depth += 1;
                        i += 2;
                    } else if bytes[i..].starts_with(b":)") {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            } else {
                let quote = bytes[i];
                i += 1;
                while i < n {
                    i += 1;
                    if bytes[i - 1] == quote {
                        if bytes.get(i) != Some(&quote) {
                            break;
                        }
                        i += 1;
                    }
                }
            }
            out.push_str(&input[begin..i]);
            continue;
        }
        if bytes[i] == b'$' {
            let mut matched = None;
            for (k, v) in params {
                let kb = k.as_bytes();
                let end = i + 1 + kb.len();
                if !kb.is_empty()
                    && end <= n
                    && &bytes[i + 1..end] == kb
                    && (end == n || !is_param_name_char(bytes[end]))
                {
                    matched = Some((end, v.as_str()));
                    break;
                }
            }
            if let Some((end, val)) = matched {
                out.push_str(val);
                i = end;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[inline]
fn is_param_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':') || b >= 0x80
}

fn parse_schema_children(
    raw: &[u8],
    tape: &DocumentTape,
    parent_idx: usize,
    base_dir: Option<&Path>,
    layer: &mut CompiledLayer,
    state: &mut SchematronParseState,
    depth: usize,
) -> Result<(), String> {
    if depth > 48 {
        return Err("Schematron include depth exceeded".into());
    }
    collect_ns_declarations(raw, tape, parent_idx, &mut layer.ns_map);

    let mut c = tape.spans[parent_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = String::from_utf8_lossy(tape.local_name_slice(raw, ci)).into_owned();
        match tag.as_str() {
            "include" => {
                let href = get_attr(raw, tape, ci, "href").ok_or("Missing include href")?;
                let fname = href.rsplit('/').next().unwrap_or(&href);
                let (inc_raw, next_dir) = if let Some(dir) = base_dir {
                    let path = [
                        dir.join(&href),
                        dir.join(fname),
                        dir.parent().unwrap_or(dir).join(fname),
                    ]
                    .into_iter()
                    .find(|p| p.is_file())
                    .ok_or_else(|| format!("Unresolved Schematron include {href}"))?;
                    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
                    preload_external_documents(&data, path.parent().unwrap_or(dir), layer);
                    if layer
                        .includes
                        .insert(href.clone(), data.clone())
                        .is_some_and(|prev| prev != data)
                    {
                        return Err(format!("Ambiguous include {href}"));
                    }
                    (data, path.parent().map(Path::to_owned))
                } else {
                    (
                        layer
                            .includes
                            .get(&href)
                            .cloned()
                            .ok_or_else(|| format!("Unresolved embedded include {href}"))?,
                        None,
                    )
                };
                let mut inc_tape = DocumentTape::with_capacity(inc_raw.len() / 36 + 32);
                index_xml_into_tape(&inc_raw, &mut inc_tape)
                    .map_err(|e| format!("Included Schematron parse error: {}", e.message))?;
                if !inc_tape.is_empty() {
                    let inc_root = String::from_utf8_lossy(inc_tape.local_name_slice(&inc_raw, 0))
                        .into_owned();
                    if inc_root == "pattern" {
                        collect_pattern_node(&inc_raw, &inc_tape, 0, state)?;
                    } else if inc_root == "rule" {
                        if get_attr(&inc_raw, &inc_tape, 0, "abstract").as_deref() == Some("true") {
                            if let Some(aid) = get_attr(&inc_raw, &inc_tape, 0, "id") {
                                state
                                    .abstract_rules
                                    .insert(aid, collect_raw_rule_node(&inc_raw, &inc_tape, 0)?);
                            }
                        } else {
                            let rule = collect_raw_rule_node(&inc_raw, &inc_tape, 0)?;
                            state.pending_patterns.push(PendingPattern::Concrete(
                                RawPatternTemplate {
                                    id: fname.to_string(),
                                    declarations: Vec::new(),
                                    lets: Vec::new(),
                                    rules: vec![rule],
                                },
                            ));
                        }
                    } else {
                        parse_schema_children(
                            &inc_raw,
                            &inc_tape,
                            0,
                            next_dir.as_deref(),
                            layer,
                            state,
                            depth + 1,
                        )?;
                    }
                }
            }
            "let" => {
                if let (Some(name), Some(val_str)) = (
                    get_attr(raw, tape, ci, "name"),
                    get_attr(raw, tape, ci, "value"),
                ) {
                    let expr = compile_xpath_to_vm_expr(&val_str, &layer.ns_map)?;
                    layer.global_lets.push((name, val_str, expr));
                }
            }
            "variable" => {
                if let (Some(name), Some(sel_str)) = (
                    get_attr(raw, tape, ci, "name"),
                    get_attr(raw, tape, ci, "select"),
                ) {
                    let expr = compile_xpath_to_vm_expr(&sel_str, &layer.ns_map)?;
                    let local_n = name.split(':').next_back().unwrap_or(&name).to_string();
                    layer.global_lets.push((local_n, sel_str, expr));
                }
            }
            "function" => {
                parse_xsl_function(raw, tape, ci, &layer.ns_map, &mut layer.user_funcs)?;
            }
            "rules" => {
                // ISO Schematron 2020 <sch:rules> container for schema-wide abstract rules.
                let mut rc = tape.spans[ci].first_child;
                while rc != NO_NODE {
                    let rci = rc as usize;
                    if tape.local_name_slice(raw, rci) == b"rule"
                        && get_attr(raw, tape, rci, "abstract").as_deref() == Some("true")
                    {
                        if let Some(aid) = get_attr(raw, tape, rci, "id") {
                            state
                                .abstract_rules
                                .insert(aid, collect_raw_rule_node(raw, tape, rci)?);
                        }
                    }
                    rc = tape.spans[rci].next_sibling;
                }
            }
            "rule" => {
                if get_attr(raw, tape, ci, "abstract").as_deref() == Some("true") {
                    if let Some(aid) = get_attr(raw, tape, ci, "id") {
                        state
                            .abstract_rules
                            .insert(aid, collect_raw_rule_node(raw, tape, ci)?);
                    }
                }
            }
            "pattern" => {
                collect_pattern_node(raw, tape, ci, state)?;
            }
            _ => {}
        }
        c = tape.spans[ci].next_sibling;
    }
    Ok(())
}

fn parse_xsl_function(
    raw: &[u8],
    tape: &DocumentTape,
    fn_idx: usize,
    ns_map: &HashMap<String, u64>,
    user_funcs: &mut HashMap<String, UserFunction>,
) -> Result<(), String> {
    let fname = match get_attr(raw, tape, fn_idx, "name") {
        Some(n) => n,
        None => return Err("Missing xsl:function name".into()),
    };
    let mut params = Vec::new();
    let mut lets = Vec::new();
    let mut body_expr: Option<VmExpr> = None;

    let mut c = tape.spans[fn_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = String::from_utf8_lossy(tape.local_name_slice(raw, ci));
        match tag.as_ref() {
            "param" => {
                if let Some(pn) = get_attr(raw, tape, ci, "name") {
                    params.push(pn.split(':').next_back().unwrap_or(&pn).to_string());
                }
            }
            "variable" => {
                if let (Some(vn), Some(sel)) = (
                    get_attr(raw, tape, ci, "name"),
                    get_attr(raw, tape, ci, "select"),
                ) {
                    {
                        let ex = compile_xpath_to_vm_expr(&sel, ns_map)?;
                        lets.push((vn.split(':').next_back().unwrap_or(&vn).to_string(), ex));
                    }
                }
            }
            "sequence" | "value-of" => {
                if let Some(sel) = get_attr(raw, tape, ci, "select") {
                    {
                        let ex = compile_xpath_to_vm_expr(&sel, ns_map)?;
                        body_expr = Some(ex);
                    }
                }
            }
            "choose" => {
                if let Some(ex) = parse_xsl_choose_as_expr(raw, tape, ci, ns_map)? {
                    body_expr = Some(ex);
                }
            }
            _ => {}
        }
        c = tape.spans[ci].next_sibling;
    }

    if let Some(body) = body_expr {
        let local = fname.split(':').next_back().unwrap_or(&fname).to_string();
        let uf = UserFunction { params, lets, body };
        user_funcs.insert(fname, uf.clone());
        user_funcs.insert(local, uf);
    }
    Ok(())
}

fn parse_xsl_choose_as_expr(
    raw: &[u8],
    tape: &DocumentTape,
    choose_idx: usize,
    ns_map: &HashMap<String, u64>,
) -> Result<Option<VmExpr>, String> {
    let mut branches: Vec<(VmExpr, VmExpr)> = Vec::new();
    let mut otherwise = VmExpr::EmptySeq;
    let mut c = tape.spans[choose_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = String::from_utf8_lossy(tape.local_name_slice(raw, ci));
        if tag == "when" {
            if let Some(tstr) = get_attr(raw, tape, ci, "test") {
                {
                    let cond = compile_xpath_to_vm_expr(&tstr, ns_map)?;
                    if let Some(val) = extract_first_select_in_block(raw, tape, ci, ns_map)? {
                        branches.push((cond, val));
                    }
                }
            }
        } else if tag == "otherwise" {
            if let Some(val) = extract_first_select_in_block(raw, tape, ci, ns_map)? {
                otherwise = val;
            }
        }
        c = tape.spans[ci].next_sibling;
    }
    let mut acc = otherwise;
    for (cond, then_br) in branches.into_iter().rev() {
        acc = VmExpr::IfThenElse {
            cond: Box::new(cond),
            then_br: Box::new(then_br),
            else_br: Box::new(acc),
        };
    }
    Ok(Some(acc))
}

fn extract_first_select_in_block(
    raw: &[u8],
    tape: &DocumentTape,
    block_idx: usize,
    ns_map: &HashMap<String, u64>,
) -> Result<Option<VmExpr>, String> {
    let mut c = tape.spans[block_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = String::from_utf8_lossy(tape.local_name_slice(raw, ci));
        if matches!(tag.as_ref(), "sequence" | "value-of") {
            if let Some(sel) = get_attr(raw, tape, ci, "select") {
                {
                    let ex = compile_xpath_to_vm_expr(&sel, ns_map)?;
                    return Ok(Some(ex));
                }
            }
        } else if tag == "choose" {
            return parse_xsl_choose_as_expr(raw, tape, ci, ns_map);
        }
        c = tape.spans[ci].next_sibling;
    }
    Ok(None)
}

fn collect_pattern_node(
    raw: &[u8],
    tape: &DocumentTape,
    pat_idx: usize,
    state: &mut SchematronParseState,
) -> Result<(), String> {
    let id = get_attr(raw, tape, pat_idx, "id").unwrap_or_default();
    if let Some(is_a) = get_attr(raw, tape, pat_idx, "is-a") {
        let mut params = Vec::new();
        let mut c = tape.spans[pat_idx].first_child;
        while c != NO_NODE {
            let ci = c as usize;
            if tape.local_name_slice(raw, ci) == b"param" {
                if let (Some(n), Some(v)) = (
                    get_attr(raw, tape, ci, "name"),
                    get_attr(raw, tape, ci, "value"),
                ) {
                    params.push((n, v));
                }
            }
            c = tape.spans[ci].next_sibling;
        }
        // Longest parameter name first so `$foo_bar` wins over `$foo`.
        params.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        state.pending_patterns.push(PendingPattern::Instantiate {
            id,
            is_a,
            params,
        });
        return Ok(());
    }

    let is_abstract = get_attr(raw, tape, pat_idx, "abstract").as_deref() == Some("true");
    let mut lets = Vec::new();
    let mut rules = Vec::new();
    let mut declarations = Vec::new();
    let mut c = tape.spans[pat_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = String::from_utf8_lossy(tape.local_name_slice(raw, ci));
        match tag.as_ref() {
            "param" if is_abstract => {
                let name = get_attr(raw, tape, ci, "name")
                    .ok_or_else(|| format!("Missing parameter name in pattern '{id}'"))?;
                declarations.push((name, get_attr(raw, tape, ci, "value")));
            }
            "let" => {
                if let (Some(n), Some(v)) = (
                    get_attr(raw, tape, ci, "name"),
                    get_attr(raw, tape, ci, "value"),
                ) {
                    lets.push((n, v));
                }
            }
            "rules" => {
                // ISO Schematron 2020 <sch:rules> container for schema-wide abstract rules.
                let mut rc = tape.spans[ci].first_child;
                while rc != NO_NODE {
                    let rci = rc as usize;
                    if tape.local_name_slice(raw, rci) == b"rule"
                        && get_attr(raw, tape, rci, "abstract").as_deref() == Some("true")
                    {
                        if let Some(aid) = get_attr(raw, tape, rci, "id") {
                            state
                                .abstract_rules
                                .insert(aid, collect_raw_rule_node(raw, tape, rci)?);
                        }
                    }
                    rc = tape.spans[rci].next_sibling;
                }
            }
            "rule" => {
                if get_attr(raw, tape, ci, "abstract").as_deref() == Some("true") {
                    if let Some(aid) = get_attr(raw, tape, ci, "id") {
                        state
                            .abstract_rules
                            .insert(aid, collect_raw_rule_node(raw, tape, ci)?);
                    }
                } else {
                    rules.push(collect_raw_rule_node(raw, tape, ci)?);
                }
            }
            _ => {}
        }
        c = tape.spans[ci].next_sibling;
    }

    let tpl = RawPatternTemplate {
        declarations,
        id: id.clone(),
        lets,
        rules,
    };
    if is_abstract {
        if !id.is_empty() {
            state.abstract_patterns.insert(id, tpl);
        }
    } else {
        state.pending_patterns.push(PendingPattern::Concrete(tpl));
    }
    Ok(())
}

fn collect_raw_rule_node(
    raw: &[u8],
    tape: &DocumentTape,
    rule_idx: usize,
) -> Result<RawRuleTemplate, String> {
    let context_raw = get_attr(raw, tape, rule_idx, "context").unwrap_or_else(|| "/".into());
    let mut items = Vec::new();
    let mut c = tape.spans[rule_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = String::from_utf8_lossy(tape.local_name_slice(raw, ci));
        match tag.as_ref() {
            "let" => {
                if let (Some(n), Some(v)) = (
                    get_attr(raw, tape, ci, "name"),
                    get_attr(raw, tape, ci, "value"),
                ) {
                    items.push(RawRuleItem::Let(n, v));
                }
            }
            "extends" => {
                if let Some(r) = get_attr(raw, tape, ci, "rule") {
                    items.push(RawRuleItem::Extends(r));
                }
            }
            "assert" | "report" => {
                let is_report = tag == "report";
                let id = get_attr(raw, tape, ci, "id").unwrap_or_default();
                let raw_flag = get_attr(raw, tape, ci, "severity")
                    .or_else(|| get_attr(raw, tape, ci, "flag"))
                    .or_else(|| get_attr(raw, tape, ci, "role"))
                    .unwrap_or_else(|| "fatal".into());
                let flag = normalize_severity_flag(&raw_flag);
                let test_raw = get_attr(raw, tape, ci, "test")
                    .ok_or_else(|| format!("Missing test for {id}"))?;
                let msg_segs = extract_raw_message_tpl(raw, tape, ci);
                items.push(RawRuleItem::Check {
                    is_report,
                    id,
                    flag,
                    test_raw,
                    msg_segs,
                });
            }
            _ => {}
        }
        c = tape.spans[ci].next_sibling;
    }
    Ok(RawRuleTemplate { context_raw, items })
}

fn materialize_patterns(
    state: &SchematronParseState,
    layer: &mut CompiledLayer,
) -> Result<(), String> {
    for pending in &state.pending_patterns {
        let mut resolved = Vec::new();
        let (pat_id, tpl, params): (String, &RawPatternTemplate, &[(String, String)]) =
            match pending {
                PendingPattern::Concrete(t) => (t.id.clone(), t, &[]),
                PendingPattern::Instantiate { id, is_a, params } => {
                    let abs = state
                        .abstract_patterns
                        .get(is_a)
                        .ok_or_else(|| format!("Unknown abstract pattern '{is_a}'"))?;
                    let final_id = if id.is_empty() {
                        is_a.clone()
                    } else {
                        id.clone()
                    };
                    resolved.extend_from_slice(params);
                    for (name, default) in &abs.declarations {
                        if !params.iter().any(|(key, _)| key == name) {
                            let value = default.as_ref().ok_or_else(|| {
                                format!("Missing required parameter '{name}' for pattern '{is_a}'")
                            })?;
                            resolved.push((name.clone(), value.clone()));
                        }
                    }
                    (final_id, abs, resolved.as_slice())
                }
            };
        let mut lets = Vec::with_capacity(tpl.lets.len());
        for (n, v) in &tpl.lets {
            let sv = subst_params(v, params);
            let ex = compile_xpath_to_vm_expr(&sv, &layer.ns_map)?;
            lets.push((n.clone(), sv, ex));
        }
        let mut rules = Vec::with_capacity(tpl.rules.len());
        for raw_rule in &tpl.rules {
            let ctx = subst_params(&raw_rule.context_raw, params);
            let branches = parse_context_pattern(&ctx, &layer.ns_map)?;
            let mut rule_lets = Vec::new();
            let mut checks = Vec::new();
            let mut visiting = HashSet::new();
            expand_raw_rule_items(
                &raw_rule.items,
                &state.abstract_rules,
                &layer.ns_map,
                params,
                &mut visiting,
                &mut rule_lets,
                &mut checks,
            )?;
            rules.push(CompiledRule {
                context_raw: ctx,
                branches,
                lets: rule_lets,
                checks,
            });
        }
        let mut pat = CompiledPattern {
            id: pat_id,
            lets,
            rules,
        };
        if pat.rules.is_empty() && !pat.lets.is_empty() {
            layer.global_lets.extend(std::mem::take(&mut pat.lets));
        }
        layer.patterns.push(pat);
    }
    Ok(())
}

fn expand_raw_rule_items(
    items: &[RawRuleItem],
    abstract_rules: &HashMap<String, RawRuleTemplate>,
    ns_map: &HashMap<String, u64>,
    params: &[(String, String)],
    visiting: &mut HashSet<String>,
    out_lets: &mut Vec<(String, String, VmExpr)>,
    out_checks: &mut Vec<CompiledCheck>,
) -> Result<(), String> {
    for item in items {
        match item {
            RawRuleItem::Let(n, v) => {
                let sv = subst_params(v, params);
                let ex = compile_xpath_to_vm_expr(&sv, ns_map)?;
                out_lets.push((n.clone(), sv, ex));
            }
            RawRuleItem::Extends(rule_id) => {
                let target_id = subst_params(rule_id, params);
                if !visiting.insert(target_id.clone()) {
                    return Err(format!("Cyclic abstract rule extends '{target_id}'"));
                }
                let abs = abstract_rules
                    .get(&target_id)
                    .ok_or_else(|| format!("Unknown abstract rule '{target_id}'"))?;
                expand_raw_rule_items(
                    &abs.items,
                    abstract_rules,
                    ns_map,
                    params,
                    visiting,
                    out_lets,
                    out_checks,
                )?;
                visiting.remove(&target_id);
            }
            RawRuleItem::Check {
                is_report,
                id,
                flag,
                test_raw,
                msg_segs,
            } => {
                let stest = subst_params(test_raw, params);
                let test_expr = compile_xpath_to_vm_expr(&stest, ns_map).map_err(|e| {
                    format!("Rule '{}' test XPath error in `{}`: {}", id, stest, e)
                })?;
                let mut compiled_msg = Vec::with_capacity(msg_segs.len());
                for seg in msg_segs {
                    match seg {
                        RawMsgSegment::Lit(s) => {
                            compiled_msg.push(MsgSegment::Lit(s.clone()));
                        }
                        RawMsgSegment::ValueOf(sel) => {
                            let ssel = subst_params(sel, params);
                            compiled_msg.push(MsgSegment::ValueOf(
                                compile_xpath_to_vm_expr(&ssel, ns_map)?,
                            ));
                        }
                        RawMsgSegment::NodeName(opt_p) => {
                            let pexpr = opt_p
                                .as_ref()
                                .map(|ps| {
                                    let sp = subst_params(ps, params);
                                    compile_xpath_to_vm_expr(&sp, ns_map)
                                })
                                .transpose()?;
                            compiled_msg.push(MsgSegment::NodeName(pexpr));
                        }
                    }
                }
                out_checks.push(CompiledCheck {
                    program: None,
                    is_report: *is_report,
                    id: id.clone(),
                    flag: flag.clone(),
                    test_raw: stest,
                    test_expr,
                    message_tpl: compiled_msg,
                    custom_formula: None,
                });
            }
        }
    }
    Ok(())
}

fn normalize_severity_flag(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    if low.contains("warn") {
        String::from("warning")
    } else if low.contains("info") || low.contains("information") || low.contains("notice") {
        String::from("info")
    } else {
        String::from("fatal")
    }
}

/// Extracts mixed raw text + `<value-of select="..."/>` + `<name path="..."/>` from raw XML slice of `<assert>`/`<report>`.
fn extract_raw_message_tpl(
    raw: &[u8],
    tape: &DocumentTape,
    check_idx: usize,
) -> Vec<RawMsgSegment> {
    let sp = &tape.spans[check_idx];
    if sp.first_child == NO_NODE {
        return vec![RawMsgSegment::Lit(
            tape.element_string_value(raw, check_idx).into_owned(),
        )];
    }

    // Find end `>` of opening `<assert ...>` tag
    let mut p = sp.byte_pos as usize;
    let mut in_q: u8 = 0;
    while p < raw.len() {
        let b = raw[p];
        if in_q != 0 {
            if b == in_q {
                in_q = 0;
            }
        } else if b == b'"' || b == b'\'' {
            in_q = b;
        } else if b == b'>' {
            p += 1;
            break;
        }
        p += 1;
    }

    // Walk direct children (`<value-of>`, `<name>`, `<emph>`, etc.) interleaved with raw text
    let mut segs = Vec::new();
    let mut cursor = p;
    let mut c = sp.first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let csp = &tape.spans[ci];
        let cstart = csp.byte_pos as usize;
        if cstart > cursor && cstart <= raw.len() {
            let txt = valmatik_tape::tape::decode_xml_entities(&raw[cursor..cstart]).into_owned();
            if !txt.is_empty() {
                segs.push(RawMsgSegment::Lit(txt));
            }
        }
        let ctag = String::from_utf8_lossy(tape.local_name_slice(raw, ci));
        if ctag == "value-of" {
            if let Some(sel) = get_attr(raw, tape, ci, "select") {
                segs.push(RawMsgSegment::ValueOf(sel));
            }
        } else if ctag == "name" {
            segs.push(RawMsgSegment::NodeName(get_attr(raw, tape, ci, "path")));
        } else {
            let inner = tape.element_string_value(raw, ci).into_owned();
            if !inner.is_empty() {
                segs.push(RawMsgSegment::Lit(inner));
            }
        }
        cursor = (csp.close_end_pos as usize).max(cstart);
        c = csp.next_sibling;
    }

    // Trailing text before `</assert>` / `</report>`
    let close_limit = (sp.close_end_pos as usize).min(raw.len());
    if cursor < close_limit {
        if let Some(rel_lt) = raw[cursor..close_limit].iter().rposition(|&b| b == b'<') {
            let end_txt = cursor + rel_lt;
            if end_txt > cursor {
                let txt =
                    valmatik_tape::tape::decode_xml_entities(&raw[cursor..end_txt]).into_owned();
                if !txt.is_empty() {
                    segs.push(RawMsgSegment::Lit(txt));
                }
            }
        }
    }

    segs
}

/// Splits top-level `|` union branches in `<rule context="...">` and compiles each XSLT pattern branch.
pub fn compile_context_pattern(
    ctx: &str,
    ns: &HashMap<String, u64>,
) -> Result<Vec<ContextBranch>, String> {
    let branches = parse_context_pattern(ctx, ns)?;
    for br in &branches {
        if let ContextBranch::Expr { expr, .. } = br {
            crate::analysis::link(expr, &HashMap::new())?
        }
    }
    Ok(branches)
}
fn parse_context_pattern(
    ctx_str: &str,
    ns_map: &HashMap<String, u64>,
) -> Result<Vec<ContextBranch>, String> {
    let parts = split_top_level_pipe(ctx_str);
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        if t == "/" {
            out.push(ContextBranch::DocRootOnly);
            continue;
        }
        let xpath_src = if is_root_anchored_context(t) {
            t.to_string()
        } else {
            format!("//{}", t)
        };
        let expr = compile_xpath_to_vm_expr(&xpath_src, ns_map)
            .map_err(|e| format!("Context pattern compile error in `{}`: {}", t, e))?;
        let leaf_local_hash = extract_anchor_leaf_local_hash(&expr);
        out.push(ContextBranch::Expr {
            raw: t.to_string(),
            expr,
            leaf_local_hash,
            slot: None,
        });
    }
    Ok(out)
}

/// Returns true when a Schematron context branch is already anchored at the document root,
/// including parenthesized unions such as `(/a | /b)[$flag]` where every branch starts with `/`.
fn is_root_anchored_context(s: &str) -> bool {
    let t = s.trim();
    if t.starts_with('/') {
        return true;
    }
    if !t.starts_with('(') {
        return false;
    }
    let bytes = t.as_bytes();
    let mut depth = 0i32;
    let mut in_q: u8 = 0;
    let mut close = None;
    for (i, &c) in bytes.iter().enumerate() {
        if in_q != 0 {
            if c == in_q {
                in_q = 0;
            }
        } else {
            match c {
                b'\'' | b'"' => in_q = c,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    let Some(end) = close else {
        return false;
    };
    let rest = t[end + 1..].trim_start();
    if !rest.is_empty() && !rest.starts_with('[') && !rest.starts_with('/') {
        return false;
    }
    let parts = split_top_level_pipe(&t[1..end]);
    !parts.is_empty() && parts.iter().all(|p| is_root_anchored_context(p))
}

fn split_top_level_pipe(s: &str) -> Vec<&str> {
    let mut res = Vec::new();
    let bytes = s.as_bytes();
    let mut p_depth = 0i32;
    let mut b_depth = 0i32;
    let mut in_q: u8 = 0;
    let mut last = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if in_q != 0 {
            if c == in_q {
                in_q = 0;
            }
        } else {
            match c {
                b'\'' | b'"' => in_q = c,
                b'(' => p_depth += 1,
                b')' => p_depth -= 1,
                b'[' => b_depth += 1,
                b']' => b_depth -= 1,
                b'|' if p_depth == 0 && b_depth == 0 => {
                    res.push(&s[last..i]);
                    last = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    res.push(&s[last..]);
    res
}

fn extract_anchor_leaf_local_hash(expr: &VmExpr) -> Option<u64> {
    match expr {
        VmExpr::AxisStep {
            axis:
                super::vm_expr::Axis::Child
                | super::vm_expr::Axis::Descendant
                | super::vm_expr::Axis::SelfAxis,
            test,
        } => match test {
            super::vm_expr::NameTest::LocalOnly(lh, _)
            | super::vm_expr::NameTest::QName(_, lh, _) => Some(*lh),
            _ => None,
        },
        VmExpr::Filter { base, .. } => extract_anchor_leaf_local_hash(base),
        VmExpr::MapSlash { right, .. } => extract_anchor_leaf_local_hash(right),
        _ => None,
    }
}

/// Parses pre-compiled XSLT Schematron `.xsl` / `.xslt` stylesheets (such as Saudi ZATCA 3.4.6).
fn parse_xslt_stylesheet_node(
    raw: &[u8],
    tape: &DocumentTape,
    root_idx: usize,
    layer: &mut CompiledLayer,
) -> Result<(), String> {
    let mut rules = Vec::new();
    let mut c = tape.spans[root_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = String::from_utf8_lossy(tape.local_name_slice(raw, ci));
        if tag == "variable" {
            if let (Some(n), Some(sel)) = (
                get_attr(raw, tape, ci, "name"),
                get_attr(raw, tape, ci, "select"),
            ) {
                {
                    let ex = compile_xpath_to_vm_expr(&sel, &layer.ns_map)?;
                    let local_n = n.split(':').next_back().unwrap_or(&n).to_string();
                    layer.global_lets.push((local_n, sel, ex));
                }
            }
        } else if tag == "function" {
            parse_xsl_function(raw, tape, ci, &layer.ns_map, &mut layer.user_funcs)?;
        } else if tag == "template" {
            if let Some(m) = get_attr(raw, tape, ci, "match") {
                let mut checks = Vec::new();
                collect_xslt_svrl_asserts(raw, tape, ci, &layer.ns_map, &mut checks)?;
                if !checks.is_empty() {
                    {
                        let branches = parse_context_pattern(&m, &layer.ns_map)?;
                        let mut lets = Vec::new();
                        for j in ci + 1..tape.spans[ci].subtree_end as usize {
                            if tape.local_name_slice(raw, j) == b"variable"
                                && tape.local_name_slice(raw, tape.parents[j] as usize) == b"rule"
                            {
                                let n = get_attr(raw, tape, j, "name")
                                    .ok_or("Missing variable name")?;
                                let select = get_attr(raw, tape, j, "select")
                                    .ok_or("Missing variable expression")?;
                                let expr = compile_xpath_to_vm_expr(&select, &layer.ns_map)?;
                                lets.push((n, select, expr));
                            }
                        }
                        rules.push(CompiledRule {
                            context_raw: m,
                            branches,
                            lets,
                            checks,
                        });
                    }
                }
            }
        }
        c = tape.spans[ci].next_sibling;
    }
    if !rules.is_empty() {
        layer.patterns.push(CompiledPattern {
            id: "xslt-compiled".into(),
            lets: Vec::new(),
            rules,
        });
    }
    Ok(())
}

// Compile the conditions that lead to each emitted SVRL diagnostic. Wrapping
// inner guards before outer selects preserves the focus for nested for-each.
fn collect_xslt_svrl_asserts(
    raw: &[u8],
    tape: &DocumentTape,
    template: usize,
    ns: &HashMap<String, u64>,
    checks: &mut Vec<CompiledCheck>,
) -> Result<(), String> {
    for i in template + 1..tape.spans[template].subtree_end as usize {
        let kind = tape.local_name_slice(raw, i);
        if !matches!(kind, b"failed-assert" | b"successful-report") {
            continue;
        }
        let id = get_attr(raw, tape, i, "id").unwrap_or_default();
        let flag = normalize_severity_flag(
            &get_attr(raw, tape, i, "flag").unwrap_or_else(|| "fatal".into()),
        );
        let mut expr = String::from("true()");
        let mut parent = tape.parents[i] as usize;
        while parent != template {
            let tag = tape.local_name_slice(raw, parent);
            if matches!(tag, b"when" | b"otherwise") {
                let choose = tape.parents[parent] as usize;
                let mut prior = tape.spans[choose].first_child;
                while prior != NO_NODE && prior as usize != parent {
                    let j = prior as usize;
                    if tape.local_name_slice(raw, j) == b"when" {
                        let condition =
                            get_attr(raw, tape, j, "test").ok_or("Missing xsl:when test")?;
                        // The per-pattern claim bitmap implements the wrapper
                        // inserted by SchXslt for its next-match dispatch.
                        if !condition.starts_with("$schxslt:patterns-matched[") {
                            expr = format!("not({condition}) and ({expr})");
                        }
                    }
                    prior = tape.spans[j].next_sibling;
                }
            }
            if matches!(tag, b"when" | b"if") {
                let test = get_attr(raw, tape, parent, "test").ok_or("Missing XSLT condition")?;
                expr = format!("({test}) and ({expr})");
            } else if tag == b"for-each" {
                let select =
                    get_attr(raw, tape, parent, "select").ok_or("Missing xsl:for-each select")?;
                expr = format!("exists(({select})[boolean({expr})])");
            }
            parent = tape.parents[parent] as usize;
        }
        let test_expr = compile_xpath_to_vm_expr(&expr, ns).map_err(|e| format!("{id}: {e}"))?;
        checks.push(CompiledCheck {
            program: None,
            is_report: true,
            id,
            flag,
            test_raw: expr,
            test_expr,
            message_tpl: vec![MsgSegment::Lit(extract_svrl_text(raw, tape, i))],
            custom_formula: None,
        });
    }
    Ok(())
}

fn extract_svrl_text(raw: &[u8], tape: &DocumentTape, svrl_idx: usize) -> String {
    let mut c = tape.spans[svrl_idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        if tape.local_name_slice(raw, ci) == b"text" {
            return normalize_ws(&tape.element_string_value(raw, ci));
        }
        c = tape.spans[ci].next_sibling;
    }
    normalize_ws(&tape.element_string_value(raw, svrl_idx))
}

/// Parses ValMatik's native **`VM-QL` (`.vmql`)** DSL!
fn parse_vmql_into_layer(src: &str, layer: &mut CompiledLayer) -> Result<(), String> {
    // Strip `//` line comments
    let mut cleaned = String::with_capacity(src.len());
    for line in src.lines() {
        let mut in_q = false;
        let bytes = line.as_bytes();
        let mut cut = line.len();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
                in_q = !in_q;
            } else if !in_q && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                // Only treat `//` as comment at start of line or after whitespace/semicolon/brace, NOT inside XPath paths like `sum(//cac:InvoiceLine)`!
                let prev = if i == 0 { b'\n' } else { bytes[i - 1] };
                if matches!(prev, b'\n' | b';' | b'{') || line[..i].trim().is_empty() {
                    cut = i;
                    break;
                }
            }
            i += 1;
        }
        cleaned.push_str(&line[..cut]);
        cleaned.push('\n');
    }

    let s = cleaned.as_str();
    let mut pos = 0usize;
    let mut rules: Vec<CompiledRule> = Vec::new();

    while pos < s.len() {
        pos += s[pos..].len() - s[pos..].trim_start().len();
        if pos >= s.len() {
            break;
        }
        let rest = &s[pos..];
        if let Some(after_ns) = rest.strip_prefix("namespace ") {
            let semi = after_ns
                .find(';')
                .ok_or_else(|| "VM-QL: missing ';' after namespace declaration".to_string())?;
            let stmt = &after_ns[..semi];
            let (pfx, rhs) = stmt
                .split_once('=')
                .ok_or_else(|| "VM-QL: expected `namespace pfx = \"uri\";`".to_string())?;
            let uri = unquote_vmql_str(rhs.trim())?;
            layer
                .ns_map
                .insert(pfx.trim().to_string(), fnv1a_64(uri.as_bytes()));
            pos += "namespace ".len() + semi + 1;
        } else if let Some(after_let) = rest.strip_prefix("let ") {
            let semi = find_unquoted_char(after_let, ';')
                .ok_or_else(|| "VM-QL: missing ';' after top-level let".to_string())?;
            let stmt = &after_let[..semi];
            let (vname, expr_str) = stmt
                .split_once('=')
                .ok_or_else(|| "VM-QL: expected `let $var = expr;`".to_string())?;
            let clean_var = vname.trim().trim_start_matches('$').to_string();
            let ex = compile_xpath_to_vm_expr(expr_str.trim(), &layer.ns_map)?;
            layer
                .global_lets
                .push((clean_var, expr_str.trim().to_string(), ex));
            pos += "let ".len() + semi + 1;
        } else if let Some(after_rule) = rest.strip_prefix("rule ") {
            let brace_open = find_unquoted_char(after_rule, '{')
                .ok_or_else(|| "VM-QL: missing '{' in rule block".to_string())?;
            let header = after_rule[..brace_open].trim();
            let body_start = pos + "rule ".len() + brace_open + 1;
            let brace_close = find_matching_brace(&s[body_start..])
                .ok_or_else(|| "VM-QL: unclosed '{' in rule block".to_string())?;
            let body = &s[body_start..body_start + brace_close];
            pos = body_start + brace_close + 1;

            // Parse header: `<ID> [fatal|warning|info] on <Context>`
            let (left_hdr, ctx_str) = header.split_once(" on ").ok_or_else(|| {
                format!(
                    "VM-QL: expected `rule <ID> [severity] on <Context>` in `{}`",
                    header
                )
            })?;
            let (rule_id, sev_flag) = if let Some((id_p, sev_p)) = left_hdr.split_once('[') {
                let f = sev_p.trim().trim_end_matches(']');
                (id_p.trim().to_string(), normalize_severity_flag(f))
            } else {
                (left_hdr.trim().to_string(), String::from("fatal"))
            };

            let branches = parse_context_pattern(ctx_str.trim(), &layer.ns_map)?;
            let mut r_lets = Vec::new();
            let mut r_checks = Vec::new();
            let mut pending_formula: Option<String> = None;

            for stmt_raw in split_unquoted_semicolons(body) {
                let st = stmt_raw.trim();
                if st.is_empty() {
                    continue;
                }
                if let Some(lbody) = st.strip_prefix("let ") {
                    let (vn, ex_s) = lbody
                        .split_once('=')
                        .ok_or_else(|| format!("VM-QL: invalid let `{}`", st))?;
                    let ex = compile_xpath_to_vm_expr(ex_s.trim(), &layer.ns_map)?;
                    r_lets.push((
                        vn.trim().trim_start_matches('$').to_string(),
                        ex_s.trim().to_string(),
                        ex,
                    ));
                } else if let Some(ebody) = st.strip_prefix("explain ") {
                    let fstr = unquote_vmql_str(ebody.trim())?;
                    if let Some(last_chk) = r_checks.last_mut() {
                        let chk_ref: &mut CompiledCheck = last_chk;
                        chk_ref.custom_formula = Some(fstr);
                    } else {
                        pending_formula = Some(fstr);
                    }
                } else if st.starts_with("assert ") || st.starts_with("forbid ") {
                    let is_report = st.starts_with("forbid ");
                    let kw_len = if is_report {
                        "forbid ".len()
                    } else {
                        "assert ".len()
                    };
                    let rem = &st[kw_len..];
                    let arrow = find_unquoted_arrow(rem)
                        .ok_or_else(|| format!("VM-QL: expected `-> \"message\"` in `{}`", st))?;
                    let test_raw = rem[..arrow].trim().to_string();
                    let msg_lit = unquote_vmql_str(rem[arrow + 2..].trim())?;
                    let test_expr = compile_xpath_to_vm_expr(&test_raw, &layer.ns_map)?;
                    let cid = if r_checks.is_empty() {
                        rule_id.clone()
                    } else {
                        format!("{}-{}", rule_id, r_checks.len() + 1)
                    };
                    r_checks.push(CompiledCheck {
                        program: None,
                        is_report,
                        id: cid,
                        flag: sev_flag.clone(),
                        test_raw,
                        test_expr,
                        message_tpl: parse_vmql_interpolated_msg(&msg_lit, &layer.ns_map)?,
                        custom_formula: pending_formula.take(),
                    });
                } else {
                    return Err(format!("VM-QL: unrecognized statement `{}`", st));
                }
            }

            // Note: in VM-QL, each `rule` block is independent (no hidden Schematron shadow suppression unless grouped!)
            rules.push(CompiledRule {
                context_raw: ctx_str.trim().to_string(),
                branches,
                lets: r_lets,
                checks: r_checks,
            });
        } else {
            return Err(format!(
                "VM-QL syntax error near `{}`",
                &rest[..rest.len().min(48)]
            ));
        }
    }

    // Put each VM-QL rule in its own pattern so independent rules on the same context (e.g. `cac:LegalMonetaryTotal`) ALL evaluate without shadowing each other!
    for (idx, r) in rules.into_iter().enumerate() {
        layer.patterns.push(CompiledPattern {
            id: format!("vmql_{}", idx + 1),
            lets: Vec::new(),
            rules: vec![r],
        });
    }
    Ok(())
}

/// Supports `{expr}` inline value interpolation inside VM-QL error strings (e.g. `"Expected {sum(//cbc:LineExtensionAmount)}, got {cbc:LineExtensionAmount}"`)!
fn parse_vmql_interpolated_msg(
    msg: &str,
    ns_map: &HashMap<String, u64>,
) -> Result<Vec<MsgSegment>, String> {
    let mut out = Vec::new();
    let mut cur = 0usize;
    while let Some(open_rel) = msg[cur..].find('{') {
        let open = cur + open_rel;
        if let Some(close_rel) = msg[open + 1..].find('}') {
            let close = open + 1 + close_rel;
            let inner = msg[open + 1..close].trim();
            if !inner.is_empty() {
                {
                    let ex = compile_xpath_to_vm_expr(inner, ns_map)?;
                    if open > cur {
                        out.push(MsgSegment::Lit(msg[cur..open].to_string()));
                    }
                    out.push(MsgSegment::ValueOf(ex));
                    cur = close + 1;
                    continue;
                }
            }
        }
        break;
    }
    if cur < msg.len() || out.is_empty() {
        out.push(MsgSegment::Lit(msg[cur..].to_string()));
    }
    Ok(out)
}

fn unquote_vmql_str(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' || bytes[bytes.len() - 1] != b'"' {
        return Err(format!("VM-QL: expected double-quoted string, got `{}`", s));
    }
    let inner = &s[1..s.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn find_unquoted_char(s: &str, target: char) -> Option<usize> {
    let mut in_dq = false;
    let mut in_sq = false;
    let mut prev = '\0';
    for (i, c) in s.char_indices() {
        if c == '"' && !in_sq && prev != '\\' {
            in_dq = !in_dq;
        } else if c == '\'' && !in_dq {
            in_sq = !in_sq;
        } else if !in_dq && !in_sq && c == target {
            return Some(i);
        }
        prev = c;
    }
    None
}

fn find_matching_brace(s: &str) -> Option<usize> {
    let mut depth = 1i32;
    let mut in_dq = false;
    let mut in_sq = false;
    let mut prev = '\0';
    for (i, c) in s.char_indices() {
        if c == '"' && !in_sq && prev != '\\' {
            in_dq = !in_dq;
        } else if c == '\'' && !in_dq {
            in_sq = !in_sq;
        } else if !in_dq && !in_sq {
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        prev = c;
    }
    None
}

fn split_unquoted_semicolons(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_dq = false;
    let mut in_sq = false;
    let mut prev = '\0';
    let mut last = 0usize;
    for (i, c) in s.char_indices() {
        if c == '"' && !in_sq && prev != '\\' {
            in_dq = !in_dq;
        } else if c == '\'' && !in_dq {
            in_sq = !in_sq;
        } else if !in_dq && !in_sq && c == ';' {
            out.push(&s[last..i]);
            last = i + 1;
        }
        prev = c;
    }
    if last < s.len() {
        out.push(&s[last..]);
    }
    out
}

fn find_unquoted_arrow(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_dq = false;
    let mut in_sq = false;
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        let c = bytes[i];
        if c == b'"' && !in_sq && (i == 0 || bytes[i - 1] != b'\\') {
            in_dq = !in_dq;
        } else if c == b'\'' && !in_dq {
            in_sq = !in_sq;
        } else if !in_dq && !in_sq && c == b'-' && bytes[i + 1] == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[test]
fn parameter_lexical_boundaries() {
    let expr = r#"$ns + $ns:var + '$ns''$ns' + "$ns" (: (: $ns :) $ns :) + $ns"#;
    assert_eq!(subst_params(expr, &[("ns".into(), "42".into())]),
        r#"42 + $ns:var + '$ns''$ns' + "$ns" (: (: $ns :) $ns :) + 42"#);
}

#[test]
fn indexed_code_membership_checks_the_selected_list() {
    let schema = br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
      <pattern><rule context="Root"><let name="key" value="string(Code)"/>
        <assert id="member" test="document('codes.xml')/codedb/cl[@id=3]/enumeration[@value=$key]">code</assert>
      </rule></pattern></schema>"#;
    let codes = br#"<codedb><cl id="2"><enumeration value="A"/></cl><cl id="3"><enumeration value="B"/></cl></codedb>"#;
    let layer = CompiledLayer::compile_resources(schema, None, "test".into(), "test".into(),
        Default::default(), vec![("codes.xml".into(), codes.to_vec())]).unwrap();
    assert_eq!(layer.compiled_test_count(), 1);
    for (key, expected) in [("A", 1), ("B", 0), ("C", 1)] {
        let xml = format!("<Root><Code>{key}</Code></Root>");
        let raw = xml.as_bytes();
        let mut tape = DocumentTape::with_capacity(4);
        index_xml_into_tape(raw, &mut tape).unwrap();
        let mut out = vec![];
        layer.evaluate_into(raw, &tape, &TagBucketIndex::build(&tape), &mut HashMap::new(), &mut out);
        assert_eq!(out.len(), expected);
    }
}

#[test]
fn root_anchored_parenthesized_union_context_avoids_descendant_prefix() {
    assert!(is_root_anchored_context("/a"));
    assert!(is_root_anchored_context("(/a | /b)[$flag]"));
    assert!(is_root_anchored_context("((/a/c[x = (1,2)] | /b/c[x = (1,2)]))[$x and $y]"));
    assert!(is_root_anchored_context("(/a | /b)/c"));
    assert!(!is_root_anchored_context("a/b"));
    assert!(!is_root_anchored_context("(a | b)[$flag]"));
    assert!(!is_root_anchored_context("(/a | b)[$flag]"));
    assert!(!is_root_anchored_context("(/a) union b"));
    let ns = HashMap::new();
    let branches = parse_context_pattern("(/Invoice | /CreditNote)[1 = 1]", &ns).unwrap();
    assert_eq!(branches.len(), 1);
    match &branches[0] {
        ContextBranch::Expr { expr, .. } => {
            assert!(
                !matches!(expr, VmExpr::MapSlash { left, .. } if matches!(left.as_ref(), VmExpr::MapSlash { left: r, .. } if matches!(r.as_ref(), VmExpr::Root))),
                "root-anchored parenthesized union must not be wrapped in leading //"
            );
        }
        other => panic!("expected Expr branch, got {:?}", other),
    }
}
