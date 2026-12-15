//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! `xsd_engine.rs` — Zero-Dependency Multi-File W3C XSD 1.0 Structural & Datatype Validator.
//!
//! Built specifically to validate complex national tax schemas such as Poland's **KSeF `FA(3)` 3.0.0**
//! (`schemat.xsd` + `ElementarneTypyDanych_v10-0E.xsd` + `KodyKrajow_v10-0E.xsd` + `StrukturyDanych_v10-0E.xsd`),
//! UBL 2.1, and UN/CEFACT CII directly over `DocumentTape` in microseconds — zero `libxml2` dependency!
//!
//! Supported W3C XSD 1.0 constructs:
//! - Multi-file `<xsd:import>` & `<xsd:include>` resolution with per-file `targetNamespace` & prefix tables
//! - Global & local `<xsd:element>` declarations (`name`, `ref`, `type`, inline `<xsd:simpleType>`/`<xsd:complexType>`)
//! - `<xsd:complexType>` content models: `<xsd:sequence>`, `<xsd:choice>`, `<xsd:all>`, nested particles,
//!   arbitrary `minOccurs` / `maxOccurs` (`unbounded` or numeric), `<xsd:complexContent>/<xsd:extension>`,
//!   `<xsd:complexContent>/<xsd:restriction>`, `<xsd:simpleContent>/<xsd:extension>`
//! - `<xsd:attribute>` validation (`use="required"`, type facets, fixed/default)
//! - `<xsd:simpleType>`: `<xsd:restriction>` (`enumeration`, `pattern` via Thompson NFA XSD regex,
//!   `length`, `minLength`, `maxLength`, `minInclusive`, `maxInclusive`, `minExclusive`, `maxExclusive`,
//!   `totalDigits`, `fractionDigits`, `whiteSpace`) and `<xsd:union>` (`memberTypes` + inline simpleTypes)
//! - Built-in XSD primitives (`string`, `token`, `normalizedString`, `decimal`, `integer`, `int`, `long`,
//!   `positiveInteger`, `nonNegativeInteger`, `boolean`, `date`, `dateTime`, `time`, `anyURI`, `base64Binary`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::RichViolation;
use crate::xsd_regex::CompiledRegex;
use valmatik_tape::decimal::VmDecimal;
use valmatik_tape::hash::fnv1a_64;
use valmatik_tape::simd_indexer::index_xml_into_tape;
use valmatik_tape::tape::{DocumentTape, NO_NODE};

/// Qualified XSD identifier `(namespace_uri, local_name)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QKey {
    pub ns: String,
    pub local: String,
}

