// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A small implementation of [`UrlPatternEngine`] for the tests. It follows
//! the URL Pattern spec for the syntax that the tests use: fixed text, named
//! groups `:name`, the wildcard `*`, groups `{...}` with modifiers, escapes,
//! and the constructor string rules (protocol, authority, pathname, search and
//! hash). It is not `liburlpattern`. The regular expressions are a
//! backtracking matcher for the syntax that the pattern generator writes. The
//! encoding callbacks are the identity, since the tests use canonical text.

use super::{ConstructorStringResult, EncodeKind, Options, UrlPatternEngine};
use url_parse_s1::Url;
use url_s1::parsed::PORT_UNSPECIFIED;
use url_s2::url_util::UrlFunctions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    None,
    Optional,
    OneOrMore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartKind {
    Fixed(String),
    Regex(String),
    SegmentWildcard,
    FullWildcard,
    Group(Vec<Part>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub kind: PartKind,
    pub name: Option<String>,
    pub prefix: String,
    pub modifier: Modifier,
}

impl Part {
    fn supports_modifier(&self) -> bool {
        matches!(
            self.kind,
            PartKind::Regex(_) | PartKind::SegmentWildcard | PartKind::Group(_)
        )
    }
}

/// A compiled pattern: its parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakePattern {
    parts: Vec<Part>,
    delimiter_list: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    Regex(String),
    Name(String),
    Char(char),
    Modifier(char),
    Asterisk,
}

/// `IsAsciiAlpha`-style start of a parameter name.
fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '$'
}

fn is_name_part(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit()
}

fn tokenize(pattern: &str) -> Result<Vec<Token>, ()> {
    let chars: Vec<char> = pattern.chars().collect();
    let n = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        // The tests do not use control characters in patterns. A tab or a
        // newline is an invalid pattern here.
        if c.is_ascii_control() {
            return Err(());
        }
        match c {
            '\\' => {
                let Some(&escaped) = chars.get(i + 1) else {
                    return Err(());
                };
                tokens.push(Token::Char(escaped));
                i += 2;
            }
            '{' => {
                tokens.push(Token::Open);
                i += 1;
            }
            '}' => {
                tokens.push(Token::Close);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Asterisk);
                i += 1;
            }
            '+' | '?' => {
                tokens.push(Token::Modifier(c));
                i += 1;
            }
            ':' => {
                let mut j = i + 1;
                let mut name = String::new();
                while j < n
                    && (if name.is_empty() {
                        is_name_start(chars[j])
                    } else {
                        is_name_part(chars[j])
                    })
                {
                    name.push(chars[j]);
                    j += 1;
                }
                if name.is_empty() {
                    return Err(());
                }
                tokens.push(Token::Name(name));
                i = j;
            }
            '(' => {
                let mut j = i + 1;
                let mut body = String::new();
                loop {
                    let Some(&d) = chars.get(j) else {
                        return Err(());
                    };
                    if d == '\\' {
                        let Some(&escaped) = chars.get(j + 1) else {
                            return Err(());
                        };
                        body.push('\\');
                        body.push(escaped);
                        j += 2;
                        continue;
                    }
                    if d == ')' {
                        break;
                    }
                    if d == '(' {
                        return Err(());
                    }
                    body.push(d);
                    j += 1;
                }
                if body.is_empty() || body.starts_with('?') {
                    return Err(());
                }
                tokens.push(Token::Regex(body));
                i = j + 1;
            }
            ')' => return Err(()),
            _ => {
                tokens.push(Token::Char(c));
                i += 1;
            }
        }
    }
    Ok(tokens)
}

