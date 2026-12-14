//! ============================================================================
//! ValMatik v4.0.0 — Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. All rights reserved (MIT / Apache-2.0).
//! ============================================================================
//! Zero-ReDoS Thompson NFA Regular Expression Engine for XSD 1.0 `<xs:pattern>` and XPath 2.0 `matches()`.
//! Supports `^`, `$`, `.`, `[a-z0-9-]` / `[^...]`, `\d`, `\D`, `\s`, `\S`, `\w`, `\W`,
//! escaped literals, grouping `(...)`, alternation `|`, `*`, `+`, `?`, and `{min,max}` quantifiers.

#[derive(Debug, Clone)]
enum CharMatcher {
    Any,
    Byte(char),
    Digit(bool),
    Space(bool),
    Word(bool),
    Class {
        ranges: Vec<(char, char)>,
        singles: Vec<char>,
        negated: bool,
    },
}

// Unicode simple scalar mappings only. A multi-scalar expansion cannot
// stand for one input character in a Thompson transition.
#[inline]
fn single_case(ch: char, mut mapped: impl Iterator<Item = char>) -> char {
    let first = mapped.next().unwrap_or(ch);
    if mapped.next().is_some() { ch } else { first }
}

#[inline]
fn same_case_pair(a: char, b: char) -> bool {
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(&b);
    }
    single_case(a, a.to_lowercase()) == single_case(b, b.to_lowercase())
        || single_case(a, a.to_uppercase()) == single_case(b, b.to_uppercase())
}

impl CharMatcher {
    #[inline]
    fn matches(&self, c: char, case_insensitive: bool) -> bool {
        match self {
            CharMatcher::Any => c != '\n' && c != '\r',
            CharMatcher::Byte(b) => c == *b || (case_insensitive && same_case_pair(c, *b)),
            CharMatcher::Digit(pos) => c.is_ascii_digit() == *pos,
            CharMatcher::Space(pos) => matches!(c, ' ' | '\t' | '\n' | '\r') == *pos,
            CharMatcher::Word(pos) => (c.is_ascii_alphanumeric() || c == '_') == *pos,
            CharMatcher::Class {
                ranges,
                singles,
                negated,
            } => {
                let in_range = |v| ranges.iter().any(|&(lo, hi)| lo <= v && v <= hi);
                let hit = in_range(c)
                    || singles.contains(&c)
                    || (case_insensitive
                        && (in_range(single_case(c, c.to_lowercase()))
                            || in_range(single_case(c, c.to_uppercase()))
                            || singles.iter().any(|&v| same_case_pair(v, c))));
                if *negated { !hit } else { hit }
            }
        }
    }
}

#[derive(Debug, Clone)]
enum RegexAst {
    Empty,
    Group(usize, Box<RegexAst>),
    AnchorStart,
    AnchorEnd,
    Match(CharMatcher),
    Seq(Vec<RegexAst>),
    Alt(Box<RegexAst>, Box<RegexAst>),
    Repeat {
        inner: Box<RegexAst>,
        min: usize,
        max: Option<usize>,
    },
}

#[derive(Debug, Clone)]
enum State {
    Match { m: CharMatcher, out: usize },
    AnchorStart { out: usize },
    AnchorEnd { out: usize },
    Split { out1: usize, out2: usize },
    Save { slot: usize, out: usize },
    Accept,
}

#[derive(Debug, Clone)]
pub struct CompiledRegex {
    states: Vec<State>,
    start: usize,
    case_insensitive: bool,
    dot_all: bool,
    multiline: bool,
    quote: bool,
    groups: usize,
}

