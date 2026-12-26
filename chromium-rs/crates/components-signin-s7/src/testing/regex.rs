// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A small backtracking regular expression engine for the tests of the
//! username patterns. It stands in for `icu::RegexMatcher` and implements
//! [`RegexCompiler`] for the syntax that those patterns use:
//!
//! - literals, escapes (`\.`, `\\`, `\[`, `\(`, ...) and `\s`;
//! - `.` (any character but a line terminator), `^` and `$`;
//! - classes `[...]` with ranges, negation `[^...]` and escaped members;
//! - groups `(...)` and `(?:...)`, and alternation `|`;
//! - the quantifiers `*`, `+`, `?`, `{m}`, `{m,}` and `{m,n}`, each lazy with a
//!   trailing `?`.
//!
//! Matching is case insensitive when the compiler is asked for it, for ASCII.
//! Anything else is a syntax error, as ICU reports one for an unknown
//! construct that is not supported here, so no test depends on it.

use crate::identity_utils::{RegexCompiler, RegexError, RegexMatcher};

/// The error code of a pattern that does not compile.
const SYNTAX_ERROR: RegexError = RegexError(1);

/// A parsed pattern.
#[derive(Clone, Debug)]
enum Node {
    Char(char),
    Any,
    Class {
        negated: bool,
        items: Vec<ClassItem>,
    },
    Start,
    End,
    Group(Box<Node>),
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: usize,
        max: Option<usize>,
        lazy: bool,
    },
}

#[derive(Clone, Debug)]
enum ClassItem {
    Range(char, char),
    Space,
}

/// The matcher of a compiled pattern.
#[derive(Debug)]
pub struct TestMatcher {
    root: Node,
    case_insensitive: bool,
    pattern: Vec<u16>,
}

