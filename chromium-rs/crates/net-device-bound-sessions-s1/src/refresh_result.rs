// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/refresh_result.h`.

/// `net::device_bound_sessions::RefreshResult`: the outcome of an attempt to
/// refresh a session. The values are persisted to logs, so they must not be
/// renumbered and must not be reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RefreshResult {
    /// Refresh was successful and was triggered by this specific request.
    #[default]
    Refreshed = 0,
    /// Service is now initialized, refresh may still be needed.
    InitializedService = 1,
    /// Refresh endpoint was unreachable.
    Unreachable = 2,
    /// Refresh endpoint served a transient error.
    ServerError = 3,
    /// Refresh failed and session was terminated. No further refresh needed.
    FatalError = 5,
    /// Signing quota exceeded.
    SigningQuotaExceeded = 6,
    /// Refresh was successful for the session, but this specific request did
    /// not trigger it (it was a waiter), a new refresh may still be needed.
    RefreshedAsWaiter = 7,
    /// Transient local signing failure. Examples include canceled key
    /// operations.
    TransientSigningError = 8,
    /// Prewarm check found in-scope session does not need a refresh yet.
    InScopeRefreshNotYetNeeded = 9,
    /// Refresh was abandoned before being sent because every request deferred
    /// on it was destroyed (e.g. canceled).
    Canceled = 10,
}

impl RefreshResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: RefreshResult = RefreshResult::Canceled;
}
