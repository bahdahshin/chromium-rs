// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/challenge_result.h`.

/// `net::device_bound_sessions::ChallengeResult`: the result of an attempt to
/// set a challenge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChallengeResult {
    /// Successfully set new challenge.
    #[default]
    Success,
    /// No session_id found in header.
    NoSessionId,
    /// Requested session not found.
    NoSessionMatch,
    /// Request is not allowed to set cookies and therefore not challenges
    /// either.
    CantSetBoundCookie,
}
