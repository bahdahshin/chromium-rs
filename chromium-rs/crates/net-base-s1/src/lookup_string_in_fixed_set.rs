// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `net/base/lookup_string_in_fixed_set.h` and `.cc`: lookups in a fixed
//! set of strings, stored as a DAFSA (deterministic acyclic finite state
//! automaton) in a byte array. The build tool `make_dafsa.py` makes the array
//! from a list of strings, such as the public suffix list, and this module
//! reads it.
//!
//! The encoding is the one of the C++. A node is a list of child offsets. Each
//! offset is one, two or three bytes, and is relative to the previous child; the
//! last offset of a list has the high bit set. A child starts with a label byte
//! of the form `char | 0x80` if the label ends there, or `char` if the label
//! goes on. A child that is a return value is a single byte `0x80 | value`
//! with a value below 32.
//!
//! The C++ `DomainRuleTags` of `registry_controlled_domain_constants.h` are
//! [`DomainRuleTags`] here, since only this module and the registry read them.
//!
//! ## Differences from the C++
//!
//! - A graph that is malformed (an offset past the end, or a truncated offset)
//!   ends the lookup as if the string were not in the set. C++ stops the
//!   program with a `CHECK`.
//! - `EnumerateDafsaLanguageForTesting` does not stop on a branch that leads to
//!   no result. The C++ `CHECK` is not kept.
//! - The key is a `&str`, so it is always valid UTF-8. The C++ key is any
//!   bytes, but only the printable ASCII bytes can match.

use crate::registry_controlled_domain::{SuffixMatch as RegistrySuffixMatch, SuffixSet};

/// `net::DomainRuleTag` of `registry_controlled_domain_constants.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainRuleTag {
    /// Key excluded from set via exception.
    Exception = 0,
    /// Key matched a wildcard rule.
    Wildcard = 1,
    /// Key matched a private rule.
    Private = 2,
}

/// `net::DomainRuleTags`: a set of [`DomainRuleTag`], one bit each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DomainRuleTags(u32);

impl DomainRuleTags {
    /// `base::EnumSet::FromEnumBitmask`: the set whose bits are `bits`.
    pub fn from_enum_bitmask(bits: u32) -> Self {
        Self(bits)
    }

    /// `base::EnumSet::Has`.
    pub fn has(self, tag: DomainRuleTag) -> bool {
        self.0 & (1 << (tag as u32)) != 0
    }
}

/// `net::SuffixMatch` of `lookup_string_in_fixed_set.h`: the tags of the rule,
/// and the suffix of the host that it matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuffixMatch<'h> {
    /// The tags of the matched rule.
    pub tags: DomainRuleTags,
    /// The matched suffix, which is the tail of the host.
    pub suffix: &'h str,
}

/// `IsEOL`: true if the byte is the last of its label.
fn is_eol(byte: u8) -> bool {
    byte & 0x80 != 0
}

/// `IsMatch`: true if the byte matches `key`, as either end-of-label or not.
fn is_match(byte: u8, key: u8) -> bool {
    (byte & 0x7F) == key
}

/// `GetReturnValue`: the result code if the byte encodes one.
fn get_return_value(byte: u8) -> Option<i32> {
    // Return values are encoded as end-of-label bytes in the range 0x80 to
    // 0x9F, which give the values 0 to 31.
    if byte & 0xE0 == 0x80 {
        Some(i32::from(byte & 0x1F))
    } else {
        None
    }
}

/// `NextOffset`: an offset, and the offset bytes that follow it.
struct NextOffset<'g> {
    offset: usize,
    remaining_bytes: &'g [u8],
}

/// `GetNextOffset`: reads the next offset of `bytes`. `None` if there is none,
/// or if the offset is cut short.
fn get_next_offset(bytes: &[u8]) -> Option<NextOffset<'_>> {
    let &first = bytes.first()?;
    let (offset, bytes_consumed) = match first & 0x60 {
        0x60 => {
            let &second = bytes.get(1)?;
            let &third = bytes.get(2)?;
            (
                (usize::from(first & 0x1F) << 16) | (usize::from(second) << 8) | usize::from(third),
                3,
            )
        }
        0x40 => {
            let &second = bytes.get(1)?;
            ((usize::from(first & 0x1F) << 8) | usize::from(second), 2)
        }
        _ => (usize::from(first & 0x3F), 1),
    };
    let empty: &[u8] = &[];
    let remaining_bytes = if is_eol(first) {
        empty
    } else {
        bytes.get(bytes_consumed..)?
    };
    Some(NextOffset {
        offset,
        remaining_bytes,
    })
}

