// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/in_memory_url_index_types.h` and `.cc`.
//!
//! Strings of UTF-16 code units (`std::u16string`) are `Vec<u16>`, because
//! they can hold unpaired surrogates. The ICU calls of the word breaks and of
//! lower-casing come from the [`TextServices`] that the caller passes in.
//!
//! Differences from the C++:
//! - `std::sort` is not stable. [`sort_matches`] uses a stable sort, so matches
//!   with the same offset and length keep their input order.
//! - `EstimateMemoryUsage()` uses the sizes of the Rust types, and the lengths
//!   of strings, not the C++ allocation sizes. The values are estimates and
//!   they differ from the C++ values.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::mem::size_of;

use components_history_s1::url_row::{URLRow, UrlId};
use components_history_s2::history_types::VisitInfo;
use components_trusted_vault_s2::tailored_word_break_iterator::TailoredWordBreakIterator;
use third_party_api::icu::TextServices;

// Convenience Types -----------------------------------------------------------

/// `String16Vector`: `std::vector<std::u16string>`.
pub type String16Vector = Vec<Vec<u16>>;
/// `String16Set`: `base::flat_set<std::u16string>`, sorted and without
/// duplicates.
pub type String16Set = BTreeSet<Vec<u16>>;
/// `Char16Set`: `base::flat_set<char16_t>`.
pub type Char16Set = BTreeSet<u16>;
/// `Char16Vector`: `std::vector<char16_t>`.
pub type Char16Vector = Vec<u16>;

/// `WordStarts`: the offsets at which each word starts within a string.
pub type WordStarts = Vec<usize>;

// Matches within URL and Title Strings ----------------------------------------

/// `TermMatch`: where an omnibox term occurs within a string.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TermMatch {
    /// The index of the term in the original search string.
    pub term_num: i32,
    /// The starting offset of the substring match.
    pub offset: usize,
    /// The length of the substring match.
    pub length: usize,
}

impl TermMatch {
    /// `TermMatch(int term_num, size_t offset, size_t length)`.
    pub fn new(term_num: i32, offset: usize, length: usize) -> Self {
        Self {
            term_num,
            offset,
            length,
        }
    }
}

/// `TermMatches`: `std::vector<TermMatch>`.
pub type TermMatches = Vec<TermMatch>;

/// `std::u16string::npos`.
const NPOS: usize = usize::MAX;

/// The maximum number of characters to consider from a URL and page title while
/// matching user-typed terms.
const K_MAX_SIGNIFICANT_CHARS: usize = 200;

/// `std::u16string::find(needle, from)`: the first index at or after `from`.
fn find_from(haystack: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if from > haystack.len() {
        return None;
    }
    if needle.is_empty() {
        return Some(from);
    }
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|position| position + from)
}

/// `MatchTermsInString`: the matches of each term, in the order of the terms.
pub fn match_terms_in_string(terms: &[Vec<u16>], cleaned_string: &[u16]) -> TermMatches {
    let mut matches = TermMatches::new();
    for (i, term) in terms.iter().enumerate() {
        // The term numbers are small. A larger index is not possible in practice.
        let term_num = i32::try_from(i).unwrap_or(i32::MAX);
        matches.extend(match_term_in_string(term, cleaned_string, term_num));
    }
    matches
}

/// `MatchTermInString`: one match for each occurrence of `term` in the first
/// 2,048 characters of `cleaned_string`.
pub fn match_term_in_string(term: &[u16], cleaned_string: &[u16], term_num: i32) -> TermMatches {
    const K_MAX_COMPARE_LENGTH: usize = 2048;
    let short_string = cleaned_string
        .get(..K_MAX_COMPARE_LENGTH)
        .unwrap_or(cleaned_string);
    let mut matches = TermMatches::new();
    let mut location = find_from(short_string, term, 0);
    while let Some(found) = location {
        matches.push(TermMatch::new(term_num, found, term.len()));
        location = find_from(short_string, term, found + 1);
    }
    matches
}

/// `SortMatchComparator`: the match that occurs first (smallest offset) comes
/// first. In the case of a tie, the longer match comes first.
pub fn sort_match_comparator(m1: &TermMatch, m2: &TermMatch) -> bool {
    if m1.offset == m2.offset {
        m1.length > m2.length
    } else {
        m1.offset < m2.offset
    }
}

