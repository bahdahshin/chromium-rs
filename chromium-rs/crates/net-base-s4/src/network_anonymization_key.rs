// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_anonymization_key.h` and
//! `net/base/network_anonymization_key.cc`.
//!
//! The C++ key shares its data through a reference counted pointer. Here the
//! data is stored by value, which has the same comparisons and hashes.
//!
//! The C++ code reads `base::FeatureList::GetInstance()` and a process global
//! flag. Here the feature list is passed in, and the flag is a static atomic.
//! `PartitionByDefault` takes whether the feature was overridden, because
//! [`FeatureList`] does not say so.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use chromium_base::feature::FeatureList;
use chromium_base::token::UnguessableToken;
use chromium_base::value::Value;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::network_isolation_partition::{
    network_isolation_partition_from_int, network_isolation_partition_to_debug_string,
    NetworkIsolationPartition,
};
use net_base_s3::features;
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use url_s2::url_util::UrlFunctions;

/// The partition that `IsPartitioningEnabled` checks by default.
static G_PARTITION_BY_DEFAULT: AtomicBool = AtomicBool::new(false);

/// Set once `IsPartitioningEnabled` has been called, so that `PartitionByDefault`
/// cannot change the answer after that.
static G_PARTITION_BY_DEFAULT_LOCKED: AtomicBool = AtomicBool::new(false);

/// The data of a key. It is immutable once made.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Data {
    top_frame_site: Option<SchemefulSite>,
    is_cross_site: bool,
    nonce: Option<UnguessableToken>,
    network_isolation_partition: NetworkIsolationPartition,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            top_frame_site: None,
            is_cross_site: false,
            nonce: None,
            network_isolation_partition: NetworkIsolationPartition::General,
        }
    }
}

impl Data {
    fn is_empty(&self) -> bool {
        self.top_frame_site.is_none()
    }
}

/// Partitions the network state, such as connections and caches.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetworkAnonymizationKey {
    data: Data,
}