/// `FixedSetIncrementalLookup`: a lookup that reads one character at a time,
/// so that the prefixes of a string can be tested in one pass.
#[derive(Clone, Copy, Debug)]
struct FixedSetIncrementalLookup<'g> {
    /// The current position in the graph. Empty if the graph is exhausted.
    bytes: &'g [u8],
    /// True if `bytes` points to a label character or a return value. False if
    /// it points to the offsets of the child nodes.
    bytes_starts_with_label_character: bool,
}

impl<'g> FixedSetIncrementalLookup<'g> {
    /// Starts a lookup of the empty string in `graph`.
    fn new(graph: &'g [u8]) -> Self {
        Self {
            bytes: graph,
            bytes_starts_with_label_character: false,
        }
    }

    /// `Advance`: adds `input` to the string. Returns true if the string so far
    /// is in the set or is a prefix of a string in it.
    fn advance(&mut self, input: u8) -> bool {
        if self.bytes.is_empty() {
            // A previous input exhausted the graph.
            return false;
        }
        // Only printable ASCII characters can match. The high bit marks the end
        // of a label, and the values below 0x20 encode return values.
        if (0x20..0x80).contains(&input) {
            if self.bytes_starts_with_label_character {
                let node_bytes = self.bytes;
                if self.try_consume_label_char(node_bytes, input) {
                    return true;
                }
            } else {
                let mut offset_bytes = self.bytes;
                while let Some(next) = get_next_offset(self.bytes) {
                    self.bytes = next.remaining_bytes;
                    let Some(child) = offset_bytes.get(next.offset..) else {
                        break;
                    };
                    offset_bytes = child;
                    if self.try_consume_label_char(offset_bytes, input) {
                        return true;
                    }
                }
            }
        }
        // No match: the graph is exhausted.
        self.bytes = &[];
        self.bytes_starts_with_label_character = false;
        false
    }

    /// `GetResultForCurrentSequence`: the result code of the string so far, if
    /// it is in the set.
    fn get_result_for_current_sequence(&self) -> Option<i32> {
        if self.bytes_starts_with_label_character {
            return get_return_value(*self.bytes.first()?);
        }
        // Look at the children for one whose label is a return value. The
        // offsets are read from a copy, so that `self` is not changed.
        let mut temp_bytes = self.bytes;
        let mut offset_bytes = self.bytes;
        while let Some(next) = get_next_offset(temp_bytes) {
            temp_bytes = next.remaining_bytes;
            let Some(child) = offset_bytes.get(next.offset..) else {
                break;
            };
            offset_bytes = child;
            if let Some(result) = offset_bytes.first().and_then(|&b| get_return_value(b)) {
                return Some(result);
            }
        }
        None
    }

    /// `TryConsumeLabelChar`: if the first byte of `node_bytes` matches
    /// `input`, moves past it.
    fn try_consume_label_char(&mut self, node_bytes: &'g [u8], input: u8) -> bool {
        let Some((&first, rest)) = node_bytes.split_first() else {
            return false;
        };
        if is_match(first, input) {
            // If the label goes on, the next byte is a label character or a
            // return value. Otherwise it is the list of child offsets.
            self.bytes = rest;
            self.bytes_starts_with_label_character = !is_eol(first);
            return true;
        }
        false
    }
}

/// `LookupStringInFixedSet`: the result code of `key` in the set `graph`, or
/// `None` if `key` is not in the set.
pub fn lookup_string_in_fixed_set(graph: &[u8], key: &str) -> Option<i32> {
    let mut lookup = FixedSetIncrementalLookup::new(graph);
    for &input in key.as_bytes() {
        if !lookup.advance(input) {
            return None;
        }
    }
    lookup.get_result_for_current_sequence()
}