impl CompiledRegex {
    pub fn compile(pattern: &str, flags: &str) -> Result<Self, String> {
        let case_insensitive = flags.contains('i');
        if let Some(flag) = flags.chars().find(|&c| !"imsxq".contains(c)) {
            return Err(format!("FORX0001: invalid flag {flag}"));
        }
        let quote = flags.contains('q');
        let mut chars = Vec::new();
        let (mut escaped, mut class) = (false, false);
        for ch in pattern.chars() {
            if !quote && !escaped {
                if ch == '[' {
                    class = true
                }
                if ch == ']' {
                    class = false
                }
                if flags.contains('x') && !class && matches!(ch, ' ' | '\n' | '\r' | '\t') {
                    continue;
                }
            }
            escaped = !escaped && ch == '\\';
            chars.push(ch);
        }
        let mut groups = 0;
        let mut pos = 0;
        let ast = if quote {
            RegexAst::Seq(
                chars
                    .iter()
                    .map(|&c| RegexAst::Match(CharMatcher::Byte(c)))
                    .collect(),
            )
        } else {
            let ast = parse_alt(&chars, &mut pos, &mut groups)?;
            if pos != chars.len() {
                return Err("FORX0002: unmatched ')'".into());
            }
            ast
        };
        let mut states = Vec::with_capacity(chars.len() * 2 + 4);
        let accept = states.len();
        states.push(State::Accept);
        let start = compile_ast(&ast, accept, &mut states);
        Ok(Self {
            states,
            start,
            case_insensitive,
            dot_all: flags.contains('s'),
            multiline: flags.contains('m'),
            quote,
            groups,
        })
    }

    /// XSD `<xs:pattern>` match: implicitly anchored across the entire string!
    pub fn is_full_match(&self, input: &str) -> bool {
        let chars: Vec<char> = input.chars().collect();
        let mut curr = Vec::with_capacity(self.states.len());
        let mut next = Vec::with_capacity(self.states.len());
        let mut visited = vec![0u32; self.states.len()];
        let mut gen_id = 1u32;

        self.add_state(self.start, 0, chars.len(), &mut curr, &mut visited, gen_id);

        for (idx, &ch) in chars.iter().enumerate() {
            next.clear();
            gen_id = gen_id.wrapping_add(1);
            for &st in &curr {
                if let State::Match { ref m, out } = self.states[st] {
                    if self.accepts(m, ch) {
                        self.add_state(out, idx + 1, chars.len(), &mut next, &mut visited, gen_id);
                    }
                }
            }
            if next.is_empty() {
                return false;
            }
            std::mem::swap(&mut curr, &mut next);
        }

        curr.iter()
            .any(|&st| matches!(self.states[st], State::Accept))
    }

