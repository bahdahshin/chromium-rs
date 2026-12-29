// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/ensemble_matcher.{h,cc}`.
//!
//! The C++ class `EnsembleMatcher` is split in two: the [`EnsembleMatcher`]
//! trait has the virtual `RunMatch()` and the accessors, and
//! [`EnsembleMatcherState`] holds the matches and the number of identical
//! matches that every implementation keeps. [`EnsembleMatcherState::trim`] is
//! the C++ `Trim()`.

use components_signin_s1::buffer_view::ConstBufferView;
use components_signin_s1::image_utils::{ElementMatch, ExecutableType};

/// The matching strategies. `run_match` is the C++ `RunMatch()`: it returns
/// whether the match was successful, and should be called at most once per
/// instance.
pub trait EnsembleMatcher {
    /// Matches the elements of `new_image` with those of `old_image`.
    fn run_match(&mut self, old_image: ConstBufferView<'_>, new_image: ConstBufferView<'_>)
        -> bool;

    /// The matched pairs, as the C++ `matches()` returns them.
    fn matches(&self) -> &[ElementMatch];

    /// The number of identical matches, which are not in [`Self::matches`].
    fn num_identical(&self) -> usize;
}

/// The state that every [`EnsembleMatcher`] keeps: the matched pairs and the
/// number of identical matches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnsembleMatcherState {
    // A list of matched pairs, where the list of "new" elements have increasing
    // offsets and don't overlap. May be empty.
    matches: Vec<ElementMatch>,
    // Number of identical matches found in match candidates. These are
    // excluded from `matches`.
    num_identical: usize,
}

impl EnsembleMatcherState {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// The matched pairs.
    pub fn matches(&self) -> &[ElementMatch] {
        &self.matches
    }

    /// The number of identical matches.
    pub fn num_identical(&self) -> usize {
        self.num_identical
    }

    /// `set_matches()`.
    pub fn set_matches(&mut self, matches: Vec<ElementMatch>) {
        self.matches = matches;
    }

    /// `set_num_identical()`.
    pub fn set_num_identical(&mut self, num_identical: usize) {
        self.num_identical = num_identical;
    }

    /// `Trim()`: post-processes the matches to remove potentially unfavorable
    /// entries.
    ///
    /// Trim rule: If more than one DEX file is found, all DEX matches are
    /// ignored. MultiDex is not supported, so forcing matches of DEX files and
    /// patching them separately can give a larger patch than naive patching.
    pub fn trim(&mut self) {
        let num_dex = self
            .matches
            .iter()
            .filter(|m| m.exe_type() == ExecutableType::Dex)
            .count();
        if num_dex > 1 {
            // The C++ logs a warning here, which is left out.
            self.matches.retain(|m| m.exe_type() != ExecutableType::Dex);
        }
    }
}
