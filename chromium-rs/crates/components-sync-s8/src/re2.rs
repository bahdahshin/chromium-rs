// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for `third_party/re2/src/re2/re2.h`: the pattern type and the one
//! call that the commerce code makes, `RE2::PartialMatch`. The regular
//! expression engine is not in the crates, so the caller supplies it through
//! [`Re2Engine`].

/// `re2::RE2` as far as this crate needs it: the pattern text and whether
/// matching is case sensitive (`RE2::Options::set_case_sensitive`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Re2Pattern {
    pub source: String,
    pub case_sensitive: bool,
}

/// The regular expression engine.
pub trait Re2Engine {
    /// `RE2::PartialMatch(text, pattern)`: whether the pattern matches
    /// anywhere in `text`. A pattern that does not compile matches nothing.
    fn partial_match(&self, text: &[u8], pattern: &Re2Pattern) -> bool;
}