impl QKey {
    pub fn new(ns: impl Into<String>, local: impl Into<String>) -> Self {
        Self {
            ns: ns.into(),
            local: local.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhiteSpaceMode {
    Preserve,
    Replace,
    Collapse,
}

#[derive(Debug, Clone)]
pub struct SimpleFacets {
    pub enumerations: Vec<String>,
    pub patterns: Vec<(String, CompiledRegex)>,
    pub exact_len: Option<usize>,
    pub min_len: Option<usize>,
    pub max_len: Option<usize>,
    pub min_incl: Option<String>,
    pub max_incl: Option<String>,
    pub min_excl: Option<String>,
    pub max_excl: Option<String>,
    pub total_digits: Option<usize>,
    pub fraction_digits: Option<usize>,
    pub whitespace: Option<WhiteSpaceMode>,
}

impl Default for SimpleFacets {
    fn default() -> Self {
        Self {
            enumerations: Vec::new(),
            patterns: Vec::new(),
            exact_len: None,
            min_len: None,
            max_len: None,
            min_incl: None,
            max_incl: None,
            min_excl: None,
            max_excl: None,
            total_digits: None,
            fraction_digits: None,
            whitespace: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum SimpleTypeDef {
    Restriction { base: QKey, facets: SimpleFacets },
    Union { members: Vec<TypeRef> },
}

#[derive(Debug, Clone)]
pub enum TypeRef {
    Named(QKey),
    InlineSimple(Box<SimpleTypeDef>),
    InlineComplex(Box<ComplexTypeDef>),
    AnyType,
}

#[derive(Debug, Clone)]
pub struct ElementDecl {
    pub name: String,
    pub ns: String,
    pub local_hash: u64,
    pub ns_hash: u64,
    pub type_ref: TypeRef,
    pub fixed: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AttrDecl {
    pub name: String,
    pub local_hash: u64,
    pub required: bool,
    pub prohibited: bool,
    pub type_ref: TypeRef,
    pub fixed: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ParticleKind {
    Element(ElementDecl),
    ElementRef(QKey),
    Sequence(Vec<Particle>),
    Choice(Vec<Particle>),
    All(Vec<Particle>),
    Any {
        other_than: Option<u64>,
        process: WildcardMode,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WildcardMode {
    Strict,
    Lax,
    Skip,
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub min_occurs: u32,
    pub max_occurs: Option<u32>, // None = unbounded
    pub kind: ParticleKind,
}

#[derive(Debug, Clone)]
pub enum ComplexContentKind {
    Empty,
    Particle(Particle),
    SimpleExtension { base: QKey },
    ComplexExtension { base: QKey, extra: Option<Particle> },
}

#[derive(Debug, Clone)]
pub struct ComplexTypeDef {
    pub mixed: bool,
    pub attrs: Vec<AttrDecl>,
    pub content: ComplexContentKind,
}

#[derive(Debug, Clone)]
pub struct CompiledXsdSchema {
    pub source_label: String,
    pub root_elements: HashMap<QKey, ElementDecl>,
    pub root_by_local: HashMap<String, Vec<QKey>>,
    pub simple_types: HashMap<QKey, SimpleTypeDef>,
    pub complex_types: HashMap<QKey, ComplexTypeDef>,
}

type FacetError = (&'static str, String, Option<String>);
fn supported_builtin(name: &str) -> bool {
    matches!(
        name,
        "anyType"
            | "anySimpleType"
            | "time"
            | "language"
            | "base64Binary"
            | "ID"
            | "string"
            | "normalizedString"
            | "token"
            | "anyURI"
            | "date"
            | "dateTime"
            | "gYear"
            | "boolean"
            | "decimal"
            | "double"
            | "float"
            | "integer"
            | "long"
            | "int"
            | "short"
            | "byte"
            | "nonNegativeInteger"
            | "unsignedLong"
            | "unsignedInt"
            | "unsignedShort"
            | "unsignedByte"
            | "positiveInteger"
    )
}
const XSD_NS: &str = "http://www.w3.org/2001/XMLSchema";

struct FileParseCtx<'a> {
    raw: &'a [u8],
    tape: &'a DocumentTape,
    target_ns: String,
    elem_qualified: bool,
    prefix_to_ns: HashMap<String, String>,
}

impl<'a> FileParseCtx<'a> {
    fn attr_val(&self, elem_idx: usize, name: &str) -> Option<String> {
        let h = fnv1a_64(name.as_bytes());
        self.tape
            .get_attr_by_local_hash(elem_idx, h)
            .map(|ai| self.tape.attr_string_value(self.raw, ai).into_owned())
    }

    fn local_name(&self, elem_idx: usize) -> String {
        String::from_utf8_lossy(self.tape.local_name_slice(self.raw, elem_idx)).into_owned()
    }

    fn resolve_qname(&self, qn: &str) -> QKey {
        let trimmed = qn.trim();
        if let Some((pfx, loc)) = trimmed.split_once(':') {
            let ns = self.prefix_to_ns.get(pfx).cloned().unwrap_or_default();
            QKey::new(ns, loc)
        } else {
            let ns = self.prefix_to_ns.get("").cloned().unwrap_or_default();
            QKey::new(ns, trimmed)
        }
    }
}

impl CompiledXsdSchema {
    /// Compiles a primary `.xsd` file and recursively loads all `<xsd:import>` / `<xsd:include>` schemas.
    pub fn compile_from_file(
        entry_path: &Path,
        source_label: impl Into<String>,
    ) -> Result<Self, String> {
        Self::compile_with_catalog(entry_path, source_label, &HashMap::new())
    }

    /// Lookup by schemaLocation, then by import namespace.
    pub fn compile_with_catalog(
        entry_path: &Path,
        source_label: impl Into<String>,
        catalog: &HashMap<String, PathBuf>,
    ) -> Result<Self, String> {
        let mut schema = CompiledXsdSchema {
            source_label: source_label.into(),
            root_elements: HashMap::new(),
            root_by_local: HashMap::new(),
            simple_types: HashMap::new(),
            complex_types: HashMap::new(),
        };
        let mut visited = HashSet::new();
        let mut references = Vec::new();
        schema.load_file_recursive(
            entry_path,
            None,
            None,
            &mut visited,
            catalog,
            &mut references,
        )?;
        // Link only after imports and forward declarations have been collected.
        for (element, key) in references {
            let known = if element {
                schema.root_elements.contains_key(&key)
            } else if key.ns == XSD_NS {
                supported_builtin(&key.local)
            } else {
                schema.simple_types.contains_key(&key) || schema.complex_types.contains_key(&key)
            };
            if !known {
                return Err(format!(
                    "Unsupported or unresolved XSD {} {{{}}}{}",
                    if element { "element" } else { "type" },
                    key.ns,
                    key.local
                ));
            }
        }
        schema.validate_derivations()?;
        Ok(schema)
    }

    fn validate_derivations(&self) -> Result<(), String> {
        // References to child elements may be recursive. Type derivation
        // and union membership chains must be acyclic.
        fn visit<'a>(
            schema: &'a CompiledXsdSchema,
            key: &'a QKey,
            seen: &mut HashSet<&'a QKey>,
            stack: &mut HashSet<&'a QKey>,
        ) -> Result<(), String> {
            if key.ns == XSD_NS || seen.contains(key) {
                return Ok(());
            }
            if !stack.insert(key) {
                return Err(format!("Cyclic type derivation at {key:?}"));
            }
            if let Some(st) = schema.simple_types.get(key) {
                let mut todo = vec![st];
                while let Some(s) = todo.pop() {
                    match s {
                        SimpleTypeDef::Restriction { base, .. } => {
                            visit(schema, base, seen, stack)?
                        }
                        SimpleTypeDef::Union { members } => {
                            for m in members {
                                match m {
                                    TypeRef::Named(base) => visit(schema, base, seen, stack)?,
                                    TypeRef::InlineSimple(st) => todo.push(st),
                                    _ => return Err("Invalid union member".into()),
                                }
                            }
                        }
                    }
                }
            }
            if let Some(ct) = schema.complex_types.get(key)
                && let ComplexContentKind::SimpleExtension { base }
                | ComplexContentKind::ComplexExtension { base, .. } = &ct.content
            {
                visit(schema, base, seen, stack)?
            }
            stack.remove(key);
            seen.insert(key);
            Ok(())
        }
        let mut seen = HashSet::new();
        let mut stack = HashSet::new();
        for key in self.simple_types.keys().chain(self.complex_types.keys()) {
            visit(self, key, &mut seen, &mut stack)?
        }
        Ok(())
    }
    fn load_file_recursive(
        &mut self,
        path: &Path,
        inherited_target_ns: Option<&str>,
        expected: Option<&str>,
        visited: &mut HashSet<(PathBuf, String)>,
        catalog: &HashMap<String, PathBuf>,
        references: &mut Vec<(bool, QKey)>,
    ) -> Result<(), String> {
        let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

        let raw = std::fs::read(&canon)
            .map_err(|e| format!("Failed reading XSD '{}': {}", canon.display(), e))?;
        let mut tape = DocumentTape::with_capacity(raw.len() / 36 + 64);
        index_xml_into_tape(&raw, &mut tape).map_err(|e| {
            format!(
                "XSD XML syntax error in '{}': {}",
                canon.display(),
                e.message
            )
        })?;
        if tape.is_empty() {
            return Err(format!("Empty XSD '{}'", canon.display()));
        }

        // Collect xmlns bindings on root `<xsd:schema>`
        let mut prefix_to_ns = HashMap::new();
        prefix_to_ns.insert("xs".into(), XSD_NS.into());
        prefix_to_ns.insert("xsd".into(), XSD_NS.into());
        for (pfx, uri) in scan_opening_tag_xmlns(&raw, tape.spans[0].byte_pos as usize) {
            prefix_to_ns.insert(pfx, uri);
        }

        let target_ns = tape
            .get_attr_by_local_hash(0, fnv1a_64(b"targetNamespace"))
            .map(|ai| tape.attr_string_value(&raw, ai).into_owned())
            .or_else(|| inherited_target_ns.map(|s| s.to_string()))
            .unwrap_or_default();

        if expected.is_some_and(|n| n != target_ns) {
            return Err(format!(
                "XSD namespace mismatch for {}: expected {:?}, found {target_ns}",
                canon.display(),
                expected
            ));
        }
        if !visited.insert((canon.clone(), target_ns.clone())) {
            return Ok(());
        }
        if tape.local_name_slice(&raw, 0) != b"schema"
            || tape.ns_hashes[0] != fnv1a_64(XSD_NS.as_bytes())
        {
            return Err(format!("Expected xs:schema in {}", canon.display()));
        }
        let elem_qualified = tape
            .get_attr_by_local_hash(0, fnv1a_64(b"elementFormDefault"))
            .map(|ai| tape.attr_string_value(&raw, ai) == "qualified")
            .unwrap_or(false);

        let ctx = FileParseCtx {
            raw: &raw,
            tape: &tape,
            target_ns: target_ns.clone(),
            elem_qualified,
            prefix_to_ns,
        };

        for i in 1..tape.len() {
            if tape.ns_hashes[i] != fnv1a_64(XSD_NS.as_bytes()) {
                continue;
            }
            let tag = ctx.local_name(i);
            if tag == "attribute"
                && (ctx.attr_val(i, "ref").is_some()
                    || ctx
                        .attr_val(i, "form")
                        .or_else(|| ctx.attr_val(0, "attributeFormDefault"))
                        .as_deref()
                        == Some("qualified"))
            {
                return Err(
                    "Unsupported XSD attribute reference or qualified attribute declaration".into(),
                );
            }
            for attr in ["type", "base", "memberTypes", "ref"] {
                if let Some(value) = ctx.attr_val(i, attr) {
                    for token in value.split_whitespace() {
                        if let Some((prefix, _)) = token.split_once(':')
                            && !ctx.prefix_to_ns.contains_key(prefix)
                        {
                            return Err(format!("Unresolved XSD prefix {prefix} in {token}"));
                        }
                        references.push((attr == "ref", ctx.resolve_qname(token)));
                    }
                }
            }
            if tag == "anyAttribute" {
                // No global attribute declarations are supported. A strict
                // wildcard therefore admits no additional declared attributes.
                if !matches!(
                    ctx.attr_val(i, "processContents").as_deref(),
                    None | Some("strict")
                ) || !matches!(
                    ctx.attr_val(i, "namespace").as_deref(),
                    None | Some("##any")
                ) {
                    return Err("Unsupported xs:anyAttribute policy".into());
                }
            }
            if tag == "attribute" && tape.parents[i] == 0 {
                return Err("Unsupported global XSD attribute".into());
            }
            if tag == "restriction" && ctx.attr_val(i, "base").is_none() {
                return Err("Unsupported anonymous XSD restriction".into());
            }
            if matches!(
                tag.as_str(),
                "redefine"
                    | "override"
                    | "key"
                    | "unique"
                    | "keyref"
                    | "assert"
                    | "assertion"
                    | "alternative"
                    | "explicitTimezone"
                    | "openContent"
                    | "defaultOpenContent"
                    | "group"
                    | "attributeGroup"
                    | "list"
            ) {
                return Err(format!(
                    "Unsupported XSD construct xs:{tag} in {}",
                    canon.display()
                ));
            }
            if tag == "element" && ctx.attr_val(i, "substitutionGroup").is_some() {
                return Err("Unsupported XSD substitutionGroup".into());
            }
            if tag == "restriction" && ctx.local_name(tape.parents[i] as usize) == "simpleContent" {
                let mut sub = tape.spans[i].first_child;
                while sub != NO_NODE {
                    let facet = ctx.local_name(sub as usize);
                    if !matches!(facet.as_str(), "attribute" | "annotation") {
                        return Err(format!(
                            "Unsupported xs:simpleContent restriction facet {facet}"
                        ));
                    }
                    sub = tape.spans[sub as usize].next_sibling;
                }
            }
        }
        let base_dir = canon.parent().unwrap_or_else(|| Path::new("."));

        // Walk top-level children of `<xsd:schema>`
        let mut child = tape.spans[0].first_child;
        while child != NO_NODE {
            let ci = child as usize;
            let tag = ctx.local_name(ci);
            match tag.as_str() {
                "import" | "include" => {
                    let loc = ctx.attr_val(ci, "schemaLocation");
                    let ns = if tag == "include" {
                        target_ns.clone()
                    } else {
                        ctx.attr_val(ci, "namespace").unwrap_or_default()
                    };
                    let inherited = (tag == "include").then_some(target_ns.as_str());
                    let resolved = loc.as_ref().and_then(|l| catalog.get(l)).or_else(|| {
                        if tag == "import" {
                            catalog.get(&ns)
                        } else {
                            None
                        }
                    });
                    if let Some(path) = resolved {
                        self.load_file_recursive(
                            path,
                            inherited,
                            Some(&ns),
                            visited,
                            catalog,
                            references,
                        )?;
                    } else if let Some(loc) = loc {
                        let direct = base_dir.join(&loc);
                        let sibling = base_dir.join(loc.rsplit('/').next().unwrap_or(&loc));
                        let path = if direct.is_file() { direct } else { sibling };
                        if !path.is_file() {
                            return Err(format!("Unresolved XSD {tag} {loc}"));
                        }
                        self.load_file_recursive(
                            &path,
                            inherited,
                            Some(&ns),
                            visited,
                            catalog,
                            references,
                        )?;
                    } else if tag == "import" {
                        // KSeF imports a namespace without a location. Inspect sibling
                        // namespaces first, so unrelated schemas never join the catalog.
                        let mut files: Vec<_> = std::fs::read_dir(base_dir)
                            .map_err(|e| e.to_string())?
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("xsd"))
                            .collect();
                        files.sort();
                        let mut found = false;
                        for file in files {
                            let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
                            let mut probe = DocumentTape::with_capacity(64);
                            if index_xml_into_tape(&bytes, &mut probe).is_err() || probe.is_empty()
                            {
                                continue;
                            }
                            let sibling_ns = probe
                                .get_attr_by_local_hash(0, fnv1a_64(b"targetNamespace"))
                                .map(|a| probe.attr_string_value(&bytes, a).into_owned())
                                .unwrap_or_default();
                            if sibling_ns == ns {
                                self.load_file_recursive(
                                    &file,
                                    None,
                                    Some(&ns),
                                    visited,
                                    catalog,
                                    references,
                                )?;
                                found = true;
                            }
                        }
                        if !found {
                            return Err(format!("Unresolved XSD import namespace {ns}"));
                        }
                    } else {
                        return Err("XSD include missing schemaLocation".into());
                    }
                }
                "simpleType" => {
                    if let Some(name) = ctx.attr_val(ci, "name") {
                        let st = parse_simple_type(&ctx, ci)?;
                        self.simple_types
                            .insert(QKey::new(&ctx.target_ns, name), st);
                    }
                }
                "complexType" => {
                    if let Some(name) = ctx.attr_val(ci, "name") {
                        let ct = parse_complex_type(&ctx, ci)?;
                        self.complex_types
                            .insert(QKey::new(&ctx.target_ns, name), ct);
                    }
                }
                "element" => {
                    let decl = parse_element_decl(&ctx, ci, true)?;
                    let key = QKey::new(&decl.ns, &decl.name);
                    self.root_by_local
                        .entry(decl.name.clone())
                        .or_default()
                        .push(key.clone());
                    self.root_elements.insert(key, decl);
                }
                _ => {}
            }
            child = tape.spans[ci].next_sibling;
        }
        Ok(())
    }

    /// Validates an indexed XML document against the compiled multi-file XSD 1.0 schema.
    pub fn validate_document(&self, raw: &[u8], tape: &DocumentTape) -> Vec<RichViolation> {
        let mut out = XsdOut::default();
        if tape.is_empty() {
            return out.violations;
        }
        let root_local = String::from_utf8_lossy(tape.local_name_slice(raw, 0)).into_owned();
        let root_ns = tape.lookup_ns_uri(tape.ns_hashes[0]).to_string();
        let exact_key = QKey::new(&root_ns, &root_local);

        let root_decl = if let Some(d) = self.root_elements.get(&exact_key) {
            d
        } else if let Some(keys) = self.root_by_local.get(&root_local) {
            self.emit_violation(
                    &mut out,
                    raw,
                    tape,
                    0,
                    "XSD-ROOT-NS",
                    format!(
                        "[XSD-ROOT-NS] Root element '{}' in namespace '{}' does not match declared schema root elements.",
                        root_local, root_ns
                    ),
                    Some(format!("<{} xmlns=\"{}\">", root_local, root_ns)),
                    keys.first().map(|k| format!("<{} xmlns=\"{}\">", k.local, k.ns)),
                    Vec::new(),
                );
            return out.violations;
        } else {
            self.emit_violation(
                &mut out,
                raw,
                tape,
                0,
                "XSD-ROOT-UNKNOWN",
                format!(
                    "[XSD-ROOT-UNKNOWN] Undeclared root element '{}'.",
                    root_local
                ),
                Some(root_local),
                None,
                Vec::new(),
            );
            return out.violations;
        };

        self.validate_element(raw, tape, 0, root_decl, &mut out);
        out.violations
    }

    // Resolve an instance QName against the nearest in-scope declaration.
    // The tape stores expanded names but not the namespace-declaration stack.
    fn instance_type(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        idx: usize,
        decl: &TypeRef,
    ) -> Result<Option<TypeRef>, String> {
        let span = &tape.spans[idx];
        if span.attr_count == 0 {
            return Ok(None);
        }
        let first = span.attr_first as usize;
        let Some(ai) = (first..first + span.attr_count as usize).find(|&ai| {
            let a = &tape.attrs[ai];
            a.ns_hash == fnv1a_64(b"http://www.w3.org/2001/XMLSchema-instance")
                && tape.attr_local_name(raw, ai) == b"type"
        }) else {
            return Ok(None);
        };
        if !matches!(tape.syntax, valmatik_tape::tape::SyntaxKind::Xml) {
            return Err("xsi:type requires XML namespace declarations".into());
        }
        let q = tape.attr_string_value(raw, ai);
        let name = q.trim();
        let (prefix, local) = name.split_once(':').unwrap_or(("", name));
        if !valmatik_tape::simd_indexer::valid_ncname(local)
            || name.contains(':') && !valmatik_tape::simd_indexer::valid_ncname(prefix)
        {
            return Err(format!("Invalid xsi:type QName {name}"));
        }
        let mut cur = idx as u32;
        let mut ns = None;
        while cur != NO_NODE {
            let i = cur as usize;
            if let Some((_, uri)) = scan_opening_tag_xmlns(raw, tape.spans[i].byte_pos as usize)
                .into_iter()
                .find(|(p, _)| p == prefix)
            {
                ns = Some(uri);
                break;
            }
            cur = tape.parents[i];
        }
        if ns.is_none() && !prefix.is_empty() {
            return Err(format!("Unbound xsi:type prefix {prefix}"));
        }
        let key = QKey::new(ns.unwrap_or_default(), local);
        if !(key.ns == XSD_NS && supported_builtin(local)
            || self.simple_types.contains_key(&key)
            || self.complex_types.contains_key(&key))
        {
            return Err(format!("Unknown xsi:type {name}"));
        }
        let valid = match decl {
            TypeRef::AnyType => true,
            TypeRef::Named(base) if base.ns == XSD_NS && base.local == "anyType" => true,
            TypeRef::Named(base) => {
                let mut cursor = &key;
                loop {
                    if cursor == base {
                        break true;
                    }
                    if let Some(SimpleTypeDef::Restriction { base: parent, .. }) =
                        self.simple_types.get(cursor)
                    {
                        cursor = parent;
                        continue;
                    }
                    if let Some(ct) = self.complex_types.get(cursor)
                        && let ComplexContentKind::SimpleExtension { base: parent }
                        | ComplexContentKind::ComplexExtension { base: parent, .. } = &ct.content
                    {
                        if !self.complex_types.contains_key(parent) {
                            break false;
                        }
                        cursor = parent;
                        continue;
                    }
                    break false;
                }
            }
            _ => false,
        };
        if !valid {
            return Err(format!(
                "Incompatible or unsupported xsi:type derivation {name}"
            ));
        }
        Ok(Some(TypeRef::Named(key)))
    }

    fn validate_element(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        elem_idx: usize,
        decl: &ElementDecl,
        out: &mut XsdOut,
    ) {
        if let Some(ref fixed_val) = decl.fixed {
            let actual = tape.element_string_value(raw, elem_idx);
            if actual.trim() != fixed_val.trim() {
                self.emit_violation(
                    out,
                    raw,
                    tape,
                    elem_idx,
                    "XSD-FIXED-VALUE",
                    format!(
                        "[XSD-FIXED-VALUE] Element '{}' must have fixed value '{}', found '{}'.",
                        decl.name, fixed_val, actual
                    ),
                    Some(actual.into_owned()),
                    Some(fixed_val.clone()),
                    Vec::new(),
                );
            }
        }

        match self.instance_type(raw, tape, elem_idx, &decl.type_ref) {
            Ok(actual) => self.validate_type_ref(
                raw,
                tape,
                elem_idx,
                &decl.name,
                actual.as_ref().unwrap_or(&decl.type_ref),
                out,
            ),
            Err(reason) => self.emit_violation(
                out,
                raw,
                tape,
                elem_idx,
                "XSD-INSTANCE-TYPE",
                reason,
                None,
                None,
                vec![],
            ),
        }
    }

    fn check_attributes(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        idx: usize,
        allowed: &[&AttrDecl],
        simple: bool,
        out: &mut XsdOut,
    ) {
        let span = &tape.spans[idx];
        let first = span.attr_first as usize;
        for ai in first..first + span.attr_count as usize {
            let attr = &tape.attrs[ai];
            let local = tape.attr_local_name(raw, ai);
            let id = if attr.ns_hash == fnv1a_64(b"http://www.w3.org/2001/XMLSchema-instance") {
                if matches!(
                    local,
                    b"type" | b"schemaLocation" | b"noNamespaceSchemaLocation"
                ) {
                    continue;
                }
                "XSD-UNSUPPORTED-INSTANCE"
            } else if attr.ns_hash == 0 && allowed.iter().any(|a| a.name.as_bytes() == local) {
                continue;
            } else if simple {
                "XSD-SIMPLE-ATTRIBUTE"
            } else {
                "XSD-UNDECLARED-ATTRIBUTE"
            };
            let name = String::from_utf8_lossy(tape.attr_qname(raw, ai));
            self.emit_violation(
                out,
                raw,
                tape,
                idx,
                id,
                format!("[{id}] Undeclared or unsupported attribute @{name}"),
                Some(name.into_owned()),
                None,
                vec![],
            );
        }
    }

    fn validate_type_ref(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        elem_idx: usize,
        elem_name: &str,
        tref: &TypeRef,
        out: &mut XsdOut,
    ) {
        if matches!(tref, TypeRef::InlineSimple(_))
            || matches!(tref,TypeRef::Named(key) if (key.ns==XSD_NS && key.local!="anyType") || self.simple_types.contains_key(key))
        {
            self.check_attributes(raw, tape, elem_idx, &[], true, out);
            if tape.spans[elem_idx].first_child != NO_NODE {
                self.emit_violation(
                    out,
                    raw,
                    tape,
                    elem_idx,
                    "XSD-SIMPLE-CHILD",
                    format!("Simple element {elem_name} cannot have children"),
                    None,
                    None,
                    vec![],
                );
            }
        }
        match tref {
            TypeRef::AnyType => {}
            TypeRef::InlineSimple(st) => {
                let val = tape.element_string_value(raw, elem_idx);
                for (code, reason, expected) in self.check_simple_def(st, &val) {
                    self.emit_violation(
                        out,
                        raw,
                        tape,
                        elem_idx,
                        code,
                        format!("[{}] Element '{}': {}", code, elem_name, reason),
                        Some(val.to_string()),
                        expected,
                        Vec::new(),
                    );
                }
            }
            TypeRef::InlineComplex(ct) => {
                self.validate_complex_def(raw, tape, elem_idx, elem_name, ct, out);
            }
            TypeRef::Named(qkey) => {
                if qkey.ns == XSD_NS {
                    let val = tape.element_string_value(raw, elem_idx);
                    if let Err((code, reason, expected)) =
                        check_builtin_primitive(&qkey.local, &val)
                    {
                        self.emit_violation(
                            out,
                            raw,
                            tape,
                            elem_idx,
                            code,
                            format!("[{}] Element '{}': {}", code, elem_name, reason),
                            Some(val.to_string()),
                            expected,
                            Vec::new(),
                        );
                    }
                } else if let Some(st) = self.simple_types.get(qkey) {
                    let val = tape.element_string_value(raw, elem_idx);
                    for (code, reason, expected) in self.check_simple_def(st, &val) {
                        self.emit_violation(
                            out,
                            raw,
                            tape,
                            elem_idx,
                            code,
                            format!(
                                "[{}] Element '{}' (type '{}'): {}",
                                code, elem_name, qkey.local, reason
                            ),
                            Some(val.to_string()),
                            expected,
                            Vec::new(),
                        );
                    }
                } else if let Some(ct) = self.complex_types.get(qkey) {
                    self.validate_complex_def(raw, tape, elem_idx, elem_name, ct, out);
                }
            }
        }
    }

    fn collect_complex_attrs_and_particles<'a>(
        &'a self,
        ct: &'a ComplexTypeDef,
        attrs_out: &mut Vec<&'a AttrDecl>,
        particles_out: &mut Vec<&'a Particle>,
        simple_base_out: &mut Option<&'a QKey>,
    ) {
        match &ct.content {
            ComplexContentKind::Empty => {}
            ComplexContentKind::Particle(p) => particles_out.push(p),
            ComplexContentKind::SimpleExtension { base } => {
                if let Some(base_ct) = self.complex_types.get(base) {
                    self.collect_complex_attrs_and_particles(
                        base_ct,
                        attrs_out,
                        particles_out,
                        simple_base_out,
                    );
                } else {
                    *simple_base_out = Some(base);
                }
            }
            ComplexContentKind::ComplexExtension { base, extra } => {
                if let Some(base_ct) = self.complex_types.get(base) {
                    self.collect_complex_attrs_and_particles(
                        base_ct,
                        attrs_out,
                        particles_out,
                        simple_base_out,
                    );
                }
                if let Some(p) = extra {
                    particles_out.push(p);
                }
            }
        }
        for a in &ct.attrs {
            // A restriction may strengthen or prohibit an inherited attribute.
            attrs_out.retain(|base| base.name != a.name);
            attrs_out.push(a);
        }
    }

    fn validate_complex_def(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        elem_idx: usize,
        elem_name: &str,
        ct: &ComplexTypeDef,
        out: &mut XsdOut,
    ) {
        let mut all_attrs = Vec::new();
        let mut particles = Vec::new();
        let mut simple_base = None;
        self.collect_complex_attrs_and_particles(
            ct,
            &mut all_attrs,
            &mut particles,
            &mut simple_base,
        );

        self.check_attributes(raw, tape, elem_idx, &all_attrs, false, out);
        // 1. Validate attributes
        for ad in &all_attrs {
            if let Some(ai) = tape.get_attr_by_local_hash(elem_idx, ad.local_hash) {
                if ad.prohibited {
                    self.emit_violation(
                        out,
                        raw,
                        tape,
                        elem_idx,
                        "XSD-ATTR-PROHIBITED",
                        format!(
                            "[XSD-ATTR-PROHIBITED] Attribute '@{}' is prohibited on '{}'.",
                            ad.name, elem_name
                        ),
                        Some(format!("@{}", ad.name)),
                        None,
                        Vec::new(),
                    );
                    continue;
                }
                let aval = tape.attr_string_value(raw, ai);
                if let Some(ref fx) = ad.fixed {
                    if aval.trim() != fx.trim() {
                        self.emit_violation(
                            out,
                            raw,
                            tape,
                            elem_idx,
                            "XSD-ATTR-FIXED",
                            format!(
                                "[XSD-ATTR-FIXED] Attribute '@{}' on '{}' must equal '{}', got '{}'.",
                                ad.name, elem_name, fx, aval
                            ),
                            Some(aval.into_owned()),
                            Some(fx.clone()),
                            Vec::new(),
                        );
                        continue;
                    }
                }
                self.validate_attr_type(raw, tape, elem_idx, &ad.name, &aval, &ad.type_ref, out);
            } else if ad.required {
                self.emit_violation(
                    out,
                    raw,
                    tape,
                    elem_idx,
                    "XSD-ATTR-MISSING",
                    format!(
                        "[XSD-ATTR-MISSING] Required attribute '@{}' is missing on element '{}'.",
                        ad.name, elem_name
                    ),
                    None,
                    Some(format!("@{}=\"...\"", ad.name)),
                    vec![format!("@{}", ad.name)],
                );
            }
        }

        // 2. If simpleContent extension, validate text value against simple base!
        if let Some(sb) = simple_base {
            if tape.spans[elem_idx].first_child != NO_NODE {
                self.emit_violation(
                    out,
                    raw,
                    tape,
                    elem_idx,
                    "XSD-SIMPLE-CONTENT-CHILD",
                    format!("Simple content of {elem_name} cannot have child elements"),
                    None,
                    None,
                    vec![],
                );
            }
            let val = tape.element_string_value(raw, elem_idx);
            for (code, reason, expected) in self.check_named_simple(sb, &val) {
                self.emit_violation(
                    out,
                    raw,
                    tape,
                    elem_idx,
                    code,
                    format!("[{}] Element '{}': {}", code, elem_name, reason),
                    Some(val.to_string()),
                    expected,
                    Vec::new(),
                );
            }
            return;
        }

        if !ct.mixed
            && tape.spans[elem_idx].first_child == NO_NODE
            && !tape.element_string_value(raw, elem_idx).trim().is_empty()
        {
            self.emit_violation(
                out,
                raw,
                tape,
                elem_idx,
                "XSD-ELEMENT-TEXT",
                format!("Element-only content of {elem_name} cannot contain text"),
                None,
                None,
                vec![],
            );
        }
        // 3. Collect direct child element indices
        let mut children = Vec::new();
        let mut c = tape.spans[elem_idx].first_child;
        while c != NO_NODE {
            children.push(c as usize);
            c = tape.spans[c as usize].next_sibling;
        }

        if particles.is_empty() {
            if !children.is_empty() {
                let cname =
                    String::from_utf8_lossy(tape.local_name_slice(raw, children[0])).into_owned();
                self.emit_violation(
                    out,
                    raw,
                    tape,
                    children[0],
                    "XSD-UNEXPECTED-CHILD",
                    format!(
                        "[XSD-UNEXPECTED-CHILD] Element '{}' must be empty, but found child '{}'.",
                        elem_name, cname
                    ),
                    Some(cname),
                    Some("empty content".into()),
                    Vec::new(),
                );
            }
            return;
        }

        // Combine base + extension particles into an effective sequence when >1
        let combined;
        let root_particle: &Particle = if particles.len() == 1 {
            particles[0]
        } else {
            combined = Particle {
                min_occurs: 1,
                max_occurs: Some(1),
                kind: ParticleKind::Sequence(particles.into_iter().cloned().collect()),
            };
            &combined
        };

        let mut matched_bindings: Vec<(usize, &ElementDecl)> = Vec::with_capacity(children.len());
        match self.match_particle(
            raw,
            tape,
            root_particle,
            &children,
            0,
            &mut matched_bindings,
        ) {
            Ok(consumed) => {
                if consumed < children.len() {
                    let bad_idx = children[consumed];
                    let bad_name =
                        String::from_utf8_lossy(tape.local_name_slice(raw, bad_idx)).into_owned();
                    let expected_tags = self.expected_first_tags(root_particle);
                    self.emit_violation(
                        out,
                        raw,
                        tape,
                        bad_idx,
                        "XSD-CONTENT-MODEL",
                        format!(
                            "[XSD-CONTENT-MODEL] Unexpected child element '{}' inside '{}'.",
                            bad_name, elem_name
                        ),
                        Some(format!("<{}>", bad_name)),
                        if expected_tags.is_empty() {
                            None
                        } else {
                            Some(expected_tags.join(" | "))
                        },
                        Vec::new(),
                    );
                }
                for (child_idx, child_decl) in matched_bindings {
                    self.validate_element(raw, tape, child_idx, child_decl, out);
                }
            }
            Err((err_pos, missing)) => {
                let target_node = if err_pos < children.len() {
                    children[err_pos]
                } else {
                    elem_idx
                };
                let found_str = if err_pos < children.len() {
                    let nm = String::from_utf8_lossy(tape.local_name_slice(raw, children[err_pos]));
                    Some(format!("<{}>", nm))
                } else {
                    None
                };
                let msg = if let Some(ref f) = found_str {
                    format!(
                        "[XSD-SEQUENCE-ERR] Invalid child {} inside '{}'; expected required element(s): {}.",
                        f,
                        elem_name,
                        missing.join(", ")
                    )
                } else {
                    format!(
                        "[XSD-MISSING-ELEMENT] Missing required child element(s) inside '{}': {}.",
                        elem_name,
                        missing.join(", ")
                    )
                };
                self.emit_violation(
                    out,
                    raw,
                    tape,
                    target_node,
                    if found_str.is_some() {
                        "XSD-SEQUENCE-ERR"
                    } else {
                        "XSD-MISSING-ELEMENT"
                    },
                    msg,
                    found_str,
                    if missing.is_empty() {
                        None
                    } else {
                        Some(missing.join(", "))
                    },
                    missing,
                );
                // Still validate any successfully bound prefix children so all datatype errors surface in 1 pass!
                for (child_idx, child_decl) in matched_bindings {
                    self.validate_element(raw, tape, child_idx, child_decl, out);
                }
            }
        }
    }

    fn validate_attr_type(
        &self,
        raw: &[u8],
        tape: &DocumentTape,
        elem_idx: usize,
        attr_name: &str,
        val: &str,
        tref: &TypeRef,
        out: &mut XsdOut,
    ) {
        let res = match tref {
            TypeRef::AnyType => vec![],
            TypeRef::InlineSimple(st) => self.check_simple_def(st, val),
            TypeRef::Named(qk) => self.check_named_simple(qk, val),
            TypeRef::InlineComplex(_) => vec![(
                "XSD-UNSUPPORTED-TYPE",
                "Complex type on attribute".into(),
                None,
            )],
        };
        for (code, reason, expected) in res {
            self.emit_violation(
                out,
                raw,
                tape,
                elem_idx,
                code,
                format!("[{}] Attribute '@{}': {}", code, attr_name, reason),
                Some(val.to_string()),
                expected,
                Vec::new(),
            );
        }
    }

    fn resolve_elem_particle<'a>(&'a self, pk: &'a ParticleKind) -> Option<&'a ElementDecl> {
        match pk {
            ParticleKind::Element(ed) => Some(ed),
            ParticleKind::ElementRef(qk) => self.root_elements.get(qk),
            _ => None,
        }
    }

    fn child_matches_decl(
        &self,
        tape: &DocumentTape,
        child_idx: usize,
        decl: &ElementDecl,
    ) -> bool {
        if tape.local_hashes[child_idx] != decl.local_hash {
            return false;
        }
        tape.ns_hashes[child_idx] == decl.ns_hash
    }

    fn expected_first_tags(&self, p: &Particle) -> Vec<String> {
        let mut v = Vec::new();
        self.collect_expected_tags(p, &mut v);
        v
    }

    fn collect_expected_tags(&self, p: &Particle, out: &mut Vec<String>) {
        match &p.kind {
            ParticleKind::Element(ed) => {
                if !out.contains(&ed.name) {
                    out.push(ed.name.clone());
                }
            }
            ParticleKind::ElementRef(qk) => {
                if !out.contains(&qk.local) {
                    out.push(qk.local.clone());
                }
            }
            ParticleKind::Sequence(items) => {
                for sub in items {
                    self.collect_expected_tags(sub, out);
                    if sub.min_occurs > 0 {
                        break;
                    }
                }
            }
            ParticleKind::Choice(items) | ParticleKind::All(items) => {
                for sub in items {
                    self.collect_expected_tags(sub, out);
                }
            }
            ParticleKind::Any { .. } => {}
        }
    }

    /// Recursive backtracking/greedy W3C XSD 1.0 Unique Particle Attribution (`UPA`) matcher.
    fn match_particle<'a>(
        &'a self,
        raw: &[u8],
        tape: &DocumentTape,
        p: &'a Particle,
        children: &[usize],
        start_pos: usize,
        bindings: &mut Vec<(usize, &'a ElementDecl)>,
    ) -> Result<usize, (usize, Vec<String>)> {
        let mut pos = start_pos;
        let mut count = 0u32;
        let max_occ = p.max_occurs.unwrap_or(u32::MAX);

        while count < max_occ {
            let saved_len = bindings.len();
            match self.match_particle_once(raw, tape, &p.kind, children, pos, bindings) {
                Ok(next_pos) => {
                    count += 1;
                    if next_pos == pos {
                        // Nullable group matched 0 elements: stop repeating to avoid infinite loop
                        break;
                    }
                    pos = next_pos;
                }
                Err((err_pos, missing)) => {
                    // If a sub-particle inside a sequence consumed >= 1 child and then failed midway,
                    // propagate that concrete deep error if we haven't satisfied min_occurs OR if progress was made!
                    if count < p.min_occurs {
                        let exp = if missing.is_empty() {
                            self.expected_first_tags(p)
                        } else {
                            missing
                        };
                        return Err((err_pos.max(pos), exp));
                    } else if err_pos > pos {
                        return Err((err_pos, missing));
                    }
                    bindings.truncate(saved_len);
                    break;
                }
            }
        }
        Ok(pos)
    }

    fn match_particle_once<'a>(
        &'a self,
        raw: &[u8],
        tape: &DocumentTape,
        kind: &'a ParticleKind,
        children: &[usize],
        pos: usize,
        bindings: &mut Vec<(usize, &'a ElementDecl)>,
    ) -> Result<usize, (usize, Vec<String>)> {
        match kind {
            ParticleKind::Any {
                other_than,
                process,
            } => {
                let Some(&node) = children.get(pos) else {
                    return Err((pos, vec!["*".into()]));
                };
                let namespace = tape.ns_hashes[node];
                if other_than.is_some_and(|excluded| namespace == 0 || namespace == excluded) {
                    return Err((pos, vec!["##other".into()]));
                }
                if *process != WildcardMode::Skip {
                    let key = QKey::new(
                        tape.lookup_ns_uri(namespace),
                        String::from_utf8_lossy(tape.local_name_slice(raw, node)),
                    );
                    if let Some(decl) = self.root_elements.get(&key) {
                        bindings.push((node, decl))
                    } else if *process == WildcardMode::Strict {
                        return Err((pos, vec!["declared element".into()]));
                    }
                }
                Ok(pos + 1)
            }
            ParticleKind::Element(_) | ParticleKind::ElementRef(_) => {
                if let Some(decl) = self.resolve_elem_particle(kind) {
                    if pos < children.len() && self.child_matches_decl(tape, children[pos], decl) {
                        bindings.push((children[pos], decl));
                        Ok(pos + 1)
                    } else {
                        Err((pos, vec![decl.name.clone()]))
                    }
                } else {
                    Err((pos, Vec::new()))
                }
            }
            ParticleKind::Sequence(seq) => {
                let mut cur = pos;
                for sub in seq {
                    cur = self.match_particle(raw, tape, sub, children, cur, bindings)?;
                }
                Ok(cur)
            }
            ParticleKind::Choice(branches) => {
                let mut best_err_pos = pos;
                let mut nullable_ok = false;
                for br in branches {
                    let saved = bindings.len();
                    match self.match_particle(raw, tape, br, children, pos, bindings) {
                        Ok(next_pos) => {
                            if next_pos > pos {
                                return Ok(next_pos);
                            }
                            nullable_ok = true;
                        }
                        Err((ep, msg)) => {
                            if ep > pos {
                                // This branch matched its opening element(s) under UPA and failed inside!
                                return Err((ep, msg));
                            }
                            bindings.truncate(saved);
                            if ep > best_err_pos {
                                best_err_pos = ep;
                            }
                        }
                    }
                }
                if nullable_ok {
                    Ok(pos)
                } else {
                    let mut all_exp = Vec::new();
                    for br in branches {
                        self.collect_expected_tags(br, &mut all_exp);
                    }
                    Err((best_err_pos, all_exp))
                }
            }
            ParticleKind::All(items) => {
                let mut used = vec![false; items.len()];
                let mut cur = pos;
                while cur < children.len() {
                    let mut matched_any = false;
                    for (idx, sub) in items.iter().enumerate() {
                        if used[idx] {
                            continue;
                        }
                        let saved = bindings.len();
                        if let Ok(next_pos) =
                            self.match_particle_once(raw, tape, &sub.kind, children, cur, bindings)
                        {
                            if next_pos > cur {
                                used[idx] = true;
                                cur = next_pos;
                                matched_any = true;
                                break;
                            }
                        }
                        bindings.truncate(saved);
                    }
                    if !matched_any {
                        break;
                    }
                }
                let mut missing = Vec::new();
                for (idx, sub) in items.iter().enumerate() {
                    if !used[idx] && sub.min_occurs > 0 {
                        self.collect_expected_tags(sub, &mut missing);
                    }
                }
                if missing.is_empty() {
                    Ok(cur)
                } else {
                    Err((cur, missing))
                }
            }
        }
    }

    fn check_named_simple(&self, qk: &QKey, raw_val: &str) -> Vec<FacetError> {
        if qk.ns == XSD_NS {
            check_builtin_primitive(&qk.local, raw_val)
                .err()
                .into_iter()
                .collect()
        } else if let Some(st) = self.simple_types.get(qk) {
            self.check_simple_def(st, raw_val)
        } else {
            vec![(
                "XSD-UNSUPPORTED-TYPE",
                format!("Expected a simple type, got {:?}", qk),
                None,
            )]
        }
    }

    fn check_simple_def(&self, st: &SimpleTypeDef, raw_val: &str) -> Vec<FacetError> {
        match st {
            SimpleTypeDef::Union { members } => {
                for m in members {
                    let ok = match m {
                        TypeRef::Named(qk) => self.check_named_simple(qk, raw_val).is_empty(),
                        TypeRef::InlineSimple(sub) => {
                            self.check_simple_def(sub, raw_val).is_empty()
                        }
                        _ => false,
                    };
                    if ok {
                        return vec![];
                    }
                }
                vec![(
                    "XSD-UNION-INVALID",
                    format!(
                        "Value '{}' does not match any member type of XSD union.",
                        raw_val
                    ),
                    None,
                )]
            }
            SimpleTypeDef::Restriction { base, facets } => {
                // Apply whitespace normalization first
                let ws_mode = facets
                    .whitespace
                    .unwrap_or_else(|| self.infer_whitespace_mode(base));
                let norm = apply_whitespace(raw_val, ws_mode);

                // Validate base type first
                let mut failures = self.check_named_simple(base, &norm);
                // Lexically invalid values have no value space in which to test
                // the derived facets. Otherwise retain independent failures.
                if failures.iter().any(|(code, _, _)| {
                    code.starts_with("XSD-TYPE-")
                        || matches!(*code, "XSD-UNION-INVALID" | "XSD-UNSUPPORTED-TYPE")
                }) {
                    return failures;
                }

                // Enumerations
                if !facets.enumerations.is_empty()
                    && !facets.enumerations.iter().any(|e| e == &norm)
                {
                    let sample = if facets.enumerations.len() <= 8 {
                        facets.enumerations.join(" | ")
                    } else {
                        format!(
                            "{} | ... ({} allowed codes)",
                            facets.enumerations[..6].join(" | "),
                            facets.enumerations.len()
                        )
                    };
                    failures.push((
                        "XSD-ENUM-VIOLATION",
                        format!("Value '{}' is not in allowed enumeration set.", norm),
                        Some(sample),
                    ));
                }

                // Patterns (in XSD 1.0, multiple `<xsd:pattern>` inside the SAME `<xsd:restriction>` are OR'ed!)
                if !facets.patterns.is_empty()
                    && !facets
                        .patterns
                        .iter()
                        .any(|(_, rx)| rx.is_full_match(&norm))
                {
                    let pat_str = facets
                        .patterns
                        .iter()
                        .map(|(p, _)| p.as_str())
                        .collect::<Vec<_>>()
                        .join(" | ");
                    failures.push((
                        "XSD-PATTERN-VIOLATION",
                        format!("Value '{}' does not match XSD pattern '{}'.", norm, pat_str),
                        Some(format!("pattern: {}", pat_str)),
                    ));
                }

                let char_len = norm.chars().count();
                if let Some(exact) = facets.exact_len {
                    if char_len != exact {
                        failures.push((
                            "XSD-LENGTH-VIOLATION",
                            format!("Length {} != required exact length {}.", char_len, exact),
                            Some(format!("length = {}", exact)),
                        ));
                    }
                }
                if let Some(min_l) = facets.min_len {
                    if char_len < min_l {
                        failures.push((
                            "XSD-MINLENGTH-VIOLATION",
                            format!("Length {} < minLength {}.", char_len, min_l),
                            Some(format!("minLength >= {}", min_l)),
                        ));
                    }
                }
                if let Some(max_l) = facets.max_len {
                    if char_len > max_l {
                        failures.push((
                            "XSD-MAXLENGTH-VIOLATION",
                            format!("Length {} > maxLength {}.", char_len, max_l),
                            Some(format!("maxLength <= {}", max_l)),
                        ));
                    }
                }

                if facets.min_incl.is_some()
                    || facets.max_incl.is_some()
                    || facets.min_excl.is_some()
                    || facets.max_excl.is_some()
                {
                    if let Some(dec) = ordered_value(norm.trim()) {
                        if let Some(ref lo_s) = facets.min_incl {
                            if let Some(lo) = ordered_value(lo_s) {
                                if dec < lo {
                                    failures.push((
                                        "XSD-MININCLUSIVE",
                                        format!("Decimal value {} < minInclusive {}.", dec, lo),
                                        Some(format!(">= {}", lo)),
                                    ));
                                }
                            }
                        }
                        if let Some(ref hi_s) = facets.max_incl {
                            if let Some(hi) = ordered_value(hi_s) {
                                if dec > hi {
                                    failures.push((
                                        "XSD-MAXINCLUSIVE",
                                        format!("Decimal value {} > maxInclusive {}.", dec, hi),
                                        Some(format!("<= {}", hi)),
                                    ));
                                }
                            }
                        }
                        if let Some(ref lo_s) = facets.min_excl {
                            if let Some(lo) = ordered_value(lo_s) {
                                if dec <= lo {
                                    failures.push((
                                        "XSD-MINEXCLUSIVE",
                                        format!("Decimal value {} <= minExclusive {}.", dec, lo),
                                        Some(format!("> {}", lo)),
                                    ));
                                }
                            }
                        }
                        if let Some(ref hi_s) = facets.max_excl {
                            if let Some(hi) = ordered_value(hi_s) {
                                if dec >= hi {
                                    failures.push((
                                        "XSD-MAXEXCLUSIVE",
                                        format!("Decimal value {} >= maxExclusive {}.", dec, hi),
                                        Some(format!("< {}", hi)),
                                    ));
                                }
                            }
                        }
                    }
                }

                if facets.total_digits.is_some() || facets.fraction_digits.is_some() {
                    let (td, fd) = count_decimal_digits(norm.trim());
                    if let Some(max_td) = facets.total_digits {
                        if td > max_td {
                            failures.push((
                                "XSD-TOTALDIGITS",
                                format!(
                                    "Total significant digits {} exceeds totalDigits {}.",
                                    td, max_td
                                ),
                                Some(format!("totalDigits <= {}", max_td)),
                            ));
                        }
                    }
                    if let Some(max_fd) = facets.fraction_digits {
                        if fd > max_fd {
                            failures.push((
                                "XSD-FRACTIONDIGITS",
                                format!(
                                    "Fractional digits {} exceeds fractionDigits {}.",
                                    fd, max_fd
                                ),
                                Some(format!("fractionDigits <= {}", max_fd)),
                            ));
                        }
                    }
                }

                failures
            }
        }
    }

    fn infer_whitespace_mode(&self, base: &QKey) -> WhiteSpaceMode {
        if base.ns == XSD_NS {
            match base.local.as_str() {
                "string" => WhiteSpaceMode::Preserve,
                "normalizedString" => WhiteSpaceMode::Replace,
                _ => WhiteSpaceMode::Collapse,
            }
        } else if let Some(SimpleTypeDef::Restriction { base: b2, facets }) =
            self.simple_types.get(base)
        {
            facets
                .whitespace
                .unwrap_or_else(|| self.infer_whitespace_mode(b2))
        } else {
            WhiteSpaceMode::Collapse
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_violation(
        &self,
        out: &mut XsdOut,
        raw: &[u8],
        tape: &DocumentTape,
        node_idx: usize,
        id: &str,
        message: String,
        actual_value: Option<String>,
        expected_value: Option<String>,
        missing_elements: Vec<String>,
    ) {
        let li = out
            .lines
            .get_or_insert_with(|| crate::location::LineIndex::build(raw));
        let (svrl_loc, pretty_loc) = tape.build_svrl_and_pretty_xpath(raw, node_idx);
        let (line, end_line, column, snippet) = li.locate_details(raw, tape, node_idx);
        let matched_tag = String::from_utf8_lossy(tape.qname_slice(raw, node_idx)).into_owned();
        let spans = crate::Locations::capture_with_index(
            raw,
            tape,
            node_idx,
            match id {
                "XSD-SIMPLE-ATTRIBUTE" | "XSD-UNDECLARED-ATTRIBUTE" => actual_value.as_deref(),
                _ => message
                    .split_once("Attribute '@")
                    .and_then(|(_, s)| s.split_once('\''))
                    .map(|x| x.0),
            },
            &[],
            !missing_elements.is_empty(),
            li,
        );
        out.violations.push(RichViolation {
            spans,
            source: self.source_label.clone(),
            layer_key: String::from("xsd"),
            id: id.to_string(),
            flag: String::from("fatal"),
            location: svrl_loc,
            pretty_xpath: pretty_loc.clone(),
            focal_xpath: pretty_loc,
            test: format!("W3C XSD 1.0 constraint ({})", id),
            message,
            line,
            end_line,
            column,
            matched_tag,
            xml_snippet: snippet,
            actual_value,
            expected_value,
            missing_elements,
            formula_hint: None,
        });
    }
}

#[derive(Default)]
struct XsdOut {
    violations: Vec<RichViolation>,
    lines: Option<crate::location::LineIndex>,
}

fn apply_whitespace(s: &str, mode: WhiteSpaceMode) -> String {
    match mode {
        WhiteSpaceMode::Preserve => s.to_string(),
        WhiteSpaceMode::Replace => s
            .chars()
            .map(|c| {
                if matches!(c, '\t' | '\r' | '\n') {
                    ' '
                } else {
                    c
                }
            })
            .collect(),
        WhiteSpaceMode::Collapse => s.split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

fn count_decimal_digits(s: &str) -> (usize, usize) {
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    if let Some((int_p, frac_p)) = s.split_once('.') {
        let int_t = int_p.trim_start_matches('0');
        let frac_t = frac_p.trim_end_matches('0');
        let td = (int_t.len() + frac_t.len()).max(1);
        (td, frac_t.len())
    } else {
        let int_t = s.trim_start_matches('0');
        (int_t.len().max(1), 0)
    }
}

// Check lexical grouping and the zero padding bits without decoding the payload.
fn valid_binary(s: &str) -> bool {
    let mut count = 0usize;
    let mut pad = 0;
    let mut last = 0;
    for byte in s.bytes() {
        if matches!(byte, b' ' | b'\r' | b'\n' | b'\t') {
            continue;
        }
        count += 1;
        if byte == b'=' {
            pad += 1;
            if pad > 2 {
                return false;
            }
            continue;
        }
        if pad != 0 {
            return false;
        }
        last = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return false,
        };
    }
    count.is_multiple_of(4)
        && match pad {
            0 => true,
            1 => last & 3 == 0,
            2 => last & 15 == 0,
            _ => false,
        }
}

fn check_builtin_primitive(
    local: &str,
    raw_val: &str,
) -> Result<(), (&'static str, String, Option<String>)> {
    let t = raw_val.trim();
    match local {
        "string" | "normalizedString" | "token" | "anySimpleType" | "anyURI" => Ok(()),
        "ID" | "language" | "base64Binary" | "time" => {
            let ok = match local {
                "ID" => valmatik_tape::simd_indexer::valid_ncname(t),
                "language" => t.split('-').enumerate().all(|(i, part)| {
                    (1..=8).contains(&part.len())
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_alphabetic() || i != 0 && b.is_ascii_digit())
                }),
                "base64Binary" => valid_binary(t),
                _ => crate::calendar::valid_time(t),
            };
            if ok {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-LEXICAL",
                    format!("Invalid xs:{local} value"),
                    None,
                ))
            }
        }
        "boolean" => {
            if matches!(t, "true" | "false" | "1" | "0") {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-BOOLEAN",
                    format!("'{}' is not a valid xs:boolean.", t),
                    Some("true | false | 1 | 0".into()),
                ))
            }
        }
        "decimal" => {
            if VmDecimal::parse_str(t).is_some() {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-DECIMAL",
                    format!("'{}' is not a valid xs:decimal.", t),
                    Some("valid decimal number".into()),
                ))
            }
        }
        "double" | "float" => {
            if matches!(t, "INF" | "-INF" | "NaN") || (!t.is_empty() && t.parse::<f64>().is_ok()) {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-FLOAT",
                    format!("'{}' is not a valid xs:{}.", t, local),
                    Some("floating-point number".into()),
                ))
            }
        }
        "integer" | "long" | "int" | "short" | "byte" => {
            let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
            if !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && match local {
                    "long" => t.parse::<i64>().is_ok(),
                    "int" => t.parse::<i32>().is_ok(),
                    "short" => t.parse::<i16>().is_ok(),
                    "byte" => t.parse::<i8>().is_ok(),
                    _ => true,
                }
            {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-INTEGER",
                    format!("'{}' is not a valid xs:{}.", t, local),
                    Some("integer".into()),
                ))
            }
        }
        "nonNegativeInteger" | "unsignedLong" | "unsignedInt" | "unsignedShort"
        | "unsignedByte" => {
            let clean = t.strip_prefix('+').unwrap_or(t);
            if t.strip_prefix('-')
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c == b'0'))
                || !clean.is_empty()
                    && clean.bytes().all(|b| b.is_ascii_digit())
                    && match local {
                        "unsignedLong" => clean.parse::<u64>().is_ok(),
                        "unsignedInt" => clean.parse::<u32>().is_ok(),
                        "unsignedShort" => clean.parse::<u16>().is_ok(),
                        "unsignedByte" => clean.parse::<u8>().is_ok(),
                        _ => true,
                    }
            {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-NONNEG-INT",
                    format!("'{}' is not a valid xs:{}.", t, local),
                    Some("integer >= 0".into()),
                ))
            }
        }
        "positiveInteger" => {
            let clean = t.strip_prefix('+').unwrap_or(t);
            if !clean.is_empty()
                && clean.bytes().all(|b| b.is_ascii_digit())
                && clean.bytes().any(|b| b != b'0')
            {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-POS-INT",
                    format!("'{}' is not a valid xs:positiveInteger.", t),
                    Some("integer >= 1".into()),
                ))
            }
        }
        "gYear" => {
            if let (Some(y), Some(zone)) = (t.get(..4), t.get(4..))
                && crate::calendar::date(&format!("{y}-01-01{zone}")).is_some()
            {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-GYEAR",
                    format!("Invalid or unsupported xs:gYear {t}"),
                    Some("YYYY".into()),
                ))
            }
        }
        "date" => {
            // YYYY-MM-DD with optional timezone Z or +HH:MM / -HH:MM
            let valid = crate::calendar::date(t).is_some();
            if valid {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-DATE",
                    format!("'{}' is not a valid ISO xs:date (YYYY-MM-DD).", t),
                    Some("YYYY-MM-DD".into()),
                ))
            }
        }
        "dateTime" => {
            let valid = t.get(10..11) == Some("T") && ordered_value(t).is_some();
            if valid {
                Ok(())
            } else {
                Err((
                    "XSD-TYPE-DATETIME",
                    format!("'{}' is not a valid ISO xs:dateTime.", t),
                    Some("YYYY-MM-DDThh:mm:ssZ".into()),
                ))
            }
        }
        "anyType" => Ok(()),
        _ => Err((
            "XSD-UNSUPPORTED-TYPE",
            format!("Unsupported xs:{local}"),
            None,
        )),
    }
}

