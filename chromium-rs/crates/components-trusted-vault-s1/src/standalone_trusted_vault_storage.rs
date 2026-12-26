// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/standalone_trusted_vault_storage.h`: the
//! storage interfaces of the standalone trusted vault.
//!
//! `LocalRecoveryFactorType` is in `local_recovery_factor.h`, which no crate
//! has. The trait takes it as the associated type `LocalRecoveryFactorType`.

use std::collections::BTreeSet;

use chromium_proto::components::trusted_vault::proto::local_domains_data::PhysicalDeviceRecoveryFactorData;
use chromium_proto::components::trusted_vault::proto::local_trusted_vault::LocalTrustedVaultDegradedRecoverabilityState;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::product_key_and_version::ProductKeyAndVersion;
use crate::trusted_vault_server_constants::SecurityDomainId;

/// `RecoveryFactorRegistrationStorage`.
pub trait RecoveryFactorRegistrationStorage {
    /// `LocalRecoveryFactorType`.
    type LocalRecoveryFactorType: Copy;

    fn is_recovery_factor_registered(
        &self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        factor_type: Self::LocalRecoveryFactorType,
    ) -> bool;

    fn set_recovery_factor_registered(
        &mut self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        factor_type: Self::LocalRecoveryFactorType,
        registered: bool,
    );

    fn get_last_registration_returned_local_data_obsolete(
        &self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
    ) -> bool;

    fn set_last_registration_returned_local_data_obsolete(
        &mut self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        obsolete: bool,
    );
}

/// `PhysicalDeviceStorage`.
pub trait PhysicalDeviceStorage {
    fn get_physical_device_recovery_factor_data(
        &self,
        gaia_id: &GaiaId,
    ) -> PhysicalDeviceRecoveryFactorData;

    /// `MutatePhysicalDeviceRecoveryFactorData`: calls `mutator` on the stored
    /// data.
    fn mutate_physical_device_recovery_factor_data(
        &mut self,
        gaia_id: &GaiaId,
        mutator: &mut dyn FnMut(&mut PhysicalDeviceRecoveryFactorData),
    );
}

/// `KeyStorage`.
pub trait KeyStorage {
    fn get_vault_keys(&self, gaia_id: &GaiaId, domain: SecurityDomainId) -> Vec<Vec<u8>>;

    fn get_last_key_version(&self, gaia_id: &GaiaId, domain: SecurityDomainId) -> i32;

    fn set_vault_keys(
        &mut self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        keys: &[Vec<u8>],
        last_key_version: i32,
    );

    fn get_keys_marked_as_stale_by_consumer(
        &self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
    ) -> bool;

    fn set_keys_marked_as_stale_by_consumer(
        &mut self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        keys_marked_as_stale: bool,
    );

    fn has_non_constant_key(&self, gaia_id: &GaiaId, domain: SecurityDomainId) -> bool;
}

/// `ConnectionThrottlingStorage`.
pub trait ConnectionThrottlingStorage {
    fn get_last_failed_request_millis(&self, gaia_id: &GaiaId, domain: SecurityDomainId) -> i64;

    fn set_last_failed_request_millis(
        &mut self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        last_failed_request_millis: i64,
    );
}

/// `DegradedRecoverabilityStorage`.
pub trait DegradedRecoverabilityStorage {
    fn get_degraded_recoverability_state(
        &self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
    ) -> LocalTrustedVaultDegradedRecoverabilityState;

    fn set_degraded_recoverability_state(
        &mut self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        state: &LocalTrustedVaultDegradedRecoverabilityState,
    );
}

/// `ProductKeyStorage`.
pub trait ProductKeyStorage {
    fn get_product_keys(
        &self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        product_name: &str,
    ) -> Vec<ProductKeyAndVersion>;

    fn set_product_keys(
        &mut self,
        gaia_id: &GaiaId,
        domain: SecurityDomainId,
        product_name: &str,
        keys: &[ProductKeyAndVersion],
    );
}

/// `StandaloneTrustedVaultStorage`: all the storage interfaces, and the
/// operations on the whole storage.
pub trait StandaloneTrustedVaultStorage:
    RecoveryFactorRegistrationStorage
    + PhysicalDeviceStorage
    + KeyStorage
    + ProductKeyStorage
    + ConnectionThrottlingStorage
    + DegradedRecoverabilityStorage
{
    fn read_data_from_disk(&mut self);

    /// `BatchMutateStorage`: calls `mutator`, with the writes to disk batched.
    fn batch_mutate_storage(&mut self, mutator: &mut dyn FnMut());

    fn clear_domain_data_for_user(&mut self, gaia_id: &GaiaId, domain: SecurityDomainId);

    fn clear_data_for_unknown_users_or_mark_for_deletion(
        &mut self,
        known_gaia_ids: &BTreeSet<GaiaId>,
        primary_account_gaia_id: Option<&GaiaId>,
    );

    fn clear_data_for_users_marked_for_deletion(
        &mut self,
        primary_account_gaia_id: Option<&GaiaId>,
    );
}
