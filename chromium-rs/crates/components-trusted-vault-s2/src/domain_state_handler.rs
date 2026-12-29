// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/domain_state_handler.h`: the interface of
//! the handler of the security domain state.
//!
//! This file has only the interface. The C++ `Delegate` class is the trait
//! [`DomainStateHandlerDelegate`]. `CoreAccountInfo` and the UMA enum of the
//! hint reason are in headers that no crate has, so the traits take them as
//! associated types.

use components_trusted_vault_s1::trusted_vault_client::Staleness;
use components_trusted_vault_s1::trusted_vault_key_and_version::TrustedVaultKeyAndVersion;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;

/// `DomainStateHandler::IsEnrolledCallback`.
pub type IsEnrolledCallback = Box<dyn FnOnce(bool /*is_enrolled*/, Staleness)>;

/// `DomainStateHandler::FetchKeysCallback`.
pub type FetchKeysCallback = Box<dyn FnOnce(&[TrustedVaultKeyAndVersion])>;

/// `DomainStateHandler::Delegate`: notified of changes of the domain state,
/// and invoked to refresh stale keys.
pub trait DomainStateHandlerDelegate {
    /// `CoreAccountInfo`, which the caller chooses.
    type AccountInfo;

    /// Notifies the delegate that the degraded recoverability state for
    /// `security_domain` has changed.
    fn on_degraded_recoverability_changed(&mut self, security_domain: SecurityDomainId);

    /// Fetches vault keys for `account_info` in `security_domain`, attempting
    /// server-side recovery if local keys are absent or marked stale.
    fn fetch_keys(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        callback: FetchKeysCallback,
    );
}

/// `DomainStateHandler`.
pub trait DomainStateHandler {
    /// `CoreAccountInfo`, which the caller chooses.
    type AccountInfo;
    /// `TrustedVaultHintDegradedRecoverabilityChangedReasonForUMA`, which the
    /// caller chooses.
    type HintReason;

    /// Triggers an immediate refresh of the degraded recoverability state if
    /// periodic refreshing is active.
    fn hint_degraded_recoverability_changed(&mut self, reason: Self::HintReason);

    /// Resets the cached degraded recoverability state (without modifying
    /// persisted storage), stops periodic refreshes, cancels any in-flight
    /// server request, resolves any pending `get_is_recoverability_degraded`
    /// callback with `false`, re-evaluates or restarts pending `is_enrolled`
    /// calls, and notifies the delegate if the degraded recoverability state was
    /// previously known.
    fn reset(&mut self);

    /// Asynchronously returns whether recoverability is currently degraded via
    /// `cb`, and starts periodic refreshing if not already running. If the state
    /// is not yet known, `cb` is invoked once the first server refresh completes.
    fn get_is_recoverability_degraded(&mut self, cb: Box<dyn FnOnce(bool)>);

    /// Asynchronously checks whether the primary account is enrolled in the
    /// security domain, invoking `cb` with the enrollment state and its
    /// `Staleness`. Concurrent calls are supported.
    fn is_enrolled(&mut self, cb: IsEnrolledCallback);
}
