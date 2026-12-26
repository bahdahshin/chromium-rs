// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/external_constants.h` and `external_constants.cc`.
//!
//! `ExternalConstants` is an interface. Its implementations are not ported,
//! and neither is `CreateExternalConstants`. `CrxVerifierFormat` is left out of
//! the trait, because `crx_file::VerifierFormat` has no crate.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_base::value::Dict;
use url_s2::gurl::GURL;

/// `updater::EventLoggingPermissionProvider`. The directory name that macOS
/// also has is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventLoggingPermissionProvider {
    pub app_id: String,
}

/// `updater::ExternalConstants`: the constants that a deployment can override.
/// An implementation can pass the lookups it does not answer to `next_provider`.
pub trait ExternalConstants {
    /// The update URLs.
    fn update_url(&self) -> Vec<GURL>;
    fn crash_upload_url(&self) -> GURL;
    fn app_logo_url(&self) -> GURL;
    fn event_logging_url(&self) -> GURL;
    fn use_cup(&self) -> bool;
    fn initial_delay(&self) -> TimeDelta;
    fn server_keep_alive_time(&self) -> TimeDelta;
    /// The public key hash of the CRX, if one is set.
    fn crx_public_key_hash(&self) -> Option<Vec<u8>>;
    fn minimum_event_logging_cooldown(&self) -> TimeDelta;
    fn get_event_logging_permission_provider(&self) -> Option<EventLoggingPermissionProvider>;
    fn dict_policies(&self) -> Dict;
    fn overinstall_timeout(&self) -> TimeDelta;
    fn idle_check_period(&self) -> TimeDelta;
    fn is_machine_managed(&self) -> Option<bool>;
    fn ceca_connection_timeout(&self) -> TimeDelta;
}

/// The `next_provider_` member of `ExternalConstants`, and its constructor.
pub struct ExternalConstantsBase {
    next_provider: Option<Rc<dyn ExternalConstants>>,
}

impl ExternalConstantsBase {
    /// `ExternalConstants::ExternalConstants(next_provider)`.
    pub fn new(next_provider: Option<Rc<dyn ExternalConstants>>) -> Self {
        Self { next_provider }
    }

    /// The provider to ask for a value that this one does not set.
    pub fn next_provider(&self) -> Option<&Rc<dyn ExternalConstants>> {
        self.next_provider.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_keeps_next_provider() {
        let base = ExternalConstantsBase::new(None);
        assert!(base.next_provider().is_none());
    }
}
