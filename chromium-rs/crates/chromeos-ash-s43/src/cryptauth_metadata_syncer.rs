// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_metadata_syncer.{h,cc}`.
//!
//! The C++ class is a base class: the derived class implements
//! `OnAttemptStarted()` and calls `OnAttemptFinished()`. Here the derived type
//! implements [`CryptAuthMetadataSyncer`] and keeps a
//! [`CryptAuthMetadataSyncerBase`], which holds the callback.

use std::collections::BTreeMap;

use chromeos_ash_s36::cryptauth_device_sync_result::ResultCode;
use chromeos_ash_s37::cryptauth_v2::{ClientDirective, DeviceMetadataPacket, EncryptedGroupPrivateKey};
use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_better_together_device_metadata::BetterTogetherDeviceMetadata;

use crate::cryptauth_key::CryptAuthKey;

/// `CryptAuthMetadataSyncer::IdToDeviceMetadataPacketMap`. It is sorted by ID,
/// as the C++ `base::flat_map` is.
pub type IdToDeviceMetadataPacketMap = BTreeMap<String, DeviceMetadataPacket>;

/// `CryptAuthMetadataSyncer::SyncMetadataAttemptFinishedCallback`.
pub type SyncMetadataAttemptFinishedCallback = Box<
    dyn FnOnce(
        &IdToDeviceMetadataPacketMap,
        Option<Box<CryptAuthKey>>,
        &Option<EncryptedGroupPrivateKey>,
        &Option<ClientDirective>,
        ResultCode,
    ),
>;

/// The state that `CryptAuthMetadataSyncer` keeps for all of its derived types.
#[derive(Default)]
pub struct CryptAuthMetadataSyncerBase {
    callback: Option<SyncMetadataAttemptFinishedCallback>,
    was_sync_metadata_called: bool,
}

impl CryptAuthMetadataSyncerBase {
    /// Creates the state of a syncer that has not started.
    pub fn new() -> Self {
        Self::default()
    }

    /// `OnAttemptFinished()`: runs the callback that `sync_metadata` stored.
    /// The callback runs once. A second call finds no callback and does
    /// nothing.
    pub fn on_attempt_finished(
        &mut self,
        id_to_device_metadata_packet_map: &IdToDeviceMetadataPacketMap,
        new_group_key: Option<Box<CryptAuthKey>>,
        encrypted_group_private_key: &Option<EncryptedGroupPrivateKey>,
        new_client_directive: &Option<ClientDirective>,
        device_sync_result_code: ResultCode,
    ) {
        debug_assert!(self.callback.is_some());
        if let Some(callback) = self.callback.take() {
            callback(
                id_to_device_metadata_packet_map,
                new_group_key,
                encrypted_group_private_key,
                new_client_directive,
                device_sync_result_code,
            );
        }
    }
}

/// `CryptAuthMetadataSyncer`: the SyncMetadata portion of the CryptAuth v2
/// DeviceSync flow.
pub trait CryptAuthMetadataSyncer {
    /// The `cryptauthv2::RequestContext` of the attempt. That message is not in
    /// `chromium-proto`, so the implementer names its type.
    type RequestContext;

    /// The state that this syncer keeps for the callback.
    fn base(&self) -> &CryptAuthMetadataSyncerBase;

    /// The state that this syncer keeps for the callback, for writing.
    fn base_mut(&mut self) -> &mut CryptAuthMetadataSyncerBase;

    /// `OnAttemptStarted()`: starts the attempt. The implementer reports its
    /// result with `self.base_mut().on_attempt_finished(..)`.
    fn on_attempt_started(
        &mut self,
        request_context: &Self::RequestContext,
        local_device_metadata: &BetterTogetherDeviceMetadata,
        initial_group_key: Option<&CryptAuthKey>,
    );

    /// `SyncMetadata()`: starts the attempt. It can be called only once.
    fn sync_metadata(
        &mut self,
        request_context: &Self::RequestContext,
        local_device_metadata: &BetterTogetherDeviceMetadata,
        initial_group_key: Option<&CryptAuthKey>,
        callback: SyncMetadataAttemptFinishedCallback,
    ) {
        let base = self.base_mut();
        debug_assert!(!base.was_sync_metadata_called);
        base.was_sync_metadata_called = true;
        base.callback = Some(callback);
        self.on_attempt_started(request_context, local_device_metadata, initial_group_key);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct FakeSyncer {
        base: CryptAuthMetadataSyncerBase,
        started_with_key: RefCell<Vec<bool>>,
        finish_with: Option<ResultCode>,
    }

    impl CryptAuthMetadataSyncer for FakeSyncer {
        type RequestContext = ();

        fn base(&self) -> &CryptAuthMetadataSyncerBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut CryptAuthMetadataSyncerBase {
            &mut self.base
        }

        fn on_attempt_started(
            &mut self,
            _request_context: &(),
            _local_device_metadata: &BetterTogetherDeviceMetadata,
            initial_group_key: Option<&CryptAuthKey>,
        ) {
            self.started_with_key
                .borrow_mut()
                .push(initial_group_key.is_some());
            if let Some(code) = self.finish_with {
                self.base.on_attempt_finished(
                    &IdToDeviceMetadataPacketMap::new(),
                    None,
                    &None,
                    &None,
                    code,
                );
            }
        }
    }

    #[test]
    fn sync_metadata_starts_attempt_and_runs_callback_once() {
        let mut syncer = FakeSyncer {
            finish_with: Some(ResultCode::Success),
            ..Default::default()
        };
        let calls = Rc::new(RefCell::new(Vec::new()));
        let calls_clone = calls.clone();
        syncer.sync_metadata(
            &(),
            &BetterTogetherDeviceMetadata::default(),
            None,
            Box::new(move |map, key, encrypted, directive, code| {
                calls_clone.borrow_mut().push((
                    map.len(),
                    key.is_none(),
                    encrypted.is_none(),
                    directive.is_none(),
                    code,
                ));
            }),
        );
        assert_eq!(*syncer.started_with_key.borrow(), vec![false]);
        assert_eq!(
            *calls.borrow(),
            vec![(0, true, true, true, ResultCode::Success)]
        );
        assert_eq!(calls.borrow().len(), 1);
    }

    #[test]
    fn callback_waits_until_attempt_finishes() {
        let mut syncer = FakeSyncer::default();
        let calls = Rc::new(RefCell::new(0));
        let calls_clone = calls.clone();
        syncer.sync_metadata(
            &(),
            &BetterTogetherDeviceMetadata::default(),
            None,
            Box::new(move |_, _, _, _, _| *calls_clone.borrow_mut() += 1),
        );
        assert_eq!(*calls.borrow(), 0);
        syncer.base.on_attempt_finished(
            &IdToDeviceMetadataPacketMap::new(),
            None,
            &None,
            &None,
            ResultCode::Success,
        );
        assert_eq!(*calls.borrow(), 1);
    }
}
