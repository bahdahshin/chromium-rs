// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/policy/policy_manager.h` and `policy_manager.cc`.
//!
//! A policy manager that holds all policies in memory. It provides a way to
//! override policies, especially in tests, and caches them.
//!
//! `IsSystemInstall()` in C++ reads the process-wide updater scope. This port
//! takes the scope as an argument in [`PolicyManager::with_scope`]. The
//! [`PolicyManager::new`] and [`create_dict_policy_manager`] functions use
//! `UpdaterScope::User`, as `chrome-updater-s1` does for Linux.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};

use chrome_updater_s1::constants::{
    POLICY_FORCE_INSTALL_MACHINE, POLICY_FORCE_INSTALL_USER, SOURCE_DICT_VALUES_POLICY_MANAGER,
};
use chrome_updater_s1::policy::manager::{PolicyManagerInterface, UpdatesSuppressedTimes};
use chrome_updater_s1::updater_scope::{is_system_install, UpdaterScope};

const CLOUD_POLICY_OVERRIDES_PLATFORM_POLICY: &str = "CloudPolicyOverridesPlatformPolicy";
const AUTO_UPDATE_CHECK_PERIOD_OVERRIDE_MINUTES: &str = "AutoUpdateCheckPeriodMinutes";
const UPDATES_SUPPRESSED_START_HOUR: &str = "UpdatesSuppressedStartHour";
const UPDATES_SUPPRESSED_START_MIN: &str = "UpdatesSuppressedStartMin";
const UPDATES_SUPPRESSED_DURATION_MIN: &str = "UpdatesSuppressedDurationMin";
const DOWNLOAD_PREFERENCE: &str = "DownloadPreference";
const PROXY_MODE: &str = "ProxyMode";
const PROXY_SERVER: &str = "ProxyServer";
const PROXY_PAC_URL: &str = "ProxyPacUrl";
const CACHE_SIZE_LIMIT_M_BYTES: &str = "PackageCacheSizeLimit";
const CACHE_LIFE_LIMIT_DAYS: &str = "PackageCacheLifeLimit";
const INSTALL_APPS_DEFAULT: &str = "installdefault";
const INSTALL_APP_PREFIX: &str = "install";
const UPDATE_APPS_DEFAULT: &str = "updatedefault";
const UPDATE_APP_PREFIX: &str = "update";
const TARGET_VERSION_PREFIX: &str = "targetversionprefix";
const TARGET_CHANNEL: &str = "targetchannel";
const ROLLBACK_TO_TARGET_VERSION: &str = "RollbackToTargetVersion";
const MAJOR_VERSION_ROLLOUT_PREFIX: &str = "MajorVersionRollout";
const MINOR_VERSION_ROLLOUT_PREFIX: &str = "MinorVersionRollout";

/// `base::StartsWith` with `INSENSITIVE_ASCII`.
fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// `PolicyManager`: a policy manager with the policies in memory.
pub struct PolicyManager {
    policies: Dict,
    force_install_apps: Vec<String>,
}

impl PolicyManager {
    /// Creates a manager for a user install, as `IsSystemInstall()` is false
    /// on Linux.
    pub fn new(policies: Dict) -> Self {
        Self::with_scope(policies, UpdaterScope::User)
    }

    /// Creates a manager for `scope`. `IsSystemInstall()` in C++ is
    /// `is_system_install(scope)` here.
    pub fn with_scope(policies: Dict, scope: UpdaterScope) -> Self {
        let is_system = is_system_install(scope);
        let mut force_install_apps = Vec::new();
        for (policy_name, policy_value) in &policies {
            if policy_name.len() <= INSTALL_APP_PREFIX.len()
                || !starts_with_ignore_ascii_case(policy_name, INSTALL_APP_PREFIX)
                || starts_with_ignore_ascii_case(policy_name, INSTALL_APPS_DEFAULT)
            {
                continue;
            }
            let Value::Int(value) = policy_value else {
                continue;
            };
            let wanted = if is_system {
                POLICY_FORCE_INSTALL_MACHINE
            } else {
                POLICY_FORCE_INSTALL_USER
            };
            if *value != wanted {
                continue;
            }
            if let Some(app) = policy_name.get(INSTALL_APP_PREFIX.len()..) {
                force_install_apps.push(app.to_string());
            }
        }
        Self {
            policies,
            force_install_apps,
        }
    }

