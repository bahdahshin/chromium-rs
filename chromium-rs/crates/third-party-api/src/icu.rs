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

    /// `uidna_nameToASCII`: the name and the `errors` of `UIDNAInfo`, see
    /// [`idna_error`]. `None` if ICU itself fails. Without a version of its own,
    /// this reports no errors.
    fn name_to_ascii(&self, host: &[u16]) -> Option<(Vec<u16>, u32)> {
        Some((self.to_ascii(host)?, 0))
    }
}

/// `UIDNA_ERROR_*` of `uidna.h`.
pub mod idna_error {
    pub const EMPTY_LABEL: u32 = 1;
    pub const LABEL_TOO_LONG: u32 = 2;
    pub const DOMAIN_NAME_TOO_LONG: u32 = 4;
    pub const LEADING_HYPHEN: u32 = 8;
    pub const TRAILING_HYPHEN: u32 = 0x10;
    pub const HYPHEN_3_4: u32 = 0x20;
    pub const LEADING_COMBINING_MARK: u32 = 0x40;
    pub const DISALLOWED: u32 = 0x80;
    pub const PUNYCODE: u32 = 0x100;
    pub const LABEL_HAS_DOT: u32 = 0x200;
    pub const INVALID_ACE_LABEL: u32 = 0x400;
    pub const BIDI: u32 = 0x800;
    pub const CONTEXTJ: u32 = 0x1000;
    pub const CONTEXTO_PUNCTUATION: u32 = 0x2000;
    pub const CONTEXTO_DIGITS: u32 = 0x4000;
}

/// Text in another character set (`ucnv.h`).
pub trait Charset {
    /// Characters that the set does not have become `&#1234;`, percent-encoded,
    /// as for queries in web pages.
    fn encode_query(&self, text: &[u16]) -> Vec<u8>;
}
