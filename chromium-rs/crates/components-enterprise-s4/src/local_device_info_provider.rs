// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync_device_info/local_device_info_provider.h`: the
//! interface that gives sync the information about the local device. The
//! header has no `.cc`.

use chromium_base::time::Time;
use components_sync_device_info_s1::device_info::DeviceInfo;

/// `syncer::LocalDeviceInfoProvider`. The release channel is an associated
/// type, because `version_info::Channel` is not in a crate that this crate can
/// depend on.
pub trait LocalDeviceInfoProvider {
    type Channel: Copy;
    /// The handle of a callback registration. Dropping it unregisters the
    /// callback, as the C++ `CallbackListSubscription` does.
    type Subscription;

    fn get_channel(&self) -> Self::Channel;

    /// Sync's representation of the local device, or `None` while it is not
    /// available, for example before `initialize` was called.
    fn get_local_device_info(&self) -> Option<&DeviceInfo>;

    /// Registers a callback that runs when the local device info becomes
    /// available. The callback stays registered while the subscription lives.
    fn register_on_initialized_callback(&self, callback: Box<dyn Fn()>) -> Self::Subscription;
}

/// `syncer::MutableLocalDeviceInfoProvider`.
pub trait MutableLocalDeviceInfoProvider: LocalDeviceInfoProvider {
    /// Initializes the provider. `device_info_restored_from_store` is a
    /// previous device info from the store, used only as a fallback.
    #[allow(clippy::too_many_arguments)]
    fn initialize(
        &mut self,
        cache_guid: &str,
        client_name: &str,
        manufacturer_name: &str,
        model_name: &str,
        full_hardware_class: &str,
        android_os_build_fingerprint_prefix: Option<String>,
        device_info_restored_from_store: Option<&DeviceInfo>,
    );

    fn clear(&mut self);

    /// Updates the client name. `initialize` must be called before.
    fn update_client_name(&mut self, client_name: &str);

    fn update_recent_sign_in_time(&mut self, time: Time);
}
