// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/policy/reporting/metrics_reporting/metric_reporting_prefs.{h,cc}`.
//!
//! The preference registries are taken as [`ProfilePrefRegistry`] and
//! [`LocalStatePrefRegistry`], and the reporting settings as
//! [`ReportingSettings`].

use chromium_base::value::Value;
use components_services_s2::app_types::AppType;

/// `reporting::metrics::kDefaultAppUsageTelemetryCollectionRate` (15 minutes) in
/// milliseconds.
pub const DEFAULT_APP_USAGE_TELEMETRY_COLLECTION_RATE_MS: i64 = 15 * 60 * 1000;
/// `reporting::metrics::kReportClassToolsSessionsEnabledDefaultValue`.
pub const REPORT_CLASS_TOOLS_SESSIONS_ENABLED_DEFAULT_VALUE: bool = false;
/// `reporting::metrics::kHeartbeatTelemetryDefaultValue`.
pub const HEARTBEAT_TELEMETRY_DEFAULT_VALUE: bool = false;
/// `ash::kHeartbeatEnabled`.
pub const HEARTBEAT_ENABLED: &str = "cros.device_status.heartbeat_enabled";

pub const REPORT_APP_INVENTORY: &str = "reporting.report_app_inventory";
pub const REPORT_APP_USAGE: &str = "reporting.report_app_usage";
pub const REPORT_APP_USAGE_COLLECTION_RATE_MS: &str =
    "reporting.report_app_usage_collection_rate_ms";
pub const REPORT_CLASS_TOOLS_SESSIONS: &str = "reporting.report_class_tools_sessions";
pub const APPS_INSTALLED: &str = "reporting.apps_installed";
pub const APP_CATEGORY_ANDROID_APPS: &str = "android_apps";
pub const APP_CATEGORY_BROWSER: &str = "browser";
pub const APP_CATEGORY_CHROME_APPS_EXTENSIONS: &str = "chrome_apps_and_extensions";
pub const APP_CATEGORY_GAMES: &str = "games";
pub const APP_CATEGORY_LINUX_APPS: &str = "linux_apps";
pub const APP_CATEGORY_PWA: &str = "progressive_web_apps";
pub const APP_CATEGORY_SYSTEM_APPS: &str = "system_apps";

/// `user_prefs::PrefRegistrySyncable`, as this file uses it.
pub trait ProfilePrefRegistry {
    fn register_list_pref(&mut self, path: &str);
    fn register_integer_pref(&mut self, path: &str, default: i64);
    fn register_boolean_pref(&mut self, path: &str, default: bool);
}

/// `PrefRegistrySimple`, as this file uses it.
pub trait LocalStatePrefRegistry {
    fn register_boolean_pref(&mut self, path: &str, default: bool);
}

/// `::reporting::ReportingSettings`, as this file uses it.
pub trait ReportingSettings {
    /// `GetList(policy_setting, &list)`. `None` when the policy is not set.
    fn get_list(&self, policy_setting: &str) -> Option<Vec<Value>>;
}

/// Registers the profile preferences. The registry is never null in Rust.
pub fn register_profile_prefs(registry: &mut dyn ProfilePrefRegistry) {
    registry.register_list_pref(REPORT_APP_INVENTORY);
    registry.register_list_pref(REPORT_APP_USAGE);
    registry.register_integer_pref(
        REPORT_APP_USAGE_COLLECTION_RATE_MS,
        DEFAULT_APP_USAGE_TELEMETRY_COLLECTION_RATE_MS,
    );
    registry.register_list_pref(APPS_INSTALLED);
    registry.register_boolean_pref(
        REPORT_CLASS_TOOLS_SESSIONS,
        REPORT_CLASS_TOOLS_SESSIONS_ENABLED_DEFAULT_VALUE,
    );
}

/// Registers the local state preferences.
pub fn register_local_state_prefs(registry: &mut dyn LocalStatePrefRegistry) {
    registry.register_boolean_pref(HEARTBEAT_ENABLED, HEARTBEAT_TELEMETRY_DEFAULT_VALUE);
}

/// The reporting category of an app type. `None` for the types that are not
/// reported.
pub fn get_app_reporting_category_for_type(app_type: AppType) -> Option<&'static str> {
    match app_type {
        AppType::Arc => Some(APP_CATEGORY_ANDROID_APPS),
        AppType::SystemWeb => Some(APP_CATEGORY_SYSTEM_APPS),
        AppType::Crostini | AppType::Bruschetta => Some(APP_CATEGORY_LINUX_APPS),
        AppType::ChromeApp | AppType::Remote | AppType::Extension => {
            Some(APP_CATEGORY_CHROME_APPS_EXTENSIONS)
        }
        AppType::Web => Some(APP_CATEGORY_PWA),
        AppType::Borealis => Some(APP_CATEGORY_GAMES),
        // PluginVm only applies to MGS, so it is skipped. Unknown is invalid.
        AppType::PluginVm | AppType::Unknown => None,
    }
}

