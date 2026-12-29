// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/password_protection/stub_password_reuse_detection_manager_client.{h,cc}`.
//!
//! The base class is in `components-safe-browsing-s1`, and the types that it
//! names are associated types there. This stub picks the real types.

use components_password_manager_s5::password_manager_metrics_util::PasswordType;
use components_password_manager_s6::password_reuse_detector::MatchingReusedCredential;
use components_password_manager_s6::password_reuse_manager::PasswordReuseManager as PasswordReuseManagerTrait;
use components_safe_browsing_s1::password_reuse_detection_manager_client::PasswordReuseDetectionManagerClient;
use components_search_engines_s1::stub_log_manager::StubLogManager;

/// `safe_browsing::StubPasswordReuseDetectionManagerClient`: a base for mock or
/// test clients. Its methods are trivial stubs. Do NOT use in production.
#[derive(Debug, Default)]
pub struct StubPasswordReuseDetectionManagerClient {
    log_manager: StubLogManager,
}

impl StubPasswordReuseDetectionManagerClient {
    /// Creates the stub client.
    pub fn new() -> Self {
        Self {
            log_manager: StubLogManager::new(),
        }
    }
}

impl PasswordReuseDetectionManagerClient for StubPasswordReuseDetectionManagerClient {
    type PasswordType = PasswordType;
    type MatchingReusedCredential = MatchingReusedCredential;
    type LogManager = StubLogManager;
    type PasswordReuseManager = dyn PasswordReuseManagerTrait;

    /// `GetCurrentLogManager()`: returns the stub log manager.
    fn get_current_log_manager(&mut self) -> Option<&mut StubLogManager> {
        Some(&mut self.log_manager)
    }

    /// `GetPasswordReuseManager()`: always `nullptr` in C++.
    fn get_password_reuse_manager(&self) -> Option<&Self::PasswordReuseManager> {
        None
    }

    /// `IsHistorySyncAccountEmail()`: always false.
    fn is_history_sync_account_email(&mut self, _username: &str) -> bool {
        false
    }

    /// `IsPasswordFieldDetectedOnPage()`: always false.
    fn is_password_field_detected_on_page(&mut self) -> bool {
        false
    }

    /// `CheckProtectedPasswordEntry()`: does nothing.
    fn check_protected_password_entry(
        &mut self,
        _reused_password_type: PasswordType,
        _username: &str,
        _matching_reused_credentials: &[MatchingReusedCredential],
        _password_field_exists: bool,
        _reused_password_hash: u64,
        _domain: &str,
    ) {
    }

    /// `MaybeLogPasswordReuseDetectedEvent()`: does nothing.
    fn maybe_log_password_reuse_detected_event(&mut self) {}
}
