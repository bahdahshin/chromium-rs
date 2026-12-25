// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_isolation_key.h` and
//! `net/base/network_isolation_key.cc`: the key that partitions network state
//! by the top frame site, the frame site, an optional nonce and a partition.

use std::fmt;
use std::rc::Rc;

use chromium_base::token::UnguessableToken;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::network_isolation_partition::{
    network_isolation_partition_to_debug_string, NetworkIsolationPartition,
};

/// The shared state of a key: `NetworkIsolationKey::Data`. Keys are compared
/// by value, in the order of the fields, as the C++ `std::tie` comparison does.
///
/// An empty key has no top frame site, and then the frame site and the nonce
/// are also empty.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Data {
    pub top_frame_site: Option<SchemefulSite>,
    pub frame_site: Option<SchemefulSite>,
    pub nonce: Option<UnguessableToken>,
    pub network_isolation_partition: NetworkIsolationPartition,
}

impl Data {
    /// `Data(PassKey<Data>)`: the empty data, in the general partition.
    fn empty() -> Self {
        Self {
            top_frame_site: None,
            frame_site: None,
            nonce: None,
            network_isolation_partition: NetworkIsolationPartition::General,
        }
    }

    /// `Data(top, frame, nonce, partition)`. `None` where the C++ `CHECK`s
    /// fail: an empty key must have no frame site and no nonce, and any other
    /// key must have a frame site.
    fn new(
        top_frame_site: Option<SchemefulSite>,
        frame_site: Option<SchemefulSite>,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Option<Self> {
        if top_frame_site.is_none() {
            if frame_site.is_some() || nonce.is_some() {
                return None;
            }
        } else if frame_site.is_none() {
            return None;
        }
        Some(Self {
            top_frame_site,
            frame_site,
            nonce,
            network_isolation_partition,
        })
    }

    /// `is_empty()`: true if there is no top frame site.
    fn is_empty(&self) -> bool {
        self.top_frame_site.is_none()
    }
}

/// `GetNetworkIsolationPartitionStringForCacheKey()`: the partition as its
/// integer value, which is what a cache key stores.
fn get_network_isolation_partition_string_for_cache_key(
    network_isolation_partition: NetworkIsolationPartition,
) -> String {
    (network_isolation_partition as i32).to_string()
}

thread_local! {
    /// The shared empty data of `GetEmptyData()`. The data holds `Rc`s of
    /// `Origin`, so it is kept per thread, not in a static.
    static EMPTY_DATA: Rc<Data> = Rc::new(Data::empty());
}

/// `GetEmptyData()`: one shared empty data per thread, as in C++.
fn empty_data() -> Rc<Data> {
    EMPTY_DATA.with(Rc::clone)
}

/// `net::NetworkIsolationKey`: partitions network state by the sites of the
/// top frame and of the frame, an optional nonce, and a partition.
///
/// The data is shared, as the C++ `scoped_refptr` shares it. Keys compare
/// equal when their data is equal.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetworkIsolationKey {
    data: Rc<Data>,
}

