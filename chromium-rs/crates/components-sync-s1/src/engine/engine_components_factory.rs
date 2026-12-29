// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/engine_components_factory.h`.
//!
//! This file has only the interface. The components that it builds (the
//! scheduler, the cycle context, the connection manager and the others) are not
//! ported by any crate of the tree, so the factory names them as associated
//! types. An implementation picks the types it builds.

use chromium_base::time::TimeDelta;

use super::cancelation_signal::CancelationSignal;

/// Whether the initial retries of a backoff are shortened, for integration
/// tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackoffOverride {
    Normal,
    /// Uses `kInitialBackoffShortRetrySeconds` for all initial retries, so that
    /// integration tests do not wait for long delays.
    ShortInitialRetryOverride,
}

/// Configuration options for the internal components. It follows the command
/// line switches of Chrome, and grows and shrinks with the experiments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches {
    pub backoff_override: BackoffOverride,
    pub force_short_nudge_delay_for_test: bool,
}

/// `EngineComponentsFactory`.
pub trait EngineComponentsFactory {
    /// `SyncScheduler`.
    type Scheduler;
    /// `SyncCycleContext`.
    type CycleContext;
    /// `ServerConnectionManager`.
    type ConnectionManager;
    /// `ExtensionsActivity`.
    type ExtensionsActivity;
    /// `DebugInfoGetter`.
    type DebugInfoGetter;
    /// `DataTypeRegistry`.
    type DataTypeRegistry;
    /// `SyncEngineEventListener`.
    type EventListener;
    /// `SyncAccessTokenFetcher`.
    type AccessTokenFetcher;

    /// `BuildScheduler`.
    fn build_scheduler(
        &self,
        name: &str,
        context: &mut Self::CycleContext,
        cancelation_signal: &CancelationSignal,
    ) -> Box<Self::Scheduler>;

    /// `BuildContext`.
    #[allow(clippy::too_many_arguments)]
    fn build_context(
        &self,
        connection_manager: &mut Self::ConnectionManager,
        extensions_activity: &mut Self::ExtensionsActivity,
        listeners: Vec<&mut Self::EventListener>,
        debug_info_getter: &mut Self::DebugInfoGetter,
        data_type_registry: &mut Self::DataTypeRegistry,
        cache_guid: &str,
        store_birthday: &str,
        bag_of_chips: &[u8],
        poll_interval: TimeDelta,
        account_email: &str,
        sync_access_token_fetcher: &mut Self::AccessTokenFetcher,
    ) -> Box<Self::CycleContext>;

    /// `BuildConnectionManager`. May be called at most once.
    fn build_connection_manager(
        &self,
        cache_guid: &str,
        cancelation_signal: &CancelationSignal,
    ) -> Box<Self::ConnectionManager>;
}
