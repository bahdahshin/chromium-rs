// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/kiosk_app_types.h` and `.cc`.
//!
//! `DUMP_WILL_BE_CHECK` of the C++ reports a crash dump without stopping. This
//! port has no crash reporting, so those checks do nothing and the functions
//! go on as the C++ does.

use components_user_manager_s1::account_id::AccountId;
use std::fmt;

/// Supported types of Kiosk apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KioskAppType {
    ChromeApp,
    WebApp,
    IsolatedWebApp,
    ArcvmApp,
}

/// Universal identifier for Kiosk apps.
#[derive(Clone, Debug, PartialEq)]
pub struct KioskAppId {
    /// The kind of the app.
    pub r#type: KioskAppType,
    /// The id of a Chrome app. `None` for the other kinds.
    pub app_id: Option<String>,
    /// The account of the Kiosk session.
    pub account_id: AccountId,
}

impl Default for KioskAppId {
    /// Gives the type `ChromeApp`, no app id and an empty account id.
    fn default() -> Self {
        Self {
            r#type: KioskAppType::ChromeApp,
            app_id: None,
            account_id: AccountId::default(),
        }
    }
}

impl KioskAppId {
    /// Identifies a Chrome app.
    pub fn for_chrome_app(chrome_app_id: &str, account_id: &AccountId) -> Self {
        // DUMP_WILL_BE_CHECK(account_id.is_valid()): not checked here.
        Self::new_chrome_app(chrome_app_id, account_id)
    }

    /// Identifies a web app.
    pub fn for_web_app(account_id: &AccountId) -> Self {
        // DUMP_WILL_BE_CHECK(account_id.is_valid()): not checked here.
        Self::new_with_type(KioskAppType::WebApp, account_id)
    }

    /// Identifies an isolated web app.
    pub fn for_isolated_web_app(account_id: &AccountId) -> Self {
        // DUMP_WILL_BE_CHECK(account_id.is_valid()): not checked here.
        Self::new_with_type(KioskAppType::IsolatedWebApp, account_id)
    }

    /// Identifies an ARCVM app.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is not valid. This is the `CHECK` of the C++
    /// function.
    pub fn for_arcvm_app(account_id: &AccountId) -> Self {
        assert!(
            account_id.is_valid(),
            "the account of an ARCVM Kiosk app must be valid"
        );
        Self::new_with_type(KioskAppType::ArcvmApp, account_id)
    }

    fn new_chrome_app(chrome_app_id: &str, account_id: &AccountId) -> Self {
        Self {
            r#type: KioskAppType::ChromeApp,
            app_id: Some(chrome_app_id.to_owned()),
            account_id: account_id.clone(),
        }
    }

    fn new_with_type(kind: KioskAppType, account_id: &AccountId) -> Self {
        Self {
            r#type: kind,
            app_id: None,
            account_id: account_id.clone(),
        }
    }
}

fn type_to_string(kind: KioskAppType) -> &'static str {
    match kind {
        KioskAppType::ChromeApp => "ChromeAppKiosk",
        KioskAppType::WebApp => "WebKiosk",
        KioskAppType::IsolatedWebApp => "IsolatedWebAppKiosk",
        KioskAppType::ArcvmApp => "ArcvmKiosk",
    }
}

impl fmt::Display for KioskAppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{type: {}, account_id: {}",
            type_to_string(self.r#type),
            self.account_id
        )?;
        if let Some(app_id) = &self.app_id {
            write!(f, ", app_id: {app_id}")?;
        }
        write!(f, "}}")
    }
}

/// Set of parameters required to install a Kiosk app from a cached location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KioskAppInstallParams {
    /// Id of the primary Kiosk app.
    pub id: String,
    /// Location of the crx file in local cache.
    pub crx_file_location: String,
    /// Version of the app to be installed.
    pub version: String,
    /// Indicates whether the app should be downloaded from Chrome Web Store.
    pub is_store_app: bool,
}

impl KioskAppInstallParams {
    /// Creates the parameters from their four parts.
    pub fn new(id: String, crx_file_location: String, version: String, is_store_app: bool) -> Self {
        Self {
            id,
            crx_file_location,
            version,
            is_store_app,
        }
    }
}

