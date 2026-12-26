// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The scope of a policy or remote command invalidation.
//!
//! Ports `components/policy/core/common/cloud/policy_invalidation_scope.h`.

/// Specifies the scope of a policy or remote command which handler is
/// responsible for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PolicyInvalidationScope {
    User,
    Device,
    DeviceLocalAccount,
    CBCM,
}
