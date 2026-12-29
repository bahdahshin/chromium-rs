// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/actions/omnibox_action_concepts.h`.

/// `OmniboxActionId`. Some values are obsolete, but keep their numbers, since
/// they are recorded in metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OmniboxActionId {
    Unknown = 0,
    Pedal = 1,
    HistoryClusters = 2,
    ActionInSuggest = 3,
    TabSwitch = 4,
    ExtensionAction = 5,
    ContextualSearchFulfillment = 6,
    /// Obsolete.
    ContextualSearchAskAboutPage = 7,
    /// Obsolete.
    ContextualSearchSelectRegion = 8,
    ContextualSearchOpenLens = 9,
    /// Obsolete.
    StarterPackBookmarks = 10,
    /// Obsolete.
    StarterPackHistory = 11,
    /// Obsolete.
    StarterPackTabs = 12,
    /// Obsolete.
    StarterPackAiMode = 13,
    SiteSearch = 14,
    CrossDeviceTab = 15,
}

/// `OmniboxActionId::LAST`: one past the last value.
pub const OMNIBOX_ACTION_ID_LAST: i32 = 16;
