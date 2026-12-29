// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/prewarm_trigger.h`.

/// `PrewarmTrigger`: the source of a prewarm trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrewarmTrigger {
    /// Triggered when the user focuses on the omnibox on the New Tab Page.
    ZeroSuggest,
    /// Triggered upon the first interaction with the omnibox.
    UserInteraction,
}
