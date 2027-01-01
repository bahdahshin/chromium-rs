// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/preconnect_request.{h,cc}`.
//!
//! The C++ test that enables `PartitionConnectionsByNetworkIsolationKey` is
//! not ported: the feature constant is in `net-base-s3`, which this crate does
//! not depend on.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::token::UnguessableToken;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use services_network_s1::constants::get_noop_network_restrictions_id;
use url_s3::origin::Origin;

/// `content::PreconnectRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreconnectRequest {
    pub origin: Origin,
    /// Zero means that only the host is preresolved.
    pub num_sockets: i32,
    pub allow_credentials: bool,
    /// The key that network requests for the preconnected URL are expected to
    /// use. A request with a different key may not use the socket. It has no
    /// effect when `num_sockets` is zero.
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub network_restrictions_id: UnguessableToken,
}

impl PreconnectRequest {
    /// The constructor with an explicit `network_restrictions_id`.
    ///
    /// # Panics
    ///
    /// Panics when `num_sockets` is negative (`CHECK_GE`), or when the network
    /// anonymization key is empty while partitioning is enabled (`CHECK`).
    pub fn new(
        origin: Origin,
        num_sockets: i32,
        network_anonymization_key: NetworkAnonymizationKey,
        network_restrictions_id: UnguessableToken,
        features: &FeatureList,
    ) -> Self {
        assert!(num_sockets >= 0, "num_sockets must not be negative");
        assert!(
            !network_anonymization_key.is_empty()
                || !NetworkAnonymizationKey::is_partitioning_enabled(features),
            "an empty network anonymization key needs partitioning to be disabled"
        );
        Self {
            origin,
            num_sockets,
            allow_credentials: true,
            network_anonymization_key,
            network_restrictions_id,
        }
    }

    /// The C++ default argument: `network_restrictions_id` is
    /// `network::GetNoOpNetworkRestrictionsId()`.
    ///
    /// # Panics
    ///
    /// The same as `new`, and when `command_line` has a `--type` switch.
    pub fn with_noop_network_restrictions_id(
        origin: Origin,
        num_sockets: i32,
        network_anonymization_key: NetworkAnonymizationKey,
        features: &FeatureList,
        command_line: &CommandLine,
    ) -> Self {
        Self::new(
            origin,
            num_sockets,
            network_anonymization_key,
            get_noop_network_restrictions_id(command_line),
            features,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> Origin {
        Origin::create_from_normalized_tuple(b"https".to_vec(), b"example.test".to_vec(), 443)
    }

    #[test]
    fn constructor_keeps_the_fields() {
        let key = NetworkAnonymizationKey::new();
        let id = UnguessableToken::deserialize(1, 2).expect("non-zero token");
        let request = PreconnectRequest::new(origin(), 3, key.clone(), id, &FeatureList::default());
        assert_eq!(request.origin, origin());
        assert_eq!(request.num_sockets, 3);
        assert!(request.allow_credentials);
        assert_eq!(request.network_anonymization_key, key);
        assert_eq!(request.network_restrictions_id, id);
    }

    #[test]
    fn zero_sockets_means_preresolve_only() {
        let id = UnguessableToken::deserialize(1, 2).expect("non-zero token");
        let request = PreconnectRequest::new(
            origin(),
            0,
            NetworkAnonymizationKey::new(),
            id,
            &FeatureList::default(),
        );
        assert_eq!(request.num_sockets, 0);
    }

    #[test]
    #[should_panic]
    fn negative_sockets_is_a_check_failure() {
        let id = UnguessableToken::deserialize(1, 2).expect("non-zero token");
        let _ = PreconnectRequest::new(
            origin(),
            -1,
            NetworkAnonymizationKey::new(),
            id,
            &FeatureList::default(),
        );
    }
}