fn ordered_value(s: &str) -> Option<VmDecimal> {
    use crate::calendar::Temporal;
    if s.as_bytes().get(4) == Some(&b'-') {
        let kind = if s.contains('T') { "dateTime" } else { "date" };
        let mut value = s.to_owned();
        let mut fraction = String::new();
        if kind == "dateTime" && s.as_bytes().get(19) == Some(&b'.') {
            let n = s[20..].bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            fraction = value.drain(19..20 + n).collect();
        }
        if let Some(Temporal::Calendar { local, offset, .. }) = Temporal::parse(kind, &value) {
            return VmDecimal::parse_str(&format!("{}{fraction}", local - offset.unwrap_or(0)));
        }
        None
    } else {
        VmDecimal::parse_str(s)
    }
}

fn parse_occurs(ctx: &FileParseCtx, idx: usize) -> Result<(u32, Option<u32>), String> {
    let read = |field: &str| {
        ctx.attr_val(idx, field)
            .map(|s| {
                s.trim()
                    .parse::<u32>()
                    .map_err(|_| format!("Invalid xs:{field} {s}"))
            })
            .transpose()
            .map(|x| x.unwrap_or(1))
    };
    let min = read("minOccurs")?;
    let max = if ctx.attr_val(idx, "maxOccurs").as_deref().map(str::trim) == Some("unbounded") {
        None
    } else {
        Some(read("maxOccurs")?)
    };
    if max.is_some_and(|x| x < min) {
        return Err("minOccurs exceeds maxOccurs".into());
    }
    Ok((min, max))
}

