// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/safe_browsing_sync_observer.h`.
//!
//! The header has only the interface. The implementation is in another
//! slice.

use std::rc::Rc;

/// `SafeBrowsingSyncObserver::Callback`, a `base::RepeatingCallback<void()>`.
pub type Callback = Rc<dyn Fn()>;

/// `SafeBrowsingSyncObserver`.
pub trait SafeBrowsingSyncObserver {
    /// Starts to observe history sync state changed events. `callback` runs
    /// when the history sync state has changed. It can run many times.
    fn observe_history_sync_state_changed(&mut self, callback: Callback);
}