/// Whether the app type is allowed by the policy. Unset policy disallows.
pub fn is_app_type_allowed(
    app_type: AppType,
    reporting_settings: &dyn ReportingSettings,
    policy_setting: &str,
) -> bool {
    let Some(allowed_app_types) = reporting_settings.get_list(policy_setting) else {
        // The policy is likely unset. App usage is not reported for any type.
        return false;
    };
    match get_app_reporting_category_for_type(app_type) {
        Some(category) => allowed_app_types
            .iter()
            .any(|value| value.as_str() == Some(category)),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct FakeProfileRegistry {
        lists: Vec<String>,
        integers: BTreeMap<String, i64>,
        booleans: BTreeMap<String, bool>,
    }

    impl ProfilePrefRegistry for FakeProfileRegistry {
        fn register_list_pref(&mut self, path: &str) {
            self.lists.push(path.to_owned());
        }
        fn register_integer_pref(&mut self, path: &str, default: i64) {
            self.integers.insert(path.to_owned(), default);
        }
        fn register_boolean_pref(&mut self, path: &str, default: bool) {
            self.booleans.insert(path.to_owned(), default);
        }
    }

    #[derive(Default)]
    struct FakeLocalRegistry {
        booleans: BTreeMap<String, bool>,
    }

    impl LocalStatePrefRegistry for FakeLocalRegistry {
        fn register_boolean_pref(&mut self, path: &str, default: bool) {
            self.booleans.insert(path.to_owned(), default);
        }
    }

    struct FakeSettings(Option<Vec<Value>>);

    impl ReportingSettings for FakeSettings {
        fn get_list(&self, policy_setting: &str) -> Option<Vec<Value>> {
            assert_eq!("policy", policy_setting);
            self.0.clone()
        }
    }

    #[test]
    fn profile_prefs_are_registered_with_defaults() {
        let mut registry = FakeProfileRegistry::default();
        register_profile_prefs(&mut registry);
        assert_eq!(
            vec![REPORT_APP_INVENTORY, REPORT_APP_USAGE, APPS_INSTALLED],
            registry.lists
        );
        assert_eq!(
            Some(15 * 60 * 1000),
            registry
                .integers
                .get(REPORT_APP_USAGE_COLLECTION_RATE_MS)
                .copied()
        );
        assert_eq!(
            Some(&false),
            registry.booleans.get(REPORT_CLASS_TOOLS_SESSIONS)
        );
    }

    #[test]
    fn local_state_prefs_are_registered_with_defaults() {
        let mut registry = FakeLocalRegistry::default();
        register_local_state_prefs(&mut registry);
        assert_eq!(Some(&false), registry.booleans.get(HEARTBEAT_ENABLED));
    }

    #[test]
    fn categories_of_app_types() {
        assert_eq!(
            Some("android_apps"),
            get_app_reporting_category_for_type(AppType::Arc)
        );
        assert_eq!(
            Some("system_apps"),
            get_app_reporting_category_for_type(AppType::SystemWeb)
        );
        assert_eq!(
            Some("linux_apps"),
            get_app_reporting_category_for_type(AppType::Crostini)
        );
        assert_eq!(
            Some("linux_apps"),
            get_app_reporting_category_for_type(AppType::Bruschetta)
        );
        assert_eq!(
            Some("chrome_apps_and_extensions"),
            get_app_reporting_category_for_type(AppType::Remote)
        );
        assert_eq!(
            Some("progressive_web_apps"),
            get_app_reporting_category_for_type(AppType::Web)
        );
        assert_eq!(
            Some("games"),
            get_app_reporting_category_for_type(AppType::Borealis)
        );
        assert_eq!(None, get_app_reporting_category_for_type(AppType::PluginVm));
        assert_eq!(None, get_app_reporting_category_for_type(AppType::Unknown));
    }

    #[test]
    fn unset_policy_disallows() {
        let settings = FakeSettings(None);
        assert!(!is_app_type_allowed(AppType::Arc, &settings, "policy"));
    }

    #[test]
    fn allowed_list_decides() {
        let settings = FakeSettings(Some(vec![Value::from("android_apps")]));
        assert!(is_app_type_allowed(AppType::Arc, &settings, "policy"));
        assert!(!is_app_type_allowed(AppType::Web, &settings, "policy"));
        assert!(!is_app_type_allowed(AppType::PluginVm, &settings, "policy"));
    }
}