/// The compiler of the tests.
#[derive(Debug, Default)]
pub struct TestRegexCompiler;

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn next(&mut self) -> Result<char, RegexError> {
        let ch = self.peek().ok_or(SYNTAX_ERROR)?;
        self.pos += 1;
        Ok(ch)
    }

    fn parse_alt(&mut self) -> Result<Node, RegexError> {
        let mut alternatives = vec![self.parse_concat()?];
        while self.peek() == Some('|') {
            self.pos += 1;
            alternatives.push(self.parse_concat()?);
        }
        if alternatives.len() == 1 {
            Ok(alternatives.swap_remove(0))
        } else {
            Ok(Node::Alt(alternatives))
        }
    }

    fn parse_concat(&mut self) -> Result<Node, RegexError> {
        let mut items = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            let atom = self.parse_atom()?;
            items.push(self.parse_quantifiers(atom)?);
        }
        Ok(Node::Concat(items))
    }

    fn parse_atom(&mut self) -> Result<Node, RegexError> {
        match self.next()? {
            '(' => {
                if self.peek() == Some('?') {
                    if self.peek_at(1) != Some(':') {
                        return Err(SYNTAX_ERROR);
                    }
                    self.pos += 2;
                }
                let inner = self.parse_alt()?;
                if self.next()? != ')' {
                    return Err(SYNTAX_ERROR);
                }
                Ok(Node::Group(Box::new(inner)))
            }
            '[' => self.parse_class(),
            '.' => Ok(Node::Any),
            '^' => Ok(Node::Start),
            '$' => Ok(Node::End),
            '*' | '+' | '?' => Err(SYNTAX_ERROR),
            '\\' => match self.next()? {
                's' => Ok(Node::Class {
                    negated: false,
                    items: vec![ClassItem::Space],
                }),
                ch if ch.is_ascii_alphanumeric() => Err(SYNTAX_ERROR),
                ch => Ok(Node::Char(ch)),
            },
            ch => Ok(Node::Char(ch)),
        }
    }

    fn parse_class(&mut self) -> Result<Node, RegexError> {
        let negated = if self.peek() == Some('^') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut items = Vec::new();
        loop {
            let first = match self.next()? {
                ']' => break,
                '\\' => match self.next()? {
                    's' => {
                        items.push(ClassItem::Space);
                        continue;
                    }
                    ch if ch.is_ascii_alphanumeric() => return Err(SYNTAX_ERROR),
                    ch => ch,
                },
                ch => ch,
            };
            // A range `a-z`, unless the dash ends the class.
            if self.peek() == Some('-') && self.peek_at(1).is_some_and(|c| c != ']') {
                self.pos += 1;
                let last = match self.next()? {
                    '\\' => self.next()?,
                    ch => ch,
                };
                if last < first {
                    return Err(SYNTAX_ERROR);
                }
                items.push(ClassItem::Range(first, last));
            } else {
                items.push(ClassItem::Range(first, first));
            }
        }
        Ok(Node::Class { negated, items })
    }

    fn parse_quantifiers(&mut self, atom: Node) -> Result<Node, RegexError> {
        let (min, max) = match self.peek() {
            Some('*') => {
                self.pos += 1;
                (0, None)
            }
            Some('+') => {
                self.pos += 1;
                (1, None)
            }
            Some('?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some('{') if self.brace_is_quantifier() => self.parse_braces()?,
            _ => return Ok(atom),
        };
        let lazy = if self.peek() == Some('?') {
            self.pos += 1;
            true
        } else {
            false
        };
        if matches!(self.peek(), Some('*' | '+' | '?' | '{')) {
            return Err(SYNTAX_ERROR);
        }
        Ok(Node::Repeat {
            node: Box::new(atom),
            min,
            max,
            lazy,
        })
    }

    /// True if the `{` at the current position starts `{m}`, `{m,}` or
    /// `{m,n}`.
    fn brace_is_quantifier(&self) -> bool {
        let mut i = self.pos + 1;
        let mut digits = 0;
        while self.chars.get(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
            digits += 1;
        }
        if digits == 0 {
            return false;
        }
        if self.chars.get(i) == Some(&',') {
            i += 1;
            while self.chars.get(i).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
            }
        }
        self.chars.get(i) == Some(&'}')
    }

    fn parse_braces(&mut self) -> Result<(usize, Option<usize>), RegexError> {
        self.pos += 1;
        let min = self.parse_number()?;
        let max = if self.peek() == Some(',') {
            self.pos += 1;
            if self.peek() == Some('}') {
                None
            } else {
                Some(self.parse_number()?)
            }
        } else {
            Some(min)
        };
        if self.next()? != '}' {
            return Err(SYNTAX_ERROR);
        }
        if max.is_some_and(|max| max < min) {
            return Err(SYNTAX_ERROR);
        }
        Ok((min, max))
    }

    fn parse_number(&mut self) -> Result<usize, RegexError> {
        let mut value: usize = 0;
        let mut digits = 0;
        while let Some(digit) = self.peek().and_then(|c| c.to_digit(10)) {
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit as usize))
                .ok_or(SYNTAX_ERROR)?;
            digits += 1;
            self.pos += 1;
        }
        if digits == 0 {
            Err(SYNTAX_ERROR)
        } else {
            Ok(value)
        }
    }
}

fn decode_utf16(pattern: &[u16]) -> Result<Vec<char>, RegexError> {
    char::decode_utf16(pattern.iter().copied())
        .map(|unit| unit.map_err(|_| SYNTAX_ERROR))
        .collect()
}

fn is_space(ch: char) -> bool {
    ch.is_whitespace()
}

