// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/file_permission_policy.h`.

use std::ops::BitOr;

/// `FilePermissionPolicy`: a set of flags, combined with `|`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FilePermissionPolicy(pub u32);

impl FilePermissionPolicy {
    /// Any access should be always denied.
    pub const ALWAYS_DENY: Self = Self(0x0);
    /// Access is sandboxed, no extra permission check is necessary.
    pub const SANDBOX: Self = Self(1 << 0);
    /// Access should be restricted to read-only.
    pub const READ_ONLY: Self = Self(1 << 1);
    /// Access should be examined by per-file permission policy.
    pub const USE_FILE_PERMISSION: Self = Self(1 << 2);
}

impl BitOr for FilePermissionPolicy {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
