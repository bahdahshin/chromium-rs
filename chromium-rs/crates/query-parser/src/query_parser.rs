// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/query_parser/query_parser.{h,cc}`.
//!
//! Queries are `&[u16]` (UTF-16 code units), and so are the positions in the
//! results. The C++ `QueryNode` class hierarchy is replaced by the `QueryNode`
//! enum. Its variants are a single word (`WordNode`) and a quoted phrase
//! (`PhraseNode`). A phrase only ever holds words, so the C++ `QueryNodeList`
//! base class is not needed.

use crate::snippet::MatchPosition;
use crate::word_break::word_segments;

/// Controls which words get a prefix match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchingAlgorithm {
    /// Only words long enough are considered for prefix search. Shorter words
    /// are considered for exact matches.
    #[default]
    Default,
    /// All words are considered for a prefix search.
    AlwaysPrefixSearch,
}

/// A word from the text, with its starting position in UTF-16 code units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryWord {
    /// The word to match against.
    pub word: Vec<u16>,
    /// The starting position of the word in the original text.
    pub position: usize,
}

/// A single word of the query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordNode {
    word: Vec<u16>,
    literal: bool,
    algorithm: MatchingAlgorithm,
}

/// A quoted phrase of the query. Its children are all `WordNode`s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhraseNode {
    children: Vec<WordNode>,
}

/// One element of a parsed query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryNode {
    Word(WordNode),
    Phrase(PhraseNode),
}

fn append_joined<'a>(nodes: impl Iterator<Item = &'a WordNode>, out: &mut Vec<u16>) -> usize {
    let mut count = 0;
    for (i, node) in nodes.enumerate() {
        if i > 0 {
            out.push(u16::from(b' '));
        }
        count += node.append_to_sqlite_query(out);
    }
    count
}

impl WordNode {
    /// The word text, without quotes or a trailing `*`.
    pub fn word(&self) -> &[u16] {
        &self.word
    }

    /// True if the word was inside quotes. Literal words never get a prefix `*`.
    pub fn literal(&self) -> bool {
        self.literal
    }

    /// Returns true if this node matches `word`. With `exact` set, the strings
    /// must be equal. Otherwise `word` must start with this node's word, but only
    /// if this node's word is long enough for prefix search.
    pub fn matches(&self, word: &[u16], exact: bool) -> bool {
        if exact || !is_word_long_enough_for_prefix_search(&self.word, self.algorithm) {
            return word == self.word.as_slice();
        }
        word.starts_with(&self.word)
    }

    /// Returns true if this node matches at least one word in `words`.
    pub fn has_match_in(&self, words: &[QueryWord], exact: bool) -> bool {
        words.iter().any(|w| self.matches(&w.word, exact))
    }

    fn push_match_positions(
        &self,
        words: &[QueryWord],
        positions: &mut Vec<MatchPosition>,
    ) -> bool {
        let mut matched = false;
        for query_word in words {
            if self.matches(&query_word.word, false) {
                let start = query_word.position;
                // The match length is this node's word length, not the length of
                // the matched text. That is the C++ behavior.
                positions.push((start, start.wrapping_add(self.word.len())));
                matched = true;
            }
        }
        matched
    }

    /// Appends the SQLite form of this word to `out`. Returns the word count (1).
    pub fn append_to_sqlite_query(&self, out: &mut Vec<u16>) -> usize {
        out.extend_from_slice(&self.word);
        if !self.literal && is_word_long_enough_for_prefix_search(&self.word, self.algorithm) {
            out.push(u16::from(b'*'));
        }
        1
    }

    /// Appends this word to `words`.
    pub fn append_words(&self, words: &mut Vec<Vec<u16>>) {
        words.push(self.word.clone());
    }
}

impl PhraseNode {
    /// The words inside the quotes.
    pub fn children(&self) -> &[WordNode] {
        &self.children
    }

    /// Returns the first run of words in `words` that matches every child in
    /// order and exactly. Returns the first and last matching `QueryWord`.
    fn matches_all<'a>(&self, words: &'a [QueryWord]) -> Option<(&'a QueryWord, &'a QueryWord)> {
        if self.children.is_empty() {
            return None;
        }
        for window in words.windows(self.children.len()) {
            let all = self
                .children
                .iter()
                .zip(window)
                .all(|(child, w)| child.matches(&w.word, true));
            if let (true, Some(first), Some(last)) = (all, window.first(), window.last()) {
                return Some((first, last));
            }
        }
        None
    }

    fn has_match_in_positions(
        &self,
        words: &[QueryWord],
        positions: &mut Vec<MatchPosition>,
    ) -> bool {
        match self.matches_all(words) {
            Some((first, last)) => {
                positions.push((first.position, last.position.wrapping_add(last.word.len())));
                true
            }
            None => false,
        }
    }

    fn append_to_sqlite_query(&self, out: &mut Vec<u16>) -> usize {
        out.push(u16::from(b'"'));
        let count = append_joined(self.children.iter(), out);
        out.push(u16::from(b'"'));
        count
    }
}

