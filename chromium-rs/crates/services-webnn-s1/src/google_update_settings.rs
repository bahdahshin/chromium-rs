// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Linux (posix) functions of
//! `chrome/installer/util/google_update_settings_posix.cc`, which implement
//! declarations of `chrome/installer/util/google_update_settings.h`.
//!
//! The C++ functions use the singleton `ClientIdBackupFileManager`, which no
//! crate has. Here the functions take the methods they call as the trait
//! [`ClientIdBackupFileManager`], and the caller passes the manager in. The
//! crash reporter's `SetUploadConsent` is passed as a callback.
//!
//! `CollectStatsConsentTaskRunner` is not ported, see the crate documentation.

use chromium_base::time::Time;
use components_metrics_s1::client_info::ClientInfo;

/// `GoogleUpdateSettings::UpdatePolicy`. The values are set by Google Update
/// and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum UpdatePolicy {
    UpdatesDisabled = 0,
    AutomaticUpdates = 1,
    ManualUpdatesOnly = 2,
    AutoUpdatesOnly = 3,
}

/// `GoogleUpdateSettings::UPDATE_POLICIES_COUNT`: the number of policies.
pub const UPDATE_POLICIES_COUNT: i32 = 4;

/// `GoogleUpdateSettings::ProductData`: product data that Google Update
/// tracks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProductData {
    /// The currently installed version.
    pub version: String,
    /// The time that Google Update last updated this product.
    pub last_success: Time,
    /// The result reported by the most recent run of an installer or updater.
    pub last_result: i32,
    /// The error code reported by the most recent run of an installer or
    /// updater.
    pub last_error_code: i32,
    /// The extra error code reported by the most recent run of an installer or
    /// updater. On Windows it is a Win32 HRESULT.
    pub last_extra_code: i32,
}

/// The methods of `installer::ClientIdBackupFileManager` that the posix
/// functions call. The class itself is not ported.
pub trait ClientIdBackupFileManager {
    /// `ClientIdFromCacheOrDisk()`.
    fn client_id_from_cache_or_disk(&self) -> Option<String>;
    /// `ClientIdFromCache()`.
    fn client_id_from_cache(&self) -> Option<String>;
    /// `SetClientId(PassKey, client_id)`.
    fn set_client_id(&self, client_id: String) -> bool;
    /// `ClearClientId(PassKey)`.
    fn clear_client_id(&self) -> bool;
}

/// `GoogleUpdateSettings::GetCollectStatsConsent()`: whether a client ID is
/// known, in the cache or on disk.
pub fn get_collect_stats_consent(manager: &dyn ClientIdBackupFileManager) -> bool {
    manager.client_id_from_cache_or_disk().is_some()
}

/// `GoogleUpdateSettings::SetCollectStatsConsent(bool)`.
///
/// `set_upload_consent` stands for `crash_reporter::SetUploadConsent`, which
/// the C++ calls first on Linux.
pub fn set_collect_stats_consent(
    manager: &dyn ClientIdBackupFileManager,
    consented: bool,
    set_upload_consent: impl FnOnce(bool),
) -> bool {
    set_upload_consent(consented);
    let has_client_id_in_backup = manager.client_id_from_cache_or_disk().is_some();
    if consented == has_client_id_in_backup {
        return true;
    }
    if !consented {
        return manager.clear_client_id();
    }
    // An empty client ID means that `consented` is true, but the ID itself is
    // not yet known.
    manager.set_client_id(String::new())
}

/// `GoogleUpdateSettings::LoadMetricsClientInfo()`. Returns `None` when there
/// is no cached client ID or it is empty. The other fields keep their
/// defaults.
pub fn load_metrics_client_info(manager: &dyn ClientIdBackupFileManager) -> Option<ClientInfo> {
    let client_id = manager.client_id_from_cache()?;
    if client_id.is_empty() {
        return None;
    }
    Some(ClientInfo {
        client_id,
        ..ClientInfo::default()
    })
}

/// `GoogleUpdateSettings::StoreMetricsClientInfo(const ClientInfo&)`. Stores
/// the client ID only when the user has chosen to send metrics. The result of
/// `SetClientId` is ignored, as in the C++.
pub fn store_metrics_client_info(
    manager: &dyn ClientIdBackupFileManager,
    client_info: &ClientInfo,
) {
    if manager.client_id_from_cache_or_disk().is_none() {
        return;
    }
    let _ = manager.set_client_id(client_info.client_id.clone());
}

/// `GoogleUpdateSettings::GetLastRunTime()`. Not implemented for posix: it
/// returns -1, which the caller handles as a failure.
pub fn get_last_run_time() -> i32 {
    -1
}

/// `GoogleUpdateSettings::SetLastRunTime()`. Not implemented for posix: it
/// returns false.
pub fn set_last_run_time() -> bool {
    false
}