    /// `GetIntegerPolicy`: the policy, looked up with its lower-case name.
    pub fn get_integer_policy(&self, key: &str) -> Option<i32> {
        self.policies
            .get(&key.to_ascii_lowercase())
            .and_then(Value::as_int)
    }

    /// `GetStringPolicy`: the policy, looked up with its lower-case name.
    pub fn get_string_policy(&self, key: &str) -> Option<String> {
        self.policies
            .get(&key.to_ascii_lowercase())
            .and_then(Value::as_str)
            .map(str::to_string)
    }
}

impl PolicyManagerInterface for PolicyManager {
    fn source(&self) -> String {
        SOURCE_DICT_VALUES_POLICY_MANAGER.to_string()
    }

    fn has_active_device_policies(&self) -> bool {
        true
    }

    fn cloud_policy_overrides_platform_policy(&self) -> Option<bool> {
        self.get_integer_policy(CLOUD_POLICY_OVERRIDES_PLATFORM_POLICY)
            .map(|policy| policy != 0)
    }

    fn get_last_check_period(&self) -> Option<TimeDelta> {
        let minutes = self.get_integer_policy(AUTO_UPDATE_CHECK_PERIOD_OVERRIDE_MINUTES)?;
        Some(TimeDelta::from_minutes(i64::from(minutes)))
    }

    fn get_updates_suppressed_times(&self) -> Option<UpdatesSuppressedTimes> {
        let start_hour = self.get_integer_policy(UPDATES_SUPPRESSED_START_HOUR);
        let start_min = self.get_integer_policy(UPDATES_SUPPRESSED_START_MIN);
        let duration_min = self.get_integer_policy(UPDATES_SUPPRESSED_DURATION_MIN);
        match (start_hour, start_min, duration_min) {
            (Some(start_hour), Some(start_minute), Some(duration_minute)) => {
                Some(UpdatesSuppressedTimes {
                    start_hour,
                    start_minute,
                    duration_minute,
                })
            }
            _ => None,
        }
    }

    fn get_download_preference(&self) -> Option<String> {
        self.get_string_policy(DOWNLOAD_PREFERENCE)
    }

    fn get_package_cache_size_limit_m_bytes(&self) -> Option<i32> {
        self.get_integer_policy(CACHE_SIZE_LIMIT_M_BYTES)
    }

    fn get_package_cache_expiration_time_days(&self) -> Option<i32> {
        self.get_integer_policy(CACHE_LIFE_LIMIT_DAYS)
    }

    fn get_effective_policy_for_app_installs(&self, app_id: &str) -> Option<i32> {
        self.get_integer_policy(&format!("{INSTALL_APP_PREFIX}{app_id}"))
            .or_else(|| self.get_integer_policy(INSTALL_APPS_DEFAULT))
    }

    fn get_effective_policy_for_app_updates(&self, app_id: &str) -> Option<i32> {
        self.get_integer_policy(&format!("{UPDATE_APP_PREFIX}{app_id}"))
            .or_else(|| self.get_integer_policy(UPDATE_APPS_DEFAULT))
    }

    fn get_target_channel(&self, app_id: &str) -> Option<String> {
        self.get_string_policy(&format!("{TARGET_CHANNEL}{app_id}"))
    }

    fn get_target_version_prefix(&self, app_id: &str) -> Option<String> {
        self.get_string_policy(&format!("{TARGET_VERSION_PREFIX}{app_id}"))
    }

    fn is_rollback_to_target_version_allowed(&self, app_id: &str) -> Option<bool> {
        self.get_integer_policy(&format!("{ROLLBACK_TO_TARGET_VERSION}{app_id}"))
            .map(|policy| policy != 0)
    }

    fn get_major_version_rollout_policy(&self, app_id: &str) -> Option<i32> {
        self.get_integer_policy(&format!("{MAJOR_VERSION_ROLLOUT_PREFIX}{app_id}"))
    }

    fn get_minor_version_rollout_policy(&self, app_id: &str) -> Option<i32> {
        self.get_integer_policy(&format!("{MINOR_VERSION_ROLLOUT_PREFIX}{app_id}"))
    }

    fn get_proxy_mode(&self) -> Option<String> {
        self.get_string_policy(PROXY_MODE)
    }

