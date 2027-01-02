// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/data_sharing/public/personal_collaboration_data/personal_collaboration_data_service.h`.
//!
//! The service is a trait. Observers are `Weak` references, because the C++
//! service does not own them. The `base::SupportsUserData` base is not ported.

use std::rc::Weak;

use chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;

/// `PersonalCollaborationDataService::SpecificsType`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecificsType {
    Unknown = 0,
    SharedTabSpecifics = 1,
    SharedTabGroupSpecifics = 2,
}

/// `PersonalCollaborationDataService::Observer`: updates to the personal
/// collaboration data, from the local or the remote clients.
pub trait PersonalCollaborationDataObserver {
    /// `OnInitialized()`: the database is loaded. Called at once when it
    /// already is.
    fn on_initialized(&self) {}

    /// `OnSpecificsUpdated()`: specifics were added or changed.
    fn on_specifics_updated(
        &self,
        _specifics_type: SpecificsType,
        _storage_key: &str,
        _specifics: &SharedTabGroupAccountDataSpecifics,
    ) {
    }

    /// `OnPersonalCollaborationDataServiceDestroyed()`: the service is being
    /// destroyed.
    fn on_personal_collaboration_data_service_destroyed(&self) {}
}

/// `PersonalCollaborationDataService`: the personal data of a collaboration.
pub trait PersonalCollaborationDataService: KeyedService {
    /// `DataTypeActivationResponse`, which the controller delegate uses.
    type ActivationResponse;

    /// `AddObserver()`.
    fn add_observer(&self, observer: Weak<dyn PersonalCollaborationDataObserver>);

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Weak<dyn PersonalCollaborationDataObserver>);

    /// `GetSpecifics()`: the specifics of a storage key, with unknown fields
    /// trimmed.
    fn get_specifics(
        &self,
        specifics_type: SpecificsType,
        storage_key: &str,
    ) -> Option<SharedTabGroupAccountDataSpecifics>;

    /// `GetAllSpecifics()`: all local specifics. The references are valid until
    /// the next change of the data.
    fn get_all_specifics(&self) -> Vec<&SharedTabGroupAccountDataSpecifics>;

    /// `CreateOrUpdateSpecifics()`: calls `mutator` with the trimmed specifics
    /// of the key, which it then changes.
    fn create_or_update_specifics(
        &mut self,
        specifics_type: SpecificsType,
        storage_key: &str,
        mutator: Box<dyn FnOnce(&mut SharedTabGroupAccountDataSpecifics) + '_>,
    );

    /// `DeleteSpecifics()`.
    fn delete_specifics(&mut self, specifics_type: SpecificsType, storage_key: &str);

    /// `IsInitialized()`.
    fn is_initialized(&self) -> bool;

    /// `GetControllerDelegate()`: the delegate of the
    /// `SHARED_TAB_GROUP_ACCOUNT_DATA` data type.
    fn get_controller_delegate(
        &mut self,
    ) -> Weak<dyn DataTypeControllerDelegate<ActivationResponse = Self::ActivationResponse>>;
}

/// `ScopedObservationTraits` of the service: adds and removes observers for a
/// `base::ScopedObservation`.
pub struct ScopedObservationTraits;

impl ScopedObservationTraits {
    /// `ScopedObservationTraits::AddObserver()`.
    pub fn add_observer<S: PersonalCollaborationDataService + ?Sized>(
        source: &S,
        observer: Weak<dyn PersonalCollaborationDataObserver>,
    ) {
        source.add_observer(observer);
    }

    /// `ScopedObservationTraits::RemoveObserver()`.
    pub fn remove_observer<S: PersonalCollaborationDataService + ?Sized>(
        source: &S,
        observer: &Weak<dyn PersonalCollaborationDataObserver>,
    ) {
        source.remove_observer(observer);
    }
}
