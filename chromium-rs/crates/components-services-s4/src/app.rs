// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/app.{h,cc}`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use components_services_s2::app_types::{
    AppType, InstallReason, InstallSource, Readiness, WindowMode,
};
use components_services_s2::intent_filter::{
    clone_intent_filters, is_equal_optional, IntentFilters,
};
use components_services_s3::icon_types::IconKey;
use components_services_s3::package_id::PackageId;
use components_services_s3::permission::{clone_permissions, is_equal, Permissions};
use components_services_s3::run_on_os_login_types::RunOnOsLogin;

/// `apps::App`: the state of one app that App Service keeps.
#[derive(Debug)]
pub struct App {
    pub app_type: AppType,
    pub app_id: String,

    pub readiness: Readiness,

    /// The name of the app, if known.
    pub name: Option<String>,
    /// The short name of the app, if known.
    pub short_name: Option<String>,

    /// The publisher of the app.
    pub publisher_id: Option<String>,

    /// The package that installed the app.
    pub installer_package_id: Option<PackageId>,

    pub description: Option<String>,
    pub version: Option<String>,
    pub additional_search_terms: Vec<String>,

    pub icon_key: Option<Box<IconKey>>,

    pub last_launch_time: Option<Time>,
    pub install_time: Option<Time>,

    /// The permissions that the app asks for.
    pub permissions: Permissions,

    pub install_reason: InstallReason,

    pub install_source: InstallSource,

    /// The policy ids that apply to the app.
    pub policy_ids: Vec<String>,

    pub is_platform_app: Option<bool>,

    pub recommendable: Option<bool>,
    pub searchable: Option<bool>,
    pub show_in_launcher: Option<bool>,
    pub show_in_shelf: Option<bool>,
    pub show_in_search: Option<bool>,
    pub show_in_management: Option<bool>,

    pub handles_intents: Option<bool>,

    pub allow_uninstall: Option<bool>,

    pub has_badge: Option<bool>,

    pub paused: Option<bool>,

    pub intent_filters: Option<IntentFilters>,

    pub resize_locked: Option<bool>,

    pub window_mode: WindowMode,

    pub run_on_os_login: Option<RunOnOsLogin>,

    pub allow_close: Option<bool>,

    pub allow_window_mode_selection: Option<bool>,

    pub app_size_in_bytes: Option<u64>,
    pub data_size_in_bytes: Option<u64>,

    pub supported_locales: Vec<String>,
    /// The locale that the app is shown in, if one is selected.
    pub selected_locale: Option<String>,

    /// Extra fields that the publisher sets, by name.
    pub extra: Option<Dict>,
}

/// `apps::AppPtr`.
pub type AppPtr = Box<App>;

impl App {
    /// `App::App(AppType app_type, const std::string& app_id)`.
    pub fn new(app_type: AppType, app_id: &str) -> Self {
        Self {
            app_type,
            app_id: app_id.to_string(),
            readiness: Readiness::Unknown,
            name: None,
            short_name: None,
            publisher_id: None,
            installer_package_id: None,
            description: None,
            version: None,
            additional_search_terms: Vec::new(),
            icon_key: None,
            last_launch_time: None,
            install_time: None,
            permissions: Permissions::new(),
            install_reason: InstallReason::Unknown,
            install_source: InstallSource::Unknown,
            policy_ids: Vec::new(),
            is_platform_app: None,
            recommendable: None,
            searchable: None,
            show_in_launcher: None,
            show_in_shelf: None,
            show_in_search: None,
            show_in_management: None,
            handles_intents: None,
            allow_uninstall: None,
            has_badge: None,
            paused: None,
            intent_filters: None,
            resize_locked: None,
            window_mode: WindowMode::Unknown,
            run_on_os_login: None,
            allow_close: None,
            allow_window_mode_selection: None,
            app_size_in_bytes: None,
            data_size_in_bytes: None,
            supported_locales: Vec::new(),
            selected_locale: None,
            extra: None,
        }
    }

    /// `App::SetExtraField`. Creates the `extra` dictionary if it is not set.
    pub fn set_extra_field(&mut self, field_name: &str, value: Value) {
        self.extra
            .get_or_insert_with(Dict::new)
            .insert(field_name.to_string(), value);
    }

