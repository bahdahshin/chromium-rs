// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/themes/cross_device/cross_device_theme_tracker.h`: the cache of
//! the themes of the other devices, and the aggregate status of the sync
//! bridges of the theme data types.
//!
//! The C++ class is a template over the local theme proto. Here the class is
//! generic over `L` (the proto) and `D` (the controller delegate that the sync
//! bridges hand out). The sync bridge is a trait, [`ThemeSyncBridge`], with the
//! one call that the tracker makes on it.
//!
//! The C++ `DCHECK_CALLED_ON_VALID_SEQUENCE` calls are not ported: the tracker
//! holds `Rc` values and is used on one thread only.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics;
use chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics;
use components_enterprise_s1::theme_comparer::ThemeComparer;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_sync_base_2::data_type::DataType;
use components_sync_device_info_s1::device_info::{FormFactor, OsType};

/// `themes::LocalThemeSpecifics` on the desktop and iOS side. The Android side
/// (`ThemeAndroidSpecifics`) is not selected: it is the `IS_ANDROID` branch.
pub type LocalThemeSpecifics = ThemeSpecifics;

/// `ThemeComparer<LocalSpecifics>::Equals`, as a trait so that the tracker can
/// compare the protos of either side.
pub trait ThemeEquals {
    /// `ThemeComparer<T>::Equals(lhs, rhs)`.
    fn theme_equals(lhs: &Self, rhs: &Self) -> bool;
}

impl ThemeEquals for ThemeSpecifics {
    fn theme_equals(lhs: &Self, rhs: &Self) -> bool {
        ThemeComparer::<ThemeSpecifics>::equals(lhs, rhs)
    }
}

impl ThemeEquals for ThemeAndroidSpecifics {
    fn theme_equals(lhs: &Self, rhs: &Self) -> bool {
        ThemeComparer::<ThemeAndroidSpecifics>::equals(lhs, rhs)
    }
}

/// `themes::ServiceStatus`. The Java enum is generated from this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStatus {
    Initializing,
    Active,
    SyncDisabled,
}

/// `themes::OsTypeToDataType`.
pub fn os_type_to_data_type(os_type: OsType, form_factor: FormFactor) -> DataType {
    match os_type {
        OsType::Android => {
            if form_factor == FormFactor::Desktop {
                DataType::Themes
            } else {
                DataType::ThemesAndroid
            }
        }
        OsType::Ios => DataType::ThemesIos,
        OsType::Windows | OsType::Mac | OsType::Linux | OsType::ChromeOsAsh => DataType::Themes,
        _ => DataType::Unspecified,
    }
}

/// `themes::DeviceThemeInfo<LocalSpecifics>`: the theme of one device.
#[derive(Clone, Debug)]
pub struct DeviceThemeInfo<L> {
    pub data_type: DataType,
    pub theme: L,
}

impl<L: Default> Default for DeviceThemeInfo<L> {
    /// `DeviceThemeInfo()`: `data_type` is `syncer::UNSPECIFIED`.
    fn default() -> Self {
        Self {
            data_type: DataType::Unspecified,
            theme: L::default(),
        }
    }
}

impl<L: ThemeEquals> PartialEq for DeviceThemeInfo<L> {
    /// `DeviceThemeInfo::operator==`.
    fn eq(&self, other: &Self) -> bool {
        self.data_type == other.data_type && L::theme_equals(&self.theme, &other.theme)
    }
}

/// `CrossDeviceThemeTracker::Observer`.
pub trait Observer {
    /// `OnCrossDeviceThemeChanged`.
    fn on_cross_device_theme_changed(&self);
    /// `OnServiceStatusChanged`.
    fn on_service_status_changed(&self, status: ServiceStatus);
}

/// The part of `syncer::DataTypeSyncBridge` that the tracker uses: the
/// delegate that the bridge's change processor hands out. `D` is the
/// controller delegate type, which is not part of this crate.
pub trait ThemeSyncBridge<D: ?Sized> {
    /// `bridge->change_processor()->GetControllerDelegate()`.
    fn controller_delegate(&self) -> Weak<RefCell<D>>;
}

/// `themes::CrossDeviceThemeTracker<LocalSpecifics>`.
pub struct CrossDeviceThemeTracker<L, D: ?Sized> {
    observers: ObserverList<dyn Observer>,
    other_themes: BTreeMap<String, DeviceThemeInfo<L>>,
    bridges: BTreeMap<DataType, Box<dyn ThemeSyncBridge<D>>>,
    /// `bridge_statuses_`, which the test subclass of the C++ reaches.
    pub bridge_statuses: BTreeMap<DataType, ServiceStatus>,
    status: ServiceStatus,
}

