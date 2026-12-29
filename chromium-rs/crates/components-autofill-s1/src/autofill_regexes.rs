// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_regexes.{h,cc}`.
//!
//! ICU's regular expressions are not in the standard library. The caller
//! supplies them through [`RegexEngine`] and [`RegexPattern`], and this module
//! ports the logic around them: the length limit, the capture groups, the
//! split rules and the cache of compiled patterns.
//!
//! Patterns are `&str`, and the text that is matched is `&[u16]`, as the C++
//! `std::u16string_view`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// `UREGEX_CASE_INSENSITIVE`, the flag that `CompileRegex` uses by default.
pub const UREGEX_CASE_INSENSITIVE: u32 = 2;

/// Maximum length of the string to match, in UTF-16 units, to avoid causing an
/// ICU `RegexMatcher` stack overflow (crbug.com/1198219).
const MAX_STRING_LENGTH: usize = 5000;

/// An ICU failure: `U_FAILURE(status)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IcuError;

/// The ICU regular expression library: `icu::RegexPattern::compile`. The
/// caller supplies it.
pub trait RegexEngine: Send + Sync {
    /// `icu::RegexPattern::compile(pattern, flags, status)`. `None` when ICU
    /// reports a failure.
    fn compile(&self, pattern: &str, flags: u32) -> Option<Arc<dyn RegexPattern>>;
}

/// A compiled `icu::RegexPattern`. The const functions of ICU are thread-safe,
/// so the pattern is `Send + Sync`.
pub trait RegexPattern: Send + Sync {
    /// `RegexPattern::matcher(input)` followed by `find(0)`. `None` when there
    /// is no match. Otherwise the text of the match, followed by the text of
    /// each capture group. A group that did not take part is empty.
    fn find(&self, input: &[u16]) -> Option<Vec<Vec<u16>>>;

    /// `RegexMatcher::replaceAll(replacement)`: every match is replaced.
    fn replace_all(&self, input: &[u16], replacement: &str) -> Vec<u16>;

    /// `RegexPattern::split(input, parts, max_parts)`. `Err` on an ICU failure.
    /// `Ok` holds the parts that ICU wrote, at most `max_parts` of them.
    fn split(&self, input: &[u16], max_parts: usize) -> Result<Vec<Vec<u16>>, IcuError>;
}

/// `ThreadSafe`: whether the cache may be used from several threads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThreadSafe(pub bool);

/// `CompileRegex(regex, flags)`. Compiles `regex` with `flags`. `None` when the
/// pattern is not valid. The C++ records a crash key for that case, which is not
/// ported.
pub fn compile_regex_with_flags(
    engine: &dyn RegexEngine,
    regex: &str,
    flags: u32,
) -> Option<Arc<dyn RegexPattern>> {
    engine.compile(regex, flags)
}

/// `CompileRegex(regex)`, with the default flags `UREGEX_CASE_INSENSITIVE`.
pub fn compile_regex(engine: &dyn RegexEngine, regex: &str) -> Option<Arc<dyn RegexPattern>> {
    compile_regex_with_flags(engine, regex, UREGEX_CASE_INSENSITIVE)
}

/// `MatchesRegex(input, regex_pattern, groups)`. Returns true if the pattern is
/// found in `input`. If `groups` is given, it is set to the matched text and the
/// capture groups. A missing pattern or an input longer than the limit does not
/// match.
pub fn matches_regex(
    input: &[u16],
    regex_pattern: Option<&dyn RegexPattern>,
    groups: Option<&mut Vec<Vec<u16>>>,
) -> bool {
    let Some(pattern) = regex_pattern else {
        return false;
    };
    if input.len() > MAX_STRING_LENGTH {
        return false;
    }
    let Some(found) = pattern.find(input) else {
        return false;
    };
    if let Some(groups) = groups {
        *groups = found;
    }
    true
}

/// `MatchesRegex<regex>(input, groups)`: the template version. The pattern is
/// compiled on the first call and kept in `slot`, which is the static variable
/// of the C++ template. A pattern that does not compile does not match.
pub fn matches_regex_const(
    engine: &dyn RegexEngine,
    input: &[u16],
    regex: &'static str,
    slot: &'static OnceLock<Option<Arc<dyn RegexPattern>>>,
    groups: Option<&mut Vec<Vec<u16>>>,
) -> bool {
    let pattern = slot.get_or_init(|| compile_regex(engine, regex));
    matches_regex(input, pattern.as_deref(), groups)
}