impl NetworkIsolationKey {
    /// `NetworkIsolationKey(top_frame_site, frame_site, nonce, partition)`.
    ///
    /// Returns `None` where the C++ `CHECK` fails: a nonce that is empty.
    pub fn new(
        top_frame_site: SchemefulSite,
        frame_site: SchemefulSite,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Option<Self> {
        if nonce.is_some_and(|nonce| nonce.token().is_zero()) {
            return None;
        }
        let data = Data::new(
            Some(top_frame_site),
            Some(frame_site),
            nonce,
            network_isolation_partition,
        )?;
        Some(Self::from_valid_data(Rc::new(data)))
    }

    /// `NetworkIsolationKey(const scoped_refptr<const Data>&)`, for data that
    /// is already known to be valid. Its nonce is not empty.
    fn from_valid_data(data: Rc<Data>) -> Self {
        Self { data }
    }

    /// `CreateEmptyWithPartition()`: an empty key in the given partition.
    pub fn create_empty_with_partition(
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Self {
        let mut data = Data::empty();
        data.network_isolation_partition = network_isolation_partition;
        Self::from_valid_data(Rc::new(data))
    }

    /// `CreateTransientForTesting()`: a key whose sites have opaque origins.
    pub fn create_transient_for_testing() -> Self {
        let site_with_opaque_origin = SchemefulSite::default();
        let data = Data {
            top_frame_site: Some(site_with_opaque_origin.clone()),
            frame_site: Some(site_with_opaque_origin),
            nonce: None,
            network_isolation_partition: NetworkIsolationPartition::General,
        };
        Self::from_valid_data(Rc::new(data))
    }

    /// `CreateWithNewFrameSite(new_frame_site)`: the same key with another
    /// frame site. An empty key gives an empty key.
    pub fn create_with_new_frame_site(&self, new_frame_site: &SchemefulSite) -> Self {
        if self.data.is_empty() {
            return Self::default();
        }
        let data = Data {
            top_frame_site: self.data.top_frame_site.clone(),
            frame_site: Some(new_frame_site.clone()),
            nonce: self.data.nonce,
            network_isolation_partition: self.data.network_isolation_partition,
        };
        Self::from_valid_data(Rc::new(data))
    }

    /// `ToCacheKeyString()`: the key as a string for a cache, or `None` for a
    /// transient key. The general partition is not in the string.
    pub fn to_cache_key_string(&self) -> Option<String> {
        if self.is_transient() {
            return None;
        }
        let top = self.data.top_frame_site.as_ref()?;
        let frame = self.data.frame_site.as_ref()?;
        let partition =
            if self.get_network_isolation_partition() == NetworkIsolationPartition::General {
                String::new()
            } else {
                format!(
                    " {}",
                    get_network_isolation_partition_string_for_cache_key(
                        self.get_network_isolation_partition()
                    )
                )
            };
        Some(format!(
            "{} {}{}",
            String::from_utf8_lossy(&top.serialize()),
            String::from_utf8_lossy(&frame.serialize()),
            partition
        ))
    }

    /// `ToDebugString()`: the key for a person to read.
    pub fn to_debug_string(&self) -> String {
        let partition = if self.get_network_isolation_partition()
            == NetworkIsolationPartition::General
        {
            String::new()
        } else {
            format!(
                " ({})",
                network_isolation_partition_to_debug_string(self.get_network_isolation_partition())
            )
        };
        if self.data.is_empty() {
            return format!("null null{partition}");
        }
        let top = self
            .data
            .top_frame_site
            .as_ref()
            .map(|site| String::from_utf8_lossy(&site.get_debug_string()).into_owned())
            .unwrap_or_default();
        let frame = self
            .data
            .frame_site
            .as_ref()
            .map(|site| String::from_utf8_lossy(&site.get_debug_string()).into_owned())
            .unwrap_or_default();
        let nonce = match self.get_nonce() {
            Some(nonce) => format!(" (with nonce {nonce})"),
            None => String::new(),
        };
        format!("{top} {frame}{nonce}{partition}")
    }

    /// `IsTransient()`: true if the key is empty or opaque.
    pub fn is_transient(&self) -> bool {
        if self.is_empty() {
            return true;
        }
        self.is_opaque()
    }

    /// `GetTopFrameSite()`: the top frame site, or `None` for an empty key.
    pub fn get_top_frame_site(&self) -> Option<&SchemefulSite> {
        self.data.top_frame_site.as_ref()
    }

    /// `GetFrameSiteForTesting()`.
    pub fn get_frame_site_for_testing(&self) -> Option<SchemefulSite> {
        self.get_frame_site().cloned()
    }

    /// `GetFrameSiteForSerialization()`. The C++ pass key, which limits the
    /// callers to the Mojo serializer, is not kept. A `CHECK` that the key is
    /// not empty gives `None` here for an empty key.
    pub fn get_frame_site_for_serialization(&self) -> Option<&SchemefulSite> {
        if self.is_empty() {
            return None;
        }
        self.data.frame_site.as_ref()
    }

    /// `GetFrameSiteForCookiePartitionKey()`. The pass key is not kept, and the
    /// `CHECK` that the key is not empty gives `None`, as above.
    pub fn get_frame_site_for_cookie_partition_key(&self) -> Option<&SchemefulSite> {
        if self.is_empty() {
            return None;
        }
        self.data.frame_site.as_ref()
    }

    /// `GetFrameSiteForNetworkAnonymizationKey()`. The pass key is not kept.
    pub fn get_frame_site_for_network_anonymization_key(&self) -> Option<&SchemefulSite> {
        self.data.frame_site.as_ref()
    }

    /// `GetNonce()`.
    pub fn get_nonce(&self) -> Option<&UnguessableToken> {
        self.data.nonce.as_ref()
    }

    /// `GetNetworkIsolationPartition()`.
    pub fn get_network_isolation_partition(&self) -> NetworkIsolationPartition {
        self.data.network_isolation_partition
    }

    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// `IsOpaque()`: true if a site is opaque, or the key has a nonce.
    fn is_opaque(&self) -> bool {
        if self
            .data
            .top_frame_site
            .as_ref()
            .is_some_and(SchemefulSite::opaque)
        {
            return true;
        }
        if self
            .data
            .frame_site
            .as_ref()
            .is_some_and(SchemefulSite::opaque)
        {
            return true;
        }
        self.data.nonce.is_some()
    }

    /// `GetFrameSite()`: the frame site, or `None` for an empty key.
    fn get_frame_site(&self) -> Option<&SchemefulSite> {
        self.data.frame_site.as_ref()
    }
}

/// `NetworkIsolationKey()`: the empty key, in the general partition.
impl Default for NetworkIsolationKey {
    fn default() -> Self {
        Self::from_valid_data(empty_data())
    }
}

/// `operator<<`: writes the debug string.
impl fmt::Display for NetworkIsolationKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_debug_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::SystemRandom;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn hash_of(key: &NetworkIsolationKey) -> u64 {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn empty_key() {
        let key = NetworkIsolationKey::default();
        assert!(key.is_empty());
        assert_eq!(None, key.to_cache_key_string());
        assert!(key.is_transient());
        assert_eq!("null null", key.to_debug_string());
        assert_eq!(None, key.get_top_frame_site());
        assert_eq!(None, key.get_frame_site_for_testing());
        assert_eq!(None, key.get_frame_site_for_serialization());
        assert_eq!(None, key.get_frame_site_for_cookie_partition_key());
        assert_eq!(None, key.get_frame_site_for_network_anonymization_key());
        assert_eq!(None, key.get_nonce());
        assert_eq!(
            NetworkIsolationPartition::General,
            key.get_network_isolation_partition()
        );
    }

    #[test]
    fn create_empty_with_partition() {
        let key = NetworkIsolationKey::create_empty_with_partition(
            NetworkIsolationPartition::DnsOverHttps,
        );
        assert!(key.is_empty());
        assert!(key.is_transient());
        assert_eq!(
            NetworkIsolationPartition::DnsOverHttps,
            key.get_network_isolation_partition()
        );
        assert_eq!(None, key.to_cache_key_string());
        assert_eq!("null null (dns over https)", key.to_debug_string());

        let same_key = NetworkIsolationKey::create_empty_with_partition(
            NetworkIsolationPartition::DnsOverHttps,
        );
        assert_eq!(key, same_key);
        assert_eq!(hash_of(&key), hash_of(&same_key));

        let other_key = NetworkIsolationKey::create_empty_with_partition(
            NetworkIsolationPartition::FedCmUncredentialedRequests,
        );
        assert_ne!(key, other_key);
        // Different from the general empty key.
        assert_ne!(key, NetworkIsolationKey::default());
    }

    #[test]
    fn empty_keys_order_by_partition() {
        let general = NetworkIsolationKey::default();
        let dns = NetworkIsolationKey::create_empty_with_partition(
            NetworkIsolationPartition::DnsOverHttps,
        );
        // The top frame site is absent in both, so the partition decides, as
        // in the C++ comparison of the data.
        assert!(general < dns);
        assert!(!(dns < general));
    }

    #[test]
    fn create_with_new_frame_site_of_empty_key_is_empty() {
        let key = NetworkIsolationKey::create_empty_with_partition(
            NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone,
        );
        let site = SchemefulSite::default();
        let result = key.create_with_new_frame_site(&site);
        assert!(result.is_empty());
        assert_eq!(
            NetworkIsolationPartition::General,
            result.get_network_isolation_partition()
        );
    }

    #[test]
    fn new_rejects_frame_site_without_top_frame_site_data() {
        // The invariants of `Data` are the C++ `CHECK`s of its constructor.
        assert!(Data::new(
            None,
            Some(SchemefulSite::default()),
            None,
            NetworkIsolationPartition::General
        )
        .is_none());
        assert!(Data::new(None, None, None, NetworkIsolationPartition::General).is_some());
        assert!(Data::new(
            Some(SchemefulSite::default()),
            None,
            None,
            NetworkIsolationPartition::General
        )
        .is_none());
        assert!(Data::new(
            Some(SchemefulSite::default()),
            Some(SchemefulSite::default()),
            None,
            NetworkIsolationPartition::General
        )
        .is_some());
    }

    #[test]
    fn nonce_is_kept_and_makes_the_key_transient() {
        let nonce = UnguessableToken::create(&SystemRandom);
        let key = NetworkIsolationKey::new(
            SchemefulSite::default(),
            SchemefulSite::default(),
            Some(nonce),
            NetworkIsolationPartition::General,
        )
        .expect("a non-empty nonce is valid");
        assert_eq!(Some(&nonce), key.get_nonce());
        assert!(key.is_transient());
        assert_eq!(None, key.to_cache_key_string());
        let copy = key.create_with_new_frame_site(&SchemefulSite::default());
        assert_eq!(Some(&nonce), copy.get_nonce());
    }

    #[test]
    fn transient_for_testing_is_not_empty() {
        let key = NetworkIsolationKey::create_transient_for_testing();
        assert!(!key.is_empty());
        assert!(key.is_transient());
        assert_eq!(key, key.clone());
    }

    #[test]
    fn two_transient_for_testing_keys_differ_as_in_cpp() {
        // Each opaque site has its own nonce, so the keys are not equal.
        let first = NetworkIsolationKey::create_transient_for_testing();
        let second = NetworkIsolationKey::create_transient_for_testing();
        assert_ne!(first, second);
    }
}