/// Parses tokens into parts. Fixed text is flushed before each part and
/// before a group. A `Close` ends a group when `in_group` is set.
fn parse_parts(
    tokens: &[Token],
    pos: &mut usize,
    in_group: bool,
    prefix_list: &str,
) -> Result<Vec<Part>, ()> {
    let mut parts: Vec<Part> = Vec::new();
    let mut pending = String::new();
    // Whether the token before the current one ended a part, so that a
    // modifier applies to it.
    let mut after_part = false;
    while *pos < tokens.len() {
        let token = tokens[*pos].clone();
        let was_after_part = after_part;
        after_part = false;
        match token {
            Token::Char(c) => {
                pending.push(c);
                *pos += 1;
            }
            Token::Modifier(c) => {
                let applies = pending.is_empty() && was_after_part;
                match parts.last_mut() {
                    Some(last) if applies && last.supports_modifier() => {
                        last.modifier = match c {
                            '?' => Modifier::Optional,
                            '+' => Modifier::OneOrMore,
                            _ => return Err(()),
                        };
                    }
                    _ => pending.push(c),
                }
                *pos += 1;
            }
            Token::Name(name) => {
                let prefix = match pending.chars().last() {
                    Some(last) if prefix_list.contains(last) => {
                        pending.pop();
                        last.to_string()
                    }
                    _ => String::new(),
                };
                flush(&mut parts, &mut pending);
                *pos += 1;
                let kind = match tokens.get(*pos) {
                    Some(Token::Regex(regex)) => {
                        let kind = PartKind::Regex(regex.clone());
                        *pos += 1;
                        kind
                    }
                    _ => PartKind::SegmentWildcard,
                };
                parts.push(Part {
                    kind,
                    name: Some(name),
                    prefix,
                    modifier: Modifier::None,
                });
                after_part = true;
            }
            Token::Regex(regex) => {
                let prefix = match pending.chars().last() {
                    Some(last) if prefix_list.contains(last) => {
                        pending.pop();
                        last.to_string()
                    }
                    _ => String::new(),
                };
                flush(&mut parts, &mut pending);
                *pos += 1;
                parts.push(Part {
                    kind: PartKind::Regex(regex),
                    name: None,
                    prefix,
                    modifier: Modifier::None,
                });
                after_part = true;
            }
            Token::Asterisk => {
                flush(&mut parts, &mut pending);
                *pos += 1;
                parts.push(Part {
                    kind: PartKind::FullWildcard,
                    name: None,
                    prefix: String::new(),
                    modifier: Modifier::None,
                });
            }
            Token::Open => {
                flush(&mut parts, &mut pending);
                *pos += 1;
                let inner = parse_parts(tokens, pos, true, prefix_list)?;
                if tokens.get(*pos) != Some(&Token::Close) {
                    return Err(());
                }
                *pos += 1;
                parts.push(Part {
                    kind: PartKind::Group(inner),
                    name: None,
                    prefix: String::new(),
                    modifier: Modifier::None,
                });
                after_part = true;
            }
            Token::Close => {
                if !in_group {
                    return Err(());
                }
                break;
            }
        }
    }
    if in_group && *pos >= tokens.len() {
        return Err(());
    }
    flush(&mut parts, &mut pending);
    Ok(parts)
}

fn flush(parts: &mut Vec<Part>, pending: &mut String) {
    if !pending.is_empty() {
        parts.push(Part {
            kind: PartKind::Fixed(pending.clone()),
            name: None,
            prefix: String::new(),
            modifier: Modifier::None,
        });
        pending.clear();
    }
}

/// The regular expression that the parts generate.
fn regex_for_parts(parts: &[Part], delimiter_list: &str) -> String {
    parts
        .iter()
        .map(|part| regex_for_part(part, delimiter_list))
        .collect()
}

