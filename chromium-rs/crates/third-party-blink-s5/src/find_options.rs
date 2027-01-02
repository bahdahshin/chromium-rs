// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `core/editing/finder/find_options.h`: the options of a text search.

/// `FindOptions`. Each option is a flag that starts off. The setters return
/// `&mut Self` so that calls can be chained, as in the C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindOptions {
    case_insensitive: bool,
    backwards: bool,
    wrapping_around: bool,
    starting_in_selection: bool,
    whole_word: bool,
    ruby_supported: bool,
    require_word_bounded_start: bool,
    require_word_bounded_end: bool,
    allow_overlap_matches: bool,
    match_across_ignored_nodes: bool,
    symmetric_diacritic_match: bool,
}

impl FindOptions {
    pub fn is_case_insensitive(&self) -> bool {
        self.case_insensitive
    }
    pub fn set_case_insensitive(&mut self, flag: bool) -> &mut Self {
        self.case_insensitive = flag;
        self
    }

    pub fn is_backwards(&self) -> bool {
        self.backwards
    }
    pub fn set_backwards(&mut self, flag: bool) -> &mut Self {
        self.backwards = flag;
        self
    }

    pub fn is_wrapping_around(&self) -> bool {
        self.wrapping_around
    }
    pub fn set_wrapping_around(&mut self, flag: bool) -> &mut Self {
        self.wrapping_around = flag;
        self
    }

    pub fn is_starting_in_selection(&self) -> bool {
        self.starting_in_selection
    }
    pub fn set_starting_in_selection(&mut self, flag: bool) -> &mut Self {
        self.starting_in_selection = flag;
        self
    }

    pub fn is_whole_word(&self) -> bool {
        self.whole_word
    }
    pub fn set_whole_word(&mut self, flag: bool) -> &mut Self {
        self.whole_word = flag;
        self
    }

    pub fn is_ruby_supported(&self) -> bool {
        self.ruby_supported
    }
    pub fn set_ruby_supported(&mut self, flag: bool) -> &mut Self {
        self.ruby_supported = flag;
        self
    }

    pub fn require_word_bounded_start(&self) -> bool {
        self.require_word_bounded_start
    }
    pub fn set_require_word_bounded_start(&mut self, v: bool) -> &mut Self {
        self.require_word_bounded_start = v;
        self
    }

    pub fn require_word_bounded_end(&self) -> bool {
        self.require_word_bounded_end
    }
    pub fn set_require_word_bounded_end(&mut self, v: bool) -> &mut Self {
        self.require_word_bounded_end = v;
        self
    }

    pub fn allow_overlap_matches(&self) -> bool {
        self.allow_overlap_matches
    }
    pub fn set_allow_overlap_matches(&mut self, v: bool) -> &mut Self {
        self.allow_overlap_matches = v;
        self
    }

    /// Construct the searchable text to allow matching across nodes that are
    /// ignored. hello<img>world becomes helloworld. Used by text fragment
    /// matching.
    pub fn match_across_ignored_nodes(&self) -> bool {
        self.match_across_ignored_nodes
    }
    pub fn set_match_across_ignored_nodes(&mut self, v: bool) -> &mut Self {
        self.match_across_ignored_nodes = v;
        self
    }

    /// When true, case-insensitive matching uses symmetric primary-strength
    /// collation even when the asymmetric diacritic search is enabled. Used by
    /// Scroll-to-Text-Fragment.
    pub fn is_symmetric_diacritic_match(&self) -> bool {
        self.symmetric_diacritic_match
    }
    pub fn set_symmetric_diacritic_match(&mut self, flag: bool) -> &mut Self {
        self.symmetric_diacritic_match = flag;
        self
    }
}