impl QueryNode {
    /// True if this is a `Word` node.
    pub fn is_word(&self) -> bool {
        matches!(self, QueryNode::Word(_))
    }

    /// Returns true if this node matches `word`. A phrase never matches a single
    /// word. The C++ version marks this as NOTREACHED, and the parser never asks.
    pub fn matches(&self, word: &[u16], exact: bool) -> bool {
        match self {
            QueryNode::Word(w) => w.matches(word, exact),
            QueryNode::Phrase(_) => false,
        }
    }

    /// Returns true if this node matches in `words`. Each match adds a
    /// `(start, end)` pair to `positions`. A phrase adds one pair when all of
    /// its words match in sequence.
    pub fn has_match_in_positions(
        &self,
        words: &[QueryWord],
        positions: &mut Vec<MatchPosition>,
    ) -> bool {
        match self {
            QueryNode::Word(w) => w.push_match_positions(words, positions),
            QueryNode::Phrase(p) => p.has_match_in_positions(words, positions),
        }
    }

    /// Returns true if this node matches in `words`. With `exact` set, only
    /// exact matches count.
    pub fn has_match_in(&self, words: &[QueryWord], exact: bool) -> bool {
        match self {
            QueryNode::Word(w) => w.has_match_in(words, exact),
            QueryNode::Phrase(p) => p.matches_all(words).is_some(),
        }
    }

    /// Appends the SQLite form of this node to `out`. Returns the word count.
    pub fn append_to_sqlite_query(&self, out: &mut Vec<u16>) -> usize {
        match self {
            QueryNode::Word(w) => w.append_to_sqlite_query(out),
            QueryNode::Phrase(p) => p.append_to_sqlite_query(out),
        }
    }

    /// Appends the words of this node to `words`.
    pub fn append_words(&self, words: &mut Vec<Vec<u16>>) {
        match self {
            QueryNode::Word(w) => w.append_words(words),
            QueryNode::Phrase(p) => {
                for child in &p.children {
                    child.append_words(words);
                }
            }
        }
    }
}

/// Returns true if `c` is a quote character. These are the ASCII double quote,
/// the guillemets, and the curly double quotes.
fn is_query_quote(c: u16) -> bool {
    matches!(c, 0x22 | 0xAB | 0xBB | 0x201C | 0x201D | 0x201E)
}

/// Returns true if `word` is long enough to be prefix-matched.
///
/// Words of two or more Hangul syllables count as long enough. Every other word
/// needs three code units. `ALWAYS_PREFIX_SEARCH` accepts every word, including
/// an empty one.
pub fn is_word_long_enough_for_prefix_search(word: &[u16], algorithm: MatchingAlgorithm) -> bool {
    if algorithm == MatchingAlgorithm::AlwaysPrefixSearch {
        return true;
    }
    let first = word.first().copied().unwrap_or(0);
    let minimum_length = if (0xAC00..=0xD7A3).contains(&first) {
        2
    } else {
        3
    };
    word.len() >= minimum_length
}