    fn get_proxy_pac_url(&self) -> Option<String> {
        self.get_string_policy(PROXY_PAC_URL)
    }

    fn get_proxy_server(&self) -> Option<String> {
        self.get_string_policy(PROXY_SERVER)
    }

    fn get_force_install_apps(&self) -> Option<Vec<String>> {
        if self.force_install_apps.is_empty() {
            None
        } else {
            Some(self.force_install_apps.clone())
        }
    }

    fn get_apps_with_policy(&self) -> Option<Vec<String>> {
        // Names that start with an app policy prefix but are global settings.
        let prefixed_policy_names = [
            UPDATES_SUPPRESSED_START_HOUR.to_ascii_lowercase(),
            UPDATES_SUPPRESSED_START_MIN.to_ascii_lowercase(),
            UPDATES_SUPPRESSED_DURATION_MIN.to_ascii_lowercase(),
        ];
        const APP_POLICY_PREFIXES: [&str; 9] = [
            INSTALL_APPS_DEFAULT,
            INSTALL_APP_PREFIX,
            UPDATE_APPS_DEFAULT,
            UPDATE_APP_PREFIX,
            TARGET_VERSION_PREFIX,
            TARGET_CHANNEL,
            ROLLBACK_TO_TARGET_VERSION,
            MAJOR_VERSION_ROLLOUT_PREFIX,
            MINOR_VERSION_ROLLOUT_PREFIX,
        ];
        let mut apps_with_policy = Vec::new();
        for policy_name in self.policies.keys() {
            for prefix in APP_POLICY_PREFIXES {
                let lower_prefix = prefix.to_ascii_lowercase();
                if policy_name.starts_with(&lower_prefix)
                    && !prefixed_policy_names.iter().any(|name| name == policy_name)
                {
                    if let Some(app) = policy_name.get(prefix.len()..) {
                        apps_with_policy.push(app.to_string());
                    }
                }
            }
        }
        Some(apps_with_policy)
    }
}

