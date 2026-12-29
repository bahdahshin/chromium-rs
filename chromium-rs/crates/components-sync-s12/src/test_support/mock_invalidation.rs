// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/test/mock_invalidation.h` and `.cc`.

use components_sync_s1::base::sync_invalidation::SyncInvalidation;

/// `MockInvalidation`: an invalidation with a fixed version and payload, or
/// an unknown-version invalidation. Acknowledging and dropping do nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockInvalidation {
    is_unknown_version: bool,
    version: i64,
    payload: Vec<u8>,
}

impl MockInvalidation {
    /// `BuildUnknownVersion()`.
    pub fn build_unknown_version() -> Box<MockInvalidation> {
        Box::new(MockInvalidation {
            is_unknown_version: true,
            version: -1,
            payload: Vec::new(),
        })
    }

    /// `Build(version, payload)`.
    pub fn build(version: i64, payload: &str) -> Box<MockInvalidation> {
        Box::new(MockInvalidation {
            is_unknown_version: false,
            version,
            payload: payload.as_bytes().to_vec(),
        })
    }
}

impl SyncInvalidation for MockInvalidation {
    fn is_unknown_version(&self) -> bool {
        self.is_unknown_version
    }

    fn payload(&self) -> &[u8] {
        &self.payload
    }

    fn version(&self) -> i64 {
        // `CHECK(!is_unknown_version_)` in C++.
        assert!(!self.is_unknown_version);
        self.version
    }

    fn acknowledge(&mut self) {}

    fn drop_invalidation(&mut self) {}
}
