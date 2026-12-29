// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/activation_decision.h`.
//!
//! The values are recorded in UMA, so they must not be renumbered. The C++
//! `ACTIVATION_DECISION_MAX` is the first value after the last one, and it is
//! [`ACTIVATION_DECISION_MAX`].

/// `ActivationDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationDecision {
    /// The activation decision is unknown, or not known yet.
    Unknown = 0,
    /// Subresource filtering was activated.
    Activated = 1,
    /// Did not activate because subresource filtering was disabled by the
    /// highest priority configuration whose activation conditions were met.
    ActivationDisabled = 2,
    /// Did not activate because although there was a configuration whose
    /// activation conditions were met, the root frame URL was allowlisted.
    UrlAllowlisted = 4,
    /// Did not activate because the root frame document URL did not match the
    /// activation conditions of any of enabled configurations.
    ActivationConditionsNotMet = 5,
    /// Activation was forced on the client (e.g. via devtools).
    ForcedActivation = 6,
}

/// `ACTIVATION_DECISION_MAX`: the max value of the enum.
pub const ACTIVATION_DECISION_MAX: i32 = 7;
