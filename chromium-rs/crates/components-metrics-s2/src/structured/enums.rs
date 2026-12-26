// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/enums.h`.

/// `metrics::structured::IdType`: the identifier attached to an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdType {
    /// Events are attached to a per-event (or per-project) id.
    ProjectId = 0,
    /// Events are attached to the UMA client_id.
    UmaId = 1,
    /// Events are attached to no id.
    Unidentified = 2,
}

/// `metrics::structured::IdScope`: whether an identifier differs for each
/// profile, or is shared by all profiles on a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdScope {
    PerProfile = 0,
    PerDevice = 1,
}