fn is_line_terminator(ch: char) -> bool {
    matches!(ch, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn fold_case(ch: char) -> char {
    ch.to_ascii_lowercase()
}

fn class_matches(items: &[ClassItem], negated: bool, ch: char, ci: bool) -> bool {
    let contains = |c: char| {
        items.iter().any(|item| match *item {
            ClassItem::Range(lo, hi) => lo <= c && c <= hi,
            ClassItem::Space => is_space(c),
        })
    };
    let mut found = contains(ch);
    if !found && ci {
        found = contains(ch.to_ascii_lowercase()) || contains(ch.to_ascii_uppercase());
    }
    found != negated
}

/// The matching state of one attempt: the input and whether case is folded.
struct Matching<'a> {
    input: &'a [char],
    case_insensitive: bool,
}

impl Matching<'_> {
    /// Matches `node` at `pos`, then calls `k` with the end position. Returns
    /// true if `k` accepts one of the ways that `node` can match.
    fn node(&self, node: &Node, pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        match node {
            Node::Char(expected) => match self.input.get(pos) {
                Some(&ch) if self.same_char(ch, *expected) => k(pos + 1),
                _ => false,
            },
            Node::Any => match self.input.get(pos) {
                Some(&ch) if !is_line_terminator(ch) => k(pos + 1),
                _ => false,
            },
            Node::Class { negated, items } => match self.input.get(pos) {
                Some(&ch) if class_matches(items, *negated, ch, self.case_insensitive) => {
                    k(pos + 1)
                }
                _ => false,
            },
            Node::Start => pos == 0 && k(pos),
            Node::End => pos == self.input.len() && k(pos),
            Node::Group(inner) => self.node(inner, pos, k),
            Node::Concat(items) => self.sequence(items, pos, k),
            Node::Alt(alternatives) => alternatives
                .iter()
                .any(|alternative| self.node(alternative, pos, k)),
            Node::Repeat {
                node,
                min,
                max,
                lazy,
            } => self.repeat(node, *min, *max, *lazy, 0, pos, k),
        }
    }

    fn same_char(&self, a: char, b: char) -> bool {
        a == b || (self.case_insensitive && fold_case(a) == fold_case(b))
    }

    fn sequence(&self, items: &[Node], pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        match items.split_first() {
            None => k(pos),
            Some((first, rest)) => self.node(first, pos, &mut |next| self.sequence(rest, next, k)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn repeat(
        &self,
        node: &Node,
        min: usize,
        max: Option<usize>,
        lazy: bool,
        count: usize,
        pos: usize,
        k: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        let more = max.is_none_or(|max| count < max);
        if lazy {
            if count >= min && k(pos) {
                return true;
            }
            more && self.node(node, pos, &mut |next| {
                // An iteration that matches nothing does not repeat.
                next != pos && self.repeat(node, min, max, lazy, count + 1, next, k)
            })
        } else {
            if more
                && self.node(node, pos, &mut |next| {
                    next != pos && self.repeat(node, min, max, lazy, count + 1, next, k)
                })
            {
                return true;
            }
            count >= min && k(pos)
        }
    }
}

impl TestMatcher {
    fn run_at(&self, input: &[char], start: usize, accept: &mut dyn FnMut(usize) -> bool) -> bool {
        let matching = Matching {
            input,
            case_insensitive: self.case_insensitive,
        };
        matching.node(&self.root, start, accept)
    }
}

impl RegexMatcher for TestMatcher {
    fn pattern(&self) -> Vec<u16> {
        self.pattern.clone()
    }

    fn matches(&self, input: &str) -> Result<bool, RegexError> {
        let chars: Vec<char> = input.chars().collect();
        let end = chars.len();
        Ok(self.run_at(&chars, 0, &mut |pos| pos == end))
    }

    fn find(&self, input: &[u16]) -> Result<bool, RegexError> {
        let chars = decode_utf16(input)?;
        Ok((0..=chars.len()).any(|start| self.run_at(&chars, start, &mut |_| true)))
    }
}

impl RegexCompiler for TestRegexCompiler {
    type Matcher = TestMatcher;

    fn compile(&self, pattern: &[u16], case_insensitive: bool) -> Result<TestMatcher, RegexError> {
        let mut parser = Parser {
            chars: decode_utf16(pattern)?,
            pos: 0,
        };
        let root = parser.parse_alt()?;
        if parser.pos != parser.chars.len() {
            // An unmatched `)`.
            return Err(SYNTAX_ERROR);
        }
        Ok(TestMatcher {
            root,
            case_insensitive,
            pattern: pattern.to_vec(),
        })
    }
}