/// `SortMatches`: a copy of `matches` sorted by offset.
pub fn sort_matches(matches: &[TermMatch]) -> TermMatches {
    let mut sorted_matches = matches.to_vec();
    sorted_matches.sort_by(|a, b| {
        if sort_match_comparator(a, b) {
            Ordering::Less
        } else if sort_match_comparator(b, a) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
    sorted_matches
}

/// `DeoverlapMatches`: removes the matches that overlap an earlier one. Assumes
/// `sorted_matches` is already sorted.
pub fn deoverlap_matches(sorted_matches: &[TermMatch]) -> TermMatches {
    let mut out = TermMatches::new();
    for m in sorted_matches {
        let keep = match out.last() {
            None => true,
            Some(last) => m.offset >= last.offset.wrapping_add(last.length),
        };
        if keep {
            out.push(*m);
        }
    }
    out
}

/// `OffsetsFromTermMatches`: the beginning and the end of each match, in order.
pub fn offsets_from_term_matches(matches: &[TermMatch]) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(matches.len() * 2);
    for m in matches {
        offsets.push(m.offset);
        offsets.push(m.offset.wrapping_add(m.length));
    }
    offsets
}

/// `ReplaceOffsetsInTermMatches`: replaces the offsets and lengths of `matches`
/// with the pairs of beginning and end offsets in `offsets`. A match whose
/// beginning or end is `npos`, or which is empty, is removed.
pub fn replace_offsets_in_term_matches(matches: &[TermMatch], offsets: &[usize]) -> TermMatches {
    debug_assert_eq!(2 * matches.len(), offsets.len());
    let mut new_matches = TermMatches::new();
    // The C++ reads two offsets per match. Here the shorter of the two lists
    // decides the count, which matches the C++ when the lengths agree.
    for (term, pair) in matches.iter().zip(offsets.chunks_exact(2)) {
        if let [start, end] = pair {
            let (starting_offset, ending_offset) = (*start, *end);
            if starting_offset != NPOS && ending_offset != NPOS && starting_offset != ending_offset
            {
                new_matches.push(TermMatch {
                    term_num: term.term_num,
                    offset: starting_offset,
                    length: ending_offset.wrapping_sub(starting_offset),
                });
            }
        }
    }
    new_matches
}

// Utility Functions -----------------------------------------------------------

/// `String16SetFromString16`: the lower-cased words of `cleaned_uni_string` as a
/// set. Each word is cut to its first 200 characters.
pub fn string16_set_from_string16(
    services: &impl TextServices,
    cleaned_uni_string: &[u16],
    word_starts: Option<&mut WordStarts>,
) -> String16Set {
    let words = string16_vector_from_string16(services, cleaned_uni_string, word_starts);
    words
        .into_iter()
        .map(|word| {
            let lower = services.to_lower(&word);
            lower
                .into_iter()
                .take(K_MAX_SIGNIFICANT_CHARS)
                .collect::<Vec<u16>>()
        })
        .collect()
}

/// `String16VectorFromString16Internal`: adds `word` if it is not empty, and its
/// start to `word_starts` if the start is within the significant characters.
fn string16_vector_from_string16_internal(
    word: Vec<u16>,
    previous_position: usize,
    words: &mut String16Vector,
    word_starts: Option<&mut WordStarts>,
) {
    if word.is_empty() {
        return;
    }
    words.push(word);
    let Some(word_starts) = word_starts else {
        return;
    };
    // The C++ adds `initial_whitespace`, which is always zero.
    let word_start = previous_position;
    if word_start < K_MAX_SIGNIFICANT_CHARS {
        word_starts.push(word_start);
    }
}

/// `String16VectorFromString16`: the words of `cleaned_uni_string` in their
/// order. If `word_starts` is given, it is cleared and gets the offset of each
/// word.
pub fn string16_vector_from_string16(
    services: &impl TextServices,
    cleaned_uni_string: &[u16],
    mut word_starts: Option<&mut WordStarts>,
) -> String16Vector {
    // Typical URLs and titles yield about one word per 6 or 7 characters.
    const K_MAX_ESTIMATED_WORDS: usize = 256;
    if let Some(starts) = word_starts.as_deref_mut() {
        starts.clear();
    }
    let estimated_words = (cleaned_uni_string.len() / 7 + 1).min(K_MAX_ESTIMATED_WORDS);
    let mut words = String16Vector::with_capacity(estimated_words);
    if let Some(starts) = word_starts.as_deref_mut() {
        starts.reserve(estimated_words);
    }
    let mut iter = TailoredWordBreakIterator::new(services, cleaned_uni_string);
    if !iter.init() {
        return words;
    }
    while iter.advance() {
        if iter.is_word() {
            string16_vector_from_string16_internal(
                iter.get_string().to_vec(),
                iter.prev(),
                &mut words,
                word_starts.as_deref_mut(),
            );
        }
    }
    words
}

/// `Char16SetFromString16`: the distinct characters of `term`.
pub fn char16_set_from_string16(term: &[u16]) -> Char16Set {
    term.iter().copied().collect()
}

// Memory usage ----------------------------------------------------------------

/// `EstimateMemoryUsage(std::vector<T>)` for a vector whose elements have no
/// memory of their own: the capacity in bytes.
fn estimate_vector_memory_usage<T>(vector: &[T], capacity: usize) -> usize {
    debug_assert!(capacity >= vector.len());
    capacity.wrapping_mul(size_of::<T>())
}

/// `HistoryInfoMapValue`: the URL row and the visits of one history item.
#[derive(Clone, Debug, Default)]
pub struct HistoryInfoMapValue {
    /// This field is always populated.
    pub url_row: URLRow,
    /// This field gets filled in asynchronously after a visit. As such, it is
    /// almost always correct. If it is wrong, it is likely to be either empty
    /// (if this URL was recently added to the index) or slightly out of date
    /// (one visit behind).
    pub visits: Vec<VisitInfo>,
}

impl HistoryInfoMapValue {
    /// `EstimateMemoryUsage()`: the URL and title of the row, and the visits.
    pub fn estimate_memory_usage(&self) -> usize {
        // The C++ row counts the capacity of the URL spec and the title string.
        // Here the lengths of the strings are counted.
        let url_bytes = self.url_row.url().spec().len();
        let title_bytes = self.url_row.title().len().wrapping_mul(size_of::<u16>());
        url_bytes
            .wrapping_add(title_bytes)
            .wrapping_add(estimate_vector_memory_usage(
                &self.visits,
                self.visits.capacity(),
            ))
    }
}

/// `HistoryID`: `history::URLID`.
pub type HistoryID = UrlId;

/// `RowWordStarts`: the word starts of the URL and of the page title of a row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowWordStarts {
    pub url_word_starts: WordStarts,
    pub title_word_starts: WordStarts,
}

