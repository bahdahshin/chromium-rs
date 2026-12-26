// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `components/autofill/core/browser/suggestions/suggestion.h`
//! that `constants.h` needs: `SuggestionTabIndex`, a `base::StrongAlias<int>`.
//! The rest of `suggestion.h` is not ported in this crate.

/// `SuggestionTabIndex`: `base::StrongAlias<struct SuggestionTabIndexTag, int>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SuggestionTabIndex(pub i32);