fn parse_element_decl(
    ctx: &FileParseCtx,
    idx: usize,
    is_global: bool,
) -> Result<ElementDecl, String> {
    let name = ctx.attr_val(idx, "name").unwrap_or_default();
    let form_qual = ctx
        .attr_val(idx, "form")
        .map(|f| f == "qualified")
        .unwrap_or(ctx.elem_qualified);
    let ns = if is_global || form_qual {
        ctx.target_ns.clone()
    } else {
        String::new()
    };
    let fixed = ctx.attr_val(idx, "fixed");

    let mut type_ref = if let Some(t) = ctx.attr_val(idx, "type") {
        TypeRef::Named(ctx.resolve_qname(&t))
    } else {
        TypeRef::AnyType
    };

    let mut c = ctx.tape.spans[idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        match ctx.local_name(ci).as_str() {
            "simpleType" => {
                type_ref = TypeRef::InlineSimple(Box::new(parse_simple_type(ctx, ci)?));
            }
            "complexType" => {
                type_ref = TypeRef::InlineComplex(Box::new(parse_complex_type(ctx, ci)?));
            }
            _ => {}
        }
        c = ctx.tape.spans[ci].next_sibling;
    }

    Ok(ElementDecl {
        local_hash: fnv1a_64(name.as_bytes()),
        ns_hash: if ns.is_empty() {
            0
        } else {
            fnv1a_64(ns.as_bytes())
        },
        name,
        ns,
        type_ref,
        fixed,
    })
}

