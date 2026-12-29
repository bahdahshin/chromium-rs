// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/omnibox_navigation_observer.h`.
//!
//! The C++ class is an interface that an embedder implements, so it is a trait.
//! The C++ comments on its memory management are not ported: in Rust the owner
//! of a boxed observer drops it.

/// `OmniboxNavigationObserver`: monitors omnibox navigations, to trigger
/// behaviours that depend on successful navigations.
pub trait OmniboxNavigationObserver {
    /// Returns true if this observer has seen a pending load since its
    /// creation.
    fn has_seen_pending_load(&self) -> bool;
}
