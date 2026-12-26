// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/account_managed_status_finder_outcome.h`.

/// The result of finding whether an account is managed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum AccountManagedStatusFinderOutcome {
    Pending = 0,
    Error = 1,
    ConsumerGmail = 2,
    ConsumerWellKnown = 3,
    ConsumerNotWellKnown = 4,
    EnterpriseGoogleDotCom = 5,
    Enterprise = 6,
    Timeout = 7,
}

impl AccountManagedStatusFinderOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: AccountManagedStatusFinderOutcome =
        AccountManagedStatusFinderOutcome::Timeout;
}