    /// `App::Clone`: a deep copy.
    pub fn clone_app(&self) -> AppPtr {
        let mut app = Box::new(App::new(self.app_type, &self.app_id));

        app.readiness = self.readiness;
        app.name = self.name.clone();
        app.short_name = self.short_name.clone();
        app.publisher_id = self.publisher_id.clone();
        app.description = self.description.clone();
        app.version = self.version.clone();
        app.additional_search_terms = self.additional_search_terms.clone();

        if let Some(icon_key) = &self.icon_key {
            app.icon_key = Some(icon_key.clone_key());
        }

        app.last_launch_time = self.last_launch_time;
        app.install_time = self.install_time;
        app.permissions = clone_permissions(&self.permissions);
        app.install_reason = self.install_reason;
        app.install_source = self.install_source;
        app.policy_ids = self.policy_ids.clone();
        app.installer_package_id = self.installer_package_id.clone();
        app.is_platform_app = self.is_platform_app;
        app.recommendable = self.recommendable;
        app.searchable = self.searchable;
        app.show_in_launcher = self.show_in_launcher;
        app.show_in_shelf = self.show_in_shelf;
        app.show_in_search = self.show_in_search;
        app.show_in_management = self.show_in_management;
        app.handles_intents = self.handles_intents;
        app.allow_uninstall = self.allow_uninstall;
        app.has_badge = self.has_badge;
        app.paused = self.paused;
        if let Some(intent_filters) = &self.intent_filters {
            app.intent_filters = Some(clone_intent_filters(intent_filters));
        }
        app.resize_locked = self.resize_locked;
        app.window_mode = self.window_mode;
        app.allow_window_mode_selection = self.allow_window_mode_selection;

        if let Some(run_on_os_login) = &self.run_on_os_login {
            app.run_on_os_login = Some(RunOnOsLogin::new(
                run_on_os_login.login_mode,
                run_on_os_login.is_managed,
            ));
        }
        app.allow_close = self.allow_close;

        app.app_size_in_bytes = self.app_size_in_bytes;
        app.data_size_in_bytes = self.data_size_in_bytes;

        app.supported_locales = self.supported_locales.clone();
        app.selected_locale = self.selected_locale.clone();

        if let Some(extra) = &self.extra {
            app.extra = Some(extra.clone());
        }

        app
    }
}

impl PartialEq for App {
    /// `App::operator==`. The comparison checks the same fields in the same
    /// order as the C++, and stops at the first difference.
    fn eq(&self, other: &Self) -> bool {
        if self.app_id != other.app_id
            || self.app_type != other.app_type
            || self.readiness != other.readiness
            || self.install_reason != other.install_reason
            || self.install_source != other.install_source
            || self.window_mode != other.window_mode
        {
            return false;
        }

        self.name == other.name
            && self.short_name == other.short_name
            && self.publisher_id == other.publisher_id
            && self.installer_package_id == other.installer_package_id
            && self.description == other.description
            && self.version == other.version
            && self.icon_key == other.icon_key
            && self.last_launch_time == other.last_launch_time
            && self.install_time == other.install_time
            && self.is_platform_app == other.is_platform_app
            && self.recommendable == other.recommendable
            && self.searchable == other.searchable
            && self.show_in_launcher == other.show_in_launcher
            && self.show_in_shelf == other.show_in_shelf
            && self.show_in_search == other.show_in_search
            && self.show_in_management == other.show_in_management
            && self.handles_intents == other.handles_intents
            && self.allow_uninstall == other.allow_uninstall
            && self.has_badge == other.has_badge
            && self.paused == other.paused
            && self.resize_locked == other.resize_locked
            && self.run_on_os_login == other.run_on_os_login
            && self.allow_close == other.allow_close
            && self.allow_window_mode_selection == other.allow_window_mode_selection
            && self.app_size_in_bytes == other.app_size_in_bytes
            && self.data_size_in_bytes == other.data_size_in_bytes
            && self.additional_search_terms == other.additional_search_terms
            && self.policy_ids == other.policy_ids
            && is_equal(&self.permissions, &other.permissions)
            && is_equal_optional(
                self.intent_filters.as_deref(),
                other.intent_filters.as_deref(),
            )
            && self.supported_locales == other.supported_locales
            && self.selected_locale == other.selected_locale
            && self.extra == other.extra
    }
}