fn regex_for_part(part: &Part, delimiter_list: &str) -> String {
    let body = match &part.kind {
        PartKind::Fixed(text) => escape_regex(text),
        PartKind::Regex(regex) => format!("({regex})"),
        PartKind::SegmentWildcard => {
            if delimiter_list.is_empty() {
                // The ECMAScript form, which the matcher replaces with `.+?`.
                "([^]+?)".to_string()
            } else {
                format!("([^{}]+?)", escape_regex(delimiter_list))
            }
        }
        PartKind::FullWildcard => "(.*)".to_string(),
        PartKind::Group(inner) => format!("(?:{})", regex_for_parts(inner, delimiter_list)),
    };
    let body = format!("{}{}", escape_regex(&part.prefix), body);
    match part.modifier {
        Modifier::None => body,
        Modifier::Optional => format!("(?:{body})?"),
        Modifier::OneOrMore => format!("(?:{body})+"),
    }
}

fn escape_regex(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii() {
            out.push(c);
        } else {
            out.push('\\');
            out.push(c);
        }
    }
    out
}

/// `liburlpattern::EscapePatternStringAndAppend`.
fn escape_pattern(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(c, '+' | '*' | '?' | ':' | '{' | '}' | '(' | ')' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn has_regex_group(parts: &[Part]) -> bool {
    parts.iter().any(|part| match &part.kind {
        PartKind::Regex(_) => true,
        PartKind::Group(inner) => has_regex_group(inner),
        _ => false,
    })
}

/// A token of the constructor string, as a range of its characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CKind {
    Name,
    Group,
    Escaped,
    Char,
}

#[derive(Clone, Copy, Debug)]
struct CTok {
    kind: CKind,
    start: usize,
    end: usize,
}

/// Index of the closing character of a group opened at `start`, or None.
fn group_end(chars: &[char], start: usize) -> Option<usize> {
    let (open, close) = if chars[start] == '{' {
        ('{', '}')
    } else {
        ('(', ')')
    };
    let mut depth = 0usize;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

fn tokenize_constructor(chars: &[char]) -> Vec<CTok> {
    let n = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        match c {
            '\\' if i + 1 < n => {
                tokens.push(CTok {
                    kind: CKind::Escaped,
                    start: i,
                    end: i + 2,
                });
                i += 2;
            }
            '{' | '(' => match group_end(chars, i) {
                Some(end) => {
                    tokens.push(CTok {
                        kind: CKind::Group,
                        start: i,
                        end,
                    });
                    i = end;
                }
                None => {
                    tokens.push(CTok {
                        kind: CKind::Char,
                        start: i,
                        end: i + 1,
                    });
                    i += 1;
                }
            },
            ':' if i + 1 < n && is_name_start(chars[i + 1]) => {
                let mut j = i + 1;
                while j < n && is_name_part(chars[j]) {
                    j += 1;
                }
                tokens.push(CTok {
                    kind: CKind::Name,
                    start: i,
                    end: j,
                });
                i = j;
            }
            _ => {
                tokens.push(CTok {
                    kind: CKind::Char,
                    start: i,
                    end: i + 1,
                });
                i += 1;
            }
        }
    }
    tokens
}

/// The character of a token that is a plain character, if any.
fn plain_char(chars: &[char], tokens: &[CTok], k: usize) -> Option<char> {
    let token = tokens.get(k)?;
    if token.kind == CKind::Char {
        chars.get(token.start).copied()
    } else {
        None
    }
}

/// Whether token `k` is a delimiter of the constructor string. A `?` after a
/// name or a group is a modifier, not the start of the search.
fn is_delimiter(chars: &[char], tokens: &[CTok], k: usize) -> Option<char> {
    let c = plain_char(chars, tokens, k)?;
    match c {
        '/' | '#' | '@' | ':' => Some(c),
        '?' => {
            let after_modifiable =
                k > 0 && matches!(tokens[k - 1].kind, CKind::Name | CKind::Group);
            if after_modifiable {
                None
            } else {
                Some('?')
            }
        }
        _ => None,
    }
}

/// The first token in `from..to` that is the delimiter `wanted`.
fn find_delimiter(
    chars: &[char],
    tokens: &[CTok],
    from: usize,
    to: usize,
    wanted: char,
) -> Option<usize> {
    (from..to).find(|&k| is_delimiter(chars, tokens, k) == Some(wanted))
}

/// The text of tokens `from..to`. `to` may be `tokens.len()`.
fn text_of(chars: &[char], tokens: &[CTok], from: usize, to: usize) -> String {
    let start = tokens.get(from).map_or(chars.len(), |t| t.start);
    let end = if to == 0 {
        0
    } else {
        tokens.get(to - 1).map_or(chars.len(), |t| t.end)
    };
    if from >= to {
        return String::new();
    }
    chars[start..end].iter().collect()
}

/// The constructor string parser of the spec, for the forms that the tests use.
fn parse_constructor(
    input: &str,
    on_protocol: &mut dyn FnMut(&str) -> Result<bool, String>,
) -> Result<ConstructorStringResult, String> {
    let chars: Vec<char> = input.chars().collect();
    let tokens = tokenize_constructor(&chars);
    let n = tokens.len();
    let mut result = ConstructorStringResult::default();

    // The protocol is the text before a `:` that is followed by `//`, if no
    // delimiter comes first.
    let mut protocol_end = None;
    let mut k = 0;
    while k < n {
        if is_delimiter(&chars, &tokens, k).is_some() && plain_char(&chars, &tokens, k) != Some(':')
        {
            break;
        }
        if plain_char(&chars, &tokens, k) == Some(':')
            && plain_char(&chars, &tokens, k + 1) == Some('/')
            && plain_char(&chars, &tokens, k + 2) == Some('/')
        {
            protocol_end = Some(k);
            break;
        }
        k += 1;
    }

    let mut pos;
    if let Some(colon) = protocol_end {
        let protocol = text_of(&chars, &tokens, 0, colon);
        on_protocol(&protocol)?;
        result.protocol = Some(protocol);
        pos = colon + 3;
        // Authority: up to the first `/`, `?` or `#`.
        let authority_end = (pos..n)
            .find(|&k| matches!(is_delimiter(&chars, &tokens, k), Some('/' | '?' | '#')))
            .unwrap_or(n);
        let host_start = match find_delimiter(&chars, &tokens, pos, authority_end, '@') {
            Some(at) => {
                let colon = find_delimiter(&chars, &tokens, pos, at, ':');
                result.username = Some(text_of(&chars, &tokens, pos, colon.unwrap_or(at)));
                if let Some(colon) = colon {
                    result.password = Some(text_of(&chars, &tokens, colon + 1, at));
                }
                at + 1
            }
            None => pos,
        };
        let colon = find_delimiter(&chars, &tokens, host_start, authority_end, ':');
        result.hostname = Some(text_of(
            &chars,
            &tokens,
            host_start,
            colon.unwrap_or(authority_end),
        ));
        // A host without a port has the empty port, as in liburlpattern.
        result.port = Some(match colon {
            Some(colon) => text_of(&chars, &tokens, colon + 1, authority_end),
            None => String::new(),
        });
        pos = authority_end;
        if plain_char(&chars, &tokens, pos) == Some('/') {
            let path_end = (pos..n)
                .find(|&k| matches!(is_delimiter(&chars, &tokens, k), Some('?' | '#')))
                .unwrap_or(n);
            result.pathname = Some(text_of(&chars, &tokens, pos, path_end));
            pos = path_end;
        }
    } else {
        let path_end = (0..n)
            .find(|&k| matches!(is_delimiter(&chars, &tokens, k), Some('?' | '#')))
            .unwrap_or(n);
        result.pathname = Some(text_of(&chars, &tokens, 0, path_end));
        pos = path_end;
    }

    if pos < n && is_delimiter(&chars, &tokens, pos) == Some('?') {
        let search_end = (pos + 1..n)
            .find(|&k| is_delimiter(&chars, &tokens, k) == Some('#'))
            .unwrap_or(n);
        result.search = Some(text_of(&chars, &tokens, pos + 1, search_end));
        pos = search_end;
    }
    if pos < n && is_delimiter(&chars, &tokens, pos) == Some('#') {
        result.hash = Some(text_of(&chars, &tokens, pos + 1, n));
    }
    Ok(result)
}

/// A compiled regular expression: the syntax that `regex_for_parts` writes,
/// plus `.`, `^`, `$`, escapes and character classes.
#[derive(Clone, Debug)]
pub enum Node {
    Literal(char),
    Any,
    Class {
        negated: bool,
        items: Vec<char>,
    },
    Start,
    End,
    Group(Box<Node>),
    Concat(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: usize,
        max: Option<usize>,
    },
}

#[derive(Clone, Debug)]
pub struct FakeRegex {
    root: Node,
}

struct RegexParser {
    chars: Vec<char>,
    pos: usize,
}

impl RegexParser {
    fn parse_seq(&mut self) -> Option<Node> {
        let mut items = Vec::new();
        while self.pos < self.chars.len() && self.chars[self.pos] != ')' {
            let atom = self.parse_atom()?;
            items.push(self.parse_quantifier(atom));
        }
        Some(Node::Concat(items))
    }

    fn parse_atom(&mut self) -> Option<Node> {
        let c = *self.chars.get(self.pos)?;
        self.pos += 1;
        match c {
            '(' => {
                if self.chars.get(self.pos) == Some(&'?')
                    && self.chars.get(self.pos + 1) == Some(&':')
                {
                    self.pos += 2;
                }
                let inner = self.parse_seq()?;
                if self.chars.get(self.pos) != Some(&')') {
                    return None;
                }
                self.pos += 1;
                Some(Node::Group(Box::new(inner)))
            }
            '[' => {
                let negated = self.chars.get(self.pos) == Some(&'^');
                if negated {
                    self.pos += 1;
                }
                let mut items = Vec::new();
                let mut first = true;
                loop {
                    let ch = *self.chars.get(self.pos)?;
                    if ch == ']' && !first {
                        self.pos += 1;
                        break;
                    }
                    first = false;
                    if ch == '\\' {
                        items.push(*self.chars.get(self.pos + 1)?);
                        self.pos += 2;
                    } else {
                        items.push(ch);
                        self.pos += 1;
                    }
                }
                Some(Node::Class { negated, items })
            }
            '.' => Some(Node::Any),
            '^' => Some(Node::Start),
            '$' => Some(Node::End),
            '\\' => {
                let escaped = *self.chars.get(self.pos)?;
                self.pos += 1;
                Some(Node::Literal(escaped))
            }
            '*' | '+' | '?' => None,
            other => Some(Node::Literal(other)),
        }
    }

    fn parse_quantifier(&mut self, atom: Node) -> Node {
        let (min, max) = match self.chars.get(self.pos) {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            _ => return atom,
        };
        self.pos += 1;
        if self.chars.get(self.pos) == Some(&'?') {
            // Lazy quantifiers match the same strings as greedy ones.
            self.pos += 1;
        }
        Node::Repeat {
            node: Box::new(atom),
            min,
            max,
        }
    }
}

fn compile(source: &str) -> Option<FakeRegex> {
    let mut parser = RegexParser {
        chars: source.chars().collect(),
        pos: 0,
    };
    let root = parser.parse_seq()?;
    if parser.pos != parser.chars.len() {
        return None;
    }
    Some(FakeRegex { root })
}

fn match_node(node: &Node, s: &[char], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
    match node {
        Node::Literal(c) => i < s.len() && s[i] == *c && k(i + 1),
        Node::Any => i < s.len() && k(i + 1),
        Node::Class { negated, items } => {
            i < s.len() && (items.contains(&s[i]) != *negated) && k(i + 1)
        }
        Node::Start => i == 0 && k(i),
        Node::End => i == s.len() && k(i),
        Node::Group(inner) => match_node(inner, s, i, k),
        Node::Concat(items) => match_seq(items, s, i, k),
        Node::Repeat { node, min, max } => match_repeat(node, *min, *max, 0, s, i, k),
    }
}

fn match_seq(items: &[Node], s: &[char], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
    match items.split_first() {
        None => k(i),
        Some((first, rest)) => match_node(first, s, i, &mut |j| match_seq(rest, s, j, &mut *k)),
    }
}

fn match_repeat(
    node: &Node,
    min: usize,
    max: Option<usize>,
    count: usize,
    s: &[char],
    i: usize,
    k: &mut dyn FnMut(usize) -> bool,
) -> bool {
    let can_repeat = max.is_none_or(|max| count < max);
    if can_repeat
        && match_node(node, s, i, &mut |j| {
            if j == i && count >= min {
                // An empty repetition does not make progress.
                return false;
            }
            match_repeat(node, min, max, count + 1, s, j, &mut *k)
        })
    {
        return true;
    }
    count >= min && k(i)
}

/// The test engine.
#[derive(Default)]
pub struct FakeEngine;

impl UrlPatternEngine for FakeEngine {
    type Pattern = FakePattern;
    type Regex = FakeRegex;

    fn parse_pattern(
        &self,
        pattern: &str,
        // The encoding callbacks are the identity in this engine, so `encode`
        // does not change the pattern.
        _encode: EncodeKind,
        options: &Options,
    ) -> Result<FakePattern, String> {
        let tokens = tokenize(pattern).map_err(|()| "invalid pattern".to_string())?;
        let mut pos = 0;
        let parts = parse_parts(&tokens, &mut pos, false, options.prefix_list)
            .map_err(|()| "invalid pattern".to_string())?;
        Ok(FakePattern {
            parts,
            delimiter_list: options.delimiter_list.to_string(),
        })
    }

    fn pattern_has_regex_groups(&self, pattern: &FakePattern) -> bool {
        has_regex_group(&pattern.parts)
    }

    fn pattern_can_direct_match(&self, pattern: &FakePattern) -> bool {
        matches!(
            pattern.parts.as_slice(),
            [] | [Part {
                kind: PartKind::Fixed(_),
                ..
            }]
        )
    }

    fn pattern_direct_match(&self, pattern: &FakePattern, value: &str) -> bool {
        match pattern.parts.as_slice() {
            [] => value.is_empty(),
            [Part {
                kind: PartKind::Fixed(text),
                ..
            }] => value == text,
            _ => false,
        }
    }

    fn pattern_generate_regex_string(&self, pattern: &FakePattern) -> String {
        regex_for_parts(&pattern.parts, &pattern.delimiter_list)
    }

    fn escape_pattern_string(&self, input: &str) -> String {
        escape_pattern(input)
    }

    fn parse_constructor_string(
        &self,
        input: &str,
        on_protocol: &mut dyn FnMut(&str) -> Result<bool, String>,
    ) -> Result<ConstructorStringResult, String> {
        parse_constructor(input, on_protocol)
    }

    fn compile_regex(&self, pattern: &str) -> Option<FakeRegex> {
        compile(pattern)
    }

    fn regex_full_match(&self, regex: &FakeRegex, value: &str) -> bool {
        let s: Vec<char> = value.chars().collect();
        match_node(&regex.root, &s, 0, &mut |j| j == s.len())
    }

    fn encode(&self, _kind: EncodeKind, value: &str) -> String {
        value.to_string()
    }

    fn treat_as_ipv6_hostname(&self, hostname: &str) -> bool {
        hostname.starts_with('[')
    }

    fn default_port_for_scheme(&self, scheme: &str) -> Option<i32> {
        let port = UrlFunctions::default_port_for_scheme(&Url::default(), scheme.as_bytes());
        (port != PORT_UNSPECIFIED).then_some(port)
    }
}
