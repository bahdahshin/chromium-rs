// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of ICU that ports call, mostly through `base::i18n`.

/// One segment of a word break, as `base::i18n::BreakIterator` in
/// `BREAK_WORD` mode returns it. The segment is `[start, end)` in UTF-16
/// units. `is_word` is `IsWord()` at that break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WordSegment {
    pub start: usize,
    pub end: usize,
    pub is_word: bool,
}

/// The ICU calls for reading and comparing text.
pub trait TextServices {
    /// Word break segments of `text`, in order, covering all of `text`.
    /// Returns `None` if the break iterator cannot be initialised. The C++
    /// reports that with `NOTREACHED`.
    fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>>;

    /// `base::i18n::ToLower`: full Unicode lower-case mapping of `text`.
    fn to_lower(&self, text: &[u16]) -> Vec<u16>;

    /// `base::i18n::StringSearchIgnoringCaseAndAccents`: the first match of
    /// `find_this` in `in_this`, as `(match_index, match_length)`.
    fn string_search_ignoring_case_and_accents(
        &self,
        find_this: &[u16],
        in_this: &[u16],
    ) -> Option<(usize, usize)>;
}

/// Internationalised domain names (`uidna.h`).
pub trait Idna {
    /// `url::IDNToASCII`: UTS 46 mapping and Punycode. `None` if the name is not
    /// valid. The result can still hold characters that hosts do not allow.
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>>;
}

/// Text in another character set (`ucnv.h`).
pub trait Charset {
    /// Characters that the set does not have become `&#1234;`, percent-encoded,
    /// as for queries in web pages.
    fn encode_query(&self, text: &[u16]) -> Vec<u8>;
}
