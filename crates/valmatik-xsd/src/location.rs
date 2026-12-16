// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Byte ranges are half-open. Line, Unicode scalar, byte and UTF-16 columns are one-based.
use valmatik_tape::{
    decimal::VmDecimal,
    tape::{DocumentTape, SyntaxKind},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SourceSpan {
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: u32,
    pub column: u32,
    pub utf8_col: u32,
    pub lsp_utf16_col: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub end_utf8_col: u32,
    pub end_lsp_utf16_col: u32,
}
impl SourceSpan {
    pub fn at(raw: &[u8], start: usize, end: usize) -> Self {
        fn point(raw: &[u8], pos: usize) -> (u32, u32, u32, u32) {
            let p = &raw[..pos];
            let mut n = 1;
            let mut at = 0;
            for (i, c) in p.iter().enumerate() {
                if *c == b'\n' || (*c == b'\r' && raw.get(i + 1) != Some(&b'\n')) {
                    n += 1;
                    at = i + 1
                }
            }
            let col = String::from_utf8_lossy(&p[at..]);
            (
                n,
                col.chars().count() as u32 + 1,
                (pos - at) as u32 + 1,
                col.encode_utf16().count() as u32 + 1,
            )
        }
        let byte_start = start.min(raw.len());
        let byte_end = end.clamp(byte_start, raw.len());
        let (line, column, utf8_col, lsp_utf16_col) = point(raw, byte_start);
        let (end_line, end_column, end_utf8_col, end_lsp_utf16_col) = point(raw, byte_end);
        Self {
            byte_start,
            byte_end,
            line,
            column,
            utf8_col,
            lsp_utf16_col,
            end_line,
            end_column,
            end_utf8_col,
            end_lsp_utf16_col,
        }
    }
    pub fn json(self) -> String {
        format!(
            r#"{{"byte_start":{},"byte_end":{},"line":{},"column":{},"utf8_col":{},"lsp_utf16_col":{},"end_line":{},"end_column":{},"end_utf8_col":{},"end_lsp_utf16_col":{}}}"#,
            self.byte_start,
            self.byte_end,
            self.line,
            self.column,
            self.utf8_col,
            self.lsp_utf16_col,
            self.end_line,
            self.end_column,
            self.end_utf8_col,
            self.end_lsp_utf16_col
        )
    }
}
/// Precomputed line-start byte offsets for O(log L) SourceSpan lookups on large documents.
pub struct LineIndex {
    starts: Vec<usize>,
}
impl LineIndex {
    pub fn build(raw: &[u8]) -> Self {
        let mut starts = vec![0usize];
        let mut i = 0;
        while i < raw.len() {
            let b = raw[i];
            if b == b'\n' || (b == b'\r' && raw.get(i + 1) != Some(&b'\n')) {
                starts.push(i + 1);
            }
            i += 1;
        }
        Self { starts }
    }
    pub fn point(&self, raw: &[u8], pos: usize) -> (u32, u32, u32, u32) {
        let idx = self.starts.partition_point(|&s| s <= pos).saturating_sub(1);
        let at = self.starts[idx];
        let col = String::from_utf8_lossy(&raw[at..pos]);
        (
            (idx + 1) as u32,
            col.chars().count() as u32 + 1,
            (pos - at) as u32 + 1,
            col.encode_utf16().count() as u32 + 1,
        )
    }
    pub fn span(&self, raw: &[u8], start: usize, end: usize) -> SourceSpan {
        let byte_start = start.min(raw.len());
        let byte_end = end.clamp(byte_start, raw.len());
        let (line, column, utf8_col, lsp_utf16_col) = self.point(raw, byte_start);
        let (end_line, end_column, end_utf8_col, end_lsp_utf16_col) = self.point(raw, byte_end);
        SourceSpan {
            byte_start,
            byte_end,
            line,
            column,
            utf8_col,
            lsp_utf16_col,
            end_line,
            end_column,
            end_utf8_col,
            end_lsp_utf16_col,
        }
    }
    pub fn line_at(&self, pos: usize) -> u32 {
        (self.starts.partition_point(|&s| s <= pos).saturating_sub(1) + 1) as u32
    }
    /// O(log L) equivalent of `DocumentTape::locate_span_details` using this precomputed index.
    pub fn locate_details(&self, raw: &[u8], t: &DocumentTape, node_idx: usize) -> (u32, u32, u32, String) {
        if t.syntax == SyntaxKind::Vmt {
            let qn = String::from_utf8_lossy(t.qname_slice(raw, node_idx));
            return (
                (node_idx + 1) as u32,
                (node_idx + 1) as u32,
                1,
                format!("<{}> [VMT node #{}]", qn, node_idx),
            );
        }
        let sp = &t.spans[node_idx];
        let pos = (sp.byte_pos as usize).min(raw.len());
        let idx = self.starts.partition_point(|&s| s <= pos).saturating_sub(1);
        let start_line = (idx + 1) as u32;
        let col = (pos - self.starts[idx]) as u32 + 1;
        let end_line = if sp.first_child == valmatik_tape::tape::NO_NODE && sp.close_end_pos > sp.byte_pos {
            self.line_at((sp.close_end_pos as usize).min(raw.len()))
        } else {
            start_line
        };
        let snippet = extract_bounded_source_line(raw, pos, self.starts[idx]);
        (start_line, end_line, col, snippet)
    }
    pub fn node_span(&self, raw: &[u8], t: &DocumentTape, i: usize) -> (SourceSpan, Option<SourceSpan>) {
        let m = t.spans[i];
        let mut s = m.text_start as usize;
        let mut e = s + m.text_len as usize;
        let value = if e > s && e <= raw.len() {
            if t.syntax == SyntaxKind::Xml {
                while s < e && raw[s].is_ascii_whitespace() {
                    s += 1
                }
                while e > s && raw[e - 1].is_ascii_whitespace() {
                    e -= 1
                }
                if e >= s + 12 && raw[s..e].starts_with(b"<![CDATA[") && raw[s..e].ends_with(b"]]>") {
                    s += 9;
                    e -= 3
                }
            }
            (s < e).then(|| self.span(raw, s, e))
        } else {
            None
        };
        let first = value.unwrap_or_else(|| {
            self.span(
                raw,
                m.qname_start as usize,
                m.qname_start as usize + m.qname_len as usize,
            )
        });
        (first, value)
    }
}

fn extract_bounded_source_line(buf: &[u8], pos: usize, line_start: usize) -> String {
    if buf.is_empty() {
        return String::new();
    }
    let p = pos.min(buf.len() - 1);
    let ls = line_start.min(p);
    let max_end = buf.len().min(p.saturating_add(1024));
    let mut le = p;
    while le < max_end && buf[le] != b'\n' && buf[le] != b'\r' {
        le += 1;
    }
    let window_start = if p.saturating_sub(ls) > 1024 {
        p - 1024
    } else {
        ls
    };
    let raw_line = String::from_utf8_lossy(&buf[window_start..le]);
    let trimmed = raw_line.trim();
    if trimmed.chars().count() > 160 {
        let prefix: String = trimmed.chars().take(157).collect();
        format!("{}...", prefix)
    } else {
        trimmed.to_string()
    }
}

#[derive(Clone, Debug)]
pub struct RelatedSpan {
    pub node_id: Option<u32>,
    pub span: SourceSpan,
    pub value: Option<VmDecimal>,
}
#[derive(Clone, Debug, Default)]
pub struct Locations {
    pub node_id: Option<u32>,
    pub primary: SourceSpan,
    pub value_span: Option<SourceSpan>,
    pub attr_span: Option<SourceSpan>,
    pub related_spans: Vec<RelatedSpan>,
    pub suggested_insert_line: Option<u32>,
}
impl std::ops::Deref for Locations {
    type Target = SourceSpan;
    fn deref(&self) -> &Self::Target {
        &self.primary
    }
}
impl std::ops::Deref for crate::RichViolation {
    type Target = Locations;
    fn deref(&self) -> &Self::Target {
        &self.spans
    }
}
pub fn node_span(raw: &[u8], t: &DocumentTape, i: usize) -> (SourceSpan, Option<SourceSpan>) {
    let m = t.spans[i];
    let mut s = m.text_start as usize;
    let mut e = s + m.text_len as usize;
    let value = if e > s && e <= raw.len() {
        if t.syntax == SyntaxKind::Xml {
            while s < e && raw[s].is_ascii_whitespace() {
                s += 1
            }
            while e > s && raw[e - 1].is_ascii_whitespace() {
                e -= 1
            }
            if e >= s + 12 && raw[s..e].starts_with(b"<![CDATA[") && raw[s..e].ends_with(b"]]>") {
                s += 9;
                e -= 3
            }
        }
        (s < e).then(|| SourceSpan::at(raw, s, e))
    } else {
        None
    };
    let first = value.unwrap_or_else(|| {
        SourceSpan::at(
            raw,
            m.qname_start as usize,
            m.qname_start as usize + m.qname_len as usize,
        )
    });
    (first, value)
}
impl Locations {
    pub fn capture(
        raw: &[u8],
        t: &DocumentTape,
        i: usize,
        attr: Option<&str>,
        related: &[u32],
        missing: bool,
    ) -> Box<Self> {
        if related.len() >= 4 {
            let idx = LineIndex::build(raw);
            return Self::capture_with_index(raw, t, i, attr, related, missing, &idx);
        }
        Self::capture_impl(raw, t, i, attr, related, missing, None)
    }
    pub fn capture_with_index(
        raw: &[u8],
        t: &DocumentTape,
        i: usize,
        attr: Option<&str>,
        related: &[u32],
        missing: bool,
        index: &LineIndex,
    ) -> Box<Self> {
        Self::capture_impl(raw, t, i, attr, related, missing, Some(index))
    }
    fn capture_impl(
        raw: &[u8],
        t: &DocumentTape,
        i: usize,
        attr: Option<&str>,
        related: &[u32],
        missing: bool,
        index: Option<&LineIndex>,
    ) -> Box<Self> {
        let Some(m) = t.spans.get(i) else {
            return Box::default();
        };
        let make_span = |s: usize, e: usize| match index {
            Some(idx) => idx.span(raw, s, e),
            None => SourceSpan::at(raw, s, e),
        };
        let make_node_span = |n: usize| match index {
            Some(idx) => idx.node_span(raw, t, n),
            None => node_span(raw, t, n),
        };
        let (mut primary, mut value_span) = make_node_span(i);
        let mut attr_span = None;
        if let Some(name) = attr {
            for j in m.attr_first as usize..m.attr_first as usize + m.attr_count as usize {
                if t.attr_qname(raw, j) == name.as_bytes()
                    || t.attr_local_name(raw, j) == name.as_bytes()
                {
                    let a = t.attrs[j];
                    let v = a.val_start as usize;
                    let e = v + a.val_len as usize;
                    let start = if t.syntax == SyntaxKind::Json {
                        (a.name_start as usize).saturating_sub(2)
                    } else {
                        a.name_start as usize
                    };
                    let end = e + usize::from(matches!(raw.get(e), Some(b'"' | b'\'')));
                    primary = make_span(start, end);
                    attr_span = Some(primary);
                    value_span = Some(make_span(v, e));
                    break;
                }
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        let related_spans = related
            .iter()
            .filter_map(|&idx| {
                let j = idx as usize;
                if j == i || j >= t.len() || !seen.insert(idx) {
                    return None;
                }
                let (span, value) = make_node_span(j);
                Some(RelatedSpan {
                    node_id: Some(idx),
                    span,
                    value: value
                        .and_then(|_| VmDecimal::parse_str(t.element_string_value(raw, j).trim())),
                })
            })
            .collect();
        let suggested_insert_line = missing
            .then(|| match index {
                Some(idx) => idx.line_at((m.close_end_pos as usize).min(raw.len())),
                None => SourceSpan::at(raw, m.close_end_pos as usize, m.close_end_pos as usize).line,
            });
        Box::new(Self {
            node_id: Some(i as u32),
            primary,
            value_span,
            attr_span,
            related_spans,
            suggested_insert_line,
        })
    }
    pub fn fields_json(&self) -> String {
        let opt = |s: Option<SourceSpan>| s.map(SourceSpan::json).unwrap_or_else(|| "null".into());
        let number = |s: Option<u32>| s.map(|n| n.to_string()).unwrap_or_else(|| "null".into());
        let rel = self
            .related_spans
            .iter()
            .map(|r| {
                format!(
                    r#"{{"node_id":{},"span":{},"decimal":{}}}"#,
                    number(r.node_id),
                    r.span.json(),
                    r.value
                        .map(|v| format!("\"{v}\""))
                        .unwrap_or_else(|| "null".into())
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#""node_id":{},"span":{},"value_span":{},"attr_span":{},"suggested_insert_line":{},"related_spans":[{}]"#,
            number(self.node_id),
            if self.primary.line == 0 {
                "null".into()
            } else {
                self.primary.json()
            },
            opt(self.value_span),
            opt(self.attr_span),
            number(self.suggested_insert_line),
            rel
        )
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(7)]
fn index_all_four_byte_lines() {
    let b = kani::any::<[u8; 4]>();
    let end = (kani::any::<u8>() % 5) as usize;
    let mut expected = 1;
    for i in 0..end {
        if b[i] == 10 || (b[i] == 13 && (i == 3 || b[i+1] != 10)) { expected += 1; }
    }
    assert_eq!(LineIndex::build(&b).line_at(end), expected);
}
