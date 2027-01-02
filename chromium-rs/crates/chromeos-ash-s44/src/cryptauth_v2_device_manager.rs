// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_v2_device_manager.{h,cc}`.
//!
//! The `cryptauthv2::ClientMetadata` message is not in any crate, so the
//! observers and the notifications take it as the type parameter `M`. The
//! device sync result is `CryptAuthDeviceSyncResult<D>`.

use std::rc::Rc;

use chromeos_ash_s36::cryptauth_device_sync_result::CryptAuthDeviceSyncResult;
use chromeos_ash_s37::group_private_key_status::{
    BetterTogetherMetadataStatus, GroupPrivateKeyStatus,
};
use chromeos_ash_s40::cryptauth_device_registry::InstanceIdToDeviceMap;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};

/// `CryptAuthV2DeviceManager::Observer`. Both methods have empty default bodies,
/// as in the C++ class.
pub trait CryptAuthV2DeviceManagerObserver<M, D> {
    /// Called when a DeviceSync attempt starts.
    fn on_device_sync_started(&self, _client_metadata: &M) {}

    /// Called when a DeviceSync attempt finishes.
    fn on_device_sync_finished(&self, _device_sync_result: &CryptAuthDeviceSyncResult<D>) {}
}

/// The part of `CryptAuthV2DeviceManager` that the class itself holds: its
/// observers.
pub struct CryptAuthV2DeviceManagerBase<M, D> {
    observers: ObserverList<dyn CryptAuthV2DeviceManagerObserver<M, D>>,
}

impl<M, D> Default for CryptAuthV2DeviceManagerBase<M, D> {
    fn default() -> Self {
        Self {
            observers: ObserverList::default(),
        }
    }
}

impl<M, D> CryptAuthV2DeviceManagerBase<M, D> {
    /// `CryptAuthV2DeviceManager::AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn CryptAuthV2DeviceManagerObserver<M, D>>) {
        self.observers.add(observer);
    }

    /// `CryptAuthV2DeviceManager::RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn CryptAuthV2DeviceManagerObserver<M, D>>) {
        self.observers.remove(observer);
    }

    /// `NotifyDeviceSyncStarted`.
    pub fn notify_device_sync_started(&self, client_metadata: &M) {
        self.observers
            .notify(|observer| observer.on_device_sync_started(client_metadata));
    }

    /// `NotifyDeviceSyncFinished`.
    pub fn notify_device_sync_finished(&self, device_sync_result: &CryptAuthDeviceSyncResult<D>) {
        self.observers
            .notify(|observer| observer.on_device_sync_finished(device_sync_result));
    }
}

/// `CryptAuthV2DeviceManager`: the methods that an implementation provides.
/// Manages syncing the user's devices that are registered with CryptAuth v2's
/// "DeviceSync:BetterTogether" group.
pub trait CryptAuthV2DeviceManager<M> {
    /// `cryptauthv2::ClientMetadata::InvocationReason`.
    type InvocationReason;

    /// Starts DeviceSync v2 scheduling. Should only be called once.
    fn start(&mut self);

    /// Returns a map from Instance ID to `CryptAuthDevice` of synced devices. This
    /// method makes no calls to CryptAuth, instead returning the local cache of
    /// devices from the most recent DeviceSync.
    fn get_synced_devices(&self) -> &InstanceIdToDeviceMap;

    /// Requests an immediate v2 DeviceSync.
    ///
    /// `invocation_reason` is the reason that the DeviceSync was triggered, which
    /// is uploaded to the server. `session_id` is the session ID sent by CryptAuth
    /// v2 in a GCM message requesting a DeviceSync. It is `None` if DeviceSync was
    /// not triggered by a GCM message or if no session ID was included in it.
    fn force_device_sync_now(
        &mut self,
        invocation_reason: &Self::InvocationReason,
        session_id: Option<&str>,
    );

    /// Returns true if a v2 DeviceSync attempt is currently in progress.
    fn is_device_sync_in_progress(&self) -> bool;

    /// Returns true if the last v2 DeviceSync attempt failed.
    fn is_recovering_from_failure(&self) -> bool;

    /// Returns the current better together metadata status of the owned device
    /// syncer object. Clients can inspect `get_device_syncer_group_private_key_status`
    /// if this returns "waiting to process device metadata" or "group private key
    /// missing" in order to understand why.
    fn get_device_syncer_better_together_metadata_status(&self) -> BetterTogetherMetadataStatus;

    /// Returns the current group private key status of the owned device syncer
    /// object.
    fn get_device_syncer_group_private_key_status(&self) -> GroupPrivateKeyStatus;

    /// Returns the time of the last successful v2 DeviceSync. Returns `None` if no
    /// successful v2 DeviceSync has ever occurred.
    fn get_last_device_sync_time(&self) -> Option<Time>;

    /// Returns the time until the next scheduled v2 DeviceSync request. Returns
    /// `None` if there is no request scheduled.
    fn get_time_to_next_attempt(&self) -> Option<TimeDelta>;
}
