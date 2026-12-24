// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An Aho-Corasick automaton over bytes that reports which registered patterns
//! occur as substrings of a text.

use std::collections::{BTreeSet, VecDeque};
use std::fmt;

use crate::matcher_string_pattern::MatcherStringPattern;

/// Index of a node in the automaton. The root is node 0.
type NodeId = u32;

const ROOT: NodeId = 0;

/// One past the largest usable node index, and also one past the largest
/// usable pattern ID. The C++ code stores both in 23 bits, so values must be
/// strictly below `(1 << 23) - 1`.
const INVALID_NODE_ID: usize = (1 << 23) - 1;

/// Errors returned by [`SubstringSetMatcher::build`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BuildError {
    /// A pattern ID is at least `(1 << 23) - 1`. This includes
    /// [`MatcherStringPattern::INVALID_ID`].
    IdOutOfRange { id: usize },
    /// The automaton would need `(1 << 23) - 1` or more nodes, or the node
    /// count does not fit in the computation.
    TooManyNodes,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::IdOutOfRange { id } => {
                write!(f, "pattern id {id} is too large")
            }
            BuildError::TooManyNodes => write!(f, "pattern trie has too many nodes"),
        }
    }
}

impl std::error::Error for BuildError {}

/// A node of the trie.
///
/// `edges` is sorted by label so that lookups can use binary search. The
/// failure link points to the node for the longest proper suffix of this
/// node's string that is also a trie node. The output link points to the
/// nearest node along the failure chain that ends a pattern.
#[derive(Clone, Debug, Default)]
struct Node {
    edges: Vec<(u8, NodeId)>,
    failure: NodeId,
    output_link: Option<NodeId>,
    match_id: Option<u32>,
}

impl Node {
    fn child(&self, byte: u8) -> Option<NodeId> {
        let pos = self
            .edges
            .binary_search_by_key(&byte, |&(label, _)| label)
            .ok()?;
        self.edges.get(pos).map(|&(_, id)| id)
    }

    fn has_outputs(&self) -> bool {
        self.match_id.is_some() || self.output_link.is_some()
    }
}

/// A set of byte patterns that can be searched for in a text.
///
/// Build one with [`SubstringSetMatcher::build`]. Matching takes time linear
/// in the length of the text, plus the number of pattern occurrences. An
/// occurrence is a pattern ending at one position of the text, so a text can
/// have more occurrences than distinct matches. Each occurrence also costs a
/// set insertion, which is logarithmic in the number of matches.
#[derive(Clone, Debug)]
pub struct SubstringSetMatcher {
    nodes: Vec<Node>,
    is_empty: bool,
}

impl Default for SubstringSetMatcher {
    /// An empty matcher. It holds no patterns and matches nothing.
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            is_empty: true,
        }
    }
}

impl SubstringSetMatcher {
    /// Builds a matcher for `patterns`.
    ///
    /// If two patterns have the same bytes, only the first one in `patterns`
    /// is kept, and the others are ignored. Patterns with the same ID but
    /// different bytes are both kept.
    ///
    /// Returns an error if a pattern ID is too large or if the automaton would
    /// have too many nodes.
    pub fn build(patterns: &[MatcherStringPattern]) -> Result<Self, BuildError> {
        if let Some(bad) = patterns.iter().find(|p| p.id() >= INVALID_NODE_ID) {
            return Err(BuildError::IdOutOfRange { id: bad.id() });
        }

        // A stable sort keeps the input order among equal byte strings, so the
        // first of them survives the deduplication below.
        let mut sorted: Vec<&MatcherStringPattern> = patterns.iter().collect();
        sorted.sort_by(|a, b| a.pattern().cmp(b.pattern()));
        sorted.dedup_by(|later, kept| later.pattern() == kept.pattern());

        let size = node_count(&sorted)
            .filter(|&n| n < INVALID_NODE_ID)
            .ok_or(BuildError::TooManyNodes)?;
        let mut nodes = Vec::with_capacity(size);
        nodes.push(Node::default());
        for pattern in &sorted {
            insert(&mut nodes, pattern).ok_or(BuildError::TooManyNodes)?;
        }
        link(&mut nodes).ok_or(BuildError::TooManyNodes)?;

        Ok(Self {
            nodes,
            is_empty: patterns.is_empty(),
        })
    }