/// `apps::IsEqual(const std::vector<AppPtr>&, const std::vector<AppPtr>&)`.
pub fn is_equal_apps(source: &[AppPtr], target: &[AppPtr]) -> bool {
    source.len() == target.len()
        && source
            .iter()
            .zip(target.iter())
            .all(|(source, target)| **source == **target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_services_s2::intent_filter::IntentFilter;
    use components_services_s3::icon_types::UpdateVersion;
    use components_services_s3::permission::{
        Permission, PermissionType, PermissionValue, TriState,
    };
    use components_services_s3::run_on_os_login_types::RunOnOsLoginMode;

    const APP_TYPE: AppType = AppType::Arc;
    const APP_ID: &str = "abc";

    /// `TestValue<std::string>`.
    fn string_values() -> (String, String) {
        ("apple".to_string(), "banana".to_string())
    }

    /// `TestValue<bool>`.
    fn bool_values() -> (bool, bool) {
        (true, false)
    }

    /// `TestValue<base::Time>`.
    fn time_values() -> (Time, Time) {
        (Time::from_time_t(1000), Time::from_time_t(2000))
    }

    /// `TestValue<uint64_t>`.
    fn uint64_values() -> (u64, u64) {
        (100, 200)
    }

    /// `TestValue<base::DictValue>`.
    fn dict_values() -> (Dict, Dict) {
        let mut dict1 = Dict::new();
        dict1.insert("vm_name".to_string(), Value::from("vm_name_value"));
        let mut dict2 = Dict::new();
        dict2.insert(
            "container_name".to_string(),
            Value::from("container_name_value"),
        );
        (dict1, dict2)
    }

    /// `IsEqual(AppPtr, AppPtr)` of the test file.
    fn is_equal_pair(app1: AppPtr, app2: AppPtr) -> bool {
        is_equal_apps(&[app1], &[app2])
    }

    fn new_app() -> AppPtr {
        Box::new(App::new(APP_TYPE, APP_ID))
    }

    /// `VerifyOptionalValue(std::optional<T> App::*field)`.
    fn verify_optional_value<T: Clone>(
        field: impl Fn(&mut App) -> &mut Option<T>,
        first: T,
        second: T,
    ) {
        {
            let mut app1 = new_app();
            *field(&mut app1) = Some(first.clone());
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        {
            let app1 = new_app();
            let mut app2 = app1.clone_app();
            *field(&mut app2) = Some(first.clone());
            assert!(!is_equal_pair(app1, app2));
        }
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            *field(&mut app1) = Some(first.clone());
            *field(&mut app2) = Some(second.clone());
            assert!(!is_equal_pair(app1, app2));
        }
    }

    fn verify_bool(field: impl Fn(&mut App) -> &mut Option<bool>) {
        let (first, second) = bool_values();
        verify_optional_value(field, first, second);
    }

    fn verify_string(field: impl Fn(&mut App) -> &mut Option<String>) {
        let (first, second) = string_values();
        verify_optional_value(field, first, second);
    }

    fn verify_time(field: impl Fn(&mut App) -> &mut Option<Time>) {
        let (first, second) = time_values();
        verify_optional_value(field, first, second);
    }

    fn verify_uint64(field: impl Fn(&mut App) -> &mut Option<u64>) {
        let (first, second) = uint64_values();
        verify_optional_value(field, first, second);
    }

    #[test]
    fn empty_apps_is_equal() {
        let apps1: Vec<AppPtr> = Vec::new();
        let apps2: Vec<AppPtr> = Vec::new();
        assert!(is_equal_apps(&apps1, &apps2));
    }

    #[test]
    fn verify_apps_is_equal_for_empty_optional_values() {
        let app1 = new_app();
        let app2 = app1.clone_app();
        assert!(is_equal_pair(app1, app2));
    }

    #[test]
    fn verify_apps_is_equal_for_readiness() {
        // Verify the app is equal with the same `readiness`.
        {
            let mut app1 = new_app();
            app1.readiness = Readiness::Ready;
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `readiness`.
        {
            let mut app1 = new_app();
            app1.readiness = Readiness::Ready;
            let mut app2 = app1.clone_app();
            app2.readiness = Readiness::UninstalledByUser;
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_name() {
        verify_string(|app| &mut app.name);
    }

    #[test]
    fn verify_apps_is_equal_for_short_name() {
        verify_string(|app| &mut app.short_name);
    }

    #[test]
    fn verify_apps_is_equal_for_publisher_id() {
        verify_string(|app| &mut app.publisher_id);
    }

    #[test]
    fn verify_apps_is_equal_for_description() {
        verify_string(|app| &mut app.description);
    }

    #[test]
    fn verify_apps_is_equal_for_version() {
        verify_string(|app| &mut app.version);
    }

    #[test]
    fn verify_apps_is_equal_for_additional_search_terms() {
        // Verify the app is equal with the same `additional_search_terms`.
        {
            let mut app1 = new_app();
            app1.additional_search_terms = vec!["aaa".to_string()];
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `additional_search_terms`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.additional_search_terms = vec!["aaa".to_string()];
            app2.additional_search_terms = vec!["bbb".to_string()];
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_icon_key() {
        // Verify the app is equal with the same `icon_key`.
        {
            let mut app1 = new_app();
            let mut icon_key = IconKey::new();
            icon_key.update_version = UpdateVersion::Int(100);
            app1.icon_key = Some(Box::new(icon_key));
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with an empty `icon_key` vs non-empty
        // `icon_key`.
        {
            let app1 = new_app();
            let mut app2 = app1.clone_app();
            let mut icon_key = IconKey::new();
            icon_key.update_version = UpdateVersion::Int(100);
            app2.icon_key = Some(Box::new(icon_key));
            assert!(!is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `icon_key`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            let mut icon_key1 = IconKey::new();
            icon_key1.update_version = UpdateVersion::Int(100);
            app1.icon_key = Some(Box::new(icon_key1));
            let mut icon_key2 = IconKey::new();
            icon_key2.update_version = UpdateVersion::Int(200);
            app2.icon_key = Some(Box::new(icon_key2));
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_last_launch_time() {
        verify_time(|app| &mut app.last_launch_time);
    }

    #[test]
    fn verify_apps_is_equal_for_install_time() {
        verify_time(|app| &mut app.install_time);
    }

    #[test]
    fn verify_apps_is_equal_for_permissions() {
        // Verify the app is equal with the same `permissions`.
        {
            let mut app1 = new_app();
            app1.permissions.push(Box::new(Permission::new(
                PermissionType::Location,
                PermissionValue::TriState(TriState::Allow),
                true,
                None,
            )));
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `permissions`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.permissions.push(Box::new(Permission::new(
                PermissionType::Location,
                PermissionValue::TriState(TriState::Allow),
                true,
                None,
            )));
            app2.permissions.push(Box::new(Permission::new(
                PermissionType::Location,
                PermissionValue::TriState(TriState::Allow),
                false,
                None,
            )));
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_install_reason() {
        // Verify the app is equal with the same `install_reason`.
        {
            let mut app1 = new_app();
            app1.install_reason = InstallReason::User;
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `install_reason`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.install_reason = InstallReason::User;
            app2.install_reason = InstallReason::System;
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_install_source() {
        // Verify the app is equal with the same `install_source`.
        {
            let mut app1 = new_app();
            app1.install_source = InstallSource::PlayStore;
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `install_source`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.install_source = InstallSource::PlayStore;
            app2.install_source = InstallSource::Browser;
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_policy_ids() {
        // Verify the app is equal with the same `policy_ids`.
        {
            let mut app1 = new_app();
            app1.policy_ids = vec!["policy1".to_string()];
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `install_source`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.policy_ids = vec!["policy1".to_string()];
            app2.policy_ids = vec!["policy2".to_string()];
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_is_platform_app() {
        verify_bool(|app| &mut app.is_platform_app);
    }

    #[test]
    fn verify_apps_is_equal_for_recommendable() {
        verify_bool(|app| &mut app.recommendable);
    }

    #[test]
    fn verify_apps_is_equal_for_searchable() {
        verify_bool(|app| &mut app.searchable);
    }

    #[test]
    fn verify_apps_is_equal_for_show_in_launcher() {
        verify_bool(|app| &mut app.show_in_launcher);
    }

    #[test]
    fn verify_apps_is_equal_for_show_in_shelf() {
        verify_bool(|app| &mut app.show_in_shelf);
    }

    #[test]
    fn verify_apps_is_equal_for_show_in_search() {
        verify_bool(|app| &mut app.show_in_search);
    }

    #[test]
    fn verify_apps_is_equal_for_show_in_management() {
        verify_bool(|app| &mut app.show_in_management);
    }

    #[test]
    fn verify_apps_is_equal_for_handles_intents() {
        verify_bool(|app| &mut app.handles_intents);
    }

    #[test]
    fn verify_apps_is_equal_for_allow_uninstall() {
        verify_bool(|app| &mut app.allow_uninstall);
    }

    #[test]
    fn verify_apps_is_equal_for_has_badge() {
        verify_bool(|app| &mut app.has_badge);
    }

    #[test]
    fn verify_apps_is_equal_for_paused() {
        verify_bool(|app| &mut app.paused);
    }

    #[test]
    fn verify_apps_is_equal_for_intent_filters() {
        let intent_filter1 = IntentFilter {
            activity_name: Some("abc".to_string()),
            ..Default::default()
        };
        let intent_filter2 = IntentFilter {
            activity_name: Some("xyz".to_string()),
            ..Default::default()
        };
        // Verify the app is equal with the same `intent_filter`.
        {
            let mut app1 = new_app();
            app1.intent_filters = Some(vec![intent_filter1.clone_intent_filter()]);
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `intent_filter`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.intent_filters = Some(vec![intent_filter1.clone_intent_filter()]);
            app2.intent_filters = Some(vec![intent_filter2.clone_intent_filter()]);
            assert!(!is_equal_pair(app1, app2));
        }
        // Verify the app is equal with null intent filters.
        {
            let app1 = new_app();
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is equal with zero and null intent filters.
        {
            let app1 = new_app();
            let mut app2 = app1.clone_app();
            app2.intent_filters = Some(Vec::new());
            assert!(is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_resize_locked() {
        verify_bool(|app| &mut app.resize_locked);
    }

    #[test]
    fn verify_apps_is_equal_for_window_mode() {
        // Verify the app is equal with the same `window_mode`.
        {
            let mut app1 = new_app();
            app1.window_mode = WindowMode::Browser;
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `window_mode`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.window_mode = WindowMode::Browser;
            app2.window_mode = WindowMode::TabbedWindow;
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_run_on_os_login() {
        // Verify the app is equal with the same `run_on_os_login`.
        {
            let mut app1 = new_app();
            app1.run_on_os_login = Some(RunOnOsLogin::new(RunOnOsLoginMode::NotRun, false));
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with an empty `run_on_os_login` vs
        // non-empty `run_on_os_login`.
        {
            let app1 = new_app();
            let mut app2 = app1.clone_app();
            app2.run_on_os_login = Some(RunOnOsLogin::new(RunOnOsLoginMode::NotRun, false));
            assert!(!is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `run_on_os_login`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.run_on_os_login = Some(RunOnOsLogin::new(RunOnOsLoginMode::NotRun, false));
            app2.run_on_os_login = Some(RunOnOsLogin::new(RunOnOsLoginMode::NotRun, true));
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_app_size_in_bytes() {
        verify_uint64(|app| &mut app.app_size_in_bytes);
    }

    #[test]
    fn verify_apps_is_equal_for_data_size_in_bytes() {
        verify_uint64(|app| &mut app.data_size_in_bytes);
    }

    #[test]
    fn verify_apps_is_equal_for_supported_locales() {
        // Verify the app is equal with the same `supported_locales`.
        {
            let mut app1 = new_app();
            app1.supported_locales = vec!["C".to_string()];
            let app2 = app1.clone_app();
            assert!(is_equal_pair(app1, app2));
        }
        // Verify the app is not equal with different `supported_locales`.
        {
            let mut app1 = new_app();
            let mut app2 = app1.clone_app();
            app1.supported_locales = vec!["C".to_string()];
            app2.supported_locales = vec!["B".to_string()];
            assert!(!is_equal_pair(app1, app2));
        }
    }

    #[test]
    fn verify_apps_is_equal_for_selected_locale() {
        verify_string(|app| &mut app.selected_locale);
    }

    #[test]
    fn verify_apps_is_equal_for_extra() {
        let (first, second) = dict_values();
        verify_optional_value(|app| &mut app.extra, first, second);
    }
}
