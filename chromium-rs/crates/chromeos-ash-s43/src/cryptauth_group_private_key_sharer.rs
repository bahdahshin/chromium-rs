// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_group_private_key_sharer.{h,cc}`.
//!
//! The C++ class is a base class: the derived class implements
//! `OnAttemptStarted()` and calls `OnAttemptFinished()`. Here the derived type
//! implements [`CryptAuthGroupPrivateKeySharer`] and keeps a
//! [`CryptAuthGroupPrivateKeySharerBase`], which holds the callback.

use std::collections::BTreeMap;

use chromeos_ash_s36::cryptauth_device_sync_result::ResultCode;

use crate::cryptauth_key::CryptAuthKey;

/// `CryptAuthGroupPrivateKeySharer::IdToEncryptingKeyMap`. It is sorted by ID,
/// as the C++ `base::flat_map` is.
pub type IdToEncryptingKeyMap = BTreeMap<String, String>;

/// `CryptAuthGroupPrivateKeySharer::ShareGroupPrivateKeyAttemptFinishedCallback`.
pub type ShareGroupPrivateKeyAttemptFinishedCallback = Box<dyn FnOnce(ResultCode)>;

/// The state that `CryptAuthGroupPrivateKeySharer` keeps for all of its
/// derived types.
#[derive(Default)]
pub struct CryptAuthGroupPrivateKeySharerBase {
    callback: Option<ShareGroupPrivateKeyAttemptFinishedCallback>,
    was_share_group_private_key_called: bool,
}

impl CryptAuthGroupPrivateKeySharerBase {
    /// Creates the state of a sharer that has not started.
    pub fn new() -> Self {
        Self::default()
    }

    /// `OnAttemptFinished()`: runs the callback that `share_group_private_key`
    /// stored. The callback runs once. A second call does nothing.
    pub fn on_attempt_finished(&mut self, device_sync_result_code: ResultCode) {
        debug_assert!(self.callback.is_some());
        if let Some(callback) = self.callback.take() {
            callback(device_sync_result_code);
        }
    }
}

/// `CryptAuthGroupPrivateKeySharer`: the ShareGroupPrivateKey portion of the
/// CryptAuth v2 DeviceSync flow.
pub trait CryptAuthGroupPrivateKeySharer {
    /// The `cryptauthv2::RequestContext` of the attempt. That message is not in
    /// `chromium-proto`, so the implementer names its type.
    type RequestContext;

    /// The state that this sharer keeps for the callback.
    fn base(&self) -> &CryptAuthGroupPrivateKeySharerBase;

    /// The state that this sharer keeps for the callback, for writing.
    fn base_mut(&mut self) -> &mut CryptAuthGroupPrivateKeySharerBase;

    /// `OnAttemptStarted()`: starts the attempt. The implementer reports its
    /// result with `self.base_mut().on_attempt_finished(..)`.
    fn on_attempt_started(
        &mut self,
        request_context: &Self::RequestContext,
        group_key: &CryptAuthKey,
        id_to_encrypting_key_map: &IdToEncryptingKeyMap,
    );

    /// `ShareGroupPrivateKey()`: sends the private key of `group_key`, encrypted
    /// for each device in `id_to_encrypting_key_map`. It can be called only once.
    /// The private key and the map cannot be empty.
    fn share_group_private_key(
        &mut self,
        request_context: &Self::RequestContext,
        group_key: &CryptAuthKey,
        id_to_encrypting_key_map: &IdToEncryptingKeyMap,
        callback: ShareGroupPrivateKeyAttemptFinishedCallback,
    ) {
        let base = self.base_mut();
        debug_assert!(!base.was_share_group_private_key_called);
        base.was_share_group_private_key_called = true;
        debug_assert!(!group_key.private_key().is_empty());
        debug_assert!(!id_to_encrypting_key_map.is_empty());
        base.callback = Some(callback);
        self.on_attempt_started(request_context, group_key, id_to_encrypting_key_map);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::cryptauth_key::{KeyType, Status};
    use crypto_s1::reference::ReferencePrimitives;

    #[derive(Default)]
    struct FakeSharer {
        base: CryptAuthGroupPrivateKeySharerBase,
        started_for: RefCell<Vec<usize>>,
        finish_with: Option<ResultCode>,
    }

    impl CryptAuthGroupPrivateKeySharer for FakeSharer {
        type RequestContext = ();

        fn base(&self) -> &CryptAuthGroupPrivateKeySharerBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut CryptAuthGroupPrivateKeySharerBase {
            &mut self.base
        }

        fn on_attempt_started(
            &mut self,
            _request_context: &(),
            _group_key: &CryptAuthKey,
            id_to_encrypting_key_map: &IdToEncryptingKeyMap,
        ) {
            self.started_for
                .borrow_mut()
                .push(id_to_encrypting_key_map.len());
            if let Some(code) = self.finish_with {
                self.base.on_attempt_finished(code);
            }
        }
    }

    fn group_key() -> CryptAuthKey {
        CryptAuthKey::new_asymmetric(
            vec![1, 2],
            vec![3, 4],
            Status::ACTIVE,
            KeyType::P256,
            None,
            &ReferencePrimitives,
        )
    }

    #[test]
    fn share_group_private_key_starts_attempt_with_the_map() {
        let mut sharer = FakeSharer {
            finish_with: Some(ResultCode::ErrorShareGroupPrivateKeyApiCallOffline),
            ..Default::default()
        };
        let mut map = IdToEncryptingKeyMap::new();
        map.insert("device1".to_string(), "key1".to_string());
        map.insert("device2".to_string(), "key2".to_string());
        let results = Rc::new(RefCell::new(Vec::new()));
        let results_clone = results.clone();
        sharer.share_group_private_key(
            &(),
            &group_key(),
            &map,
            Box::new(move |code| results_clone.borrow_mut().push(code)),
        );
        assert_eq!(*sharer.started_for.borrow(), vec![2]);
        assert_eq!(
            *results.borrow(),
            vec![ResultCode::ErrorShareGroupPrivateKeyApiCallOffline]
        );
    }

    #[test]
    fn callback_waits_until_attempt_finishes() {
        let mut sharer = FakeSharer::default();
        let mut map = IdToEncryptingKeyMap::new();
        map.insert("device1".to_string(), "key1".to_string());
        let results = Rc::new(RefCell::new(Vec::new()));
        let results_clone = results.clone();
        sharer.share_group_private_key(
            &(),
            &group_key(),
            &map,
            Box::new(move |code| results_clone.borrow_mut().push(code)),
        );
        assert!(results.borrow().is_empty());
        sharer.base.on_attempt_finished(ResultCode::Success);
        assert_eq!(*results.borrow(), vec![ResultCode::Success]);
    }
}