/// `CreateDictPolicyManager`: `None` when there are no policies.
pub fn create_dict_policy_manager(policies: Dict) -> Option<Rc<dyn PolicyManagerInterface>> {
    if policies.is_empty() {
        None
    } else {
        Some(Rc::new(PolicyManager::new(policies)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_APP_ID: &str = "{d07d2b56-f583-4631-9e8e-9942f63765be}";
    const TEST_APP_ID_FORCE_INSTALL: &str = "appidforceinstall";

    #[test]
    fn no_policies() {
        assert!(create_dict_policy_manager(Dict::new()).is_none());
    }

    #[test]
    fn invalid_policies() {
        let mut policies = Dict::new();
        policies.insert(
            "autoupdatecheckperiodminutes".to_string(),
            Value::String("NotAnInteger".to_string()),
        );
        let policy_manager = create_dict_policy_manager(policies).expect("policies are set");
        assert!(policy_manager.has_active_device_policies());
        assert_eq!(policy_manager.source(), "DictValuePolicy");
        assert_eq!(
            policy_manager.cloud_policy_overrides_platform_policy(),
            None
        );
        assert_eq!(policy_manager.get_last_check_period(), None);
        assert_eq!(policy_manager.get_updates_suppressed_times(), None);
        assert_eq!(policy_manager.get_download_preference(), None);
        assert_eq!(policy_manager.get_package_cache_size_limit_m_bytes(), None);
        assert_eq!(
            policy_manager.get_package_cache_expiration_time_days(),
            None
        );
        assert_eq!(policy_manager.get_proxy_mode(), None);
        assert_eq!(policy_manager.get_proxy_server(), None);
        assert_eq!(policy_manager.get_proxy_pac_url(), None);
        assert_eq!(
            policy_manager.get_effective_policy_for_app_installs(TEST_APP_ID),
            None
        );
        assert_eq!(
            policy_manager
                .get_effective_policy_for_app_installs("non-exist-app-fallback-to-global"),
            None
        );
        assert_eq!(
            policy_manager.get_effective_policy_for_app_updates(TEST_APP_ID),
            None
        );
        assert_eq!(
            policy_manager.get_effective_policy_for_app_updates("non-exist-app-fallback-to-global"),
            None
        );
        assert_eq!(policy_manager.get_target_channel(TEST_APP_ID), None);
        assert_eq!(policy_manager.get_target_channel("non-exist-app"), None);
        assert_eq!(policy_manager.get_target_version_prefix(TEST_APP_ID), None);
        assert_eq!(
            policy_manager.get_target_version_prefix("non-exist-app"),
            None
        );
        assert_eq!(
            policy_manager.is_rollback_to_target_version_allowed(TEST_APP_ID),
            None
        );
        assert_eq!(
            policy_manager.is_rollback_to_target_version_allowed("non-exist-app"),
            None
        );
        assert_eq!(policy_manager.get_force_install_apps(), None);
    }

    #[test]
    fn policy_read() {
        let mut policies = Dict::new();
        let mut set = |name: &str, value: Value| {
            policies.insert(name.to_string(), value);
        };
        set("autoupdatecheckperiodminutes", Value::Int(480));
        set("updatessuppressedstarthour", Value::Int(2));
        set("updatessuppressedstartmin", Value::Int(30));
        set("updatessuppresseddurationmin", Value::Int(500));
        set("downloadpreference", Value::from("cacheable"));
        set("packagecachesizelimit", Value::Int(100));
        set("packagecachelifelimit", Value::Int(45));
        set("proxymode", Value::from("fixed_servers"));
        set("proxyserver", Value::from("http://foo.bar"));
        set("proxypacurl", Value::from("go/pac.url"));
        set("installdefault", Value::Int(2));
        set("updatedefault", Value::Int(1));
        set(&format!("install{TEST_APP_ID}"), Value::Int(3));
        set(&format!("update{TEST_APP_ID}"), Value::Int(2));
        set(
            &format!("targetversionprefix{TEST_APP_ID}"),
            Value::from("55.55."),
        );
        set(&format!("targetchannel{TEST_APP_ID}"), Value::from("beta"));
        set(
            &format!("rollbacktotargetversion{TEST_APP_ID}"),
            Value::Int(1),
        );
        set(
            &format!("install{TEST_APP_ID_FORCE_INSTALL}"),
            Value::Int(POLICY_FORCE_INSTALL_USER),
        );
        set(&format!("majorversionrollout{TEST_APP_ID}"), Value::Int(1));
        set(&format!("minorversionrollout{TEST_APP_ID}"), Value::Int(2));
        let policy_manager = PolicyManager::new(policies);

        assert!(policy_manager.has_active_device_policies());
        assert_eq!(
            policy_manager.cloud_policy_overrides_platform_policy(),
            None
        );
        assert_eq!(
            policy_manager.get_last_check_period(),
            Some(TimeDelta::from_minutes(480))
        );
        let suppressed_times = policy_manager.get_updates_suppressed_times();
        assert_eq!(
            suppressed_times,
            Some(UpdatesSuppressedTimes {
                start_hour: 2,
                start_minute: 30,
                duration_minute: 500,
            })
        );
        assert_eq!(
            policy_manager.get_download_preference().as_deref(),
            Some("cacheable")
        );
        assert_eq!(
            policy_manager.get_package_cache_size_limit_m_bytes(),
            Some(100)
        );
        assert_eq!(
            policy_manager.get_package_cache_expiration_time_days(),
            Some(45)
        );
        assert_eq!(
            policy_manager.get_proxy_mode().as_deref(),
            Some("fixed_servers")
        );
        assert_eq!(
            policy_manager.get_proxy_server().as_deref(),
            Some("http://foo.bar")
        );
        assert_eq!(
            policy_manager.get_proxy_pac_url().as_deref(),
            Some("go/pac.url")
        );
        assert_eq!(
            policy_manager.get_effective_policy_for_app_installs(TEST_APP_ID),
            Some(3)
        );
        assert_eq!(
            policy_manager
                .get_effective_policy_for_app_installs("non-exist-app-fallback-to-global"),
            Some(2)
        );
        assert_eq!(
            policy_manager.get_effective_policy_for_app_updates(TEST_APP_ID),
            Some(2)
        );
        assert_eq!(
            policy_manager.get_effective_policy_for_app_updates("non-exist-app-fallback-to-global"),
            Some(1)
        );
        assert_eq!(
            policy_manager.get_target_channel(TEST_APP_ID).as_deref(),
            Some("beta")
        );
        assert_eq!(policy_manager.get_target_channel("non-exist-app"), None);
        assert_eq!(
            policy_manager
                .get_target_version_prefix(TEST_APP_ID)
                .as_deref(),
            Some("55.55.")
        );
        assert_eq!(
            policy_manager.get_target_version_prefix("non-exist-app"),
            None
        );
        assert_eq!(
            policy_manager.is_rollback_to_target_version_allowed(TEST_APP_ID),
            Some(true)
        );
        assert_eq!(
            policy_manager.is_rollback_to_target_version_allowed("non-exist-app"),
            None
        );
        assert_eq!(
            policy_manager.get_major_version_rollout_policy(TEST_APP_ID),
            Some(1)
        );
        assert_eq!(
            policy_manager.get_minor_version_rollout_policy(TEST_APP_ID),
            Some(2)
        );
        assert_eq!(
            policy_manager.get_major_version_rollout_policy("non-exist-app"),
            None
        );
        assert_eq!(
            policy_manager.get_minor_version_rollout_policy("non-exist-app"),
            None
        );

        // The test runs as a user install, so the force-install app is found.
        assert_eq!(
            policy_manager.get_force_install_apps(),
            Some(vec![TEST_APP_ID_FORCE_INSTALL.to_string()])
        );
    }

    #[test]
    fn wrong_policy_value_type() {
        let mut policies = Dict::new();
        let mut set = |name: &str, value: Value| {
            policies.insert(name.to_string(), value);
        };
        set("autoupdatecheckperiodminutes", Value::from("NotAnInteger"));
        set("updatessuppressedstarthour", Value::from(""));
        set("updatessuppressedstartmin", Value::from("30"));
        set("updatessuppresseddurationmin", Value::from("WrongType"));
        set("downloadpreference", Value::Int(15));
        set("packagecachesizelimit", Value::from("100"));
        set("packagecachelifelimit", Value::from("45"));
        set("proxymode", Value::Int(10));
        set("proxyserver", Value::Int(1));
        set("proxypacurl", Value::Int(2));
        set("installdefault", Value::from("install"));
        set("updatedefault", Value::from("automatic"));
        set(&format!("install{TEST_APP_ID}"), Value::from("3"));
        set(&format!("update{TEST_APP_ID}"), Value::from("2"));
        set(&format!("targetversionprefix{TEST_APP_ID}"), Value::Int(55));
        set(&format!("targetchannel{TEST_APP_ID}"), Value::Int(10));
        set(
            &format!("rollbacktotargetversion{TEST_APP_ID}"),
            Value::from("1"),
        );
        let policy_manager = PolicyManager::new(policies);

        assert!(policy_manager.has_active_device_policies());
        assert_eq!(
            policy_manager.cloud_policy_overrides_platform_policy(),
            None
        );
        assert_eq!(policy_manager.get_last_check_period(), None);
        assert_eq!(policy_manager.get_updates_suppressed_times(), None);
        assert_eq!(policy_manager.get_download_preference(), None);
        assert_eq!(policy_manager.get_package_cache_size_limit_m_bytes(), None);
        assert_eq!(
            policy_manager.get_package_cache_expiration_time_days(),
            None
        );
        assert_eq!(policy_manager.get_proxy_mode(), None);
        assert_eq!(policy_manager.get_proxy_server(), None);
        assert_eq!(policy_manager.get_proxy_pac_url(), None);
        assert_eq!(
            policy_manager.get_effective_policy_for_app_installs(TEST_APP_ID),
            None
        );
        assert_eq!(
            policy_manager
                .get_effective_policy_for_app_installs("non-exist-app-fallback-to-global"),
            None
        );
        assert_eq!(
            policy_manager.get_effective_policy_for_app_updates(TEST_APP_ID),
            None
        );
        assert_eq!(
            policy_manager.get_effective_policy_for_app_updates("non-exist-app-fallback-to-global"),
            None
        );
        assert_eq!(policy_manager.get_target_channel(TEST_APP_ID), None);
        assert_eq!(policy_manager.get_target_channel("non-exist-app"), None);
        assert_eq!(policy_manager.get_target_version_prefix(TEST_APP_ID), None);
        assert_eq!(
            policy_manager.get_target_version_prefix("non-exist-app"),
            None
        );
        assert_eq!(
            policy_manager.is_rollback_to_target_version_allowed(TEST_APP_ID),
            None
        );
        assert_eq!(
            policy_manager.is_rollback_to_target_version_allowed("non-exist-app"),
            None
        );
    }
}
