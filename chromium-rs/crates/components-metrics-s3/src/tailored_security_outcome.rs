// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/tailored_security_service/
//! tailored_security_outcome.h`.

/// The outcome of displaying a prompt to the user when the account tailored
/// security bit changes. The values are persisted to logs, so they must not be
/// renumbered and must not be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TailoredSecurityOutcome {
    Accepted = 0,
    Dismissed = 1,
    Settings = 2,
    Shown = 3,
    Rejected = 4,
    ClosedByAnotherDialog = 5,
}

/// `TailoredSecurityOutcome::kMaxValue`.
pub const TAILORED_SECURITY_OUTCOME_MAX_VALUE: TailoredSecurityOutcome =
    TailoredSecurityOutcome::ClosedByAnotherDialog;