/// `GoogleUpdateSettings::GetCollectStatsConsentDefault(bool*)`. The default
/// of the consent button is never known on posix, so this returns false and
/// does not write the out parameter.
pub fn get_collect_stats_consent_default(_stats_consent_default: &mut bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A manager whose calls are recorded, with fixed results.
    struct FakeManager {
        cached: Option<String>,
        disk: Option<String>,
        set_result: bool,
        clear_result: bool,
        calls: RefCell<Vec<String>>,
    }

    impl FakeManager {
        fn new(cached: Option<&str>, disk: Option<&str>) -> Self {
            FakeManager {
                cached: cached.map(str::to_string),
                disk: disk.map(str::to_string),
                set_result: true,
                clear_result: true,
                calls: RefCell::new(Vec::new()),
            }
        }
    }

    impl ClientIdBackupFileManager for FakeManager {
        fn client_id_from_cache_or_disk(&self) -> Option<String> {
            self.cached.clone().or_else(|| self.disk.clone())
        }

        fn client_id_from_cache(&self) -> Option<String> {
            self.cached.clone()
        }

        fn set_client_id(&self, client_id: String) -> bool {
            self.calls.borrow_mut().push(format!("set:{client_id}"));
            self.set_result
        }

        fn clear_client_id(&self) -> bool {
            self.calls.borrow_mut().push("clear".to_string());
            self.clear_result
        }
    }

    #[test]
    fn consent_is_known_from_cache_or_disk() {
        assert!(get_collect_stats_consent(&FakeManager::new(
            Some("id"),
            None
        )));
        assert!(get_collect_stats_consent(&FakeManager::new(
            None,
            Some("id")
        )));
        assert!(!get_collect_stats_consent(&FakeManager::new(None, None)));
    }

    #[test]
    fn set_consent_true_without_client_id_sets_empty_id() {
        let manager = FakeManager::new(None, None);
        let mut upload = None;
        assert!(set_collect_stats_consent(&manager, true, |c| upload = Some(c)));
        assert_eq!(upload, Some(true));
        assert_eq!(*manager.calls.borrow(), vec!["set:".to_string()]);
    }

    #[test]
    fn set_consent_true_with_client_id_changes_nothing() {
        let manager = FakeManager::new(Some("id"), None);
        assert!(set_collect_stats_consent(&manager, true, |_| {}));
        assert!(manager.calls.borrow().is_empty());
    }

    #[test]
    fn set_consent_false_clears_the_client_id() {
        let manager = FakeManager::new(None, Some("id"));
        let mut upload = None;
        assert!(set_collect_stats_consent(&manager, false, |c| upload = Some(c)));
        assert_eq!(upload, Some(false));
        assert_eq!(*manager.calls.borrow(), vec!["clear".to_string()]);
    }

    #[test]
    fn set_consent_false_without_client_id_changes_nothing() {
        let manager = FakeManager::new(None, None);
        assert!(set_collect_stats_consent(&manager, false, |_| {}));
        assert!(manager.calls.borrow().is_empty());
    }

    #[test]
    fn set_consent_returns_the_result_of_the_change() {
        let mut manager = FakeManager::new(None, None);
        manager.set_result = false;
        assert!(!set_collect_stats_consent(&manager, true, |_| {}));
        let mut manager = FakeManager::new(Some("id"), None);
        manager.clear_result = false;
        assert!(!set_collect_stats_consent(&manager, false, |_| {}));
    }

    #[test]
    fn load_client_info_needs_a_non_empty_cached_id() {
        assert_eq!(
            load_metrics_client_info(&FakeManager::new(None, Some("id"))),
            None
        );
        assert_eq!(
            load_metrics_client_info(&FakeManager::new(Some(""), None)),
            None
        );
        let info = load_metrics_client_info(&FakeManager::new(Some("abc"), None));
        assert_eq!(
            info,
            Some(ClientInfo {
                client_id: "abc".to_string(),
                ..ClientInfo::default()
            })
        );
    }

    #[test]
    fn store_client_info_only_when_consented() {
        let info = ClientInfo {
            client_id: "abc".to_string(),
            ..ClientInfo::default()
        };
        let manager = FakeManager::new(None, None);
        store_metrics_client_info(&manager, &info);
        assert!(manager.calls.borrow().is_empty());

        let manager = FakeManager::new(Some("old"), None);
        store_metrics_client_info(&manager, &info);
        assert_eq!(*manager.calls.borrow(), vec!["set:abc".to_string()]);
    }

    #[test]
    fn last_run_time_and_default_consent_are_not_implemented_on_posix() {
        assert_eq!(get_last_run_time(), -1);
        assert!(!set_last_run_time());
        let mut value = true;
        assert!(!get_collect_stats_consent_default(&mut value));
        assert!(value);
    }
}