/// Lowercases UTF-16 text. Runs of valid text use Rust's full Unicode lowercase
/// mapping, and unpaired surrogates are copied unchanged.
fn to_lower(text: &[u16]) -> Vec<u16> {
    fn flush(run: &mut String, out: &mut Vec<u16>) {
        if !run.is_empty() {
            out.extend(run.to_lowercase().encode_utf16());
            run.clear();
        }
    }

    let mut out = Vec::with_capacity(text.len());
    let mut run = String::new();
    for decoded in char::decode_utf16(text.iter().copied()) {
        match decoded {
            Ok(c) => run.push(c),
            Err(e) => {
                flush(&mut run, &mut out);
                out.push(e.unpaired_surrogate());
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// Parses `query` into the root nodes. Empty quoted phrases are removed.
fn parse_impl(query: &[u16], algorithm: MatchingAlgorithm) -> Vec<QueryNode> {
    let mut root: Vec<QueryNode> = Vec::new();
    let mut in_quotes = false;
    for segment in word_segments(query) {
        if segment.is_word {
            let Some(word) = query.get(segment.start..segment.end) else {
                continue;
            };
            let node = WordNode {
                word: word.to_vec(),
                literal: in_quotes,
                algorithm,
            };
            if in_quotes {
                if let Some(QueryNode::Phrase(phrase)) = root.last_mut() {
                    phrase.children.push(node);
                }
            } else {
                root.push(QueryNode::Word(node));
            }
        } else if query
            .get(segment.start)
            .copied()
            .is_some_and(is_query_quote)
        {
            if in_quotes {
                in_quotes = false;
            } else {
                root.push(QueryNode::Phrase(PhraseNode {
                    children: Vec::new(),
                }));
                in_quotes = true;
            }
        }
    }
    root.retain(|node| !matches!(node, QueryNode::Phrase(p) if p.children.is_empty()));
    root
}

/// Parses `query` into a SQLite full-text query. Returns the query text and the
/// number of words in it.
pub fn parse_query(query: &[u16], algorithm: MatchingAlgorithm) -> (Vec<u16>, usize) {
    let root = parse_impl(query, algorithm);
    let mut out = Vec::new();
    let mut count = 0;
    for (i, node) in root.iter().enumerate() {
        if i > 0 {
            out.push(u16::from(b' '));
        }
        count += node.append_to_sqlite_query(&mut out);
    }
    (out, count)
}

/// Parses `query` and returns the words in it. Quotes are dropped.
pub fn parse_query_words(query: &[u16], algorithm: MatchingAlgorithm) -> Vec<Vec<u16>> {
    let mut words = Vec::new();
    for node in parse_impl(query, algorithm) {
        node.append_words(&mut words);
    }
    words
}

/// Parses `query` into nodes for use with `does_query_match_text` or
/// `does_query_match_words`. The query is lowercased first.
pub fn parse_query_nodes(query: &[u16], algorithm: MatchingAlgorithm) -> Vec<QueryNode> {
    parse_impl(&to_lower(query), algorithm)
}

/// Returns the words of `text`, which must already be lowercased. The
/// positions are offsets into `text`. Non-word segments are skipped.
pub fn extract_query_words(text: &[u16]) -> Vec<QueryWord> {
    word_segments(text)
        .into_iter()
        .filter(|s| s.is_word)
        .filter_map(|s| {
            let word = text.get(s.start..s.end)?;
            (!word.is_empty()).then(|| QueryWord {
                word: word.to_vec(),
                position: s.start,
            })
        })
        .collect()
}

/// Checks whether every node in `find_nodes` matches `find_in_text`.
///
/// The text is lowercased first. Returns `None` if there is no match. On a
/// match, returns the matched regions in the text, sorted and merged. If
/// lowercasing changed the text's length, the positions no longer line up with
/// the original text, so an empty list is returned.
pub fn does_query_match_text(
    find_in_text: &[u16],
    find_nodes: &[QueryNode],
) -> Option<Vec<MatchPosition>> {
    if find_nodes.is_empty() {
        return None;
    }
    let lower = to_lower(find_in_text);
    let query_words = extract_query_words(&lower);
    if query_words.is_empty() {
        return None;
    }
    let mut matches = Vec::new();
    for node in find_nodes {
        if !node.has_match_in_positions(&query_words, &mut matches) {
            return None;
        }
    }
    if lower.len() != find_in_text.len() {
        return Some(Vec::new());
    }
    sort_and_coalesce_match_positions(&mut matches);
    Some(matches)
}

/// Returns true if every node in `find_nodes` matches in `find_in_words`. With
/// `exact` set, only exact word matches count.
pub fn does_query_match_words(
    find_in_words: &[QueryWord],
    find_nodes: &[QueryNode],
    exact: bool,
) -> bool {
    if find_nodes.is_empty() || find_in_words.is_empty() {
        return false;
    }
    find_nodes
        .iter()
        .all(|node| node.has_match_in(find_in_words, exact))
}

/// Sorts `matches` by start, then merges pairs that overlap or touch. The
/// result is the same set of ranges that the C++ `AddMatch` / `CoalesceMatchesFrom`
/// produce, computed in one pass.
pub fn sort_and_coalesce_match_positions(matches: &mut Vec<MatchPosition>) {
    matches.sort_by_key(|m| m.0);
    let mut merged: Vec<MatchPosition> = Vec::with_capacity(matches.len());
    for (start, end) in matches.drain(..) {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    *matches = merged;
}
