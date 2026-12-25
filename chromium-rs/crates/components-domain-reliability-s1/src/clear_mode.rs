// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/clear_mode.h.

/// What to remove when browsing data is cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainReliabilityClearMode {
    /// Clear accumulated beacons (which betray browsing history) but leave
    /// registered contexts intact.
    ClearBeacons,
    /// Clear registered contexts (which can act like cookies).
    ClearContexts,
}