impl NetworkAnonymizationKey {
    /// Creates an empty key, the same as `NetworkAnonymizationKey()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty key that has `network_isolation_partition`.
    pub fn create_empty_with_partition(
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Self {
        Self::from_data(None, false, None, network_isolation_partition)
    }

    /// Creates a key for a same-site top frame.
    pub fn create_same_site(top_frame_site: SchemefulSite) -> Self {
        Self::from_data(
            Some(top_frame_site),
            false,
            None,
            NetworkIsolationPartition::General,
        )
    }

    /// Creates a key for a cross-site top frame.
    pub fn create_cross_site(top_frame_site: SchemefulSite) -> Self {
        Self::from_data(
            Some(top_frame_site),
            true,
            None,
            NetworkIsolationPartition::General,
        )
    }

    /// Creates a key from the top frame site and the frame site. It is cross-site
    /// when the two sites differ.
    pub fn create_from_frame_site(
        top_frame_site: &SchemefulSite,
        frame_site: &SchemefulSite,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Self {
        let is_cross_site = top_frame_site != frame_site;
        Self::from_data(
            Some(top_frame_site.clone()),
            is_cross_site,
            nonce,
            network_isolation_partition,
        )
    }

    /// Creates a key from a network isolation key.
    pub fn create_from_network_isolation_key(network_isolation_key: &NetworkIsolationKey) -> Self {
        let top = network_isolation_key.get_top_frame_site();
        let frame = network_isolation_key.get_frame_site_for_network_anonymization_key();
        Self::from_data(
            top.cloned(),
            top != frame,
            network_isolation_key.get_nonce().copied(),
            network_isolation_key.get_network_isolation_partition(),
        )
    }

    /// Creates a key from the top frame site, cross-site or not, with the nonce
    /// and the partition.
    pub fn create_from_parts(
        top_frame_site: SchemefulSite,
        is_cross_site: bool,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Self {
        Self::from_data(
            Some(top_frame_site),
            is_cross_site,
            nonce,
            network_isolation_partition,
        )
    }

    /// Creates a transient key, with an opaque top frame site.
    pub fn create_transient() -> Self {
        // A default site has an opaque origin.
        Self::from_data(
            Some(SchemefulSite::default()),
            false,
            None,
            NetworkIsolationPartition::General,
        )
    }

    fn from_data(
        top_frame_site: Option<SchemefulSite>,
        is_cross_site: bool,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Self {
        Self {
            data: Data {
                top_frame_site,
                is_cross_site,
                nonce,
                network_isolation_partition,
            },
        }
    }

    /// The debug string of the key, with the partition, nonce and site.
    pub fn to_debug_string(&self) -> String {
        let partition = if self.network_isolation_partition() == NetworkIsolationPartition::General
        {
            String::new()
        } else {
            format!(
                " ({})",
                network_isolation_partition_to_debug_string(self.network_isolation_partition())
            )
        };
        if self.is_empty() {
            return format!("null{partition}");
        }
        let top_frame_site = self.get_site_debug_string(self.get_top_frame_site());
        let is_cross_site = if self.is_cross_site() {
            " cross_site"
        } else {
            " same_site"
        };
        // A key with a nonce is transient, but the nonce is still printed here.
        let nonce = match self.get_nonce() {
            Some(nonce) => format!(" (with nonce {nonce})"),
            None => String::new(),
        };
        format!("{top_frame_site}{is_cross_site}{nonce}{partition}")
    }

    /// Whether the key is empty, which means it has no top frame site.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Whether the key is transient: empty, or with an opaque site or a nonce.
    pub fn is_transient(&self) -> bool {
        if self.is_empty() {
            return true;
        }
        match &self.data.top_frame_site {
            Some(site) => site.opaque() || self.get_nonce().is_some(),
            None => true,
        }
    }

    /// The top frame site, if any.
    pub fn get_top_frame_site(&self) -> Option<&SchemefulSite> {
        self.data.top_frame_site.as_ref()
    }

    /// Whether the top frame is cross-site.
    pub fn is_cross_site(&self) -> bool {
        self.data.is_cross_site
    }

    /// Whether the top frame is same-site.
    pub fn is_same_site(&self) -> bool {
        !self.is_cross_site()
    }

    /// The nonce, if any.
    pub fn get_nonce(&self) -> Option<&UnguessableToken> {
        self.data.nonce.as_ref()
    }

    /// The network isolation partition.
    pub fn network_isolation_partition(&self) -> NetworkIsolationPartition {
        self.data.network_isolation_partition
    }

    /// Returns the value for a NetLog or a pref, or `None` for a transient key.
    ///
    /// The C++ function returns a bool and writes `out_value`.
    pub fn to_value(&self) -> Option<Value> {
        if self.is_empty() {
            // An empty general key is an empty list. Other partitions are a
            // single-element list with the partition.
            let mut list = Vec::new();
            if self.network_isolation_partition() != NetworkIsolationPartition::General {
                list.push(Value::Int(self.network_isolation_partition() as i32));
            }
            return Some(Value::List(list));
        }
        if self.is_transient() {
            return None;
        }
        let top_frame_value = self.data.top_frame_site.as_ref()?.serialize_with_nonce()?;
        Some(Value::List(vec![
            Value::String(top_frame_value),
            Value::Bool(self.is_cross_site()),
            Value::Int(self.network_isolation_partition() as i32),
        ]))
    }

    /// Reads a key from a value written by [`Self::to_value`]. Returns `None` on
    /// a value of the wrong format.
    pub fn from_value<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        features: &FeatureList,
        value: &Value,
    ) -> Option<NetworkAnonymizationKey> {
        let Value::List(list) = value else {
            return None;
        };
        if list.is_empty() {
            return Some(NetworkAnonymizationKey::new());
        }
        let cleanup = features.is_enabled(&features::CLEANUP_LEGACY_NETWORK_ANONYMIZATION_KEYS);
        if list.len() == 1 {
            let partition = value_to_network_isolation_partition(list.first()?)?;
            if partition == NetworkIsolationPartition::General && cleanup {
                return None;
            }
            return Some(NetworkAnonymizationKey::create_empty_with_partition(
                partition,
            ));
        }
        // The format is one of two or three elements.
        let (Some(Value::String(top_frame_text)), Some(Value::Bool(is_cross_site))) =
            (list.first(), list.get(1))
        else {
            return None;
        };
        if list.len() > 3 || (list.len() == 2 && cleanup) {
            return None;
        }
        // The top frame site must be valid for any key scheme.
        let top_frame_site =
            SchemefulSite::deserialize_with_nonce(deps, graph, top_frame_text.as_bytes())?;
        let network_isolation_partition = match list.get(2) {
            Some(value) => value_to_network_isolation_partition(value)?,
            None => NetworkIsolationPartition::General,
        };
        Some(Self::from_data(
            Some(top_frame_site),
            *is_cross_site,
            None,
            network_isolation_partition,
        ))
    }

    fn get_site_debug_string(&self, site: Option<&SchemefulSite>) -> String {
        match site {
            Some(site) => String::from_utf8_lossy(&site.get_debug_string()).into_owned(),
            None => "null".to_string(),
        }
    }

    /// Whether partitioning by network anonymization key is enabled.
    pub fn is_partitioning_enabled(features: &FeatureList) -> bool {
        G_PARTITION_BY_DEFAULT_LOCKED.store(true, Ordering::Relaxed);
        G_PARTITION_BY_DEFAULT.load(Ordering::Relaxed)
            || features.is_enabled(&features::PARTITION_CONNECTIONS_BY_NETWORK_ISOLATION_KEY)
    }

    /// Turns on partitioning for everyone, unless the feature was overridden.
    ///
    /// `feature_overridden` says whether `PartitionConnectionsByNetworkIsolationKey`
    /// was overridden, which the C++ asks `base::FeatureList` for.
    ///
    /// Must not be called after [`Self::is_partitioning_enabled`].
    pub fn partition_by_default(feature_overridden: bool) {
        debug_assert!(!G_PARTITION_BY_DEFAULT_LOCKED.load(Ordering::Relaxed));
        // Only set the flag when the feature is not overridden.
        if !feature_overridden {
            G_PARTITION_BY_DEFAULT.store(true, Ordering::Relaxed);
        }
    }

    /// Clears the globals. Only for tests.
    pub fn clear_globals_for_testing() {
        G_PARTITION_BY_DEFAULT.store(false, Ordering::Relaxed);
        G_PARTITION_BY_DEFAULT_LOCKED.store(false, Ordering::Relaxed);
    }
}

fn value_to_network_isolation_partition(value: &Value) -> Option<NetworkIsolationPartition> {
    match value {
        Value::Int(number) => network_isolation_partition_from_int(*number),
        _ => None,
    }
}

impl fmt::Display for NetworkAnonymizationKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_debug_string())
    }
}
