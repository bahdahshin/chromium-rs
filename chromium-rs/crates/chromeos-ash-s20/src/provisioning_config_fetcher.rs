// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/carrier_lock/provisioning_config_fetcher`: the
//! interface of the fetcher of the Carrier Lock configuration.

use chromeos_ash_s2::carrier_lock_common::{Callback, Result as CarrierLockResult};
use chromium_proto::chromeos::ash::components::carrier_lock::carrier_lock::CarrierRestrictionsMode;

/// `RestrictedNetworks`: the number of allowed and disallowed networks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestrictedNetworks {
    pub allowed: i32,
    pub disallowed: i32,
}

/// `ProvisioningConfigFetcher`. Communicates with the Carrier Lock
/// provisioning server, which provides the configuration of the modem.
pub trait ProvisioningConfigFetcher {
    /// Sends a request for the latest Carrier Lock configuration. The
    /// callback gets the result, which is `Success` or an error.
    #[allow(clippy::too_many_arguments)]
    fn request_config(
        &mut self,
        serial: &str,
        imei: &str,
        manufacturer: &str,
        model: &str,
        fcm_token: &str,
        attested_id: &str,
        callback: Callback,
    );

    /// The FCM topic of the received configuration.
    fn get_fcm_topic(&self) -> String;

    /// The signed part of the received configuration.
    fn get_signed_config(&self) -> Vec<u8>;

    /// The default restriction mode of the received configuration.
    fn get_restriction_mode(&self) -> CarrierRestrictionsMode;

    /// The number of allowed and disallowed networks in the received
    /// configuration.
    fn get_number_of_networks(&self) -> RestrictedNetworks;
}

/// The result type of the callback, as the C++ header names it.
pub type Result = CarrierLockResult;
