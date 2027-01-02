// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/preconnect_manager.h`.
//!
//! `PreconnectManager` is created by `content/browser`, which is in no slice.
//! Its interface is the trait `PreconnectManager`. The delegate and the
//! observer are traits as well. The C++ `base::WeakPtr` of the manager is a
//! `std::rc::Weak`, and the delegate is held through a `Weak` too.

use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::services::network::public::mojom::connection_change_observer_client::{
    ConnectionChangeObserverClient, ConnectionKeepAliveConfig,
};
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::preconnect_request::PreconnectRequest;

/// `content::PreconnectedRequestStats`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreconnectedRequestStats {
    pub origin: Origin,
    pub was_preconnected: bool,
}

impl PreconnectedRequestStats {
    pub fn new(origin: Origin, was_preconnected: bool) -> Self {
        Self {
            origin,
            was_preconnected,
        }
    }
}

/// `content::PreconnectStats`.
#[derive(Clone, Debug, PartialEq)]
pub struct PreconnectStats {
    pub url: GURL,
    /// `base::TimeTicks`: unset (`None`) until the manager sets it.
    pub start_time: Option<Instant>,
    pub requests_stats: Vec<PreconnectedRequestStats>,
}

impl PreconnectStats {
    /// The C++ constructor: `start_time` is unset, and the list is empty.
    pub fn new(url: GURL) -> Self {
        Self {
            url,
            start_time: None,
            requests_stats: Vec::new(),
        }
    }
}

/// `content::PreconnectManager::Delegate`.
pub trait PreconnectManagerDelegate {
    fn preconnect_initiated(&mut self, url: &GURL, preconnect_url: &GURL);

    fn preconnect_finished(&mut self, stats: Box<PreconnectStats>);

    fn is_preconnect_enabled(&mut self) -> bool;
}

/// `content::PreconnectManager::Observer`. Each method has the C++ default
/// body, which does nothing.
pub trait PreconnectManagerObserver {
    fn on_preconnect_url(
        &mut self,
        _url: &GURL,
        _num_sockets: i32,
        _allow_credentials: bool,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _connection_change_observer_client: &mut PendingRemote<dyn ConnectionChangeObserverClient>,
    ) {
    }

    fn on_preresolve_finished(
        &mut self,
        _url: &GURL,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _observer: &mut PendingRemote<dyn ConnectionChangeObserverClient>,
        _success: bool,
    ) {
    }

    fn on_proxy_lookup_finished(
        &mut self,
        _url: &GURL,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _success: bool,
    ) {
    }
}

/// `content::PreconnectManager`.
pub trait PreconnectManager {
    fn start(
        &mut self,
        url: &GURL,
        requests: Vec<PreconnectRequest>,
        traffic_annotation: NetworkTrafficAnnotationTag,
    );

    /// `storage_partition_config` is the C++ pointer, which may be null.
    fn start_preresolve_host(
        &mut self,
        url: &GURL,
        network_anonymization_key: &NetworkAnonymizationKey,
        traffic_annotation: NetworkTrafficAnnotationTag,
        storage_partition_config: Option<
            &content_public_s3::storage_partition_config::StoragePartitionConfig,
        >,
        network_restrictions_id: &UnguessableToken,
    );

    fn start_preresolve_hosts(
        &mut self,
        urls: &[GURL],
        network_anonymization_key: &NetworkAnonymizationKey,
        traffic_annotation: NetworkTrafficAnnotationTag,
        storage_partition_config: Option<
            &content_public_s3::storage_partition_config::StoragePartitionConfig,
        >,
        network_restrictions_id: &UnguessableToken,
    );

    #[allow(clippy::too_many_arguments)]
    fn start_preconnect_url(
        &mut self,
        url: &GURL,
        allow_credentials: bool,
        network_anonymization_key: NetworkAnonymizationKey,
        traffic_annotation: NetworkTrafficAnnotationTag,
        storage_partition_config: Option<
            &content_public_s3::storage_partition_config::StoragePartitionConfig,
        >,
        network_restrictions_id: &UnguessableToken,
        keepalive_config: Option<ConnectionKeepAliveConfig>,
        connection_change_observer_client: PendingRemote<dyn ConnectionChangeObserverClient>,
    );

    fn stop(&mut self, url: &GURL);

    fn get_weak_ptr(&self) -> Weak<std::cell::RefCell<dyn PreconnectManager>>;

    fn set_network_context_for_testing(&mut self, network_context: Option<&dyn NetworkContext>);

    fn set_observer_for_testing(&mut self, observer: Option<Box<dyn PreconnectManagerObserver>>);
}

/// `content::PreconnectManager::Create`. The delegate is held through a `Weak`,
/// as the C++ `base::WeakPtr` is.
pub type PreconnectManagerFactory = fn(
    delegate: Weak<std::cell::RefCell<dyn PreconnectManagerDelegate>>,
    browser_context: &dyn content_public_s7::stand_ins::BrowserContextRef,
) -> Rc<std::cell::RefCell<dyn PreconnectManager>>;
