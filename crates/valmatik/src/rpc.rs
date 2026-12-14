// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Local XML Language Server (LSP) over stdio for ValMatik Community Edition.
//! Provides incremental diagnostics, UTF-16 ranges, related line spans, and hover explanations.

use crate::{
    ENGINE_VERSION, SourceSpan, ValMatikPipeline,
    incremental::XmlSession,
    xray::{Inspection, inspect, q},
};
use std::{
    collections::BTreeMap as Map,
    io::{self, BufRead, Read, Write},
};

#[derive(Debug)]
enum J {
    Null,
    Str(String),
    Num(String),
    Bool,
    Arr(Vec<J>),
    Obj(Map<String, J>),
}

impl J {
    fn get(&self, k: &str) -> &J {
        if let J::Obj(m) = self {
            m.get(k).unwrap_or(&J::Null)
        } else {
            &J::Null
        }
    }
    fn txt(&self) -> Option<&str> {
        if let J::Str(s) = self { Some(s) } else { None }
    }
    fn int(&self) -> Option<usize> {
        if let J::Num(s) = self {
            s.parse().ok()
        } else {
            None
        }
    }
    fn id(&self) -> Option<String> {
        match self {
            J::Str(s) => Some(q(s)),
            J::Num(n) => Some(n.clone()),
            _ => None,
        }
    }
}

struct Reader<'a> {
    s: &'a str,
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.s = self.s.trim_start_matches([' ', '\t', '\r', '\n'])
    }
    fn eat(&mut self, t: &str) -> bool {
        if let Some(rem) = self.s.strip_prefix(t) {
            self.s = rem;
            true
        } else {
            false
        }
    }
    fn hex(&mut self) -> Option<u16> {
        let n = u16::from_str_radix(self.s.get(..4)?, 16).ok()?;
        self.s = &self.s[4..];
        Some(n)
    }
    fn string(&mut self) -> Option<String> {
        if !self.eat("\"") {
            return None;
        }
        let mut v = String::new();
        loop {
            let idx = self.s.find(['"', '\\']).unwrap_or(self.s.len());
            if self.s[..idx].bytes().any(|c| c < 32) {
                return None;
            }
            v.push_str(&self.s[..idx]);
            self.s = &self.s[idx..];
            if self.eat("\"") {
                return Some(v);
            }
            if !self.eat("\\") {
                return None;
            }
            let k = self.s.chars().next()?;
            self.s = &self.s[k.len_utf8()..];
            v.push(match k {
                '"' | '/' | '\\' => k,
                'n' => '\n',
                'r' => '\r',
                'b' => '\x08',
                't' => '\t',
                'f' => '\x0c',
                'u' => {
                    let n = self.hex()?;
                    if (0xd800..=0xdbff).contains(&n) {
                        if !self.eat("\\u") {
                            return None;
                        }
                        let low = self.hex()?;
                        if !(0xdc00..=0xdfff).contains(&low) {
                            return None;
                        }
                        char::from_u32(65536 + ((n as u32 - 0xd800) << 10) + low as u32 - 0xdc00)?
                    } else {
                        char::from_u32(n as u32)?
                    }
                }
                _ => return None,
            })
        }
    }
    fn value(&mut self, depth: u8) -> Option<J> {
        if depth > 64 {
            return None;
        }
        self.skip();
        if self.s.starts_with('"') {
            return Some(J::Str(self.string()?));
        }
        if self.eat("{") {
            self.skip();
            let mut m = Map::new();
            if !self.eat("}") {
                loop {
                    self.skip();
                    let k = self.string()?;
                    self.skip();
                    if !self.eat(":") || m.insert(k, self.value(depth + 1)?).is_some() {
                        return None;
                    }
                    self.skip();
                    if self.eat("}") {
                        break;
                    }
                    if !self.eat(",") {
                        return None;
                    }
                }
            }
            return Some(J::Obj(m));
        }
        if self.eat("[") {
            self.skip();
            let mut a = Vec::new();
            if !self.eat("]") {
                loop {
                    a.push(self.value(depth + 1)?);
                    self.skip();
                    if self.eat("]") {
                        break;
                    }
                    if !self.eat(",") {
                        return None;
                    }
                }
            }
            return Some(J::Arr(a));
        }
        if self.eat("true") || self.eat("false") {
            return Some(J::Bool);
        }
        if self.eat("null") {
            return Some(J::Null);
        }
        let origin = self.s;
        self.eat("-");
        if !self.eat("0") {
            self.digits()?
        }
        if self.eat(".") {
            self.digits()?
        }
        if self.eat("e") || self.eat("E") {
            if !self.eat("+") {
                self.eat("-");
            }
            self.digits()?
        }
        Some(J::Num(origin[..origin.len() - self.s.len()].into()))
    }
    fn digits(&mut self) -> Option<()> {
        let n = self.s.len();
        self.s = self.s.trim_start_matches(|c: char| c.is_ascii_digit());
        (self.s.len() < n).then_some(())
    }
}

