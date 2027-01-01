// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/local_discovery/service_discovery_client.{h,cc}`.
//!
//! The whole file is ported: the interfaces, [`ServiceDescription`] and its
//! two accessors. The implementation is in
//! [`crate::service_discovery_client_impl`].

use std::rc::Rc;

use chromium_base::time::Time;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::host_port_pair::HostPortPair;

/// `local_discovery::ServiceDescription`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceDescription {
    /// The name of the service.
    pub service_name: String,
    /// The address (in host/port format) for the service (from SRV record).
    pub address: HostPortPair,
    /// The metadata (from TXT record) of the service. Each entry is the bytes
    /// of one string of the record.
    pub metadata: Vec<Vec<u8>>,
    /// IP address of the service, if available from cache. May be empty.
    pub ip_address: IPAddress,
    /// Last time the service was seen.
    pub last_seen: Time,
}

impl ServiceDescription {
    /// Convenience function to get the instance name, the part of the service
    /// name before the first period. A service name follows the format
    /// `<instance_name>.<service_type>`.
    pub fn instance_name(&self) -> &str {
        match self.service_name.find('.') {
            Some(first_period) => &self.service_name[..first_period],
            None => &self.service_name,
        }
    }

    /// Convenience function to get the service type, the part of the service
    /// name after the first period. It is empty if there is no period.
    pub fn service_type(&self) -> &str {
        match self.service_name.find('.') {
            Some(first_period) => &self.service_name[first_period + 1..],
            None => "",
        }
    }
}

/// `ServiceWatcher::UpdateType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateType {
    Added,
    Changed,
    Removed,
    Invalidated,
    PermissionRejected,
}

/// `ServiceWatcher::UpdatedCallback`. It runs once for each update, so it is
/// shared.
pub type UpdatedCallback = Rc<dyn Fn(UpdateType, &str)>;

/// `ServiceWatcher`: lets users browse the network for services of interest,
/// or listen for changes in the services they are interested in.
///
/// Listening stops when the watcher is dropped.
pub trait ServiceWatcher {
    /// Starts the service type watcher.
    ///
    /// # Panics
    ///
    /// Panics if the watcher was started already.
    fn start(&mut self);

    /// Probes for services of this type.
    ///
    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn discover_new_services(&mut self);

    /// Turns active refresh of the services on or off.
    ///
    /// # Panics
    ///
    /// Panics if the watcher has not been started.
    fn set_actively_refresh_services(&mut self, actively_refresh_services: bool);

    /// The service type that this watcher listens for.
    fn get_service_type(&self) -> String;
}

/// `ServiceResolver::RequestStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestStatus {
    Success,
    RequestTimeout,
    KnownNonexistent,
}

/// `ServiceResolver::ResolveCompleteCallback`: runs once.
pub type ResolveCompleteCallback = Box<dyn FnOnce(RequestStatus, &ServiceDescription)>;

/// `ServiceResolver`: represents a service on the network and gives access to
/// the service's address and metadata.
///
/// Listening stops when the resolver is dropped.
pub trait ServiceResolver {
    /// Starts resolving the service.
    fn start_resolving(&mut self);

    /// The service name that this resolver resolves.
    fn get_name(&self) -> String;
}

/// `LocalDomainResolver::IPAddressCallback`: runs once, with whether the
/// resolution succeeded and the IPv4 and IPv6 addresses found.
pub type IpAddressCallback = Box<dyn FnOnce(bool, &IPAddress, &IPAddress)>;

/// `LocalDomainResolver`: resolves a local domain to its IPv4 and IPv6
/// addresses.
pub trait LocalDomainResolver {
    /// Starts the resolution.
    fn start(&mut self);
}

/// `ServiceDiscoveryClient`: creates watchers, resolvers and local domain
/// resolvers.
pub trait ServiceDiscoveryClient {
    /// Creates a service watcher object listening for DNS-SD service
    /// announcements on the service type `service_type`.
    fn create_service_watcher(
        &mut self,
        service_type: &str,
        callback: UpdatedCallback,
    ) -> Box<dyn ServiceWatcher>;

    /// Creates a service resolver object for getting detailed service
    /// information for the service called `service_name`.
    fn create_service_resolver(
        &mut self,
        service_name: &str,
        callback: ResolveCompleteCallback,
    ) -> Box<dyn ServiceResolver>;

    /// Creates a resolver for a local domain, IPv4 or IPv6.
    fn create_local_domain_resolver(
        &mut self,
        domain: &str,
        address_family: AddressFamily,
        callback: IpAddressCallback,
    ) -> Box<dyn LocalDomainResolver>;
}
