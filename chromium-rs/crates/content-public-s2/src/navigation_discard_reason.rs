// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/navigation_discard_reason.h`.

/// `content::NavigationDiscardReason`: why a navigation was discarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NavigationDiscardReason {
    kNewReloadNavigation,
    kNewHistoryNavigation,
    kNewOtherNavigationBrowserInitiated,
    kNewOtherNavigationRendererInitiated,
    kWillRemoveFrame,
    kExplicitCancellation,
    kInternalCancellation,
    kCommittedNavigation,
    kRenderProcessGone,
    kRenderFrameHostDestruction,
    kNeverStarted,
    kFailedSecurityCheck,
    kNewDuplicateNavigation,
}