    fn accepts(&self, m: &CharMatcher, ch: char) -> bool {
        self.dot_all && matches!(m, CharMatcher::Any) || m.matches(ch, self.case_insensitive)
    }
    pub fn is_xpath_match(&self, input: &str) -> bool {
        self.search(input, 0, false).is_some()
    }
    // Ordered Thompson threads. First visit wins for each (state, offset).
    // Keep a candidate accept while earlier greedy threads can still advance.
    fn search(&self, input: &str, from: usize, capture: bool) -> Option<Vec<usize>> {
        let mut seen = vec![usize::MAX; self.states.len()];
        let mut current = Vec::new();
        let mut next = Vec::new();
        let mut stack = Vec::new();
        let mut best = None;
        for (offset, ch) in input[from..]
            .char_indices()
            .map(|(i, c)| (from + i, Some(c)))
            .chain(std::iter::once((input.len(), None)))
        {
            if best.is_none() {
                let mut tags = if capture {
                    vec![usize::MAX; 2 * self.groups + 2]
                } else {
                    Vec::new()
                };
                if capture {
                    tags[0] = offset
                }
                current.push((self.start, tags));
            }
            stack.extend(current.drain(..).rev());
            while let Some((pc, mut tags)) = stack.pop() {
                if seen[pc] == offset {
                    continue;
                }
                seen[pc] = offset;
                match &self.states[pc] {
                    State::Match { m, out } => {
                        if ch.is_some_and(|c| self.accepts(m, c)) {
                            next.push((*out, tags))
                        }
                    }
                    State::AnchorStart { out } => {
                        if offset == 0 || self.multiline && input.as_bytes()[offset - 1] == b'\n' {
                            stack.push((*out, tags))
                        }
                    }
                    State::AnchorEnd { out } => {
                        if ch.is_none() || self.multiline && ch == Some('\n') {
                            stack.push((*out, tags))
                        }
                    }
                    State::Save { slot, out } => {
                        if capture {
                            tags[*slot] = offset
                        }
                        stack.push((*out, tags))
                    }
                    State::Split { out1, out2 } => {
                        stack.push((*out2, tags.clone()));
                        stack.push((*out1, tags))
                    }
                    State::Accept => {
                        if !capture {
                            return Some(tags);
                        }
                        tags[1] = offset;
                        best = Some(tags);
                        stack.clear();
                        break;
                    }
                }
            }
            if next.is_empty() && best.is_some() {
                break;
            }
            std::mem::swap(&mut current, &mut next);
        }
        best
    }
    pub fn check_separator(&self) -> Result<(), String> {
        if self.is_xpath_match("") {
            Err("FORX0003: expression matches the empty string".into())
        } else {
            Ok(())
        }
    }
    pub fn tokenize<'a>(&self, input: &'a str) -> Result<Vec<&'a str>, String> {
        self.check_separator()?;
        if input.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = vec![];
        let mut last = 0;
        while let Some(t) = self.search(input, last, true) {
            if t[0] == t[1] {
                return Err("FORX0003: zero-width separator".into());
            }
            out.push(&input[last..t[0]]);
            last = t[1];
        }
        out.push(&input[last..]);
        Ok(out)
    }
    pub fn replace(&self, input: &str, replacement: &str) -> Result<String, String> {
        self.check_separator()?;
        let mut template = Vec::new();
        let mut chars = replacement.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' if !self.quote => match chars.next() {
                    Some(v @ ('\\' | '$')) => template.push(Ok(v)),
                    _ => return Err("FORX0004: invalid replacement escape".into()),
                },
                '$' if !self.quote => {
                    let mut n = chars
                        .next()
                        .and_then(|c| c.to_digit(10))
                        .ok_or("FORX0004: expected capture number")?
                        as usize;
                    while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                        if n * 10 + d as usize > self.groups {
                            break;
                        }
                        n = n * 10 + d as usize;
                        chars.next();
                    }
                    template.push(Err(n))
                }
                _ => template.push(Ok(c)),
            }
        }
        let mut out = String::with_capacity(input.len());
        let mut last = 0;
        while let Some(t) = self.search(input, last, true) {
            if t[0] == t[1] {
                return Err("FORX0003: zero-width replacement".into());
            }
            out.push_str(&input[last..t[0]]);
            for &part in &template {
                match part {
                    Ok(c) => out.push(c),
                    Err(g)
                        if g <= self.groups
                            && t[2 * g] <= t[2 * g + 1]
                            && t[2 * g + 1] <= input.len() =>
                    {
                        out.push_str(&input[t[2 * g]..t[2 * g + 1]])
                    }
                    _ => {}
                }
            }
            last = t[1]
        }
        out.push_str(&input[last..]);
        Ok(out)
    }
    fn add_state(
        &self,
        st: usize,
        char_pos: usize,
        total_len: usize,
        list: &mut Vec<usize>,
        visited: &mut [u32],
        gen_id: u32,
    ) {
        if visited[st] == gen_id {
            return;
        }
        visited[st] = gen_id;
        match self.states[st] {
            State::Save { out, .. } => {
                self.add_state(out, char_pos, total_len, list, visited, gen_id)
            }
            State::Split { out1, out2 } => {
                self.add_state(out1, char_pos, total_len, list, visited, gen_id);
                self.add_state(out2, char_pos, total_len, list, visited, gen_id);
            }
            State::AnchorStart { out } => {
                if char_pos == 0 {
                    self.add_state(out, char_pos, total_len, list, visited, gen_id);
                }
            }
            State::AnchorEnd { out } => {
                if char_pos == total_len {
                    self.add_state(out, char_pos, total_len, list, visited, gen_id);
                }
            }
            State::Match { .. } | State::Accept => {
                list.push(st);
            }
        }
    }
}

