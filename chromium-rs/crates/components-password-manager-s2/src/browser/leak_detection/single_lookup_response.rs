// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/single_lookup_response.h`
//! and `.cc`: the parts of a single-lookup response that the client needs.

/// `SingleLookupResponse`. The fields hold bytes from the server, so they are
/// kept as `Vec<u8>` rather than as text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SingleLookupResponse {
    /// The encrypted prefixes of the leaked credentials that matched.
    pub encrypted_leak_match_prefixes: Vec<Vec<u8>>,
    /// The lookup hash, encrypted again with the server's key.
    pub reencrypted_lookup_hash: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let response = SingleLookupResponse::default();
        assert!(response.encrypted_leak_match_prefixes.is_empty());
        assert!(response.reencrypted_lookup_hash.is_empty());
    }
}
