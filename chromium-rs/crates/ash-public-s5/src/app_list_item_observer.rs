// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/app_list/model/app_list_item_observer.h` and `.cc`: the observer of an
//! app list item.

/// `ash::AppListConfigType` (from `ash/public/cpp/app_list/app_list_types.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppListConfigType {
    /// Config for tablet mode on typical size screens.
    Regular,
    /// Config for clamshell mode. Also used for tablet mode on small screens.
    Dense,
}

/// `ash::AppListItemObserver`. Every method does nothing by default.
pub trait AppListItemObserver {
    /// The item icon changed for the app list configuration `config_type`.
    fn item_icon_changed(&self, _config_type: AppListConfigType) {}
    fn item_default_icon_changed(&self) {}
    fn item_icon_version_changed(&self) {}
    fn item_name_changed(&self) {}
    fn item_host_badge_icon_changed(&self) {}
    fn item_badge_visibility_changed(&self) {}
    fn item_badge_color_changed(&self) {}
    fn item_is_new_install_changed(&self) {}
    /// The item is about to be destroyed.
    fn item_being_destroyed(&self) {}
    fn item_progress_updated(&self) {}
    fn item_app_status_updated(&self) {}
}