fn compile_ast(ast: &RegexAst, next: usize, states: &mut Vec<State>) -> usize {
    match ast {
        RegexAst::Empty => next,
        RegexAst::Group(g, inner) => {
            let end = states.len();
            states.push(State::Save {
                slot: 2 * g + 1,
                out: next,
            });
            let out = compile_ast(inner, end, states);
            let start = states.len();
            states.push(State::Save { slot: 2 * g, out });
            start
        }
        RegexAst::AnchorStart => {
            let id = states.len();
            states.push(State::AnchorStart { out: next });
            id
        }
        RegexAst::AnchorEnd => {
            let id = states.len();
            states.push(State::AnchorEnd { out: next });
            id
        }
        RegexAst::Match(m) => {
            let id = states.len();
            states.push(State::Match {
                m: m.clone(),
                out: next,
            });
            id
        }
        RegexAst::Seq(items) => {
            let mut cur = next;
            for item in items.iter().rev() {
                cur = compile_ast(item, cur, states);
            }
            cur
        }
        RegexAst::Alt(a, b) => {
            let s1 = compile_ast(a, next, states);
            let s2 = compile_ast(b, next, states);
            let id = states.len();
            states.push(State::Split { out1: s1, out2: s2 });
            id
        }
        RegexAst::Repeat { inner, min, max } => {
            // Unroll bounded prefix + optional/unbounded tail cleanly
            let tail = match max {
                None => {
                    // Kleene star loop `L: Split(inner -> L, next)`
                    let split_id = states.len();
                    states.push(State::Split {
                        out1: 0,
                        out2: next,
                    });
                    let body = compile_ast(inner, split_id, states);
                    states[split_id] = State::Split {
                        out1: body,
                        out2: next,
                    };
                    split_id
                }
                Some(mx) => {
                    let opt_count = mx.saturating_sub(*min);
                    let mut cur = next;
                    for _ in 0..opt_count {
                        let body = compile_ast(inner, cur, states);
                        let sp = states.len();
                        states.push(State::Split {
                            out1: body,
                            out2: cur,
                        });
                        cur = sp;
                    }
                    cur
                }
            };
            let mut cur = tail;
            for _ in 0..(*min) {
                cur = compile_ast(inner, cur, states);
            }
            cur
        }
    }
}

fn parse_alt(chars: &[char], pos: &mut usize, groups: &mut usize) -> Result<RegexAst, String> {
    let mut left = parse_seq(chars, pos, groups)?;
    while *pos < chars.len() && chars[*pos] == '|' {
        *pos += 1;
        let right = parse_seq(chars, pos, groups)?;
        left = RegexAst::Alt(Box::new(left), Box::new(right));
    }
    Ok(left)
}

fn parse_seq(chars: &[char], pos: &mut usize, groups: &mut usize) -> Result<RegexAst, String> {
    let mut items = Vec::new();
    while *pos < chars.len() && chars[*pos] != ')' && chars[*pos] != '|' {
        let atom = parse_atom(chars, pos, groups)?;
        let quantified = parse_quantifier(chars, pos, atom)?;
        items.push(quantified);
    }
    if items.is_empty() {
        Ok(RegexAst::Empty)
    } else if items.len() == 1 {
        Ok(items.remove(0))
    } else {
        Ok(RegexAst::Seq(items))
    }
}

fn parse_atom(chars: &[char], pos: &mut usize, groups: &mut usize) -> Result<RegexAst, String> {
    let c = chars[*pos];
    *pos += 1;
    match c {
        '^' => Ok(RegexAst::AnchorStart),
        '$' => Ok(RegexAst::AnchorEnd),
        '.' => Ok(RegexAst::Match(CharMatcher::Any)),
        '(' => {
            let id = if chars.get(*pos..*pos + 2) == Some(&['?', ':']) {
                *pos += 2;
                None
            } else {
                *groups += 1;
                Some(*groups)
            };
            let inner = parse_alt(chars, pos, groups)?;
            if chars.get(*pos) != Some(&')') {
                return Err("FORX0002: unclosed group".into());
            }
            *pos += 1;
            Ok(if let Some(g) = id {
                RegexAst::Group(g, Box::new(inner))
            } else {
                inner
            })
        }
        '*' | '+' | '?' => Err("FORX0002: quantifier without operand".into()),
        '[' => parse_char_class(chars, pos),
        '\\' => {
            if *pos >= chars.len() {
                return Err("FORX0002: trailing escape".into());
            }
            let esc = chars[*pos];
            *pos += 1;
            match esc {
                'd' => Ok(RegexAst::Match(CharMatcher::Digit(true))),
                'D' => Ok(RegexAst::Match(CharMatcher::Digit(false))),
                's' => Ok(RegexAst::Match(CharMatcher::Space(true))),
                'S' => Ok(RegexAst::Match(CharMatcher::Space(false))),
                'w' => Ok(RegexAst::Match(CharMatcher::Word(true))),
                'W' => Ok(RegexAst::Match(CharMatcher::Word(false))),
                'n' => Ok(RegexAst::Match(CharMatcher::Byte('\n'))),
                'r' => Ok(RegexAst::Match(CharMatcher::Byte('\r'))),
                't' => Ok(RegexAst::Match(CharMatcher::Byte('\t'))),
                other => Ok(RegexAst::Match(CharMatcher::Byte(other))),
            }
        }
        lit => Ok(RegexAst::Match(CharMatcher::Byte(lit))),
    }
}

