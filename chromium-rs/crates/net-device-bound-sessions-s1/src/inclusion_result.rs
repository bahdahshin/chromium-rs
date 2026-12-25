// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/inclusion_result.h`.

/// `net::device_bound_sessions::InclusionResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InclusionResult {
    /// Definitely do not defer a request on behalf of this DBSC session.
    #[default]
    Exclude = 0,
    /// Consider a request eligible for deferral on behalf of this session, if
    /// other conditions are met.
    Include = 1,
}
