// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/credential_manager_logger.{h,cc}`.
//!
//! The C++ class keeps a raw pointer to the `autofill::LogManager`. Here the
//! logger borrows the manager for its lifetime.

use components_autofill_s6::components::password_manager::core::common::credential_manager_types::{
    credential_type_to_string, CredentialMediationRequirement, CredentialType,
};
use components_autofill_s9::log_buffer_submitter::log_af_to_manager;
use components_autofill_s9::log_manager::LogManager;
use components_autofill_s14::save_password_progress_logger::scrub_url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// Logs Credential Management API calls to `chrome://password-manager-internals`.
pub struct CredentialManagerLogger<'a> {
    /// The LogManager to which logs can be sent for display.
    log_manager: &'a dyn LogManager,
}

impl<'a> CredentialManagerLogger<'a> {
    /// `CredentialManagerLogger(autofill::LogManager*)`.
    pub fn new(log_manager: &'a dyn LogManager) -> Self {
        Self { log_manager }
    }

    /// `LogRequestCredential`: a `get()` call, with the origin, the mediation
    /// and the federation providers.
    pub fn log_request_credential(
        &self,
        origin: &Origin,
        mediation: CredentialMediationRequirement,
        federations: &[GURL],
    ) {
        let mut s = format!("CM API get credentials: origin={}", serialize(origin));
        s.push_str(", mediation=");
        s.push_str(match mediation {
            CredentialMediationRequirement::Silent => "silent",
            CredentialMediationRequirement::Optional => "optional",
            CredentialMediationRequirement::Required => "required",
            CredentialMediationRequirement::Conditional => "conditional",
        });
        s.push_str(", federations=");
        for federation_provider in federations {
            s.push_str(&scrub_url(federation_provider));
            s.push_str(", ");
        }
        self.write(&s);
    }

    /// `LogSendCredential`: a credential is sent to the page.
    pub fn log_send_credential(&self, origin: &Origin, credential_type: CredentialType) {
        let s = format!(
            "CM API send a credential: origin={}, CredentialType={}",
            serialize(origin),
            credential_type_to_string(credential_type)
        );
        self.write(&s);
    }

    /// `LogStoreCredential`: a credential is saved.
    pub fn log_store_credential(&self, origin: &Origin, credential_type: CredentialType) {
        let s = format!(
            "CM API save a credential: origin={}, CredentialType={}",
            serialize(origin),
            credential_type_to_string(credential_type)
        );
        self.write(&s);
    }

    /// `LogPreventSilentAccess`: the page signs out.
    pub fn log_prevent_silent_access(&self, origin: &Origin) {
        let s = format!("CM API sign out: origin={}", serialize(origin));
        self.write(&s);
    }

    /// `LOG_AF(*log_manager_) << s`.
    fn write(&self, s: &str) {
        log_af_to_manager(self.log_manager, |buffer| {
            buffer.text(s);
        });
    }
}

/// `url::Origin::Serialize()`. The serialization is ASCII.
fn serialize(origin: &Origin) -> String {
    String::from_utf8_lossy(&origin.serialize()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{Dict, Value};
    use components_autofill_s9::log_buffer_submitter::LogBufferSubmitter;
    use std::cell::RefCell;
    use url_parse_s1::gurl;
    use url_parse_s1::Url;

    const SITE_ORIGIN: &str = "https://example.com";
    const FEDERATION_ORIGIN: &str = "https://google.com";

    /// The `LogManager` of the C++ test: records each entry that is submitted.
    #[derive(Default)]
    struct MockLogManager {
        entries: RefCell<Vec<Dict>>,
    }

    impl LogManager for MockLogManager {
        fn is_logging_active(&self) -> bool {
            true
        }

        fn log(&self) -> LogBufferSubmitter<'_> {
            LogBufferSubmitter::new(Some(self))
        }

        fn process_log(&self, node: Dict) {
            self.entries.borrow_mut().push(node);
        }
    }

    impl MockLogManager {
        /// The `value` string of each entry, in order.
        fn values(&self) -> Vec<String> {
            self.entries
                .borrow()
                .iter()
                .map(|entry| {
                    entry
                        .get("value")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                })
                .collect()
        }
    }

    fn origin(text: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(text))
    }

    #[test]
    fn log_request_credential() {
        let log_manager = MockLogManager::default();
        let logger = CredentialManagerLogger::new(&log_manager);
        logger.log_request_credential(
            &origin(SITE_ORIGIN),
            CredentialMediationRequirement::Silent,
            &[gurl(FEDERATION_ORIGIN)],
        );
        let values = log_manager.values();
        assert_eq!(values.len(), 1);
        assert!(values[0].contains(SITE_ORIGIN));
        assert!(values[0].contains(FEDERATION_ORIGIN));
    }

    #[test]
    fn log_send_credential() {
        let log_manager = MockLogManager::default();
        let logger = CredentialManagerLogger::new(&log_manager);
        logger.log_send_credential(&origin(SITE_ORIGIN), CredentialType::Password);
        let values = log_manager.values();
        assert_eq!(values.len(), 1);
        assert!(values[0].contains(SITE_ORIGIN));
    }

    #[test]
    fn log_store_credential() {
        let log_manager = MockLogManager::default();
        let logger = CredentialManagerLogger::new(&log_manager);
        logger.log_store_credential(&origin(SITE_ORIGIN), CredentialType::Password);
        let values = log_manager.values();
        assert_eq!(values.len(), 1);
        assert!(values[0].contains(SITE_ORIGIN));
    }

    #[test]
    fn log_prevent_silent_access() {
        let log_manager = MockLogManager::default();
        let logger = CredentialManagerLogger::new(&log_manager);
        logger.log_prevent_silent_access(&origin(SITE_ORIGIN));
        let values = log_manager.values();
        assert_eq!(values.len(), 1);
        assert!(values[0].contains(SITE_ORIGIN));
    }
}