    /// Returns true if no patterns were given to [`Self::build`].
    pub fn is_empty(&self) -> bool {
        self.is_empty
    }

    /// Returns the IDs of all patterns that occur in `text`.
    ///
    /// A pattern that is empty occurs in every text, including the empty text.
    pub fn find_matches(&self, text: &[u8]) -> BTreeSet<usize> {
        let mut matches = BTreeSet::new();
        self.collect_matches(ROOT, &mut matches);

        let mut state = ROOT;
        for &byte in text {
            // When the state is the root, this only repeats the ID of the empty
            // pattern, if there is one. The set does not change.
            state = self.transition(state, byte);
            self.collect_matches(state, &mut matches);
        }
        matches
    }

    /// Returns true if at least one pattern occurs in `text`. This stops at the
    /// first match.
    pub fn any_match(&self, text: &[u8]) -> bool {
        if self.nodes.first().is_some_and(|root| root.has_outputs()) {
            return true;
        }

        let mut state = ROOT;
        for &byte in text {
            state = self.transition(state, byte);
            if self
                .nodes
                .get(state as usize)
                .is_some_and(|node| node.has_outputs())
            {
                return true;
            }
        }
        false
    }

    /// Returns the state reached from `state` after reading `byte`.
    ///
    /// If there is no edge for `byte`, this follows failure links until one is
    /// found. If none is found, the result is the root.
    fn transition(&self, mut state: NodeId, byte: u8) -> NodeId {
        loop {
            let Some(node) = self.nodes.get(state as usize) else {
                return ROOT;
            };
            if let Some(child) = node.child(byte) {
                return child;
            }
            if state == ROOT {
                return ROOT;
            }
            // A failure link always points to a shallower node, so this loop
            // ends at the root.
            state = node.failure;
        }
    }

    /// Adds the IDs of the pattern ending at `state` and of every shorter
    /// pattern that is a suffix of it.
    fn collect_matches(&self, state: NodeId, matches: &mut BTreeSet<usize>) {
        let Some(mut node) = self.nodes.get(state as usize) else {
            return;
        };
        if let Some(id) = node.match_id {
            matches.insert(id as usize);
        }
        // An output link always points to a strictly shallower node, so this
        // loop ends.
        while let Some(link) = node.output_link {
            let Some(next) = self.nodes.get(link as usize) else {
                break;
            };
            if let Some(id) = next.match_id {
                matches.insert(id as usize);
            }
            node = next;
        }
    }
}

/// Returns the number of trie nodes needed for the sorted, deduplicated
/// `sorted` patterns, including the root. Each pattern adds one node per byte
/// that is not shared with the previous pattern. Returns `None` on overflow.
fn node_count(sorted: &[&MatcherStringPattern]) -> Option<usize> {
    let mut total: usize = 1;
    let mut previous: Option<&[u8]> = None;
    for pattern in sorted {
        let current = pattern.pattern();
        let shared = previous.map_or(0, |prev| common_prefix_len(prev, current));
        total = total.checked_add(current.len().saturating_sub(shared))?;
        previous = Some(current);
    }
    Some(total)
}