impl RowWordStarts {
    /// `EstimateMemoryUsage()`.
    pub fn estimate_memory_usage(&self) -> usize {
        estimate_vector_memory_usage(&self.url_word_starts, self.url_word_starts.capacity())
            .wrapping_add(estimate_vector_memory_usage(
                &self.title_word_starts,
                self.title_word_starts.capacity(),
            ))
    }

    /// `Clear()`: clears both `url_word_starts` and `title_word_starts`.
    pub fn clear(&mut self) {
        self.url_word_starts.clear();
        self.title_word_starts.clear();
    }
}

/// `WordStartsMap`. Only accessed by key.
pub type WordStartsMap = HashMap<HistoryID, RowWordStarts>;

/// `WordID`: an index into the list of all words that were indexed.
pub type WordID = u32;

/// `WordMap`: the word ID of each word.
pub type WordMap = HashMap<Vec<u16>, WordID>;

/// `WordIDSet`: `base::flat_set<WordID>`.
pub type WordIDSet = BTreeSet<WordID>;

/// `CharWordIDMap`: the word IDs of the words that contain each character.
pub type CharWordIDMap = HashMap<u16, WordIDSet>;

/// `HistoryIDSet`: `base::flat_set<HistoryID>`.
pub type HistoryIDSet = BTreeSet<HistoryID>;

/// `HistoryIDVector`: `std::vector<HistoryID>`.
pub type HistoryIDVector = Vec<HistoryID>;

/// `WordIDHistoryMap`: the history items that contain each word.
pub type WordIDHistoryMap = HashMap<WordID, HistoryIDSet>;

/// `HistoryIDWordMap`: the words of each history item.
pub type HistoryIDWordMap = HashMap<HistoryID, WordIDSet>;

/// `VisitInfoVector`: `std::vector<history::VisitInfo>`.
pub type VisitInfoVector = Vec<VisitInfo>;

