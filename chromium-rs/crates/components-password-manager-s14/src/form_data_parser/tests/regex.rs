// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A small backtracking regular expression engine for the tests of the form
//! parser.
//!
//! The C++ tests match fields against the ICU patterns of the password manager
//! and the autofill regexes. The tree has no production [`RegexEngine`], so the
//! tests use this one. It supports the syntax of those patterns and nothing
//! more: literals, `.`, classes with ranges and the escapes `\d \D \w \W \s \S`,
//! `^` and `$`, `\b` and `\B`, groups (capturing and `(?:...)`), alternation,
//! the quantifiers `? * + {n} {n,} {n,m}` and backreferences `\1` to `\9`.
//!
//! Matching is case-insensitive when the flag `UREGEX_CASE_INSENSITIVE` is
//! given, as in `CompileRegex`. The search tries start positions from left to
//! right and takes the first match in backtracking order, as ICU does.

use std::sync::Arc;

use components_autofill_s1::autofill_regexes::{IcuError, RegexEngine, RegexPattern};

const CASE_INSENSITIVE_FLAG: u32 = 2;

#[derive(Debug, Clone)]
enum ClassItem {
    Char(char),
    Range(char, char),
    Digit(bool),
    Word(bool),
    Space(bool),
}

#[derive(Debug, Clone)]
enum Node {
    Char(char),
    Any,
    Class {
        items: Vec<ClassItem>,
        negated: bool,
    },
    Start,
    End,
    WordBoundary(bool),
    Backref(usize),
    Group {
        index: Option<usize>,
        alts: Vec<Vec<Node>>,
    },
    Repeat {
        node: Box<Node>,
        min: usize,
        max: Option<usize>,
    },
}

#[derive(Debug)]
struct Program {
    root: Node,
    group_count: usize,
    icase: bool,
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    groups: usize,
}

