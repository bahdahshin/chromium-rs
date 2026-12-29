// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `CTPolicyCompliance` enum of `net/cert/ct_policy_status.h`.
//! The header has no crate yet, so only the enum is here.

/// Whether a connection complied with the Certificate Transparency policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum CtPolicyCompliance {
    /// The connection complied by including SCTs that satisfy the policy.
    CompliesViaScts = 0,
    /// The connection did not have enough SCTs to comply.
    NotEnoughScts = 1,
    /// The connection did not have diverse enough SCTs to comply.
    NotDiverseScts = 2,
    /// The build is not timely, so the log information may be out of date.
    BuildNotTimely = 3,
    /// Compliance details are not available, for example because a resource
    /// was loaded from the disk cache.
    ComplianceDetailsNotAvailable = 4,
}

impl Default for CtPolicyCompliance {
    /// The value that `SSLInfo` starts with.
    fn default() -> Self {
        CtPolicyCompliance::ComplianceDetailsNotAvailable
    }
}