/// `LookupSuffixInReversedSet`: the longest suffix of `host` that is in the set,
/// where the set holds reversed strings such as `moc` for `com`. Private rules
/// are skipped if `include_private` is false, and the search stops at them.
pub fn lookup_suffix_in_reversed_set<'h>(
    graph: &[u8],
    include_private: bool,
    host: &'h str,
) -> Option<SuffixMatch<'h>> {
    let mut lookup = FixedSetIncrementalLookup::new(graph);
    let mut result = None;
    let host_bytes = host.as_bytes();
    // Look up the host from right to left.
    let mut len = host_bytes.len();
    while len > 0 {
        let Some(&input) = host_bytes.get(len - 1) else {
            break;
        };
        if !lookup.advance(input) {
            break;
        }
        // Only the host itself, or a part that follows a dot, can match.
        let at_label_start = len == 1 || host_bytes.get(len - 2) == Some(&b'.');
        if at_label_start {
            if let Some(bits) = lookup.get_result_for_current_sequence() {
                // A result code is never negative.
                let tags = DomainRuleTags::from_enum_bitmask(bits as u32);
                if tags.has(DomainRuleTag::Private) && !include_private {
                    break;
                }
                // The last match saved is the longest one.
                result = Some(SuffixMatch {
                    tags,
                    suffix: host.get(len - 1..).unwrap_or(""),
                });
            }
        }
        len -= 1;
    }
    result
}

/// `EnumerateDafsaLanguageForTesting`: each string in the set with its result
/// code, as `"string, code"`, in lexicographic order.
pub fn enumerate_dafsa_language_for_testing(graph: &[u8]) -> Vec<String> {
    let query = FixedSetIncrementalLookup::new(graph);
    let mut sequence = String::new();
    let mut language = Vec::new();
    recursively_enumerate_dafsa_language(&query, &mut sequence, &mut language);
    language
}

/// `RecursivelyEnumerateDafsaLanguage`: adds the strings below `lookup`.
fn recursively_enumerate_dafsa_language(
    lookup: &FixedSetIncrementalLookup<'_>,
    sequence: &mut String,
    language: &mut Vec<String>,
) {
    if let Some(result) = lookup.get_result_for_current_sequence() {
        language.push(format!("{sequence}, {result}"));
    }
    // `advance` only accepts the printable ASCII characters.
    for c in 0x20u8..0x80 {
        let mut continued_lookup = *lookup;
        if continued_lookup.advance(c) {
            sequence.push(char::from(c));
            recursively_enumerate_dafsa_language(&continued_lookup, sequence, language);
            sequence.pop();
        }
    }
}

/// A [`SuffixSet`] over a graph made by `make_dafsa.py` from the reversed rules
/// of the public suffix list. The graph is the C++ `g_graph`, when a caller has
/// it.
#[derive(Clone, Copy, Debug)]
pub struct DafsaSuffixSet<'g> {
    graph: &'g [u8],
}

impl<'g> DafsaSuffixSet<'g> {
    /// Uses `graph` as the set of reversed rules.
    pub fn new(graph: &'g [u8]) -> Self {
        Self { graph }
    }
}

impl SuffixSet for DafsaSuffixSet<'_> {
    fn lookup_suffix_in_reversed_set<'h>(
        &self,
        include_private: bool,
        host: &'h str,
    ) -> Option<RegistrySuffixMatch<'h>> {
        let found = lookup_suffix_in_reversed_set(self.graph, include_private, host)?;
        Some(RegistrySuffixMatch {
            suffix: found.suffix,
            is_wildcard: found.tags.has(DomainRuleTag::Wildcard),
            is_exception: found.tags.has(DomainRuleTag::Exception),
        })
    }
}

/// A small encoder for DAFSA graphs in the format of `make_dafsa.py`, and the
/// word lists of the C++ tests. The generated graphs of the C++ tests are not in
/// the tree, so the graphs are built here from the same words.
#[cfg(test)]
pub(crate) mod test_dafsa {
    /// A trie of the words, before it is laid out as a graph.
    #[derive(Default)]
    struct TrieNode {
        value: Option<i32>,
        children: std::collections::BTreeMap<u8, TrieNode>,
    }

    /// The entry of a node's offset list.
    enum Entry {
        /// A return value.
        Value(i32),
        /// A label, which leads to a unit.
        Unit(usize),
    }

    /// A label and the node that it leads to.
    struct Unit {
        label: Vec<u8>,
        branch: usize,
    }

    /// A node: the offsets of its entries.
    struct Branch {
        entries: Vec<Entry>,
    }

    struct Tree {
        branches: Vec<Branch>,
        units: Vec<Unit>,
    }

    fn add_word(root: &mut TrieNode, word: &[u8], value: i32) {
        let mut node = root;
        for &c in word {
            node = node.children.entry(c).or_default();
        }
        node.value = Some(value);
    }