impl<L: Clone + ThemeEquals, D: ?Sized> Default for CrossDeviceThemeTracker<L, D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<L: Clone + ThemeEquals, D: ?Sized> CrossDeviceThemeTracker<L, D> {
    /// `CrossDeviceThemeTracker()`: the status starts as `kInitializing`.
    pub fn new() -> Self {
        Self {
            observers: ObserverList::default(),
            other_themes: BTreeMap::new(),
            bridges: BTreeMap::new(),
            bridge_statuses: BTreeMap::new(),
            status: ServiceStatus::Initializing,
        }
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `GetOtherDevicesThemes`: the themes in the order of the cache GUIDs.
    pub fn get_other_devices_themes(&self) -> Vec<DeviceThemeInfo<L>> {
        self.other_themes.values().cloned().collect()
    }

    /// `GetServiceStatus`.
    pub fn get_service_status(&self) -> ServiceStatus {
        self.status
    }

    /// `RegisterBridge`.
    pub fn register_bridge(&mut self, data_type: DataType, bridge: Box<dyn ThemeSyncBridge<D>>) {
        debug_assert!(!self.bridges.contains_key(&data_type));
        self.bridges.insert(data_type, bridge);
        self.bridge_statuses
            .insert(data_type, ServiceStatus::Initializing);
        self.update_aggregate_status();
    }

    /// `GetSyncDelegateForType`: `None` for a type without a bridge, as the
    /// C++ returns a null WeakPtr.
    pub fn get_sync_delegate_for_type(&self, data_type: DataType) -> Option<Weak<RefCell<D>>> {
        self.bridges
            .get(&data_type)
            .map(|bridge| bridge.controller_delegate())
    }

    /// `UpdateThemeInfo`. Observers are told only when the theme changes.
    pub fn update_theme_info(&mut self, cache_guid: &str, theme_info: DeviceThemeInfo<L>) {
        if let Some(existing) = self.other_themes.get(cache_guid) {
            if *existing == theme_info {
                return;
            }
        }
        self.other_themes.insert(cache_guid.to_string(), theme_info);
        self.notify_observers();
    }

    /// `RemoveThemeInfo`.
    pub fn remove_theme_info(&mut self, cache_guid: &str) {
        if self.other_themes.remove(cache_guid).is_some() {
            self.notify_observers();
        }
    }

    /// `OnBridgeSyncStarting`.
    pub fn on_bridge_sync_starting(&mut self, data_type: DataType) {
        self.bridge_statuses
            .insert(data_type, ServiceStatus::Initializing);
        self.update_aggregate_status();
    }

    /// `OnBridgeSyncStarted`.
    pub fn on_bridge_sync_started(&mut self, data_type: DataType) {
        self.bridge_statuses
            .insert(data_type, ServiceStatus::Active);
        self.update_aggregate_status();
    }

    /// `OnBridgeSyncDisabled`.
    pub fn on_bridge_sync_disabled(&mut self, data_type: DataType) {
        self.bridge_statuses
            .insert(data_type, ServiceStatus::SyncDisabled);
        self.clear_themes_for_data_type(data_type);
        self.update_aggregate_status();
    }

    /// `ClearThemesForDataType`: removes every cached theme of the type, and
    /// tells the observers once if there was one.
    pub fn clear_themes_for_data_type(&mut self, data_type: DataType) {
        let before = self.other_themes.len();
        self.other_themes
            .retain(|_, theme_info| theme_info.data_type != data_type);
        if self.other_themes.len() != before {
            self.notify_observers();
        }
    }

    /// `NotifyObservers`.
    pub fn notify_observers(&self) {
        self.observers
            .notify(|observer| observer.on_cross_device_theme_changed());
    }

    /// `UpdateAggregateStatus`.
    pub fn update_aggregate_status(&mut self) {
        if self.bridge_statuses.is_empty() {
            self.set_status(ServiceStatus::Initializing);
            return;
        }

        let mut any_initializing = false;
        let mut all_disabled = true;

        for status in self.bridge_statuses.values() {
            if *status == ServiceStatus::Initializing {
                any_initializing = true;
            }
            if *status != ServiceStatus::SyncDisabled {
                all_disabled = false;
            }
        }

        if any_initializing {
            self.set_status(ServiceStatus::Initializing);
        } else if all_disabled {
            self.set_status(ServiceStatus::SyncDisabled);
        } else {
            self.set_status(ServiceStatus::Active);
        }
    }

    /// `SetStatus`: tells the observers only when the status changes.
    pub fn set_status(&mut self, status: ServiceStatus) {
        if self.status == status {
            return;
        }
        self.status = status;
        self.observers
            .notify(|observer| observer.on_service_status_changed(status));
    }
}

impl<L: Clone + ThemeEquals, D: ?Sized> KeyedService for CrossDeviceThemeTracker<L, D> {
    /// `CrossDeviceThemeTracker::Shutdown`: drops the observers and the bridges.
    fn shutdown(&mut self) {
        self.observers = ObserverList::default();
        self.bridges.clear();
    }
}

#[cfg(test)]
mod tests;
