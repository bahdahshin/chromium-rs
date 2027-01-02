// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/settings_ui/settings_app_manager.h` and `.cc`.
//!
//! The `chromeos::settings::mojom::Setting` enum is not in `chromium-mojom`, so
//! [`OpenParams`] takes the setting type as `S`.

use std::rc::Rc;

use components_user_manager_s1::user::User;
use ui_base_s1::display_constants::INVALID_DISPLAY_ID;

use crate::singleton;

/// The path of the app details subpage, `kAppDetailsSubpagePath` in
/// `ash/webui/settings/public/constants/routes.mojom`.
pub const APP_DETAILS_SUBPAGE_PATH: &str = "app-management/detail";

/// These are used in histograms, do not remove/renumber entries. If you're
/// adding to this enum with the intention that it will be logged, update the
/// EntryPoint enum listing in tools/metrics/histograms/metadata/apps/enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum EntryPoint {
    AppListContextMenuAppInfoArc = 0,
    AppListContextMenuAppInfoChromeApp = 1,
    AppListContextMenuAppInfoWebApp = 2,
    ShelfContextMenuAppInfoArc = 3,
    ShelfContextMenuAppInfoChromeApp = 4,
    ShelfContextMenuAppInfoWebApp = 5,
    AppManagementMainViewArc = 6,
    AppManagementMainViewChromeApp = 7,
    AppManagementMainViewWebApp = 8,
    OsSettingsMainPage = 9,
    DeprecatedAppManagementMainViewPluginVm = 10,
    DeprecatedDBusServicePluginVm = 11,
    DeprecatedNotificationPluginVm = 12,
    AppManagementMainViewBorealis = 13,
    PageInfoView = 14,
    PrivacyIndicatorsNotificationSettings = 15,
    SubAppsInstallPrompt = 16,
    SiteDataDialog = 17,
}

impl EntryPoint {
    /// `kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::SiteDataDialog;
}

/// `SettingsAppManager::CreateAppManagementPagePath`: the app details subpage
/// for `app_id`.
pub fn create_app_management_page_path(app_id: &str) -> String {
    format!("{APP_DETAILS_SUBPAGE_PATH}?id={app_id}")
}

/// `SettingsAppManager::OpenParams`.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenParams<'a, S> {
    /// If specified, opens the subpage, instead of settings top page.
    pub sub_page: &'a str,
    pub setting_id: Option<S>,
    /// If specified, used to record AppManagement.EntryPoints histogram.
    pub entry_point: Option<EntryPoint>,
    /// ID of the display to be used, if given.
    pub display_id: i64,
}

impl<S> Default for OpenParams<'_, S> {
    fn default() -> Self {
        Self {
            sub_page: "",
            setting_id: None,
            entry_point: None,
            display_id: INVALID_DISPLAY_ID,
        }
    }
}

/// Manages Settings System Web App interaction.
pub trait SettingsAppManager<S> {
    /// Opens the settings app of the given `user`.
    fn open(&self, user: &User, params: OpenParams<'_, S>);
}

/// `SettingsAppManager::Get`: the instance that is alive, if any.
pub fn get_instance<S: 'static>() -> Option<Rc<dyn SettingsAppManager<S>>> {
    singleton::get_instance()
}

/// The constructor of the C++ class sets the instance, and CHECKs that there is none.
///
/// # Panics
///
/// Panics if another instance is alive, as the C++ CHECK does.
pub fn register_instance<S: 'static>(manager: &Rc<dyn SettingsAppManager<S>>) {
    assert!(
        singleton::set_instance(manager),
        "SettingsAppManager is created at most once at a time"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_management_page_path() {
        assert_eq!(
            create_app_management_page_path("abc.def"),
            "app-management/detail?id=abc.def"
        );
    }

    #[test]
    fn entry_point_values() {
        assert_eq!(EntryPoint::AppListContextMenuAppInfoArc as i32, 0);
        assert_eq!(EntryPoint::MAX_VALUE as i32, 17);
    }

    struct NoopManager;

    impl SettingsAppManager<u32> for NoopManager {
        fn open(&self, _user: &User, _params: OpenParams<'_, u32>) {}
    }

    #[test]
    fn instance_is_registered_while_alive() {
        assert!(get_instance::<u32>().is_none());
        let manager: Rc<dyn SettingsAppManager<u32>> = Rc::new(NoopManager);
        register_instance(&manager);
        assert!(get_instance::<u32>().is_some());
        drop(manager);
        assert!(get_instance::<u32>().is_none());
    }

    #[test]
    fn default_open_params() {
        let params = OpenParams::<u32>::default();
        assert_eq!(params.sub_page, "");
        assert_eq!(params.setting_id, None);
        assert_eq!(params.entry_point, None);
        assert_eq!(params.display_id, INVALID_DISPLAY_ID);
    }
}