/// Calls [`matches_regex_const`] with a static slot for the pattern, as the C++
/// `MatchesRegex<kRegex>` template. Each expansion has its own slot.
#[macro_export]
macro_rules! matches_regex_static {
    ($engine:expr, $input:expr, $regex:expr, $groups:expr $(,)?) => {{
        static SLOT: ::std::sync::OnceLock<
            ::std::option::Option<::std::sync::Arc<dyn $crate::autofill_regexes::RegexPattern>>,
        > = ::std::sync::OnceLock::new();
        $crate::autofill_regexes::matches_regex_const($engine, $input, $regex, &SLOT, $groups)
    }};
}

/// `MatchAndReplace(input, pattern, replacement)`. Every match of `pattern` in
/// `input` is replaced with `replacement`.
pub fn match_and_replace(input: &[u16], pattern: &dyn RegexPattern, replacement: &str) -> Vec<u16> {
    pattern.replace_all(input, replacement)
}

/// `SplitByRegex(input, regex_pattern, max_groups)`. Splits `input` into up to
/// `max_groups` segments. `None` when ICU fails or writes no part, which is the
/// case for empty input.
pub fn split_by_regex(
    input: &[u16],
    regex_pattern: &dyn RegexPattern,
    max_groups: usize,
) -> Option<Vec<Vec<u16>>> {
    match regex_pattern.split(input, max_groups) {
        Ok(parts) if !parts.is_empty() => Some(parts),
        _ => None,
    }
}

/// `AutofillRegexCache`: compiled regex patterns, by their text. Patterns that
/// do not compile are cached as `None`, as the C++ `GetOrCreate` caches a null
/// pointer.
///
/// The C++ cache uses a lock when `thread_safe` and a sequence checker when it
/// is not. Here the map is always behind a mutex, which is also safe on one
/// thread.
pub struct AutofillRegexCache {
    engine: Arc<dyn RegexEngine>,
    thread_safe: ThreadSafe,
    cache: Mutex<BTreeMap<String, Option<Arc<dyn RegexPattern>>>>,
}

impl AutofillRegexCache {
    /// The C++ constructor.
    pub fn new(engine: Arc<dyn RegexEngine>, thread_safe: ThreadSafe) -> Self {
        Self {
            engine,
            thread_safe,
            cache: Mutex::new(BTreeMap::new()),
        }
    }

    /// Whether the cache was created to be used from several threads.
    pub fn thread_safe(&self) -> ThreadSafe {
        self.thread_safe
    }