fn parse(s: &str) -> Option<J> {
    let mut r = Reader { s };
    let x = r.value(0)?;
    r.skip();
    r.s.is_empty().then_some(x)
}

fn answer(id: &str, result: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#)
}

fn error(id: &str, code: i32, msg: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":{code},"message":{}}}}}"#,
        q(msg)
    )
}

fn offset(src: &str, pos: &J) -> Option<usize> {
    let line = pos.get("line").int()?;
    let col = pos.get("character").int()?;
    let start = if line == 0 {
        0
    } else {
        src.match_indices('\n').nth(line - 1)?.0 + 1
    };
    let mut n = 0;
    for (i, c) in src[start..].char_indices() {
        if n == col {
            return Some(start + i);
        }
        if c == '\r' || c == '\n' || n > col {
            return None;
        }
        n += c.len_utf16()
    }
    (n == col).then_some(src.len())
}

fn range(s: SourceSpan) -> String {
    format!(
        r#"{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}}"#,
        s.line.saturating_sub(1),
        s.lsp_utf16_col.saturating_sub(1),
        s.end_line.saturating_sub(1),
        s.end_lsp_utf16_col.saturating_sub(1)
    )
}

fn publish(uri: &str, version: Option<usize>, view: Option<&Inspection>) -> String {
    let mut items = vec![];
    if let Some(view) = view {
        for v in &view.report.violations {
            let related = v
                .related_spans
                .iter()
                .map(|r| {
                    format!(
                        r#"{{"location":{{"uri":{},"range":{}}},"message":{}}}"#,
                        q(uri),
                        range(r.span),
                        q(&r.value
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "Related input".into()))
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            items.push(format!(
                r#"{{"range":{},"severity":{},"source":"ValMatik","code":{},"message":{},"relatedInformation":[{related}]}}"#,
                range(v.primary),
                match v.flag.as_str() {
                    "warning" => 2,
                    "info" => 3,
                    _ => 1,
                },
                q(&v.id),
                q(&v.message)
            ))
        }
    }
    let ver = version
        .map(|n| format!(",\"version\":{n}"))
        .unwrap_or_default();
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":{},"diagnostics":[{}]{ver}}}}}"#,
        q(uri),
        items.join(",")
    )
}

struct Open<'a> {
    text: String,
    version: Option<usize>,
    view: Option<Inspection>,
    session: Option<XmlSession<'a>>,
}

impl<'a> Open<'a> {
    fn new(pipe: &'a ValMatikPipeline, text: String, version: Option<usize>) -> Self {
        let session = if text.trim_start().starts_with('<') {
            XmlSession::start(pipe, text.as_bytes()).ok().map(|s| s.0)
        } else {
            None
        };
        let view = inspect(pipe, text.as_bytes()).ok();
        Self {
            text,
            version,
            view,
            session,
        }
    }
    fn change(
        &mut self,
        pipe: &'a ValMatikPipeline,
        changes: &[J],
        version: Option<usize>,
    ) -> bool {
        if version.zip(self.version).is_some_and(|(n, old)| n <= old) {
            return false;
        }
        let mut edited = self.text.clone();
        let mut single = None;
        for ch in changes {
            let r = ch.get("range");
            let Some(value) = ch.get("text").txt() else {
                return false;
            };
            let span = if matches!(r, J::Null) {
                0..edited.len()
            } else {
                let (Some(start), Some(end)) = (
                    offset(&edited, r.get("start")),
                    offset(&edited, r.get("end")),
                ) else {
                    return false;
                };
                if start > end {
                    return false;
                }
                start..end
            };
            if changes.len() == 1 {
                single = Some((span.clone(), value))
            }
            edited.replace_range(span, value);
        }
        if let (Some((r, replacement)), Some(session)) = (single, self.session.as_mut())
            && let Ok((rep, _)) = session.edit(r, replacement.as_bytes())
            && rep.violations.is_empty()
        {
            self.text = edited;
            self.version = version;
            self.view = None;
        } else {
            *self = Self::new(pipe, edited, version)
        }
        true
    }
}