fn parse_attr_decl(ctx: &FileParseCtx, idx: usize) -> Result<AttrDecl, String> {
    let name = ctx
        .attr_val(idx, "name")
        .or_else(|| {
            ctx.attr_val(idx, "ref")
                .map(|r| ctx.resolve_qname(&r).local)
        })
        .unwrap_or_default();
    let use_str = ctx.attr_val(idx, "use").unwrap_or_default();
    let required = use_str == "required";
    let prohibited = use_str == "prohibited";
    let fixed = ctx.attr_val(idx, "fixed");
    let mut type_ref = if let Some(t) = ctx.attr_val(idx, "type") {
        TypeRef::Named(ctx.resolve_qname(&t))
    } else {
        TypeRef::AnyType
    };

    let mut c = ctx.tape.spans[idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        if ctx.local_name(ci) == "simpleType" {
            type_ref = TypeRef::InlineSimple(Box::new(parse_simple_type(ctx, ci)?));
        }
        c = ctx.tape.spans[ci].next_sibling;
    }

    Ok(AttrDecl {
        local_hash: fnv1a_64(name.as_bytes()),
        name,
        required,
        prohibited,
        type_ref,
        fixed,
    })
}

fn parse_simple_type(ctx: &FileParseCtx, idx: usize) -> Result<SimpleTypeDef, String> {
    let mut c = ctx.tape.spans[idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        match ctx.local_name(ci).as_str() {
            "restriction" => {
                let base = ctx
                    .attr_val(ci, "base")
                    .map(|b| ctx.resolve_qname(&b))
                    .unwrap_or_else(|| QKey::new(XSD_NS, "string"));
                let mut facets = SimpleFacets::default();
                let mut fc = ctx.tape.spans[ci].first_child;
                while fc != NO_NODE {
                    let fi = fc as usize;
                    let ftag = ctx.local_name(fi);
                    if ftag == "annotation" {
                        fc = ctx.tape.spans[fi].next_sibling;
                        continue;
                    }
                    let fval = ctx.attr_val(fi, "value").ok_or_else(|| {
                        format!("Missing value or unsupported XSD facet xs:{ftag}")
                    })?;
                    let size = || {
                        fval.parse::<usize>()
                            .map_err(|_| format!("Invalid xs:{ftag} value {fval}"))
                    };
                    match ftag.as_str() {
                        "enumeration" => facets.enumerations.push(fval),
                        "pattern" => {
                            let rx = CompiledRegex::compile(&fval, "")
                                .map_err(|e| format!("Invalid xs:pattern {fval}: {e}"))?;
                            facets.patterns.push((fval, rx));
                        }
                        "length" => facets.exact_len = Some(size()?),
                        "minLength" => facets.min_len = Some(size()?),
                        "maxLength" => facets.max_len = Some(size()?),
                        "minInclusive" => facets.min_incl = Some(fval),
                        "maxInclusive" => facets.max_incl = Some(fval),
                        "minExclusive" => facets.min_excl = Some(fval),
                        "maxExclusive" => facets.max_excl = Some(fval),
                        "totalDigits" => facets.total_digits = Some(size()?),
                        "fractionDigits" => facets.fraction_digits = Some(size()?),
                        "whiteSpace" => {
                            facets.whitespace = match fval.as_str() {
                                "preserve" => Some(WhiteSpaceMode::Preserve),
                                "replace" => Some(WhiteSpaceMode::Replace),
                                "collapse" => Some(WhiteSpaceMode::Collapse),
                                _ => return Err(format!("Invalid xs:whiteSpace {fval}")),
                            };
                        }
                        _ => return Err(format!("Unsupported XSD facet xs:{ftag}")),
                    }
                    fc = ctx.tape.spans[fi].next_sibling;
                }
                if facets.total_digits == Some(0) {
                    return Err("Invalid xs:totalDigits 0".into());
                }
                for value in [
                    &facets.min_incl,
                    &facets.min_excl,
                    &facets.max_incl,
                    &facets.max_excl,
                ]
                .into_iter()
                .flatten()
                {
                    if ordered_value(value).is_none() {
                        return Err(format!("Unsupported XSD bound {value}"));
                    }
                }
                return Ok(SimpleTypeDef::Restriction { base, facets });
            }
            "union" => {
                let mut members = Vec::new();
                if let Some(mt) = ctx.attr_val(ci, "memberTypes") {
                    for tok in mt.split_whitespace() {
                        members.push(TypeRef::Named(ctx.resolve_qname(tok)));
                    }
                }
                let mut uc = ctx.tape.spans[ci].first_child;
                while uc != NO_NODE {
                    let ui = uc as usize;
                    if ctx.local_name(ui) == "simpleType" {
                        members.push(TypeRef::InlineSimple(Box::new(parse_simple_type(ctx, ui)?)));
                    }
                    uc = ctx.tape.spans[ui].next_sibling;
                }
                return Ok(SimpleTypeDef::Union { members });
            }
            _ => {}
        }
        c = ctx.tape.spans[ci].next_sibling;
    }
    Err("Missing or unsupported simple type definition".into())
}

