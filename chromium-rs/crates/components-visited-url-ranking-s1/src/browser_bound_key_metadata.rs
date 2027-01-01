// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/browser_bound_key_metadata.h` and `.cc`.

use chromium_base::time::Time;

/// `BrowserBoundKeyMetadata`: the metadata of one browser bound key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserBoundKeyMetadata {
    /// The primary key of the metadata: the relying party and the passkey ID.
    pub passkey: RelyingPartyAndCredentialId,
    /// The platform-specific id of the browser bound key.
    pub browser_bound_key_id: Vec<u8>,
    /// The last time the browser bound key was used.
    pub last_used: Time,
}

/// `BrowserBoundKeyMetadata::RelyingPartyAndCredentialId`. The fields are
/// compared in order, as the defaulted `operator<=>` of the C++ does.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct RelyingPartyAndCredentialId {
    /// The relying party associated to the passkey.
    pub relying_party_id: String,
    /// The id of the passkey. It is bytes, not text.
    pub credential_id: Vec<u8>,
}

impl RelyingPartyAndCredentialId {
    /// `RelyingPartyAndCredentialId(relying_party_id, credential_id)`.
    pub fn new(relying_party_id: String, credential_id: Vec<u8>) -> Self {
        Self {
            relying_party_id,
            credential_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering_compares_relying_party_then_credential() {
        let a = RelyingPartyAndCredentialId::new("a.example".to_owned(), vec![2]);
        let b = RelyingPartyAndCredentialId::new("a.example".to_owned(), vec![3]);
        let c = RelyingPartyAndCredentialId::new("b.example".to_owned(), vec![0]);
        assert!(a < b);
        assert!(b < c);
    }

    #[test]
    fn default_metadata_is_empty() {
        let metadata = BrowserBoundKeyMetadata::default();
        assert!(metadata.passkey.relying_party_id.is_empty());
        assert!(metadata.passkey.credential_id.is_empty());
        assert!(metadata.browser_bound_key_id.is_empty());
        assert!(metadata.last_used.is_null());
    }
}
