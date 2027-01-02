// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_device_syncer.{h,cc}`.
//!
//! The C++ class is a base class with one pure virtual method, `OnAttemptStarted`.
//! The `cryptauthv2` messages are not in any crate, so the trait
//! [`CryptAuthDeviceSyncerImpl`] takes them as associated types.
//!
//! The implementation finishes the attempt later, possibly after `sync` has
//! returned, so the state is shared: [`CryptAuthDeviceSyncerHandle`] is the
//! `this` of the C++ methods that a subclass calls. The callback is taken out
//! of the state before it runs, so it can use the handle again.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s36::cryptauth_device_sync_result::CryptAuthDeviceSyncResult;
use chromeos_ash_s37::group_private_key_status::{
    BetterTogetherMetadataStatus, GroupPrivateKeyStatus,
};

/// `OnceCallback<void(CryptAuthDeviceSyncResult)>`.
pub type DeviceSyncAttemptFinishedCallback<D> = Box<dyn FnOnce(CryptAuthDeviceSyncResult<D>)>;

/// The state of one DeviceSync attempt, as the base class holds it.
pub struct CryptAuthDeviceSyncerState<D> {
    callback: Option<DeviceSyncAttemptFinishedCallback<D>>,
    was_sync_called: bool,
    group_private_key_status: GroupPrivateKeyStatus,
    better_together_metadata_status: BetterTogetherMetadataStatus,
}

/// The shared handle of the state. A subclass keeps it to finish the attempt.
pub type CryptAuthDeviceSyncerHandle<D> = Rc<RefCell<CryptAuthDeviceSyncerState<D>>>;

/// The pure virtual part of `CryptAuthDeviceSyncer`.
pub trait CryptAuthDeviceSyncerImpl {
    /// `cryptauthv2::ClientMetadata`.
    type ClientMetadata;
    /// `cryptauthv2::ClientAppMetadata`.
    type ClientAppMetadata;
    /// `cryptauthv2::ClientDirective`.
    type ClientDirective;

    /// Starts the attempt. The implementation finishes it through `syncer`.
    fn on_attempt_started(
        &mut self,
        syncer: CryptAuthDeviceSyncerHandle<Self::ClientDirective>,
        client_metadata: &Self::ClientMetadata,
        client_app_metadata: &Self::ClientAppMetadata,
    );
}

/// `CryptAuthDeviceSyncer::CryptAuthDeviceSyncer()`: a new state for one attempt.
pub fn new_syncer_state<D>() -> CryptAuthDeviceSyncerHandle<D> {
    Rc::new(RefCell::new(CryptAuthDeviceSyncerState {
        callback: None,
        was_sync_called: false,
        group_private_key_status: GroupPrivateKeyStatus::kWaitingForGroupPrivateKey,
        better_together_metadata_status:
            BetterTogetherMetadataStatus::kWaitingToProcessDeviceMetadata,
    }))
}

/// `CryptAuthDeviceSyncer::Sync()`. It can be called only once per state.
///
/// # Panics
///
/// Debug builds panic when `sync` is called twice, as the C++ `DCHECK` does.
pub fn sync<I: CryptAuthDeviceSyncerImpl>(
    syncer: &CryptAuthDeviceSyncerHandle<I::ClientDirective>,
    imp: &mut I,
    client_metadata: &I::ClientMetadata,
    client_app_metadata: &I::ClientAppMetadata,
    callback: DeviceSyncAttemptFinishedCallback<I::ClientDirective>,
) {
    {
        let mut state = syncer.borrow_mut();
        // Enforce that Sync() can only be called once.
        debug_assert!(!state.was_sync_called);
        state.was_sync_called = true;
        state.callback = Some(callback);
    }
    // The borrow ends before the implementation runs, since it may call back.
    imp.on_attempt_started(Rc::clone(syncer), client_metadata, client_app_metadata);
}

/// `CryptAuthDeviceSyncer::OnAttemptFinished()`: runs the callback with the
/// result. The callback must have been set by [`sync`].
pub fn on_attempt_finished<D>(
    syncer: &CryptAuthDeviceSyncerHandle<D>,
    device_sync_result: CryptAuthDeviceSyncResult<D>,
) {
    // The callback is taken out first, so that it runs with no borrow held.
    let callback = syncer.borrow_mut().callback.take();
    debug_assert!(callback.is_some());
    if let Some(callback) = callback {
        callback(device_sync_result);
    }
}

/// `group_private_key_status()`.
pub fn group_private_key_status<D>(
    syncer: &CryptAuthDeviceSyncerHandle<D>,
) -> GroupPrivateKeyStatus {
    syncer.borrow().group_private_key_status
}

/// `better_together_metadata_status()`.
pub fn better_together_metadata_status<D>(
    syncer: &CryptAuthDeviceSyncerHandle<D>,
) -> BetterTogetherMetadataStatus {
    syncer.borrow().better_together_metadata_status
}

/// Sets the group private key status, which the implementation updates as the
/// C++ protected member `group_private_key_status_` is.
pub fn set_group_private_key_status<D>(
    syncer: &CryptAuthDeviceSyncerHandle<D>,
    status: GroupPrivateKeyStatus,
) {
    syncer.borrow_mut().group_private_key_status = status;
}

/// Sets the BetterTogether metadata status, as the C++ protected member
/// `better_together_metadata_status_` is.
pub fn set_better_together_metadata_status<D>(
    syncer: &CryptAuthDeviceSyncerHandle<D>,
    status: BetterTogetherMetadataStatus,
) {
    syncer.borrow_mut().better_together_metadata_status = status;
}
