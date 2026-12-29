// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/gpm_pin_recovery_factor_impl.h` and `.cc`.
//!
//! The C++ class is still a fail-closed stub: every operation answers as if
//! nothing is stored and nothing is reachable. The port keeps that behaviour.

use components_feed_s2::gpm_pin_recovery_factor::{
    FetchPinStateCallback, FetchPinStatus, GpmPinRecoveryFactor, HashedPin, UploadPinCallback,
    MAX_FAILED_ATTEMPTS,
};
use components_trusted_vault_s1::standalone_trusted_vault_storage::KeyStorage;
use components_trusted_vault_s3::trusted_vault_request::current_default_task_queue;

/// Production implementation of [`GpmPinRecoveryFactor`].
#[derive(Debug)]
pub struct GpmPinRecoveryFactorImpl {}

impl GpmPinRecoveryFactorImpl {
    /// The C++ constructor `CHECK`s that `key_storage` is not null. A Rust
    /// reference is never null. The C++ stores none of its arguments, so the
    /// port stores none either, and it does not take the primary account or the
    /// two network connections, which are not used.
    pub fn new(_key_storage: &dyn KeyStorage) -> Self {
        Self {}
    }
}

impl GpmPinRecoveryFactor for GpmPinRecoveryFactorImpl {
    /// Posts a call of `callback` with `kError` and no state to the current
    /// default task queue, as `BindPostTaskToCurrentDefault` does. The call runs
    /// when the queue runs its tasks, not before this function returns.
    fn fetch_pin_state(&mut self, callback: FetchPinStateCallback) {
        current_default_task_queue().post(move || callback(FetchPinStatus::Error, None));
    }

    /// Posts a call of `callback` with `false`, as the C++ does when nothing is
    /// uploaded. The call runs when the queue runs its tasks, see
    /// `fetch_pin_state`.
    fn upload_pin(&mut self, _hashed_pin: HashedPin, callback: UploadPinCallback) {
        current_default_task_queue().post(move || callback(false));
    }

    fn record_failed_attempt(&mut self) -> i32 {
        MAX_FAILED_ATTEMPTS
    }

    fn reset_failed_attempts(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use components_feed_s2::gpm_pin_recovery_factor::PinForm;
    use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    /// A storage without any keys, which is what the stub sees.
    struct FakeKeyStorage;

    impl KeyStorage for FakeKeyStorage {
        fn get_vault_keys(&self, _gaia_id: &GaiaId, _domain: SecurityDomainId) -> Vec<Vec<u8>> {
            Vec::new()
        }

        fn get_last_key_version(&self, _gaia_id: &GaiaId, _domain: SecurityDomainId) -> i32 {
            0
        }

        fn set_vault_keys(
            &mut self,
            _gaia_id: &GaiaId,
            _domain: SecurityDomainId,
            _keys: &[Vec<u8>],
            _last_key_version: i32,
        ) {
        }

        fn get_keys_marked_as_stale_by_consumer(
            &self,
            _gaia_id: &GaiaId,
            _domain: SecurityDomainId,
        ) -> bool {
            false
        }

        fn set_keys_marked_as_stale_by_consumer(
            &mut self,
            _gaia_id: &GaiaId,
            _domain: SecurityDomainId,
            _keys_marked_as_stale: bool,
        ) {
        }

        fn has_non_constant_key(&self, _gaia_id: &GaiaId, _domain: SecurityDomainId) -> bool {
            false
        }
    }

    #[test]
    fn fetch_pin_state_reports_error() {
        let mut factor = GpmPinRecoveryFactorImpl::new(&FakeKeyStorage);
        let reported = Rc::new(RefCell::new(None));
        let sink = reported.clone();
        factor.fetch_pin_state(Box::new(move |status, state| {
            *sink.borrow_mut() = Some((status, state.is_none()));
        }));
        // The callback is posted, so it has not run yet.
        assert_eq!(*reported.borrow(), None);
        current_default_task_queue().run_until_idle();
        assert_eq!(*reported.borrow(), Some((FetchPinStatus::Error, true)));
    }

    #[test]
    fn upload_pin_reports_failure() {
        let mut factor = GpmPinRecoveryFactorImpl::new(&FakeKeyStorage);
        let reported = Rc::new(RefCell::new(None));
        let sink = reported.clone();
        let hashed_pin = HashedPin::new(
            crypto_s1::process_bound_string::ProcessBoundString::new(b"hash", false),
            vec![1, 2, 3],
            1024,
            PinForm::SixDigits,
        );
        factor.upload_pin(
            hashed_pin,
            Box::new(move |success| {
                *sink.borrow_mut() = Some(success);
            }),
        );
        // The callback is posted, so it has not run yet.
        assert_eq!(*reported.borrow(), None);
        current_default_task_queue().run_until_idle();
        assert_eq!(*reported.borrow(), Some(false));
    }

    #[test]
    fn record_failed_attempt_returns_max() {
        let mut factor = GpmPinRecoveryFactorImpl::new(&FakeKeyStorage);
        assert_eq!(factor.record_failed_attempt(), MAX_FAILED_ATTEMPTS);
        factor.reset_failed_attempts();
    }
}
