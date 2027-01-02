// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The two enums of `components/shared_highlighting/core/common/shared_highlighting_metrics.h`
//! that [`crate::link_to_text_mojom_traits`] converts. The other enums and the
//! metric functions of that header are not ported here.

/// `shared_highlighting::LinkGenerationReadyStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LinkGenerationReadyStatus {
    /// The link was requested before the generation was ready.
    RequestedBeforeReady = 0,
    /// The link was requested after the generation was ready.
    RequestedAfterReady = 1,
}

/// `shared_highlighting::LinkGenerationError`. The values are those of the
/// header, with `kNone` at -1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LinkGenerationError {
    None = -1,
    IncorrectSelector = 0,
    NoRange = 1,
    NoContext = 2,
    ContextExhausted = 3,
    ContextLimitReached = 4,
    EmptySelection = 5,
    TabHidden = 6,
    OmniboxNavigation = 7,
    TabCrash = 8,
    Unknown = 9,
    IFrame = 10,
    Timeout = 11,
    BlockList = 12,
    NoRemoteConnection = 13,
    NotGenerated = 14,
    NotScrolled = 15,
}

impl LinkGenerationError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotScrolled;
}