/// `HistoryInfoMap`: the URL and title of each history item.
pub type HistoryInfoMap = HashMap<HistoryID, HistoryInfoMapValue>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits the text at the boundaries of ICU word breaks. Letters and digits
    /// form words, and so does an underscore between them, as ICU's ExtendNumLet
    /// rule does. Every other code unit is a segment of its own.
    struct WordBreaks;

    impl WordBreaks {
        fn is_word_unit(unit: u16) -> bool {
            let c = char::from_u32(u32::from(unit)).unwrap_or('\u{fffd}');
            c.is_alphanumeric() || c == '_'
        }
    }

    impl TextServices for WordBreaks {
        fn word_segments(&self, text: &[u16]) -> Option<Vec<third_party_api::icu::WordSegment>> {
            let mut segments = Vec::new();
            let mut start = 0;
            while start < text.len() {
                let is_run = text.get(start).is_some_and(|&u| Self::is_word_unit(u));
                let mut end = start + 1;
                if is_run {
                    while text.get(end).is_some_and(|&u| Self::is_word_unit(u)) {
                        end += 1;
                    }
                }
                // A run of letters, digits and underscores is a word only if it
                // has a letter or a digit.
                let slice = text.get(start..end).unwrap_or(&[]);
                let has_alnum = slice
                    .iter()
                    .any(|&u| char::from_u32(u32::from(u)).is_some_and(|c| c.is_alphanumeric()));
                segments.push(third_party_api::icu::WordSegment {
                    start,
                    end,
                    is_word: is_run && has_alnum,
                });
                start = end;
            }
            Some(segments)
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            text.iter()
                .map(|&u| {
                    char::from_u32(u32::from(u)).map_or(u, |c| {
                        let lower = c.to_lowercase().next().unwrap_or(c);
                        u16::try_from(u32::from(lower)).unwrap_or(u)
                    })
                })
                .collect()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            _find_this: &[u16],
            _in_this: &[u16],
        ) -> Option<(usize, usize)> {
            // Not used by the functions of this file.
            None
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn assert_starts(expected: &[usize], actual: &[usize]) {
        assert_eq!(expected, actual);
    }

    #[test]
    fn static_functions() {
        let services = WordBreaks;

        // Test String16VectorFromString16.
        let string_a = utf16("http://www.google.com/ frammy  the brammy");
        let mut actual_starts_a = WordStarts::new();
        let string_vec =
            string16_vector_from_string16(&services, &string_a, Some(&mut actual_starts_a));
        assert_eq!(7, string_vec.len());
        // See if we got the words we expected.
        assert_eq!(utf16("http"), string_vec[0]);
        assert_eq!(utf16("www"), string_vec[1]);
        assert_eq!(utf16("google"), string_vec[2]);
        assert_eq!(utf16("com"), string_vec[3]);
        assert_eq!(utf16("frammy"), string_vec[4]);
        assert_eq!(utf16("the"), string_vec[5]);
        assert_eq!(utf16("brammy"), string_vec[6]);
        // Verify the word starts.
        let expected_starts_a = [0, 7, 11, 18, 23, 31, 35];
        assert_starts(&expected_starts_a, &actual_starts_a);

        let string_b = utf16(" funky%20string-with=@strange   sequences, intended(to exceed)");
        let mut actual_starts_b = WordStarts::new();
        let string_vec =
            string16_vector_from_string16(&services, &string_b, Some(&mut actual_starts_b));
        assert_eq!(9, string_vec.len());
        // Note that we stop collecting words and word starts at kMaxSignificantChars.
        let expected_starts_b = [1, 7, 9, 16, 22, 32, 43, 52, 55];
        assert_starts(&expected_starts_b, &actual_starts_b);

        let string_c = utf16("http://www.google.com/frammy_the_brammy");
        let mut actual_starts_c = WordStarts::new();
        let string_vec =
            string16_vector_from_string16(&services, &string_c, Some(&mut actual_starts_c));
        assert_eq!(7, string_vec.len());
        assert_eq!(utf16("http"), string_vec[0]);
        assert_eq!(utf16("www"), string_vec[1]);
        assert_eq!(utf16("google"), string_vec[2]);
        assert_eq!(utf16("com"), string_vec[3]);
        assert_eq!(utf16("frammy"), string_vec[4]);
        assert_eq!(utf16("the"), string_vec[5]);
        assert_eq!(utf16("brammy"), string_vec[6]);
        let expected_starts_c = [0, 7, 11, 18, 22, 29, 33];
        assert_starts(&expected_starts_c, &actual_starts_c);

        // Test trailing underscore case. https://crbug.com/1071216
        let string_d = utf16("http://www.google.com/frammy_");
        let mut actual_starts_d = WordStarts::new();
        let string_vec =
            string16_vector_from_string16(&services, &string_d, Some(&mut actual_starts_d));
        assert_eq!(5, string_vec.len());
        assert_eq!(utf16("http"), string_vec[0]);
        assert_eq!(utf16("www"), string_vec[1]);
        assert_eq!(utf16("google"), string_vec[2]);
        assert_eq!(utf16("com"), string_vec[3]);
        assert_eq!(utf16("frammy"), string_vec[4]);
        let expected_starts_d = [0, 7, 11, 18, 22];
        assert_starts(&expected_starts_d, &actual_starts_d);

        // Test String16SetFromString16.
        let string_e = utf16("http://web.google.com/search Google Web Search");
        let mut actual_starts_e = WordStarts::new();
        let string_set =
            string16_set_from_string16(&services, &string_e, Some(&mut actual_starts_e));
        assert_eq!(5, string_set.len());
        // See if we got the words we expected.
        assert!(string_set.contains(&utf16("com")));
        assert!(string_set.contains(&utf16("google")));
        assert!(string_set.contains(&utf16("http")));
        assert!(string_set.contains(&utf16("search")));
        assert!(string_set.contains(&utf16("web")));
        let expected_starts_e = [0, 7, 11, 18, 22, 29, 36, 40];
        assert_starts(&expected_starts_e, &actual_starts_e);

        // Test SortMatches and DeoverlapMatches.
        let mut matches_e = vec![
            TermMatch::new(1, 13, 10),
            TermMatch::new(2, 23, 10),
            TermMatch::new(3, 3, 10),
            TermMatch::new(4, 40, 5),
        ];
        let matches_f = deoverlap_matches(&sort_matches(&matches_e));
        // Nothing should have been eliminated.
        assert_eq!(matches_e.len(), matches_f.len());
        // The order should now be 3, 1, 2, 4.
        assert_eq!(3, matches_f[0].term_num);
        assert_eq!(1, matches_f[1].term_num);
        assert_eq!(2, matches_f[2].term_num);
        assert_eq!(4, matches_f[3].term_num);
        matches_e.push(TermMatch::new(5, 18, 10));
        matches_e.push(TermMatch::new(6, 38, 5));
        let matches_f = deoverlap_matches(&sort_matches(&matches_e));
        // Two matches should have been eliminated.
        assert_eq!(matches_e.len() - 2, matches_f.len());
        // The order should now be 3, 1, 2, 6.
        assert_eq!(3, matches_f[0].term_num);
        assert_eq!(1, matches_f[1].term_num);
        assert_eq!(2, matches_f[2].term_num);
        assert_eq!(6, matches_f[3].term_num);

        // Test MatchTermInString.
        let matches_g = match_term_in_string(&utf16("x"), &utf16("axbxcxdxex fxgx/hxixjx.kx"), 123);
        let expected_offsets = [1, 3, 5, 7, 9, 12, 14, 17, 19, 21, 24];
        assert_eq!(expected_offsets.len(), matches_g.len());
        for (i, expected) in expected_offsets.iter().enumerate() {
            assert_eq!(*expected, matches_g[i].offset);
        }
    }

    #[test]
    fn offsets_and_term_matches() {
        // Test OffsetsFromTermMatches.
        let matches_a = vec![
            TermMatch::new(1, 1, 2),
            TermMatch::new(2, 4, 3),
            TermMatch::new(3, 9, 1),
            TermMatch::new(3, 10, 1),
            TermMatch::new(4, 14, 5),
        ];
        let mut offsets = offsets_from_term_matches(&matches_a);
        let expected_offsets_a = [1, 3, 4, 7, 9, 10, 10, 11, 14, 19];
        assert_eq!(expected_offsets_a.len(), offsets.len());
        for (i, expected) in expected_offsets_a.iter().enumerate() {
            assert_eq!(*expected, offsets[i]);
        }

        // Test ReplaceOffsetsInTermMatches.
        offsets[4] = NPOS; // offset of third term
        let matches_b = replace_offsets_in_term_matches(&matches_a, &offsets);
        let expected_offsets_b = [1, 4, 10, 14];
        assert_eq!(expected_offsets_b.len(), matches_b.len());
        for (i, expected) in expected_offsets_b.iter().enumerate() {
            assert_eq!(*expected, matches_b[i].offset);
        }
    }

    #[test]
    fn char16_set_is_distinct_characters() {
        let set = char16_set_from_string16(&utf16("abca"));
        assert_eq!(3, set.len());
        assert!(set.contains(&u16::from(b'a')));
        assert!(set.contains(&u16::from(b'b')));
        assert!(set.contains(&u16::from(b'c')));
    }
}
