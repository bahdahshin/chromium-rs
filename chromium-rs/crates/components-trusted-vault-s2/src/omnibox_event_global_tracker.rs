// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/omnibox_event_global_tracker.h` and
//! `.cc`.
//!
//! The C++ class is a `base::Singleton` of `OmniboxLog`. `OmniboxLog` is a
//! class of `components/omnibox/browser/omnibox_log.h`, which no crate has, so
//! the tracker is generic over the log type `L`. A caller creates the tracker
//! with [`OmniboxEventGlobalTracker::new`]. `GetInstance` is not ported,
//! because a process-wide singleton of a type parameter cannot be written in
//! Rust without a fixed log type.

use chromium_base::observers::{CallbackList, Subscription};

/// `OmniboxEventGlobalTracker::OnURLOpenedCallbackList`.
pub type OnUrlOpenedCallbackList<L> = CallbackList<L>;

/// `OmniboxEventGlobalTracker`.
pub struct OmniboxEventGlobalTracker<L: 'static> {
    on_url_opened_callback_list: OnUrlOpenedCallbackList<L>,
}

impl<L: 'static> Default for OmniboxEventGlobalTracker<L> {
    fn default() -> Self {
        Self::new()
    }
}

impl<L: 'static> OmniboxEventGlobalTracker<L> {
    /// The C++ private constructor.
    pub fn new() -> Self {
        Self {
            on_url_opened_callback_list: CallbackList::default(),
        }
    }

    /// `RegisterCallback`: registers `cb` to be invoked when the user opens a
    /// URL from the omnibox. The callback is removed when the subscription is
    /// dropped.
    pub fn register_callback(&self, cb: impl Fn(&L) + 'static) -> Subscription {
        self.on_url_opened_callback_list.add(cb)
    }

    /// `OnURLOpened`: notifies all registered callbacks that a URL was opened
    /// from the omnibox.
    pub fn on_url_opened(&self, log: &L) {
        self.on_url_opened_callback_list.notify(log);
    }
}