    /// Makes the nodes of `node`, joining labels that have no branch, and
    /// returns the index of the node made for it.
    fn add_branch(node: &TrieNode, tree: &mut Tree) -> usize {
        let mut entries = Vec::new();
        if let Some(value) = node.value {
            entries.push(Entry::Value(value));
        }
        for (&c, child) in &node.children {
            let mut label = vec![c];
            let mut current = child;
            while current.value.is_none() && current.children.len() == 1 {
                let Some((&next_c, next)) = current.children.iter().next() else {
                    break;
                };
                label.push(next_c);
                current = next;
            }
            let branch = add_branch(current, tree);
            entries.push(Entry::Unit(tree.units.len()));
            tree.units.push(Unit { label, branch });
        }
        tree.branches.push(Branch { entries });
        tree.branches.len() - 1
    }

    /// The smallest offset width for `delta`.
    fn needed_width(delta: usize) -> usize {
        if delta < 0x40 {
            1
        } else if delta < 0x2000 {
            2
        } else {
            assert!(delta < 0x20_0000, "offset too large for the encoding");
            3
        }
    }

    /// Writes `delta` in `buf`, which has the width of the encoding.
    fn write_offset(buf: &mut [u8], delta: usize, last: bool) {
        let eol = if last { 0x80 } else { 0 };
        match buf.len() {
            1 => buf[0] = delta as u8 | eol,
            2 => {
                buf[0] = 0x40 | ((delta >> 8) as u8) | eol;
                buf[1] = delta as u8;
            }
            _ => {
                buf[0] = 0x60 | ((delta >> 16) as u8) | eol;
                buf[1] = (delta >> 8) as u8;
                buf[2] = delta as u8;
            }
        }
    }

    /// Writes the node `branch` at the end of `out`, and the nodes below it.
    /// `needed` gets the width that each offset needs.
    fn emit_branch(
        tree: &Tree,
        branch: usize,
        widths: &[Vec<usize>],
        out: &mut Vec<u8>,
        needed: &mut [Vec<usize>],
    ) {
        let list_start = out.len();
        let branch_widths = &widths[branch];
        let list_len: usize = branch_widths.iter().sum();
        out.resize(list_start + list_len, 0);
        let entries = &tree.branches[branch].entries;
        let mut targets = Vec::with_capacity(entries.len());
        for entry in entries {
            targets.push(out.len());
            match *entry {
                Entry::Value(value) => {
                    assert!((0..32).contains(&value));
                    out.push(0x80 | value as u8);
                }
                Entry::Unit(unit_index) => {
                    let unit = &tree.units[unit_index];
                    let last_index = unit.label.len() - 1;
                    for (j, &c) in unit.label.iter().enumerate() {
                        out.push(if j == last_index { c | 0x80 } else { c });
                    }
                    emit_branch(tree, unit.branch, widths, out, needed);
                }
            }
        }
        let mut previous = list_start;
        let mut pos = list_start;
        for (i, &target) in targets.iter().enumerate() {
            let delta = target - previous;
            previous = target;
            let width = branch_widths[i];
            write_offset(&mut out[pos..pos + width], delta, i + 1 == targets.len());
            needed[branch][i] = needed_width(delta);
            pos += width;
        }
    }

    /// Makes a graph for `words`, each with its result code. The words are
    /// stored as they are, so a suffix set takes them reversed.
    pub(crate) fn build_graph(words: &[(&str, i32)]) -> Vec<u8> {
        let mut root = TrieNode::default();
        for &(word, value) in words {
            add_word(&mut root, word.as_bytes(), value);
        }
        let mut tree = Tree {
            branches: Vec::new(),
            units: Vec::new(),
        };
        let root_branch = add_branch(&root, &mut tree);
        // The offset widths depend on the layout, which depends on the widths.
        // Start with the widest, and shrink them until they agree.
        let mut widths: Vec<Vec<usize>> = tree
            .branches
            .iter()
            .map(|b| vec![3; b.entries.len()])
            .collect();
        for _ in 0..64 {
            let mut out = Vec::new();
            let mut needed = widths.clone();
            emit_branch(&tree, root_branch, &widths, &mut out, &mut needed);
            if needed == widths {
                return out;
            }
            widths = needed;
        }
        panic!("the offset widths did not settle");
    }

