// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/metrics_enums.h`.

/// Events related to data list suggestions. Used for debugging the feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AutofillDataListEvents {
    DataListSuggestionsShown = 0,
    DataListOptionsParsed = 1,
    DataListSuggestionsUpdated = 2,
    DataListSuggestionsInserted = 3,
}

impl AutofillDataListEvents {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DataListSuggestionsInserted;
}