    /// Returns the compiled pattern for `regex`. `None` when the pattern does
    /// not compile. The C++ DCHECKs that the pattern is not null.
    pub fn get_regex_pattern(&self, regex: &str) -> Option<Arc<dyn RegexPattern>> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pattern) = cache.get(regex) {
            return pattern.clone();
        }
        // The engine does not call back into this cache, so the lock is held
        // only while the pattern is compiled.
        let pattern = compile_regex(self.engine.as_ref(), regex);
        cache.insert(regex.to_owned(), pattern.clone());
        pattern
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test engine for the patterns that need no regular expression engine.
    /// A pattern is literal text, with an optional `^` at the start and an
    /// optional `$` at the end. The case is folded for ASCII letters when
    /// `UREGEX_CASE_INSENSITIVE` is set. Any other syntax is refused, as ICU
    /// refuses an invalid pattern. There are no capture groups: a match has
    /// only the matched text.
    #[derive(Debug, Default)]
    struct LiteralEngine;

    struct LiteralPattern {
        text: Vec<u16>,
        anchor_start: bool,
        anchor_end: bool,
        fold: bool,
    }

    fn fold_unit(unit: u16) -> u16 {
        if (u16::from(b'A')..=u16::from(b'Z')).contains(&unit) {
            unit + 32
        } else {
            unit
        }
    }

    impl RegexEngine for LiteralEngine {
        fn compile(&self, pattern: &str, flags: u32) -> Option<Arc<dyn RegexPattern>> {
            let (anchor_start, body) = match pattern.strip_prefix('^') {
                Some(rest) => (true, rest),
                None => (false, pattern),
            };
            let (anchor_end, body) = match body.strip_suffix('$') {
                Some(rest) => (true, rest),
                None => (false, body),
            };
            if body.chars().any(|c| "[](){}*+?.|\\^$".contains(c)) {
                return None;
            }
            Some(Arc::new(LiteralPattern {
                text: body.encode_utf16().collect(),
                anchor_start,
                anchor_end,
                fold: flags & UREGEX_CASE_INSENSITIVE != 0,
            }))
        }
    }

    impl LiteralPattern {
        fn matches_at(&self, input: &[u16], start: usize) -> bool {
            let end = start + self.text.len();
            let Some(window) = input.get(start..end) else {
                return false;
            };
            window.iter().zip(&self.text).all(|(&a, &b)| {
                if self.fold {
                    fold_unit(a) == fold_unit(b)
                } else {
                    a == b
                }
            })
        }

        /// The first match that starts at or after `from`, as a range.
        fn find_at(&self, input: &[u16], from: usize) -> Option<(usize, usize)> {
            let starts = if self.anchor_start {
                0..=0
            } else {
                from..=input.len()
            };
            for start in starts {
                if start < from {
                    continue;
                }
                let end = start + self.text.len();
                if self.anchor_end && end != input.len() {
                    continue;
                }
                if self.matches_at(input, start) {
                    return Some((start, end));
                }
            }
            None
        }
    }

    impl RegexPattern for LiteralPattern {
        fn find(&self, input: &[u16]) -> Option<Vec<Vec<u16>>> {
            let (start, end) = self.find_at(input, 0)?;
            Some(vec![input.get(start..end).unwrap_or_default().to_vec()])
        }

        fn replace_all(&self, input: &[u16], replacement: &str) -> Vec<u16> {
            let replacement: Vec<u16> = replacement.encode_utf16().collect();
            let mut out = Vec::new();
            let mut pos = 0;
            while let Some((start, end)) = self.find_at(input, pos) {
                out.extend(input.get(pos..start).unwrap_or_default());
                out.extend_from_slice(&replacement);
                if start == end {
                    // An empty match: copy one unit and go on after it.
                    out.extend(input.get(start).copied());
                    pos = start + 1;
                } else {
                    pos = end;
                }
            }
            out.extend(input.get(pos..).unwrap_or_default());
            out
        }

        fn split(&self, input: &[u16], max_parts: usize) -> Result<Vec<Vec<u16>>, IcuError> {
            if input.is_empty() || max_parts == 0 {
                return Ok(Vec::new());
            }
            let mut parts = Vec::new();
            let mut pos = 0;
            while parts.len() + 1 < max_parts {
                let Some((start, end)) = self.find_at(input, pos) else {
                    break;
                };
                if start == end {
                    break;
                }
                parts.push(input.get(pos..start).unwrap_or_default().to_vec());
                pos = end;
            }
            parts.push(input.get(pos..).unwrap_or_default().to_vec());
            Ok(parts)
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `MatchesRegex(input, regex, groups)` of the C++ test, with its cache.
    fn cached_matches(
        cache: &AutofillRegexCache,
        input: &str,
        regex: &str,
        groups: Option<&mut Vec<Vec<u16>>>,
    ) -> bool {
        let pattern = cache.get_regex_pattern(regex);
        matches_regex(&utf16(input), pattern.as_deref(), groups)
    }

    /// `SplitByRegex(input, regex, max_groups)` of the C++ test. A pattern that
    /// does not compile gives `None`.
    fn split_case(input: &str, regex: &str, max_groups: usize) -> Option<Vec<Vec<u16>>> {
        let pattern = compile_regex(&LiteralEngine, regex)?;
        split_by_regex(&utf16(input), pattern.as_ref(), max_groups)
    }

    #[test]
    fn input_longer_than_the_limit_does_not_match() {
        let engine = LiteralEngine;
        let pattern = compile_regex(&engine, "a");
        let long = vec![u16::from(b'a'); MAX_STRING_LENGTH + 1];
        assert!(!matches_regex(&long, pattern.as_deref(), None));
        assert!(matches_regex(
            &long[..MAX_STRING_LENGTH],
            pattern.as_deref(),
            None
        ));
    }

    #[test]
    fn missing_pattern_does_not_match() {
        assert!(!matches_regex(&utf16("a"), None, None));
    }

    #[test]
    fn groups_are_set_on_a_match_only() {
        let engine = LiteralEngine;
        let pattern = compile_regex(&engine, "b");
        let mut groups = Vec::new();
        assert!(matches_regex(
            &utf16("abc"),
            pattern.as_deref(),
            Some(&mut groups)
        ));
        assert_eq!(vec![utf16("b")], groups);
        let mut groups = Vec::new();
        assert!(!matches_regex(
            &utf16("ac"),
            pattern.as_deref(),
            Some(&mut groups)
        ));
        assert!(groups.is_empty());
    }

    #[test]
    fn invalid_pattern_does_not_compile() {
        let engine = LiteralEngine;
        assert!(compile_regex(&engine, "[").is_none());
        assert!(compile_regex_with_flags(&engine, "[", 0).is_none());
    }

    #[test]
    fn cache_returns_the_same_pattern_and_keeps_failures() {
        let cache = AutofillRegexCache::new(Arc::new(LiteralEngine), ThreadSafe(true));
        let first = cache.get_regex_pattern("abc");
        let second = cache.get_regex_pattern("abc");
        assert!(matches!((&first, &second), (Some(a), Some(b)) if Arc::ptr_eq(a, b)));
        assert!(cache.get_regex_pattern("[").is_none());
        assert!(cache.get_regex_pattern("[").is_none());
    }

    #[test]
    fn positive_samples_match() {
        // The `PositiveSampleTest` cases. Each pattern is literal text, with an
        // optional anchor, so the test engine can match it.
        let cache = AutofillRegexCache::new(Arc::new(LiteralEngine), ThreadSafe(true));
        let cases = [
            ("", ""),
            ("Look, ma' -- a non-empty string!", ""),
            ("string", "tri"),
            ("string", "str"),
            ("string", "^str"),
            ("string", "ring"),
            ("string", "ring$"),
            ("StRiNg", "string"),
        ];
        for (input, pattern) in cases {
            assert!(
                cached_matches(&cache, input, pattern, None),
                "input {input:?} pattern {pattern:?}"
            );
        }
    }

    #[test]
    fn negative_samples_do_not_match() {
        // The `NegativeSampleTest` cases.
        let cache = AutofillRegexCache::new(Arc::new(LiteralEngine), ThreadSafe(true));
        let cases = [
            ("", "Look, ma' -- a non-empty pattern!"),
            ("string", "trn"),
            ("string", " str"),
            ("string", "^tri"),
            ("string", "ring "),
            ("string", "rin$"),
        ];
        for (input, pattern) in cases {
            assert!(
                !cached_matches(&cache, input, pattern, None),
                "input {input:?} pattern {pattern:?}"
            );
        }
    }

    #[test]
    fn split_by_regex_splits_at_literal_separators() {
        // The `SplitByRegex` test cases that need no regular expression
        // syntax. The cases with `\s*` are not here.
        assert_eq!(None, split_case("이영 호", "[", 10));
        assert_eq!(
            Some(vec![utf16("이영"), utf16("호")]),
            split_case("이영 호", " ", 10)
        );
        assert_eq!(Some(vec![utf16("이영 호")]), split_case("이영 호", " ", 1));
        assert_eq!(Some(vec![utf16("regex")]), split_case("regex", " ", 10));
        assert_eq!(
            Some(vec![utf16("1"), utf16(" 2 3")]),
            split_case("1  2 3", " ", 2)
        );
        assert_eq!(None, split_case("", " ", 10));
        assert_eq!(None, split_case("", "", 10));
    }

    #[test]
    fn capture_groups_of_a_literal_match_are_the_matched_text() {
        // The `CaptureTest` cases use a pattern with `(`, `+` and `?`, so they
        // are in `capture_test_sample_regexes`. This checks the logic around
        // the groups for a literal pattern: only the matched text, and only on
        // a match.
        let cache = AutofillRegexCache::new(Arc::new(LiteralEngine), ThreadSafe(true));
        let mut groups = Vec::new();
        assert!(cached_matches(
            &cache,
            "Foo abcde Bar",
            "abcde",
            Some(&mut groups)
        ));
        assert_eq!(vec![utf16("abcde")], groups);
        let mut groups = Vec::new();
        assert!(!cached_matches(
            &cache,
            "Foo acde Bar",
            "abcde",
            Some(&mut groups)
        ));
        assert!(groups.is_empty());
    }

    /// A test engine with capture groups, for the `CaptureTest` cases. A
    /// pattern is ASCII literal characters, groups `( )` (not nested in a way
    /// that matters here: each group has its own number, in the order of the
    /// `(`), and the quantifiers `+` and `?` on a character or a group. The
    /// matcher backtracks, as ICU does. Anything else is refused. Only `find`
    /// is implemented, as the `CaptureTest` cases only call that.
    #[derive(Debug, Default)]
    struct CaptureEngine;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Quant {
        One,
        Plus,
        Opt,
    }

    #[derive(Debug)]
    enum Atom {
        /// A character, with the case folded when the case-insensitive flag is set.
        Char { unit: u16, fold: bool },
        /// A group, with its number from 1.
        Group { nodes: Vec<Node>, index: usize },
    }

    #[derive(Debug)]
    struct Node {
        atom: Atom,
        quant: Quant,
    }

    /// The captured range of each group. Index 0 is the whole match, which is
    /// not used here.
    type Caps = Vec<Option<(usize, usize)>>;

    struct CapturePattern {
        nodes: Vec<Node>,
        groups: usize,
    }

    fn parse_nodes(
        chars: &[char],
        pos: &mut usize,
        groups: &mut usize,
        in_group: bool,
        fold: bool,
    ) -> Option<Vec<Node>> {
        let mut nodes = Vec::new();
        while let Some(&c) = chars.get(*pos) {
            if c == ')' {
                return in_group.then_some(nodes);
            }
            *pos += 1;
            let atom = if c == '(' {
                *groups += 1;
                let index = *groups;
                let inner = parse_nodes(chars, pos, groups, true, fold)?;
                if chars.get(*pos) != Some(&')') {
                    return None;
                }
                *pos += 1;
                Atom::Group {
                    nodes: inner,
                    index,
                }
            } else if c.is_ascii() && !"+?*[]{}|.^$\\".contains(c) {
                Atom::Char {
                    unit: u16::from(c as u8),
                    fold,
                }
            } else {
                return None;
            };
            let quant = match chars.get(*pos) {
                Some('+') => Quant::Plus,
                Some('?') => Quant::Opt,
                _ => Quant::One,
            };
            if quant != Quant::One {
                *pos += 1;
            }
            nodes.push(Node { atom, quant });
        }
        (!in_group).then_some(nodes)
    }

    fn units_equal(a: u16, b: u16, fold: bool) -> bool {
        if fold {
            fold_unit(a) == fold_unit(b)
        } else {
            a == b
        }
    }

    /// Matches `nodes` at `pos`, then calls `k` with the end position. `k`
    /// returns true to accept the match, and false to backtrack.
    fn match_nodes(
        nodes: &[Node],
        input: &[u16],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        match nodes.split_first() {
            None => k(pos, caps),
            Some((node, rest)) => match_node(node, input, pos, caps, &mut |end, caps| {
                match_nodes(rest, input, end, caps, &mut *k)
            }),
        }
    }

    fn match_node(
        node: &Node,
        input: &[u16],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        match node.quant {
            Quant::One => match_atom(&node.atom, input, pos, caps, k),
            Quant::Opt => {
                let matched = match_atom(&node.atom, input, pos, caps, &mut *k);
                matched || k(pos, caps)
            }
            Quant::Plus => match_atom(&node.atom, input, pos, caps, &mut |end, caps| {
                match_star(&node.atom, input, end, caps, &mut *k)
            }),
        }
    }

    /// Zero or more of `atom`, each one consuming input, then `k`.
    fn match_star(
        atom: &Atom,
        input: &[u16],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        let more = match_atom(atom, input, pos, caps, &mut |end, caps| {
            end > pos && match_star(atom, input, end, caps, &mut *k)
        });
        more || k(pos, caps)
    }

    fn match_atom(
        atom: &Atom,
        input: &[u16],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        match atom {
            Atom::Char { unit, fold } => match input.get(pos) {
                Some(&actual) if units_equal(actual, *unit, *fold) => k(pos + 1, caps),
                _ => false,
            },
            Atom::Group { nodes, index } => {
                match_nodes(nodes, input, pos, caps, &mut |end, caps| {
                    let saved = caps[*index];
                    caps[*index] = Some((pos, end));
                    if k(end, caps) {
                        true
                    } else {
                        caps[*index] = saved;
                        false
                    }
                })
            }
        }
    }

    impl RegexEngine for CaptureEngine {
        fn compile(&self, pattern: &str, flags: u32) -> Option<Arc<dyn RegexPattern>> {
            let chars: Vec<char> = pattern.chars().collect();
            let fold = flags & UREGEX_CASE_INSENSITIVE != 0;
            let mut pos = 0;
            let mut groups = 0;
            let nodes = parse_nodes(&chars, &mut pos, &mut groups, false, fold)?;
            Some(Arc::new(CapturePattern { nodes, groups }))
        }
    }

    impl RegexPattern for CapturePattern {
        fn find(&self, input: &[u16]) -> Option<Vec<Vec<u16>>> {
            for start in 0..=input.len() {
                let mut caps: Caps = vec![None; self.groups + 1];
                let mut found: Option<(usize, Caps)> = None;
                let matched =
                    match_nodes(&self.nodes, input, start, &mut caps, &mut |end, caps| {
                        found = Some((end, caps.clone()));
                        true
                    });
                if !matched {
                    continue;
                }
                let (end, caps) = found?;
                let mut out = vec![input.get(start..end).unwrap_or_default().to_vec()];
                for range in caps.iter().skip(1) {
                    let text = range.and_then(|(s, e)| input.get(s..e)).unwrap_or_default();
                    out.push(text.to_vec());
                }
                return Some(out);
            }
            None
        }

        fn replace_all(&self, _input: &[u16], _replacement: &str) -> Vec<u16> {
            unreachable!("the CaptureTest cases only call find")
        }

        fn split(&self, _input: &[u16], _max_parts: usize) -> Result<Vec<Vec<u16>>, IcuError> {
            unreachable!("the CaptureTest cases only call find")
        }
    }

    /// The `CaptureTest` cases of `autofill_regexes_unittest.cc`: the groups of
    /// a match, where an optional group that did not take part is empty, and
    /// nothing is set when there is no match.
    #[test]
    fn capture_test_sample_regexes() {
        let cache = AutofillRegexCache::new(Arc::new(CaptureEngine), ThreadSafe(true));
        let cases: [(&str, &str, bool, Vec<&str>); 3] = [
            (
                "Foo abcde Bar",
                "a(b+)c(d+)e",
                true,
                vec!["abcde", "b", "d"],
            ),
            ("Foo acde Bar", "a(b+)?c(d+)e", true, vec!["acde", "", "d"]),
            ("Foo acde Bar", "a(b+)c(d+)e", false, vec![]),
        ];
        for (input, pattern, matches, groups) in cases {
            let mut actual = Vec::new();
            assert_eq!(
                matches,
                cached_matches(&cache, input, pattern, Some(&mut actual)),
                "pattern {pattern:?}"
            );
            let expected: Vec<Vec<u16>> = groups.into_iter().map(utf16).collect();
            assert_eq!(expected, actual, "pattern {pattern:?}");
        }
    }

    #[test]
    fn split_gives_none_for_failure_and_empty_output() {
        let pattern = LiteralEngine.compile("x", 0);
        let pattern = pattern.as_deref();
        assert_eq!(
            None,
            pattern.and_then(|p| split_by_regex(&utf16("ab"), p, 0))
        );
        assert_eq!(
            pattern.and_then(|p| split_by_regex(&utf16("ab"), p, 2)),
            Some(vec![utf16("ab")])
        );
    }

    #[test]
    fn match_and_replace_replaces_every_match() {
        let pattern = LiteralEngine.compile("a", 0);
        let pattern = pattern.as_deref();
        assert_eq!(
            pattern.map(|p| match_and_replace(&utf16("abab"), p, "x")),
            Some(utf16("xbxb"))
        );
    }

    #[test]
    fn anchors_limit_replacement_to_the_ends() {
        let pattern = LiteralEngine.compile("^a", 0);
        let pattern = pattern.as_deref();
        assert_eq!(
            pattern.map(|p| match_and_replace(&utf16("aaa"), p, "x")),
            Some(utf16("xaa"))
        );
    }
}