    /// The words of `effective_tld_names_unittest1.gperf`, as the C++ test lists
    /// them with their result codes.
    pub(crate) const TEST1_WORDS: [(&str, i32); 13] = [
        ("ac.jp", 0),
        ("b.c", 1),
        ("bar.baz.com", 0),
        ("bar.jp", 2),
        ("baz.bar.jp", 2),
        ("c", 2),
        ("er", 2),
        ("jp", 0),
        ("no", 0),
        ("pref.bar.jp", 1),
        ("priv.no", 4),
        ("private", 4),
        ("xn--fiqs8s", 0),
    ];

    pub(crate) const TEST5_WORDS: [(&str, i32); 6] = [
        ("aaaam", 0),
        ("aak", 0),
        ("ai", 0),
        ("bbbbn", 0),
        ("bbl", 4),
        ("bj", 4),
    ];

    pub(crate) const TEST6_WORDS: [(&str, i32); 6] = [
        ("ia", 0),
        ("jb", 4),
        ("kaa", 0),
        ("lbb", 4),
        ("maaaa", 0),
        ("nbbbb", 0),
    ];
}

#[cfg(test)]
mod tests {
    use super::test_dafsa::{build_graph, TEST1_WORDS, TEST5_WORDS, TEST6_WORDS};
    use super::*;

    fn underscores(count: usize) -> String {
        "_".repeat(count)
    }

    fn check<K: AsRef<str>>(graph: &[u8], cases: &[(K, Option<i32>)]) {
        for (key, value) in cases {
            let key = key.as_ref();
            assert_eq!(
                *value,
                lookup_string_in_fixed_set(graph, key),
                "key {key:?}"
            );
        }
    }

    #[test]
    fn basic_lookups() {
        let _serial = crate::test_serial();
        let graph = build_graph(&TEST1_WORDS);
        check(
            &graph,
            &[
                ("", None),
                ("j", None),
                ("jp", Some(0)),
                ("jjp", None),
                ("jpp", None),
                ("bar.jp", Some(2)),
                ("pref.bar.jp", Some(1)),
                ("c", Some(2)),
                ("b.c", Some(1)),
                ("priv.no", Some(4)),
            ],
        );
    }

    #[test]
    fn two_byte_offset_lookups() {
        let _serial = crate::test_serial();
        let graph = build_graph(&[
            (&format!("0{}0", underscores(100)), 0),
            (&format!("7{}7", underscores(100)), 4),
        ]);
        check(
            &graph,
            &[
                (&format!("0{}0", underscores(100)), Some(0)),
                (&format!("7{}7", underscores(100)), Some(4)),
                (&format!("a{}8", underscores(100)), None),
            ],
        );
    }

