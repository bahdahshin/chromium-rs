// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/autocomplete_enums.h`.

/// `AutocompleteStopReason`: why the autocomplete stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutocompleteStopReason {
    Clobbered,
    Interaction,
    Inactivity,
}

/// `KeywordState`: whether the omnibox is in keyword mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeywordState {
    /// Not in keyword mode.
    None,
    /// Show the chip to enter keyword mode.
    Hint,
    /// In keyword mode.
    Keyword,
}
