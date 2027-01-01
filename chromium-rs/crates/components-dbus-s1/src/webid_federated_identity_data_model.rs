// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webid/federated_identity_data_model.h` and `.cc`.

use url_s3::origin::Origin;

/// The key of one stored federated identity record. It is the C++
/// `webid::FederatedIdentityDataModel::DataKey`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DataKey {
    relying_party_requester: Origin,
    relying_party_embedder: Origin,
    identity_provider: Origin,
    account_id: String,
}

impl DataKey {
    /// Makes a key. The origins must not be opaque and the account id must not
    /// be empty; the C++ code `DCHECK`s these, and so does this function in
    /// debug builds.
    pub fn new(
        relying_party_requester: Origin,
        relying_party_embedder: Origin,
        identity_provider: Origin,
        account_id: String,
    ) -> Self {
        debug_assert!(!relying_party_requester.opaque());
        debug_assert!(!relying_party_embedder.opaque());
        debug_assert!(!identity_provider.opaque());
        debug_assert!(!account_id.is_empty());
        Self {
            relying_party_requester,
            relying_party_embedder,
            identity_provider,
            account_id,
        }
    }

    /// The relying party that made the request.
    pub fn relying_party_requester(&self) -> &Origin {
        &self.relying_party_requester
    }

    /// The relying party that embeds the requester.
    pub fn relying_party_embedder(&self) -> &Origin {
        &self.relying_party_embedder
    }

    /// The identity provider.
    pub fn identity_provider(&self) -> &Origin {
        &self.identity_provider
    }

    /// The account id.
    pub fn account_id(&self) -> &str {
        &self.account_id
    }
}

/// The storage of federated identity data. `webid::FederatedIdentityDataModel`
/// in C++, an interface whose implementation is elsewhere.
pub trait FederatedIdentityDataModel {
    /// Calls `callback` with every stored key.
    fn get_all_data_keys(&mut self, callback: Box<dyn FnOnce(Vec<DataKey>)>);

    /// Removes the data of `data_key`, then calls `callback`.
    fn remove_federated_identity_data_by_data_key(
        &mut self,
        data_key: &DataKey,
        callback: Box<dyn FnOnce()>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(host: &str) -> Origin {
        Origin::create_from_normalized_tuple(b"https".to_vec(), host.as_bytes().to_vec(), 443)
    }

    #[test]
    fn keys_order_by_each_field_in_turn() {
        let a = DataKey::new(
            origin("a.test"),
            origin("b.test"),
            origin("idp.test"),
            "account".to_string(),
        );
        let b = DataKey::new(
            origin("a.test"),
            origin("b.test"),
            origin("idp.test"),
            "zzz".to_string(),
        );
        assert!(a < b);
        assert_ne!(a, b);
        assert_eq!(a.account_id(), "account");
    }
}