    #[test]
    fn three_byte_offset_lookups() {
        // The trie of a word is as deep as the word is long, and it is dropped
        // recursively, so the test runs on a thread with a larger stack.
        let worker = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                let _serial = crate::test_serial();
                // The first label is longer than 0x2000 bytes, so the offset of
                // the second label from the same node does not fit in two
                // bytes. Shorter labels would only need two-byte offsets.
                let graph = build_graph(&[
                    (&format!("Z6{}Z6", underscores(9000)), 0),
                    (&format!("Z7{}Z7", underscores(9000)), 4),
                ]);
                assert!(
                    graph.len() > 0x2000,
                    "the graph is too small for three-byte offsets"
                );
                check(
                    &graph,
                    &[
                        (&format!("Z6{}Z6", underscores(9000)), Some(0)),
                        (&format!("Z7{}Z7", underscores(9000)), Some(4)),
                        (&format!("Za{}Z8", underscores(9000)), None),
                    ],
                );
            })
            .expect("the test thread starts");
        worker.join().expect("the test passes");
    }

    #[test]
    fn joined_prefixes_lookups() {
        let _serial = crate::test_serial();
        let graph = build_graph(&TEST5_WORDS);
        check(
            &graph,
            &[
                ("ai", Some(0)),
                ("bj", Some(4)),
                ("aak", Some(0)),
                ("bbl", Some(4)),
                ("aaa", None),
                ("bbb", None),
                ("aaaam", Some(0)),
                ("bbbbn", Some(0)),
            ],
        );
    }

    #[test]
    fn joined_suffixes_lookups() {
        let _serial = crate::test_serial();
        let graph = build_graph(&TEST6_WORDS);
        check(
            &graph,
            &[
                ("ia", Some(0)),
                ("jb", Some(4)),
                ("kaa", Some(0)),
                ("lbb", Some(4)),
                ("aaa", None),
                ("bbb", None),
                ("maaaa", Some(0)),
                ("nbbbb", Some(0)),
            ],
        );
    }

    #[test]
    fn enumerate_language_test1() {
        let _serial = crate::test_serial();
        let graph = build_graph(&TEST1_WORDS);
        assert_eq!(
            vec![
                "ac.jp, 0",
                "b.c, 1",
                "bar.baz.com, 0",
                "bar.jp, 2",
                "baz.bar.jp, 2",
                "c, 2",
                "er, 2",
                "jp, 0",
                "no, 0",
                "pref.bar.jp, 1",
                "priv.no, 4",
                "private, 4",
                "xn--fiqs8s, 0",
            ],
            enumerate_dafsa_language_for_testing(&graph)
        );
    }

    #[test]
    fn enumerate_language_test5() {
        let _serial = crate::test_serial();
        let graph = build_graph(&TEST5_WORDS);
        assert_eq!(
            vec!["aaaam, 0", "aak, 0", "ai, 0", "bbbbn, 0", "bbl, 4", "bj, 4"],
            enumerate_dafsa_language_for_testing(&graph)
        );
    }

    #[test]
    fn enumerate_language_test6() {
        let _serial = crate::test_serial();
        let graph = build_graph(&TEST6_WORDS);
        assert_eq!(
            vec!["ia, 0", "jb, 4", "kaa, 0", "lbb, 4", "maaaa, 0", "nbbbb, 0"],
            enumerate_dafsa_language_for_testing(&graph)
        );
    }

    #[test]
    fn wide_offsets_reach_every_word() {
        let _serial = crate::test_serial();
        // Enough distinct words that the offsets need two and three bytes.
        let mut words: Vec<(String, i32)> = Vec::new();
        for i in 0..400u32 {
            let middle = underscores((i % 7) as usize * 40);
            let last = char::from(b'b' + (i % 20) as u8);
            words.push((format!("{i:03}{middle}{last}"), (i % 8) as i32));
        }
        let refs: Vec<(&str, i32)> = words.iter().map(|(w, v)| (w.as_str(), *v)).collect();
        let graph = build_graph(&refs);
        assert!(
            graph.len() > 0x2000,
            "the graph is too small for two-byte offsets"
        );
        for (word, value) in &words {
            assert_eq!(Some(*value), lookup_string_in_fixed_set(&graph, word));
        }
        assert_eq!(None, lookup_string_in_fixed_set(&graph, "zzz"));
    }

    #[test]
    fn reversed_suffix_lookup_takes_longest_rule() {
        let _serial = crate::test_serial();
        // The rules `com`, `example.com` and the private `blogspot.com`, reversed.
        let graph = build_graph(&[("moc", 0), ("moc.elpmaxe", 0), ("moc.topsgolb", 4)]);
        let found = lookup_suffix_in_reversed_set(&graph, true, "www.example.com");
        assert_eq!(Some("example.com"), found.map(|m| m.suffix));
        let found = lookup_suffix_in_reversed_set(&graph, true, "a.blogspot.com");
        assert_eq!(Some("blogspot.com"), found.map(|m| m.suffix));
        assert_eq!(
            Some(DomainRuleTags::from_enum_bitmask(4)),
            found.map(|m| m.tags)
        );
        // Private rules are skipped, so the search stops at `com`.
        let found = lookup_suffix_in_reversed_set(&graph, false, "a.blogspot.com");
        assert_eq!(Some("com"), found.map(|m| m.suffix));
        assert_eq!(
            None,
            lookup_suffix_in_reversed_set(&graph, true, "example.org")
        );
    }

    #[test]
    fn dafsa_suffix_set_reports_wildcard_and_exception() {
        let _serial = crate::test_serial();
        // The tag bits are 1 for an exception and 2 for a wildcard. `ck` is a
        // wildcard rule (`*.ck`), and `www.ck` an exception (`!www.ck`), both
        // reversed.
        let graph = build_graph(&[("kc", 2), ("kc.www", 1)]);
        let set = DafsaSuffixSet::new(&graph);
        let found = set.lookup_suffix_in_reversed_set(true, "www.ck");
        assert_eq!(
            Some(RegistrySuffixMatch {
                suffix: "www.ck",
                is_wildcard: false,
                is_exception: true,
            }),
            found
        );
        let found = set.lookup_suffix_in_reversed_set(true, "foo.ck");
        assert_eq!(
            Some(RegistrySuffixMatch {
                suffix: "ck",
                is_wildcard: true,
                is_exception: false,
            }),
            found
        );
    }
}