fn parse_particle(ctx: &FileParseCtx, idx: usize) -> Result<Option<Particle>, String> {
    let (min_occurs, max_occurs) = parse_occurs(ctx, idx)?;
    let tag = ctx.local_name(idx);
    let kind = match tag.as_str() {
        "element" => {
            if let Some(r) = ctx.attr_val(idx, "ref") {
                ParticleKind::ElementRef(ctx.resolve_qname(&r))
            } else {
                ParticleKind::Element(parse_element_decl(ctx, idx, false)?)
            }
        }
        "any" => ParticleKind::Any {
            other_than: match ctx.attr_val(idx, "namespace").as_deref() {
                None | Some("##any") => None,
                Some("##other") => Some(fnv1a_64(ctx.target_ns.as_bytes())),
                Some(ns) => return Err(format!("Unsupported xs:any namespace {ns}")),
            },
            process: match ctx.attr_val(idx, "processContents").as_deref() {
                None | Some("strict") => WildcardMode::Strict,
                Some("lax") => WildcardMode::Lax,
                Some("skip") => WildcardMode::Skip,
                Some(mode) => return Err(format!("Unsupported xs:any processContents {mode}")),
            },
        },
        "sequence" | "choice" | "all" => {
            let mut subs = Vec::new();
            let mut c = ctx.tape.spans[idx].first_child;
            while c != NO_NODE {
                let ci = c as usize;
                if let Some(sp) = parse_particle(ctx, ci)? {
                    subs.push(sp);
                }
                c = ctx.tape.spans[ci].next_sibling;
            }
            match tag.as_str() {
                "sequence" => ParticleKind::Sequence(subs),
                "choice" => ParticleKind::Choice(subs),
                _ => ParticleKind::All(subs),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(Particle {
        min_occurs,
        max_occurs,
        kind,
    }))
}

fn parse_complex_type(ctx: &FileParseCtx, idx: usize) -> Result<ComplexTypeDef, String> {
    let mixed = ctx
        .attr_val(idx, "mixed")
        .map(|m| m == "true")
        .unwrap_or(false);
    let mut attrs = Vec::new();
    let mut content = ComplexContentKind::Empty;

    let mut c = ctx.tape.spans[idx].first_child;
    while c != NO_NODE {
        let ci = c as usize;
        let tag = ctx.local_name(ci);
        match tag.as_str() {
            "attribute" => attrs.push(parse_attr_decl(ctx, ci)?),
            "sequence" | "choice" | "all" => {
                if let Some(p) = parse_particle(ctx, ci)? {
                    content = ComplexContentKind::Particle(p);
                }
            }
            "simpleContent" => {
                let mut sc = ctx.tape.spans[ci].first_child;
                while sc != NO_NODE {
                    let sci = sc as usize;
                    let stag = ctx.local_name(sci);
                    if stag == "extension" || stag == "restriction" {
                        if let Some(b) = ctx.attr_val(sci, "base") {
                            content = ComplexContentKind::SimpleExtension {
                                base: ctx.resolve_qname(&b),
                            };
                        }
                        let mut ac = ctx.tape.spans[sci].first_child;
                        while ac != NO_NODE {
                            let aci = ac as usize;
                            if ctx.local_name(aci) == "attribute" {
                                attrs.push(parse_attr_decl(ctx, aci)?);
                            }
                            ac = ctx.tape.spans[aci].next_sibling;
                        }
                    }
                    sc = ctx.tape.spans[sci].next_sibling;
                }
            }
            "complexContent" => {
                let mut cc = ctx.tape.spans[ci].first_child;
                while cc != NO_NODE {
                    let cci = cc as usize;
                    let ctag = ctx.local_name(cci);
                    if ctag == "extension" {
                        let base = ctx
                            .attr_val(cci, "base")
                            .map(|b| ctx.resolve_qname(&b))
                            .unwrap_or_else(|| QKey::new(XSD_NS, "anyType"));
                        let mut extra = None;
                        let mut ac = ctx.tape.spans[cci].first_child;
                        while ac != NO_NODE {
                            let aci = ac as usize;
                            let atag = ctx.local_name(aci);
                            if atag == "attribute" {
                                attrs.push(parse_attr_decl(ctx, aci)?);
                            } else if matches!(atag.as_str(), "sequence" | "choice" | "all") {
                                extra = parse_particle(ctx, aci)?;
                            }
                            ac = ctx.tape.spans[aci].next_sibling;
                        }
                        content = ComplexContentKind::ComplexExtension { base, extra };
                    } else if ctag == "restriction" {
                        let mut ac = ctx.tape.spans[cci].first_child;
                        while ac != NO_NODE {
                            let aci = ac as usize;
                            let atag = ctx.local_name(aci);
                            if atag == "attribute" {
                                attrs.push(parse_attr_decl(ctx, aci)?);
                            } else if matches!(atag.as_str(), "sequence" | "choice" | "all") {
                                if let Some(p) = parse_particle(ctx, aci)? {
                                    content = ComplexContentKind::Particle(p);
                                }
                            }
                            ac = ctx.tape.spans[aci].next_sibling;
                        }
                    }
                    cc = ctx.tape.spans[cci].next_sibling;
                }
            }
            _ => {}
        }
        c = ctx.tape.spans[ci].next_sibling;
    }

    Ok(ComplexTypeDef {
        mixed,
        attrs,
        content,
    })
}

fn scan_opening_tag_xmlns(raw: &[u8], byte_pos: usize) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = byte_pos;
    let mut end = raw.len();
    let mut in_q = 0u8;
    while i < raw.len() {
        let b = raw[i];
        if in_q != 0 {
            if b == in_q {
                in_q = 0;
            }
        } else if b == b'"' || b == b'\'' {
            in_q = b;
        } else if b == b'>' {
            end = i;
            break;
        }
        i += 1;
    }
    let tag_str = String::from_utf8_lossy(&raw[byte_pos..end]);
    let bytes = tag_str.as_bytes();
    let mut p = 0;
    while p < bytes.len() {
        while p < bytes.len() && !bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if p >= bytes.len() {
            break;
        }
        let ks = p;
        while p < bytes.len() && bytes[p] != b'=' && !bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        let key = &tag_str[ks..p];
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if p >= bytes.len() || bytes[p] != b'=' {
            continue;
        }
        p += 1;
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if p >= bytes.len() || (bytes[p] != b'"' && bytes[p] != b'\'') {
            continue;
        }
        let q = bytes[p];
        p += 1;
        let vs = p;
        while p < bytes.len() && bytes[p] != q {
            p += 1;
        }
        let val = valmatik_tape::tape::decode_xml_entities(&bytes[vs..p]).into_owned();
        if p < bytes.len() {
            p += 1;
        }
        if key == "xmlns" {
            out.push((String::new(), val));
        } else if let Some(pfx) = key.strip_prefix("xmlns:") {
            out.push((pfx.to_string(), val));
        }
    }
    out
}
