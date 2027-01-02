// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wifi/wifi_service.{h,cc}`.
//!
//! `WiFiService` is an interface. The platform implementations are outside
//! this slice, so only the interface and the error strings are here.

use std::rc::Rc;

use chromium_base::task::RemotePoster;
use chromium_base::value::{Dict, List};

/// `WiFiService::kErrorAssociateToNetwork`.
pub const ERROR_ASSOCIATE_TO_NETWORK: &str = "Error.AssociateToNetwork";
/// `WiFiService::kErrorInvalidData`.
pub const ERROR_INVALID_DATA: &str = "Error.InvalidData";
/// `WiFiService::kErrorNotConfigured`.
pub const ERROR_NOT_CONFIGURED: &str = "Error.NotConfigured";
/// `WiFiService::kErrorNotConnected`.
pub const ERROR_NOT_CONNECTED: &str = "Error.NotConnected";
/// `WiFiService::kErrorNotFound`.
pub const ERROR_NOT_FOUND: &str = "Error.NotFound";
/// `WiFiService::kErrorNotImplemented`.
pub const ERROR_NOT_IMPLEMENTED: &str = "Error.NotImplemented";
/// `WiFiService::kErrorScanForNetworksWithName`.
pub const ERROR_SCAN_FOR_NETWORKS_WITH_NAME: &str = "Error.ScanForNetworksWithName";
/// `WiFiService::kErrorWiFiService`.
pub const ERROR_WI_FI_SERVICE: &str = "Error.WiFiService";

/// `WiFiService::NetworkGuidList`.
pub type NetworkGuidList = Vec<String>;

/// `WiFiService::NetworkGuidListCallback`, a `base::RepeatingCallback`.
pub type NetworkGuidListCallback = Rc<dyn Fn(&NetworkGuidList)>;

/// `wifi::WiFiService`. The methods that return `Result` populate the out
/// parameters on success and the error string on failure in C++.
///
/// All methods are called on the worker thread. Creating an implementation
/// should not be expensive, because it can happen on any thread.
pub trait WiFiService {
    /// Stores `task_runner` for posting worker tasks.
    fn initialize(&mut self, task_runner: RemotePoster);

    /// Uninitializes the service.
    fn un_initialize(&mut self);

    /// Properties of the network identified by `network_guid`.
    fn get_properties(&self, network_guid: &str) -> Result<Dict, String>;

    /// Merged properties of the network from user settings, shared settings,
    /// user policy, device policy and the active settings.
    fn get_managed_properties(&self, network_guid: &str) -> Result<Dict, String>;

    /// Cached read-only properties of the network. A subset of
    /// [`WiFiService::get_properties`], answered without a round trip.
    fn get_state(&self, network_guid: &str) -> Result<Dict, String>;

    /// Sets the properties of the network identified by `network_guid`.
    fn set_properties(&mut self, network_guid: &str, properties: Dict) -> Result<(), String>;

    /// Creates a network configuration from `properties`. `shared` shares it
    /// with other users. Returns the guid of the new network.
    fn create_network(&mut self, shared: bool, properties: Dict) -> Result<String, String>;

    /// Visible networks of `network_type` (one of `onc::network_type`).
    fn get_visible_networks(&self, network_type: &str, include_details: bool) -> List;

    /// Requests a network scan. A `NetworkListChanged` event follows.
    fn request_network_scan(&mut self);

    /// Starts connecting to the network identified by `network_guid`.
    fn start_connect(&mut self, network_guid: &str) -> Result<(), String>;

    /// Starts disconnecting from the network identified by `network_guid`.
    fn start_disconnect(&mut self, network_guid: &str) -> Result<(), String>;

    /// The WiFi key of the network from the system. Privilege elevation may
    /// be needed.
    fn get_key_from_system(&self, network_guid: &str) -> Result<Vec<u8>, String>;

    /// Sets the observers for the `NetworksChanged` and `NetworksListChanged`
    /// events. Notifications are posted on `task_runner`.
    fn set_event_observers(
        &mut self,
        task_runner: RemotePoster,
        networks_changed_observer: NetworkGuidListCallback,
        network_list_changed_observer: NetworkGuidListCallback,
    );

    /// Requests an update of the connected network. A `NetworksChanged` event
    /// follows.
    fn request_connected_network_update(&mut self);

    /// The SSID of the connected network. An SSID is bytes, not text.
    fn get_connected_network_ssid(&self) -> Result<Vec<u8>, String>;
}