fn parse_char_class(chars: &[char], pos: &mut usize) -> Result<RegexAst, String> {
    let mut negated = false;
    if *pos < chars.len() && chars[*pos] == '^' {
        negated = true;
        *pos += 1;
    }
    let mut ranges = Vec::new();
    let mut singles = Vec::new();

    if *pos < chars.len() && (chars[*pos] == ']' || chars[*pos] == '-') {
        singles.push(chars[*pos]);
        *pos += 1;
    }

    while *pos < chars.len() && chars[*pos] != ']' {
        let ch = chars[*pos];
        *pos += 1;
        if ch == '\\' && *pos < chars.len() {
            let esc = chars[*pos];
            *pos += 1;
            match esc {
                'd' => ranges.push(('0', '9')),
                's' => {
                    singles.extend_from_slice(&[' ', '\t', '\n', '\r']);
                }
                'w' => {
                    ranges.extend_from_slice(&[('0', '9'), ('A', 'Z'), ('a', 'z')]);
                    singles.push('_');
                }
                'n' => singles.push('\n'),
                'r' => singles.push('\r'),
                't' => singles.push('\t'),
                other => singles.push(other),
            }
        } else if *pos + 1 < chars.len() && chars[*pos] == '-' && chars[*pos + 1] != ']' {
            *pos += 1; // skip '-'
            let hi = chars[*pos];
            *pos += 1;
            let lo_b = ch;
            let hi_b = hi;
            if lo_b <= hi_b {
                ranges.push((lo_b, hi_b));
            }
        } else {
            singles.push(ch);
        }
    }
    if *pos < chars.len() && chars[*pos] == ']' {
        *pos += 1;
    } else {
        return Err("FORX0002: unclosed character class".into());
    }
    Ok(RegexAst::Match(CharMatcher::Class {
        ranges,
        singles,
        negated,
    }))
}

fn parse_quantifier(chars: &[char], pos: &mut usize, atom: RegexAst) -> Result<RegexAst, String> {
    if *pos >= chars.len() {
        return Ok(atom);
    }
    match chars[*pos] {
        '*' => {
            *pos += 1;
            Ok(RegexAst::Repeat {
                inner: Box::new(atom),
                min: 0,
                max: None,
            })
        }
        '+' => {
            *pos += 1;
            Ok(RegexAst::Repeat {
                inner: Box::new(atom),
                min: 1,
                max: None,
            })
        }
        '?' => {
            *pos += 1;
            Ok(RegexAst::Repeat {
                inner: Box::new(atom),
                min: 0,
                max: Some(1),
            })
        }
        '{' => {
            let save = *pos;
            *pos += 1;
            let mut min_s = String::new();
            while *pos < chars.len() && chars[*pos].is_ascii_digit() {
                min_s.push(chars[*pos]);
                *pos += 1;
            }
            if min_s.is_empty() {
                *pos = save;
                return Ok(atom);
            }
            let min_v: usize = min_s.parse().map_err(|_| "Invalid repeat minimum")?;
            let max_v = if *pos < chars.len() && chars[*pos] == ',' {
                *pos += 1;
                let mut max_s = String::new();
                while *pos < chars.len() && chars[*pos].is_ascii_digit() {
                    max_s.push(chars[*pos]);
                    *pos += 1;
                }
                if max_s.is_empty() {
                    None
                } else {
                    Some(
                        max_s
                            .parse::<usize>()
                            .map_err(|_| "Invalid repeat maximum")?,
                    )
                }
            } else {
                Some(min_v)
            };
            if *pos < chars.len() && chars[*pos] == '}' {
                *pos += 1;
                if min_v > 4096 || max_v.is_some_and(|n| n < min_v || n > 4096) {
                    return Err("Unsupported repeat range".into());
                }
                Ok(RegexAst::Repeat {
                    inner: Box::new(atom),
                    min: min_v,
                    max: max_v,
                })
            } else {
                *pos = save;
                Ok(atom)
            }
        }
        _ => Ok(atom),
    }
}
