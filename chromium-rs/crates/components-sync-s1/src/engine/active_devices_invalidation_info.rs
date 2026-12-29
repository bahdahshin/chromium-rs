// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/active_devices_invalidation_info.h` and `.cc`.

use std::collections::BTreeMap;

use components_sync_base_2::DataTypeSet;

/// The most FCM registration tokens that are sent with an invalidation.
const MAX_FCM_REGISTRATION_TOKENS: usize = 5;

/// What the device knows about the other devices that are interested in
/// invalidations.
///
/// `fcm_token_and_interested_data_types` is a `BTreeMap` here, where the C++ has
/// an `absl::flat_hash_map`. The order of its tokens is not part of the
/// contract in the C++ either.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveDevicesInvalidationInfo {
    initialized: bool,
    all_fcm_registration_tokens: Vec<String>,
    all_interested_data_types: DataTypeSet,
    fcm_token_and_interested_data_types: BTreeMap<String, DataTypeSet>,
    old_invalidations_interested_data_types: DataTypeSet,
}

impl ActiveDevicesInvalidationInfo {
    /// `CreateUninitialized`: the sync engine is not initialized, and there is no
    /// information about other devices.
    pub fn create_uninitialized() -> Self {
        Self::new(false)
    }

    /// `Create`: the information from all the other devices, and from the local
    /// device if it waits for its own invalidations.
    pub fn create(
        all_fcm_registration_tokens: Vec<String>,
        all_interested_data_types: DataTypeSet,
        fcm_token_and_interested_data_types: BTreeMap<String, DataTypeSet>,
        old_invalidations_interested_data_types: DataTypeSet,
    ) -> Self {
        Self {
            initialized: true,
            all_fcm_registration_tokens,
            all_interested_data_types,
            fcm_token_and_interested_data_types,
            old_invalidations_interested_data_types,
        }
    }

    /// The private constructor of the C++ class.
    fn new(initialized: bool) -> Self {
        Self {
            initialized,
            ..Self::default()
        }
    }

    /// `IsSingleClientForTypes`: true when no other device is interested in any
    /// of `types`. False when that is not known, or when `types` is interested.
    pub fn is_single_client_for_types(&self, types: DataTypeSet) -> bool {
        if !self.initialized {
            return false;
        }
        types.intersection(self.all_interested_data_types).empty()
    }

    /// `IsSingleClientWithStandaloneInvalidationsForTypes`: true when no other
    /// active device with standalone invalidations enabled is interested in
    /// `types`.
    pub fn is_single_client_with_standalone_invalidations_for_types(
        &self,
        types: DataTypeSet,
    ) -> bool {
        if !self.initialized {
            return false;
        }
        types
            .intersection(self.get_all_interested_data_types_for_standalone_invalidations())
            .empty()
    }

    /// `IsSingleClientWithOldInvalidationsForTypes`: true when no other active
    /// device with standalone invalidations disabled is interested in `types`.
    pub fn is_single_client_with_old_invalidations_for_types(&self, types: DataTypeSet) -> bool {
        if !self.initialized {
            return false;
        }
        types
            .intersection(self.old_invalidations_interested_data_types)
            .empty()
    }

    /// `all_fcm_registration_tokens`: every remote FCM token of the device. The
    /// list may hold the local token, if the server sends a reflection.
    pub fn all_fcm_registration_tokens(&self) -> &[String] {
        &self.all_fcm_registration_tokens
    }

    /// `GetFcmRegistrationTokensForInterestedClients`: the tokens of the devices
    /// that are interested in any of `types`. When there are more than
    /// [`MAX_FCM_REGISTRATION_TOKENS`], the list is empty, and the caller uses
    /// the single-client check instead.
    pub fn get_fcm_registration_tokens_for_interested_clients(
        &self,
        types: DataTypeSet,
    ) -> Vec<String> {
        let mut fcm_tokens = Vec::new();
        for (fcm_token, interested_types) in &self.fcm_token_and_interested_data_types {
            if types.intersection(*interested_types).empty() {
                continue;
            }
            if fcm_tokens.len() >= MAX_FCM_REGISTRATION_TOKENS {
                fcm_tokens.clear();
                // The single client check decides whether devices with standalone
                // invalidations are interested.
                debug_assert!(!self.is_single_client_with_standalone_invalidations_for_types(types));
                break;
            }
            fcm_tokens.push(fcm_token.clone());
        }
        fcm_tokens
    }

    /// The types of all the devices with standalone invalidations.
    fn get_all_interested_data_types_for_standalone_invalidations(&self) -> DataTypeSet {
        let mut result = DataTypeSet::default();
        for interested_types in self.fcm_token_and_interested_data_types.values() {
            for data_type in interested_types.iter() {
                result.put(data_type);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use components_sync_base_2::DataType;

    use super::*;

    fn bookmarks() -> DataTypeSet {
        DataTypeSet::from_types(&[DataType::Bookmarks])
    }

    #[test]
    fn uninitialized_is_never_a_single_client() {
        let info = ActiveDevicesInvalidationInfo::create_uninitialized();
        assert!(!info.is_single_client_for_types(bookmarks()));
        assert!(!info.is_single_client_with_standalone_invalidations_for_types(bookmarks()));
        assert!(!info.is_single_client_with_old_invalidations_for_types(bookmarks()));
    }

    #[test]
    fn single_client_when_no_other_device_has_the_types() {
        let info = ActiveDevicesInvalidationInfo::create(
            vec!["token".to_owned()],
            DataTypeSet::from_types(&[DataType::Preferences]),
            BTreeMap::new(),
            DataTypeSet::default(),
        );
        assert!(info.is_single_client_for_types(bookmarks()));
        assert!(!info.is_single_client_for_types(DataTypeSet::from_types(&[DataType::Preferences])));
        assert!(info.is_single_client_with_standalone_invalidations_for_types(bookmarks()));
        assert!(info.is_single_client_with_old_invalidations_for_types(bookmarks()));
        assert_eq!(&["token".to_owned()], info.all_fcm_registration_tokens());
    }

    #[test]
    fn tokens_of_interested_clients_are_returned() {
        let mut map = BTreeMap::new();
        map.insert("a".to_owned(), bookmarks());
        map.insert(
            "b".to_owned(),
            DataTypeSet::from_types(&[DataType::Preferences]),
        );
        let info = ActiveDevicesInvalidationInfo::create(
            Vec::new(),
            DataTypeSet::from_types(&[DataType::Bookmarks, DataType::Preferences]),
            map,
            DataTypeSet::default(),
        );
        assert_eq!(
            vec!["a".to_owned()],
            info.get_fcm_registration_tokens_for_interested_clients(bookmarks())
        );
        assert!(!info.is_single_client_with_standalone_invalidations_for_types(bookmarks()));
    }

    #[test]
    fn too_many_tokens_give_an_empty_list() {
        let mut map = BTreeMap::new();
        for i in 0..6 {
            map.insert(format!("token{i}"), bookmarks());
        }
        let info = ActiveDevicesInvalidationInfo::create(
            Vec::new(),
            bookmarks(),
            map,
            DataTypeSet::default(),
        );
        assert!(info
            .get_fcm_registration_tokens_for_interested_clients(bookmarks())
            .is_empty());
    }
}