/// The result of installing the apps of a Kiosk session. The values persist
/// to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KioskInstallResult {
    Unknown = 0,
    /// Installation completed successfully, kiosk is ready to launch.
    Success = 1,
    /// Primary app is not cached yet, network is required to rectify.
    PrimaryAppNotCached = 2,
    /// Install of primary app failed.
    PrimaryAppInstallFailed = 3,
    /// Install of a secondary app failed.
    SecondaryAppInstallFailed = 4,
    /// The primary app does not have kiosk support in the manifest.
    PrimaryAppNotKioskEnabled = 5,
    /// Update of primary app failed, but an installed version already exists.
    PrimaryAppUpdateFailed = 6,
    /// Update of secondary app failed, but an installed version already exists.
    SecondaryAppUpdateFailed = 7,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> AccountId {
        AccountId::from_user_email("kiosk-user@example.com")
    }

    #[test]
    fn chrome_app_keeps_its_id() {
        let id = KioskAppId::for_chrome_app("abcdefghijklmnop", &account());
        assert_eq!(id.r#type, KioskAppType::ChromeApp);
        assert_eq!(id.app_id.as_deref(), Some("abcdefghijklmnop"));
        assert_eq!(id.account_id, account());
    }

    #[test]
    fn other_kinds_have_no_app_id() {
        assert_eq!(KioskAppId::for_web_app(&account()).app_id, None);
        assert_eq!(KioskAppId::for_isolated_web_app(&account()).app_id, None);
        assert_eq!(KioskAppId::for_arcvm_app(&account()).app_id, None);
        assert_eq!(
            KioskAppId::for_web_app(&account()).r#type,
            KioskAppType::WebApp
        );
        assert_eq!(
            KioskAppId::for_isolated_web_app(&account()).r#type,
            KioskAppType::IsolatedWebApp
        );
        assert_eq!(
            KioskAppId::for_arcvm_app(&account()).r#type,
            KioskAppType::ArcvmApp
        );
    }

    #[test]
    fn equality_compares_type_app_id_and_account() {
        let chrome = KioskAppId::for_chrome_app("app", &account());
        assert_eq!(chrome, KioskAppId::for_chrome_app("app", &account()));
        assert_ne!(chrome, KioskAppId::for_chrome_app("other", &account()));
        assert_ne!(chrome, KioskAppId::for_web_app(&account()));
    }

    #[test]
    fn default_is_a_chrome_app_without_id() {
        let id = KioskAppId::default();
        assert_eq!(id.r#type, KioskAppType::ChromeApp);
        assert_eq!(id.app_id, None);
        assert_eq!(id.account_id, AccountId::default());
    }

    #[test]
    fn display_names_each_kind() {
        let account = account();
        let text = format!("{account}");
        assert_eq!(
            KioskAppId::for_chrome_app("abc", &account).to_string(),
            format!("{{type: ChromeAppKiosk, account_id: {text}, app_id: abc}}")
        );
        assert_eq!(
            KioskAppId::for_web_app(&account).to_string(),
            format!("{{type: WebKiosk, account_id: {text}}}")
        );
        assert_eq!(
            KioskAppId::for_isolated_web_app(&account).to_string(),
            format!("{{type: IsolatedWebAppKiosk, account_id: {text}}}")
        );
        assert_eq!(
            KioskAppId::for_arcvm_app(&account).to_string(),
            format!("{{type: ArcvmKiosk, account_id: {text}}}")
        );
    }

    #[test]
    #[should_panic]
    fn arcvm_app_needs_a_valid_account() {
        let _ = KioskAppId::for_arcvm_app(&AccountId::default());
    }

    #[test]
    fn install_params_keep_their_parts() {
        let params = KioskAppInstallParams::new(
            "id".to_owned(),
            "/cache/app.crx".to_owned(),
            "1.2.3".to_owned(),
            true,
        );
        assert_eq!(params.id, "id");
        assert_eq!(params.crx_file_location, "/cache/app.crx");
        assert_eq!(params.version, "1.2.3");
        assert!(params.is_store_app);
        assert_eq!(params.clone(), params);
    }

    #[test]
    fn install_result_values_persist_to_logs() {
        assert_eq!(KioskInstallResult::Unknown as i32, 0);
        assert_eq!(KioskInstallResult::Success as i32, 1);
        assert_eq!(KioskInstallResult::PrimaryAppNotCached as i32, 2);
        assert_eq!(KioskInstallResult::PrimaryAppInstallFailed as i32, 3);
        assert_eq!(KioskInstallResult::SecondaryAppInstallFailed as i32, 4);
        assert_eq!(KioskInstallResult::PrimaryAppNotKioskEnabled as i32, 5);
        assert_eq!(KioskInstallResult::PrimaryAppUpdateFailed as i32, 6);
        assert_eq!(KioskInstallResult::SecondaryAppUpdateFailed as i32, 7);
    }
}
