// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_session_tracker.{h,cc}`.
//!
//! Keeps the ids of the open sessions of a CDM, so that they can be closed
//! together.

use std::collections::HashSet;

use media_base_s11::content_decryption_module::CdmSessionClosedReason;

/// Tracks the session ids that are open. See the module documentation.
#[derive(Debug, Default)]
pub struct CdmSessionTracker {
    session_ids: HashSet<String>,
}

impl CdmSessionTracker {
    /// Creates a tracker with no sessions.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `session_id`. The id must not be tracked already (DCHECK in C++).
    pub fn add_session(&mut self, session_id: &str) {
        debug_assert!(!self.session_ids.contains(session_id));
        self.session_ids.insert(session_id.to_string());
    }

    /// Removes `session_id`.
    ///
    /// # Panics
    ///
    /// Panics if `session_id` is not tracked, as the C++ CHECK does.
    pub fn remove_session(&mut self, session_id: &str) {
        assert!(
            self.session_ids.remove(session_id),
            "CdmSessionTracker::remove_session: unknown session"
        );
    }

    /// Takes every tracked session and calls `session_closed_cb` with each id
    /// and `reason`. The tracker is empty when the callbacks run.
    pub fn close_remaining_sessions(
        &mut self,
        session_closed_cb: &dyn Fn(&str, CdmSessionClosedReason),
        reason: CdmSessionClosedReason,
    ) {
        let session_ids = std::mem::take(&mut self.session_ids);
        for session_id in &session_ids {
            session_closed_cb(session_id, reason);
        }
    }

    /// Returns true if any session is tracked.
    pub fn has_remaining_sessions(&self) -> bool {
        !self.session_ids.is_empty()
    }
}

impl Drop for CdmSessionTracker {
    fn drop(&mut self) {
        debug_assert!(!self.has_remaining_sessions());
    }
}