fn common_prefix_len(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Adds the path for `pattern` to the trie and records its ID at the end.
/// Returns `None` only if node IDs cannot be represented, which the size check
/// in `build` prevents.
fn insert(nodes: &mut Vec<Node>, pattern: &MatcherStringPattern) -> Option<()> {
    let mut current = ROOT;
    for &byte in pattern.pattern() {
        let lookup = nodes
            .get(current as usize)?
            .edges
            .binary_search_by_key(&byte, |&(label, _)| label);
        current = match lookup {
            Ok(pos) => nodes.get(current as usize)?.edges.get(pos)?.1,
            Err(pos) => {
                let child = NodeId::try_from(nodes.len()).ok()?;
                nodes.push(Node::default());
                nodes
                    .get_mut(current as usize)?
                    .edges
                    .insert(pos, (byte, child));
                child
            }
        };
    }
    nodes.get_mut(current as usize)?.match_id = Some(u32::try_from(pattern.id()).ok()?);
    Some(())
}

/// Sets the failure and output links of every node, breadth first.
///
/// Returns `None` only on an internal inconsistency, which is not reachable
/// because all node IDs come from `insert`.
fn link(nodes: &mut [Node]) -> Option<()> {
    let root_output = nodes.first()?.match_id.map(|_| ROOT);
    let root_children: Vec<NodeId> = nodes
        .first()?
        .edges
        .iter()
        .map(|&(_, child)| child)
        .collect();

    let mut queue = VecDeque::new();
    for child in root_children {
        nodes.get_mut(child as usize)?.output_link = root_output;
        queue.push_back(child);
    }

    while let Some(current) = queue.pop_front() {
        let current_node = nodes.get(current as usize)?;
        let current_failure = current_node.failure;
        let edges = current_node.edges.clone();

        for (label, child) in edges {
            // Walk the failure chain of `current` to the longest proper suffix
            // that has an edge labelled `label`. Failure links point to
            // shallower nodes, so this terminates.
            let mut parent = current_failure;
            let mut candidate = nodes.get(parent as usize)?.child(label);
            while candidate.is_none() && parent != ROOT {
                parent = nodes.get(parent as usize)?.failure;
                candidate = nodes.get(parent as usize)?.child(label);
            }

            let candidate_id = match candidate {
                Some(id) => {
                    nodes.get_mut(child as usize)?.failure = id;
                    id
                }
                None => ROOT,
            };

            let candidate_node = nodes.get(candidate_id as usize)?;
            let output = if candidate_node.match_id.is_some() {
                Some(candidate_id)
            } else {
                candidate_node.output_link
            };
            nodes.get_mut(child as usize)?.output_link = output;
            queue.push_back(child);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_one_pattern(test_string: &str, pattern: &str, is_match: bool) {
        let test = format!(
            "TestOnePattern({test_string}, {pattern}, {})",
            if is_match { "1" } else { "0" }
        );
        let patterns = [MatcherStringPattern::new(pattern, 1)];
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");
        let matches = matcher.find_matches(test_string.as_bytes());

        let expected_matches = usize::from(is_match);
        assert_eq!(expected_matches, matches.len(), "{test}");
        assert_eq!(is_match, matches.contains(&1), "{test}");
    }

    fn test_two_patterns(
        test_string: &str,
        pattern_1: &str,
        pattern_2: &str,
        is_match_1: bool,
        is_match_2: bool,
    ) {
        let test = format!(
            "TestTwoPatterns({test_string}, {pattern_1}, {pattern_2}, {}, {})",
            if is_match_1 { "1" } else { "0" },
            if is_match_2 { "1" } else { "0" }
        );
        assert_ne!(pattern_1, pattern_2);
        let substring_pattern_1 = MatcherStringPattern::new(pattern_1, 1);
        let substring_pattern_2 = MatcherStringPattern::new(pattern_2, 2);
        // Try both registration orders, so the order does not change results.
        for permutation in 0..2 {
            let patterns = if permutation == 0 {
                vec![substring_pattern_1.clone(), substring_pattern_2.clone()]
            } else {
                vec![substring_pattern_2.clone(), substring_pattern_1.clone()]
            };
            let matcher = SubstringSetMatcher::build(&patterns).expect("build");
            let matches = matcher.find_matches(test_string.as_bytes());

            let expected_matches = usize::from(is_match_1) + usize::from(is_match_2);
            assert_eq!(expected_matches, matches.len(), "{test}");
            assert_eq!(is_match_1, matches.contains(&1), "{test}");
            assert_eq!(is_match_2, matches.contains(&2), "{test}");
        }
    }

    #[test]
    fn test_matcher() {
        // Test overlapping patterns
        // String    abcde
        // Pattern 1  bc
        // Pattern 2   cd
        test_two_patterns("abcde", "bc", "cd", true, true);

        // Test subpatterns - part 1
        // String    abcde
        // Pattern 1  bc
        // Pattern 2  b
        test_two_patterns("abcde", "bc", "b", true, true);

        // Test subpatterns - part 2
        // String    abcde
        // Pattern 1  bc
        // Pattern 2   c
        test_two_patterns("abcde", "bc", "c", true, true);

        // Test identical matches
        // String    abcde
        // Pattern 1 abcde
        test_one_pattern("abcde", "abcde", true);

        // Test multiple matches
        // String    aaaaa
        // Pattern 1 a
        test_one_pattern("abcde", "a", true);

        // Test matches at beginning and end
        // String    abcde
        // Pattern 1 ab
        // Pattern 2    de
        test_two_patterns("abcde", "ab", "de", true, true);

        // Test non-match
        // String    abcde
        // Pattern 1        fg
        test_one_pattern("abcde", "fg", false);

        // Test empty pattern and too long pattern
        // String    abcde
        // Pattern 1
        // Pattern 2 abcdef
        test_two_patterns("abcde", "", "abcdef", true, false);
    }

    #[test]
    fn test_matcher2() {
        let pattern_1 = MatcherStringPattern::new("a", 1);
        let pattern_2 = MatcherStringPattern::new("b", 2);
        let pattern_3 = MatcherStringPattern::new("c", 3);

        let patterns = vec![pattern_1.clone(), pattern_2, pattern_3.clone()];
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");

        let matches = matcher.find_matches(b"abd");
        assert_eq!(2, matches.len());
        assert!(matches.contains(&1));
        assert!(matches.contains(&2));

        let patterns = vec![pattern_1, pattern_3];
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");

        let matches = matcher.find_matches(b"abd");
        assert_eq!(1, matches.len());
        assert!(matches.contains(&1));
        assert!(!matches.contains(&2));

        let matcher = SubstringSetMatcher::build(&[]).expect("build");
        assert!(matcher.is_empty());
    }

    #[test]
    fn test_matcher3() {
        let text = "abcde";

        let mut patterns = Vec::new();
        let mut id = 0usize;
        // Add all substrings of this string, including empty string.
        patterns.push(MatcherStringPattern::new("", id));
        id += 1;
        for i in 0..text.len() {
            for j in i..text.len() {
                patterns.push(MatcherStringPattern::new(&text[i..=j], id));
                id += 1;
            }
        }

        let matcher = SubstringSetMatcher::build(&patterns).expect("build");
        let matches = matcher.find_matches(text.as_bytes());
        assert_eq!(patterns.len(), matches.len());
        for pattern in &patterns {
            assert!(matches.contains(&pattern.id()), "{:?}", pattern.pattern());
        }
    }

    #[test]
    fn test_empty_matcher() {
        let patterns: Vec<MatcherStringPattern> = Vec::new();
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");
        let matches = matcher.find_matches(b"abd");
        assert!(matches.is_empty());
        assert!(matcher.is_empty());
    }

    #[test]
    fn default_matcher_matches_nothing() {
        let matcher = SubstringSetMatcher::default();
        assert!(matcher.is_empty());
        assert!(matcher.find_matches(b"abc").is_empty());
        assert!(!matcher.any_match(b"abc"));
    }

    // Test a case where we have more than 256 edges from one node
    // (the "a" node gets one for each possible ASCII bytes, and then
    // one for the output link).
    #[test]
    fn lots_of_edges() {
        let mut patterns = Vec::new();
        for i in 0..256u32 {
            let str = [b'a', i as u8];
            patterns.push(MatcherStringPattern::new(str.to_vec(), i as usize));
        }

        patterns.push(MatcherStringPattern::new(b"a".to_vec(), 256));

        let matcher = SubstringSetMatcher::build(&patterns);
        assert!(matcher.is_ok());
    }

    #[test]
    fn lots_of_edges_matches() {
        let mut patterns = Vec::new();
        for i in 0..256u32 {
            let str = [b'a', i as u8];
            patterns.push(MatcherStringPattern::new(str.to_vec(), i as usize));
        }
        patterns.push(MatcherStringPattern::new(b"a".to_vec(), 256));
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");

        let matches = matcher.find_matches(&[b'a', 0x7f]);
        assert_eq!(BTreeSet::from([0x7f, 256]), matches);
    }

    // Duplicate pattern strings are not a CHECK failure here. As in the C++
    // release build, the first pattern with a given string is kept and the
    // later ones are ignored.
    #[test]
    fn duplicate_patterns() {
        let mut patterns = Vec::new();
        let mut id = 0usize;

        // "a" is a pattern so node "ba" gets a non-root failure edge.
        patterns.push(MatcherStringPattern::new("a", id)); // ID 0
        id += 1;

        // Four identical "ba" patterns.
        patterns.push(MatcherStringPattern::new("ba", id)); // ID 1
        id += 1;
        patterns.push(MatcherStringPattern::new("ba", id)); // ID 2
        id += 1;
        patterns.push(MatcherStringPattern::new("ba", id)); // ID 3
        id += 1;
        patterns.push(MatcherStringPattern::new("ba", id)); // ID 4
        id += 1;

        // 256 character children on node "ba" to fill capacity.
        for i in 0..256u32 {
            let str = [b'b', b'a', i as u8];
            patterns.push(MatcherStringPattern::new(str.to_vec(), id));
            id += 1;
        }

        let matcher = SubstringSetMatcher::build(&patterns).expect("build");

        let matches = matcher.find_matches(b"ba");

        // We expect to match "a" (ID 0) and the first "ba" pattern (ID 1).
        // Duplicate "ba" patterns (IDs 2-4) should be ignored.
        assert_eq!(2, matches.len());
        assert!(matches.contains(&0));
        assert!(matches.contains(&1));
        assert!(!matches.contains(&2));
        assert!(!matches.contains(&3));
        assert!(!matches.contains(&4));
    }

    #[test]
    fn any_match_agrees_with_find_matches() {
        let patterns = vec![
            MatcherStringPattern::new("bc", 1),
            MatcherStringPattern::new("xyz", 2),
        ];
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");
        assert!(matcher.any_match(b"abcde"));
        assert!(matcher.any_match(b"xyz"));
        assert!(!matcher.any_match(b"abde"));
        assert!(!matcher.any_match(b""));
    }

    #[test]
    fn empty_pattern_matches_everything() {
        let patterns = vec![MatcherStringPattern::new("", 7)];
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");
        assert!(!matcher.is_empty());
        assert_eq!(BTreeSet::from([7]), matcher.find_matches(b""));
        assert_eq!(BTreeSet::from([7]), matcher.find_matches(b"zzz"));
        assert!(matcher.any_match(b""));
    }

    #[test]
    fn non_ascii_bytes_are_matched_as_bytes() {
        let patterns = vec![MatcherStringPattern::new([0xffu8, 0x00], 1)];
        let matcher = SubstringSetMatcher::build(&patterns).expect("build");
        assert_eq!(
            BTreeSet::from([1]),
            matcher.find_matches(&[0x01, 0xff, 0x00, 0x02])
        );
        assert!(!matcher.any_match(&[0xff, 0x01]));
    }

    #[test]
    fn id_limit_is_enforced() {
        let ok = [MatcherStringPattern::new("a", INVALID_NODE_ID - 1)];
        assert!(SubstringSetMatcher::build(&ok).is_ok());

        let too_big = [MatcherStringPattern::new("a", INVALID_NODE_ID)];
        assert_eq!(
            Err(BuildError::IdOutOfRange {
                id: INVALID_NODE_ID
            }),
            SubstringSetMatcher::build(&too_big).map(|_| ())
        );

        let invalid = [MatcherStringPattern::new(
            "a",
            MatcherStringPattern::INVALID_ID,
        )];
        assert!(SubstringSetMatcher::build(&invalid).is_err());
    }

    #[test]
    fn node_limit_is_enforced() {
        // One pattern of this length needs 1 + len nodes, which is exactly the
        // limit, so the build is rejected before any node is allocated.
        let long = vec![b'a'; INVALID_NODE_ID - 1];
        let patterns = [MatcherStringPattern::new(long, 1)];
        assert_eq!(
            Err(BuildError::TooManyNodes),
            SubstringSetMatcher::build(&patterns).map(|_| ())
        );
    }
}