pub fn run_lsp(pipe: &ValMatikPipeline) -> io::Result<()> {
    let mut documents: Map<String, Open<'_>> = Map::new();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut shutdown = false;
    loop {
        let mut line = String::new();
        let mut length = None;
        loop {
            line.clear();
            if input.read_line(&mut line)? == 0 {
                return Ok(());
            }
            if line.trim().is_empty() {
                break;
            }
            if let Some((name, v)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = v.trim().parse::<usize>().ok()
            }
        }
        let Some(len) = length.filter(|n| *n <= 64 * 1024 * 1024) else {
            return Err(io::Error::other("Invalid Content-Length"));
        };
        let mut bytes = vec![0; len];
        input.read_exact(&mut bytes)?;
        let mut send = |s: &str| -> io::Result<()> {
            write!(output, "Content-Length: {}\r\n\r\n{s}", s.len())?;
            output.flush()
        };
        let Some(r) = std::str::from_utf8(&bytes).ok().and_then(parse) else {
            send(&error("null", -32700, "Invalid JSON"))?;
            continue;
        };
        let method = r.get("method").txt().unwrap_or("");
        let id = r.get("id").id();
        let p = r.get("params");
        let doc = p.get("textDocument");
        let uri = doc.get("uri").txt().unwrap_or("");
        let version = doc.get("version").int();
        if method == "exit" {
            break;
        }
        if shutdown {
            if let Some(id) = id {
                send(&error(&id, -32600, "Server shut down"))?
            }
            continue;
        }
        let result = match method {
            "initialize" => format!(
                r#"{{"capabilities":{{"textDocumentSync":2,"hoverProvider":true,"codeActionProvider":false,"positionEncoding":"utf-16"}},"serverInfo":{{"name":"ValMatik","version":{}}}}}"#,
                q(ENGINE_VERSION)
            ),
            "shutdown" => {
                shutdown = true;
                "null".into()
            }
            "textDocument/didOpen" | "textDocument/didChange" => {
                if method.ends_with("didOpen") {
                    let Some(text) = doc.get("text").txt() else {
                        continue;
                    };
                    documents.insert(uri.into(), Open::new(pipe, text.into(), version));
                } else if let (Some(d), J::Arr(changes)) =
                    (documents.get_mut(uri), p.get("contentChanges"))
                {
                    if !d.change(pipe, changes, version) {
                        continue;
                    }
                } else {
                    continue;
                }
                send(&publish(uri, version, documents[uri].view.as_ref()))?;
                continue;
            }
            "textDocument/didClose" => {
                documents.remove(uri);
                send(&publish(uri, None, None))?;
                continue;
            }
            "textDocument/hover" => {
                let mut msg = "null".to_string();
                if let Some(d) = documents.get(uri)
                    && let Some(at) = offset(&d.text, p.get("position"))
                {
                    let fresh;
                    if d.view.is_none() {
                        fresh = inspect(pipe, d.text.as_bytes()).ok()
                    } else {
                        fresh = None
                    }
                    if let Some(view) = d.view.as_ref().or(fresh.as_ref())
                        && let Some(cell) = view
                            .cells
                            .iter()
                            .find(|c| c.span.byte_start <= at && at < c.span.byte_end)
                    {
                        let explanation = view
                            .report
                            .violations
                            .iter()
                            .find(|v| v.node_id == Some(cell.area.node_id))
                            .map(|v| {
                                format!(
                                    "\n{} · {}",
                                    v.id,
                                    v.formula_hint.as_deref().unwrap_or(&v.message)
                                )
                            })
                            .unwrap_or_default();
                        msg = format!(
                            r#"{{"contents":{{"kind":"plaintext","value":{}}},"range":{}}}"#,
                            q(&format!("{} = {}{}", cell.label, cell.value, explanation)),
                            range(cell.span)
                        )
                    }
                }
                msg
            }
            "textDocument/codeAction" => "[]".into(),
            _ => {
                if let Some(id) = id {
                    send(&error(&id, -32601, "Method not found"))?
                }
                continue;
            }
        };
        if let Some(id) = id {
            send(&answer(&id, &result))?
        }
    }
    Ok(())
}
