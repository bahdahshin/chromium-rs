// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/sync_invalidation_adapter.h` and `.cc`.

use components_sync_s1::base::sync_invalidation::SyncInvalidation;

/// `SyncInvalidationAdapter`: an invalidation that owns its payload. Acknowledging
/// and dropping it do nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncInvalidationAdapter {
    payload: Vec<u8>,
    /// `None` for an unknown version.
    version: Option<i64>,
}

impl SyncInvalidationAdapter {
    /// `SyncInvalidationAdapter(payload, version)`. The payload is copied, and
    /// may hold any bytes.
    pub fn new(payload: &[u8], version: Option<i64>) -> Self {
        Self {
            payload: payload.to_vec(),
            version,
        }
    }
}

impl SyncInvalidation for SyncInvalidationAdapter {
    fn is_unknown_version(&self) -> bool {
        self.version.is_none()
    }

    fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// `GetVersion`. The C++ DCHECKs that the version is known; the port returns
    /// 0 for an unknown version in a build without debug assertions.
    fn version(&self) -> i64 {
        debug_assert!(self.version.is_some(), "DCHECK(version_.has_value())");
        self.version.unwrap_or(0)
    }

    fn acknowledge(&mut self) {}

    fn drop_invalidation(&mut self) {}
}
