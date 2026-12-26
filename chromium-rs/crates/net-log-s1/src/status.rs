// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::StorageAccessApiStatus` from `net/storage_access_api/status.h`.

/// Whether a context has opted into unpartitioned cookie access through the
/// Storage Access API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageAccessApiStatus {
    /// The context has not opted in.
    None,
    /// The context has opted in through the API.
    AccessViaApi,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_differ() {
        assert_ne!(
            StorageAccessApiStatus::None,
            StorageAccessApiStatus::AccessViaApi
        );
    }
}
