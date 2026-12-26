// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/configure_context.h` and `.cc`.

use chromium_base::time::Time;
use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
use components_sync_s1::base::sync_mode::SyncMode;
use components_sync_s1::engine::configure_reason::ConfigureReason;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `ConfigureContext`: the context in which sync was enabled. It holds the state
/// that can be assumed to be fixed while sync is enabled, or that is
/// representative of the last (re)configuration request. The sync service builds
/// it and passes it to the data type controllers, which pass the analogous
/// information on in the `DataTypeActivationRequest`.
#[derive(Clone, Debug)]
pub struct ConfigureContext {
    pub authenticated_gaia_id: GaiaId,
    pub account_managed_status: AccountManagedStatusFinderOutcome,
    pub cache_guid: String,
    pub sync_mode: SyncMode,
    pub reason: ConfigureReason,
    pub configuration_start_time: Time,
}

impl Default for ConfigureContext {
    fn default() -> Self {
        Self {
            authenticated_gaia_id: GaiaId::default(),
            account_managed_status: AccountManagedStatusFinderOutcome::Pending,
            cache_guid: String::new(),
            sync_mode: SyncMode::Full,
            reason: ConfigureReason::Unknown,
            configuration_start_time: Time::default(),
        }
    }
}