type ParseResult<T> = Result<T, ()>;

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next_char(&mut self) -> ParseResult<char> {
        let c = self.peek().ok_or(())?;
        self.pos += 1;
        Ok(c)
    }

    fn parse_alts(&mut self) -> ParseResult<Vec<Vec<Node>>> {
        let mut alts = vec![self.parse_seq()?];
        while self.peek() == Some('|') {
            self.pos += 1;
            alts.push(self.parse_seq()?);
        }
        Ok(alts)
    }

    fn parse_seq(&mut self) -> ParseResult<Vec<Node>> {
        let mut seq = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.parse_atom()?;
            let atom = self.parse_quantifier(atom)?;
            seq.push(atom);
        }
        Ok(seq)
    }

    fn parse_quantifier(&mut self, node: Node) -> ParseResult<Node> {
        let (min, max) = match self.peek() {
            Some('?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some('*') => {
                self.pos += 1;
                (0, None)
            }
            Some('+') => {
                self.pos += 1;
                (1, None)
            }
            Some('{') => {
                let save = self.pos;
                match self.parse_braces() {
                    Some(range) => range,
                    None => {
                        self.pos = save;
                        return Ok(node);
                    }
                }
            }
            _ => return Ok(node),
        };
        if let Some(m) = max {
            if m < min {
                return Err(());
            }
        }
        Ok(Node::Repeat {
            node: Box::new(node),
            min,
            max,
        })
    }

    /// Parses `{n}`, `{n,}` or `{n,m}` at the current position.
    fn parse_braces(&mut self) -> Option<(usize, Option<usize>)> {
        self.pos += 1; // '{'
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
        if self.peek() != Some('}') {
            return None;
        }
        self.pos += 1;
        Some((min, max))
    }

    fn parse_number(&mut self) -> Option<usize> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        let digits: String = self.chars[start..self.pos].iter().collect();
        digits.parse().ok()
    }

    fn parse_atom(&mut self) -> ParseResult<Node> {
        let c = self.next_char()?;
        match c {
            '(' => {
                let index = if self.peek() == Some('?') {
                    self.pos += 1;
                    if self.next_char()? != ':' {
                        return Err(());
                    }
                    None
                } else {
                    self.groups += 1;
                    Some(self.groups)
                };
                let alts = self.parse_alts()?;
                if self.next_char()? != ')' {
                    return Err(());
                }
                Ok(Node::Group { index, alts })
            }
            '[' => self.parse_class(),
            '.' => Ok(Node::Any),
            '^' => Ok(Node::Start),
            '$' => Ok(Node::End),
            '\\' => self.parse_escape(),
            '*' | '+' | '?' => Err(()),
            c => Ok(Node::Char(c)),
        }
    }

    fn parse_escape(&mut self) -> ParseResult<Node> {
        let c = self.next_char()?;
        let item = match c {
            'b' => return Ok(Node::WordBoundary(true)),
            'B' => return Ok(Node::WordBoundary(false)),
            '1'..='9' => {
                let index = c.to_digit(10).ok_or(())? as usize;
                return Ok(Node::Backref(index));
            }
            'd' => ClassItem::Digit(true),
            'D' => ClassItem::Digit(false),
            'w' => ClassItem::Word(true),
            'W' => ClassItem::Word(false),
            's' => ClassItem::Space(true),
            'S' => ClassItem::Space(false),
            'n' => ClassItem::Char('\n'),
            't' => ClassItem::Char('\t'),
            'r' => ClassItem::Char('\r'),
            // Any other letter or digit is an escape this engine does not know,
            // such as `\p{N}` or `\A`. ICU refuses these, so the pattern does
            // not compile here either.
            other if other.is_ascii_alphanumeric() => return Err(()),
            other => ClassItem::Char(other),
        };
        Ok(match item {
            ClassItem::Char(c) => Node::Char(c),
            other => Node::Class {
                items: vec![other],
                negated: false,
            },
        })
    }

    fn parse_class(&mut self) -> ParseResult<Node> {
        let negated = if self.peek() == Some('^') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut items = Vec::new();
        loop {
            let c = self.next_char()?;
            if c == ']' && !items.is_empty() {
                break;
            }
            let item = if c == '\\' {
                match self.next_char()? {
                    'd' => ClassItem::Digit(true),
                    'D' => ClassItem::Digit(false),
                    'w' => ClassItem::Word(true),
                    'W' => ClassItem::Word(false),
                    's' => ClassItem::Space(true),
                    'S' => ClassItem::Space(false),
                    'n' => ClassItem::Char('\n'),
                    't' => ClassItem::Char('\t'),
                    other if other.is_ascii_alphanumeric() => return Err(()),
                    other => ClassItem::Char(other),
                }
            } else {
                ClassItem::Char(c)
            };
            // A range is a single character, then '-', then a single character.
            // A '-' before ']' is a literal.
            if let ClassItem::Char(lo) = item {
                if self.peek() == Some('-') && self.chars.get(self.pos + 1) != Some(&']') {
                    self.pos += 1;
                    let hi = match self.next_char()? {
                        '\\' => self.next_char()?,
                        other => other,
                    };
                    if hi < lo {
                        return Err(());
                    }
                    items.push(ClassItem::Range(lo, hi));
                    continue;
                }
            }
            items.push(item);
        }
        Ok(Node::Class { items, negated })
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `\d`. This is every numeric character, which is a superset of the decimal
/// digits (`\p{Nd}`) of ICU. None of the parser's patterns depends on the
/// difference.
fn is_digit(c: char) -> bool {
    c.is_numeric()
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn class_item_matches(item: &ClassItem, c: char, icase: bool) -> bool {
    match *item {
        ClassItem::Char(x) => x == c || (icase && fold(x) == fold(c)),
        ClassItem::Range(lo, hi) => {
            let inside = |c: char| lo <= c && c <= hi;
            inside(c) || (icase && (inside(fold(c)) || inside(upper(c))))
        }
        ClassItem::Digit(want) => is_digit(c) == want,
        ClassItem::Word(want) => is_word(c) == want,
        ClassItem::Space(want) => c.is_whitespace() == want,
    }
}

fn upper(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}

type Caps = Vec<Option<(usize, usize)>>;

struct Matcher<'a> {
    input: &'a [char],
    icase: bool,
}

impl Matcher<'_> {
    fn char_eq(&self, a: char, b: char) -> bool {
        a == b || (self.icase && fold(a) == fold(b))
    }

    fn match_seq(
        &self,
        seq: &[Node],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        match seq.split_first() {
            None => k(pos, caps),
            Some((first, rest)) => {
                self.match_node(first, pos, caps, &mut |p, c| self.match_seq(rest, p, c, k))
            }
        }
    }

    fn match_node(
        &self,
        node: &Node,
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        let len = self.input.len();
        match node {
            Node::Char(c) => match self.input.get(pos) {
                Some(&x) if self.char_eq(x, *c) => k(pos + 1, caps),
                _ => false,
            },
            Node::Any => match self.input.get(pos) {
                // ICU's `.` excludes all the line terminators.
                Some(&x) if !matches!(x, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}') => {
                    k(pos + 1, caps)
                }
                _ => false,
            },
            Node::Class { items, negated } => match self.input.get(pos) {
                Some(&x) => {
                    let hit = items
                        .iter()
                        .any(|item| class_item_matches(item, x, self.icase));
                    if hit != *negated {
                        k(pos + 1, caps)
                    } else {
                        false
                    }
                }
                None => false,
            },
            Node::Start => pos == 0 && k(pos, caps),
            Node::End => {
                let at_end = pos == len || (pos + 1 == len && self.input[pos] == '\n');
                at_end && k(pos, caps)
            }
            Node::WordBoundary(want) => {
                let before = pos > 0 && is_word(self.input[pos - 1]);
                let after = pos < len && is_word(self.input[pos]);
                ((before != after) == *want) && k(pos, caps)
            }
            Node::Backref(index) => {
                let Some(Some((s, e))) = caps.get(*index).copied() else {
                    return false;
                };
                let n = e - s;
                if pos + n > len {
                    return false;
                }
                for i in 0..n {
                    if !self.char_eq(self.input[s + i], self.input[pos + i]) {
                        return false;
                    }
                }
                k(pos + n, caps)
            }
            Node::Group { index, alts } => {
                for seq in alts {
                    let found = self.match_seq(seq, pos, caps, &mut |p, c| {
                        let saved = index.map(|i| c[i]);
                        if let Some(i) = *index {
                            c[i] = Some((pos, p));
                        }
                        if k(p, c) {
                            return true;
                        }
                        if let (Some(i), Some(old)) = (*index, saved) {
                            c[i] = old;
                        }
                        false
                    });
                    if found {
                        return true;
                    }
                }
                false
            }
            Node::Repeat { node, min, max } => self.match_repeat(node, *min, *max, 0, pos, caps, k),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn match_repeat(
        &self,
        node: &Node,
        min: usize,
        max: Option<usize>,
        count: usize,
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        let can_repeat = match max {
            None => true,
            Some(m) => count < m,
        };
        if can_repeat {
            let more = self.match_node(node, pos, caps, &mut |p, c| {
                // An empty iteration cannot make progress once the minimum is met.
                if p == pos && count >= min {
                    return false;
                }
                self.match_repeat(node, min, max, count + 1, p, c, k)
            });
            if more {
                return true;
            }
        }
        count >= min && k(pos, caps)
    }

    /// Finds the first match at or after `start`.
    fn find_from(&self, start: usize, group_count: usize, root: &Node) -> Option<Caps> {
        for begin in start..=self.input.len() {
            let mut caps: Caps = vec![None; group_count + 1];
            let mut end = None;
            let matched = self.match_node(root, begin, &mut caps, &mut |p, _| {
                end = Some(p);
                true
            });
            if matched {
                let end = end?;
                caps[0] = Some((begin, end));
                return Some(caps);
            }
        }
        None
    }
}

impl Program {
    fn new(pattern: &str, flags: u32) -> Option<Self> {
        let mut parser = Parser {
            chars: pattern.chars().collect(),
            pos: 0,
            groups: 0,
        };
        let alts = parser.parse_alts().ok()?;
        if parser.pos != parser.chars.len() {
            return None;
        }
        Some(Program {
            root: Node::Group {
                index: Some(0),
                alts,
            },
            group_count: parser.groups,
            icase: flags & CASE_INSENSITIVE_FLAG != 0,
        })
    }

    /// Returns the characters of `input` and the first match in them.
    fn search(&self, input: &[u16]) -> Option<(Vec<char>, Caps)> {
        let text = String::from_utf16_lossy(input);
        let chars: Vec<char> = text.chars().collect();
        let matcher = Matcher {
            input: &chars,
            icase: self.icase,
        };
        let caps = matcher.find_from(0, self.group_count, &self.root)?;
        Some((chars, caps))
    }
}

fn units(chars: &[char]) -> Vec<u16> {
    chars.iter().collect::<String>().encode_utf16().collect()
}

/// A compiled pattern of [`TestRegexEngine`].
#[derive(Debug)]
pub(crate) struct TestRegexPattern {
    program: Program,
}

impl RegexPattern for TestRegexPattern {
    fn find(&self, input: &[u16]) -> Option<Vec<Vec<u16>>> {
        let (chars, caps) = self.program.search(input)?;
        Some(
            caps.iter()
                .map(|cap| match cap {
                    Some((s, e)) => units(&chars[*s..*e]),
                    None => Vec::new(),
                })
                .collect(),
        )
    }

    fn replace_all(&self, input: &[u16], replacement: &str) -> Vec<u16> {
        let text = String::from_utf16_lossy(input);
        let chars: Vec<char> = text.chars().collect();
        let matcher = Matcher {
            input: &chars,
            icase: self.program.icase,
        };
        let mut out: Vec<char> = Vec::new();
        let mut pos = 0;
        while pos <= chars.len() {
            let Some(caps) = matcher.find_from(pos, self.program.group_count, &self.program.root)
            else {
                break;
            };
            let Some((s, e)) = caps[0] else { break };
            out.extend_from_slice(&chars[pos..s]);
            expand_replacement(replacement, &chars, &caps, &mut out);
            if e == s {
                if s < chars.len() {
                    out.push(chars[s]);
                }
                pos = s + 1;
            } else {
                pos = e;
            }
        }
        if pos < chars.len() {
            out.extend_from_slice(&chars[pos..]);
        }
        units(&out)
    }

    fn split(&self, input: &[u16], max_parts: usize) -> Result<Vec<Vec<u16>>, IcuError> {
        let text = String::from_utf16_lossy(input);
        let chars: Vec<char> = text.chars().collect();
        let matcher = Matcher {
            input: &chars,
            icase: self.program.icase,
        };
        let mut parts = Vec::new();
        let mut pos = 0;
        let mut start = 0;
        while parts.len() + 1 < max_parts {
            let Some(caps) = matcher.find_from(pos, self.program.group_count, &self.program.root)
            else {
                break;
            };
            let Some((s, e)) = caps[0] else { break };
            if e == s {
                pos = s + 1;
                if pos > chars.len() {
                    break;
                }
                continue;
            }
            parts.push(units(&chars[start..s]));
            start = e;
            pos = e;
        }
        parts.push(units(&chars[start..]));
        Ok(parts)
    }
}

/// Writes `replacement` with `$n` replaced by group `n`. A `$` that is not
/// followed by a digit is copied as it is.
fn expand_replacement(replacement: &str, chars: &[char], caps: &Caps, out: &mut Vec<char>) {
    let rep: Vec<char> = replacement.chars().collect();
    let mut i = 0;
    while i < rep.len() {
        if rep[i] == '$' && i + 1 < rep.len() && rep[i + 1].is_ascii_digit() {
            let n = rep[i + 1].to_digit(10).unwrap_or(0) as usize;
            if let Some(Some((s, e))) = caps.get(n) {
                out.extend_from_slice(&chars[*s..*e]);
            }
            i += 2;
        } else {
            out.push(rep[i]);
            i += 1;
        }
    }
}

/// A [`RegexEngine`] for the tests. It compiles with the syntax described in
/// the module documentation, and returns `None` for a pattern it cannot
/// compile, as ICU does.
#[derive(Debug, Default)]
pub(crate) struct TestRegexEngine;

impl RegexEngine for TestRegexEngine {
    fn compile(&self, pattern: &str, flags: u32) -> Option<Arc<dyn RegexPattern>> {
        let program = Program::new(pattern, flags)?;
        Some(Arc::new(TestRegexPattern { program }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(pattern: &str, input: &str) -> Option<Vec<String>> {
        let engine = TestRegexEngine;
        let compiled = engine.compile(pattern, CASE_INSENSITIVE_FLAG)?;
        let utf16: Vec<u16> = input.encode_utf16().collect();
        let groups = compiled.find(&utf16)?;
        Some(
            groups
                .iter()
                .map(|g| String::from_utf16(g).unwrap_or_default())
                .collect(),
        )
    }

    fn matches(pattern: &str, input: &str) -> bool {
        find(pattern, input).is_some()
    }

    #[test]
    fn literals_and_case_folding() {
        assert!(matches("pass", "Password"));
        assert!(matches("PASS", "password"));
        assert!(!matches("pass", "pa ss"));
    }

    #[test]
    fn alternation_and_groups() {
        assert_eq!(
            find("(?:ab|cd)(e)?", "xxcde"),
            Some(vec!["cde".to_owned(), "e".to_owned()])
        );
        assert_eq!(
            find("a(b)?c", "ac"),
            Some(vec!["ac".to_owned(), String::new()])
        );
    }

    #[test]
    fn quantifiers() {
        assert!(matches("^a{2,3}$", "aaa"));
        assert!(!matches("^a{2,3}$", "aaaa"));
        assert!(matches("^[0-9()+-]{7,25}$", "+1(234)56"));
        assert!(!matches("^[0-9()+-]{7,25}$", "12345"));
        assert!(matches("^ab*c+d?$", "acc"));
    }

    #[test]
    fn leftmost_first_alternative_wins() {
        assert_eq!(find("a|ab", "ab"), Some(vec!["a".to_owned()]));
    }

    #[test]
    fn anchors_and_word_boundaries() {
        assert!(matches("^ssn$", "SSN"));
        assert!(!matches("^ssn$", "ssn2"));
        assert!(matches("(?:\\b|_)otp(?:\\b|_)", "enter otp now"));
        assert!(!matches("\\bcid\\b", "cidade"));
        assert!(matches("\\bcid\\b", "cid"));
        assert!(matches("^abc$", "abc\n"));
    }

    #[test]
    fn classes_and_escapes() {
        assert!(matches("^\\d+$", "2024"));
        assert!(!matches("^\\d+$", "20a4"));
        assert!(matches("^\\W$", "!"));
        assert!(!matches("^\\W$", "a"));
        assert!(matches("^[a-z_]+$", "user_name"));
        assert!(matches("^[^0-9]+$", "abc"));
        assert!(!matches("^[^0-9]+$", "ab1"));
        assert!(matches("^[a-]+$", "a-a"));
    }

    #[test]
    fn backreferences() {
        assert!(matches("^(\\W)\\1+$", "****"));
        assert!(!matches("^(\\W)\\1+$", "*-*"));
        assert!(!matches("^(\\W)\\1+$", "*"));
    }

    #[test]
    fn dot_and_multibyte_text() {
        assert!(matches("^a.c$", "abc"));
        assert!(!matches("^a.c$", "a\nc"));
        assert!(matches("código de segurança", "Código de Segurança"));
    }

    #[test]
    fn invalid_patterns_do_not_compile() {
        let engine = TestRegexEngine;
        assert!(engine.compile("(ab", 0).is_none());
        assert!(engine.compile("ab)", 0).is_none());
        assert!(engine.compile("a{3,2}", 0).is_none());
        // Escapes that the engine does not know are refused, not read as letters.
        assert!(engine.compile("\\p{N}", 0).is_none());
        assert!(engine.compile("\\A", 0).is_none());
        assert!(engine.compile("[\\x41]", 0).is_none());
        assert!(engine.compile("\\0", 0).is_none());
        // Punctuation escapes are literals, as in ICU.
        assert!(engine.compile("\\.\\#\\$", 0).is_some());
    }

    #[test]
    fn replace_all_expands_groups() {
        let engine = TestRegexEngine;
        let pattern = engine.compile("(a)(b)?", 0).unwrap();
        let input: Vec<u16> = "ab-a".encode_utf16().collect();
        let out = pattern.replace_all(&input, "[$1$2]");
        assert_eq!(String::from_utf16(&out).unwrap(), "[ab]-[a]");
    }

    #[test]
    fn split_at_matches() {
        let engine = TestRegexEngine;
        let pattern = engine.compile(",", 0).unwrap();
        let input: Vec<u16> = "a,b,c".encode_utf16().collect();
        let parts = pattern.split(&input, 10).unwrap();
        let texts: Vec<String> = parts
            .iter()
            .map(|p| String::from_utf16(p).unwrap())
            .collect();
        assert_eq!(texts, vec!["a", "b", "c"]);
        let limited = pattern.split(&input, 2).unwrap();
        assert_eq!(limited.len(), 2);
    }

    use components_autofill_s1::autofill_regex_constants::CARD_CVC_RE;
    use components_password_manager_s1::common::password_manager_constants as constants;

    /// The five patterns that the form parser matches field names and values
    /// against: `StringMatchesCVC`, `StringMatchesSSN`, `StringMatchesOTP`,
    /// `StringMatchesPassword` and `StringMatchesHiddenValue`.
    const PARSER_PATTERNS: [(&str, &str); 5] = [
        ("CARD_CVC_RE", CARD_CVC_RE),
        ("SOCIAL_SECURITY_RE", constants::SOCIAL_SECURITY_RE),
        ("ONE_TIME_PWD_RE", constants::ONE_TIME_PWD_RE),
        ("PASSWORD_RE", constants::PASSWORD_RE),
        ("HIDDEN_VALUE_RE", constants::HIDDEN_VALUE_RE),
    ];

    /// Whether `pattern`, compiled case-insensitively as `MatchesRegex` does,
    /// is found in `input`.
    fn parser_matches(pattern: &str, input: &str) -> bool {
        let compiled = TestRegexEngine
            .compile(pattern, CASE_INSENSITIVE_FLAG)
            .unwrap_or_else(|| panic!("the pattern does not compile: {pattern}"));
        let utf16: Vec<u16> = input.encode_utf16().collect();
        compiled.find(&utf16).is_some()
    }

    #[test]
    fn parser_patterns_use_only_supported_constructs() {
        for (name, pattern) in PARSER_PATTERNS {
            assert!(
                TestRegexEngine
                    .compile(pattern, CASE_INSENSITIVE_FLAG)
                    .is_some(),
                "{name} does not compile"
            );
        }
    }

    #[test]
    fn one_time_pwd_re_on_the_field_names_of_the_cpp_tests() {
        let otp = constants::ONE_TIME_PWD_RE;
        for name in [
            "OneTimePassword",
            "one_time_password",
            "SMS-token",
            "otp-code",
            "input_SMS",
            "second.factor",
            "2FA",
            "Sms{Otp}",
            "login$$verif_vcode",
            "repeated_otp",
        ] {
            assert!(
                parser_matches(otp, name),
                "{name} should match the OTP pattern"
            );
        }
        for name in [
            "SocialSecurityNumber",
            "verification_type",
            "ccnumber",
            "cvc",
            "cardholder",
            "expiration",
            "email",
            "password",
            "pw",
        ] {
            assert!(
                !parser_matches(otp, name),
                "{name} should not match the OTP pattern"
            );
        }
    }

    #[test]
    fn social_security_re_on_the_field_names_of_the_cpp_tests() {
        let ssn = constants::SOCIAL_SECURITY_RE;
        for name in [
            "SocialSecurityNumber",
            "social_security_number",
            "social security #",
            "SSN",
            "ssn",
        ] {
            assert!(
                parser_matches(ssn, name),
                "{name} should match the SSN pattern"
            );
        }
        for name in ["ccnumber", "cvc", "password", "verification_type"] {
            assert!(
                !parser_matches(ssn, name),
                "{name} should not match the SSN pattern"
            );
        }
    }

    #[test]
    fn card_cvc_re_on_the_field_names_of_the_cpp_tests() {
        for name in [
            "verification_type",
            "cvc",
            "CVV",
            "c-v-v",
            "card_code",
            "security_code",
            "SocialSecurityNumber",
            "cid",
            "cccid",
            "código de segurança",
            "Karten Prüfnummer",
        ] {
            assert!(
                parser_matches(CARD_CVC_RE, name),
                "{name} should match the CVC pattern"
            );
        }
        for name in [
            "cidade",
            "ccnumber",
            "cardholder",
            "expiration",
            "OneTimePassword",
            "password",
        ] {
            assert!(
                !parser_matches(CARD_CVC_RE, name),
                "{name} should not match the CVC pattern"
            );
        }
    }

    #[test]
    fn password_re_on_the_field_names_of_the_cpp_tests() {
        let password = constants::PASSWORD_RE;
        for name in [
            "password",
            "new_password",
            "js_new_password",
            "one_time_password",
            "passcode",
            "Passwort",
            "pwd",
        ] {
            assert!(
                parser_matches(password, name),
                "{name} should match the password pattern"
            );
        }
        for name in [
            "ccnumber",
            "username",
            "email",
            "SocialSecurityNumber",
            "pw",
        ] {
            assert!(
                !parser_matches(password, name),
                "{name} should not match the password pattern"
            );
        }
    }

    #[test]
    fn hidden_value_re_on_the_field_values_of_the_cpp_tests() {
        let hidden = constants::HIDDEN_VALUE_RE;
        for value in ["**", "***********", "••••••••"] {
            assert!(parser_matches(hidden, value), "{value} should match");
        }
        for value in ["a*******a", ".....*****", "0 0 0 0 0", "a**", "pw", "*", ""] {
            assert!(!parser_matches(hidden, value), "{value} should not match");
        }
    }
}
