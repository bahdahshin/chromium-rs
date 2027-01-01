// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `cross_device_theme_tracker_unittest.cc`. The tests of
//! `ThemeTranslationTest` are compiled for Android only, except the four that
//! run on Linux and ChromeOS, which are at the end of this file.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics;
use chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics;
use chromium_proto::components::sync::protocol::theme_specifics::{
    ThemeSpecifics, ThemeSpecifics_ColorOneof,
};
use chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground;
use chromium_proto::components::sync::protocol::theme_types::UserColorTheme;
use components_enterprise_s1::theme_comparer::ThemeComparer;
use components_offline_pages_s2::image_url_options::get_image_options;
use components_sync_base_2::data_type::DataType;
use components_sync_device_info_s1::device_info::{FormFactor, OsType};

use super::{
    os_type_to_data_type, CrossDeviceThemeTracker, DeviceThemeInfo, Observer, ServiceStatus,
};
use crate::theme_translation::{translate_android, translate_ios};

/// `SK_ColorBLUE`, `SK_ColorRED` and `SK_ColorGREEN` (`SkColorSetARGB`).
const SK_COLOR_BLUE: u32 = 0xFF00_00FF;
const SK_COLOR_RED: u32 = 0xFFFF_0000;
const SK_COLOR_GREEN: u32 = 0xFF00_FF00;

/// `MockObserver`: counts the calls, and keeps the statuses it was given.
#[derive(Default)]
struct MockObserver {
    changed: Cell<u32>,
    statuses: RefCell<Vec<ServiceStatus>>,
}

impl Observer for MockObserver {
    fn on_cross_device_theme_changed(&self) {
        self.changed.set(self.changed.get() + 1);
    }

    fn on_service_status_changed(&self, status: ServiceStatus) {
        self.statuses.borrow_mut().push(status);
    }
}

type Tracker = CrossDeviceThemeTracker<ThemeSpecifics, ()>;

/// `theme_info.theme.mutable_user_color_theme()->set_color(color)`.
fn theme_with_user_color(color: u32) -> ThemeSpecifics {
    ThemeSpecifics {
        color: Some(ThemeSpecifics_ColorOneof::UserColorTheme(UserColorTheme {
            color: Some(color),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn info(data_type: DataType, color: u32) -> DeviceThemeInfo<ThemeSpecifics> {
    DeviceThemeInfo {
        data_type,
        theme: theme_with_user_color(color),
    }
}

/// The user color of a translated theme, as the C++ reads it.
fn user_color(theme: &ThemeSpecifics) -> Option<u32> {
    match &theme.color {
        Some(ThemeSpecifics_ColorOneof::UserColorTheme(user)) => user.color,
        _ => None,
    }
}

fn observer_pair() -> (Rc<MockObserver>, Rc<dyn Observer>) {
    let observer = Rc::new(MockObserver::default());
    let as_dyn: Rc<dyn Observer> = observer.clone();
    (observer, as_dyn)
}

#[test]
fn initial_state() {
    let tracker = Tracker::new();
    assert_eq!(tracker.get_service_status(), ServiceStatus::Initializing);
    assert!(tracker.get_other_devices_themes().is_empty());
}

#[test]
fn update_and_remove_theme() {
    let mut tracker = Tracker::new();
    let (observer, observer_dyn) = observer_pair();
    tracker.add_observer(&observer_dyn);

    // Expect observer notification on update.
    tracker.update_theme_info("current_theme", info(DataType::Themes, SK_COLOR_BLUE));
    assert_eq!(observer.changed.get(), 1);

    // Verify theme is in the list.
    let themes = tracker.get_other_devices_themes();
    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].data_type, DataType::Themes);
    assert_eq!(user_color(&themes[0].theme), Some(SK_COLOR_BLUE));

    // Update same tag.
    tracker.update_theme_info("current_theme", info(DataType::Themes, SK_COLOR_RED));
    assert_eq!(observer.changed.get(), 2);
    let themes = tracker.get_other_devices_themes();
    assert_eq!(themes.len(), 1);
    assert_eq!(user_color(&themes[0].theme), Some(SK_COLOR_RED));

    // Update with same info, expect NO notification.
    tracker.update_theme_info("current_theme", info(DataType::Themes, SK_COLOR_RED));
    assert_eq!(observer.changed.get(), 2);

    // Add another tag.
    tracker.update_theme_info(
        "current_theme_ios",
        info(DataType::ThemesIos, SK_COLOR_GREEN),
    );
    assert_eq!(observer.changed.get(), 3);
    assert_eq!(tracker.get_other_devices_themes().len(), 2);

    // Remove one.
    tracker.remove_theme_info("current_theme");
    assert_eq!(observer.changed.get(), 4);
    let themes = tracker.get_other_devices_themes();
    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].data_type, DataType::ThemesIos);

    // Remove non-existent.
    tracker.remove_theme_info("tag_non_existent");
    assert_eq!(observer.changed.get(), 4);

    tracker.remove_observer(&observer_dyn);
}

#[test]
fn status_changes() {
    let mut tracker = Tracker::new();
    let (observer, observer_dyn) = observer_pair();
    tracker.add_observer(&observer_dyn);

    tracker.set_status(ServiceStatus::Active);
    assert_eq!(tracker.get_service_status(), ServiceStatus::Active);
    assert_eq!(*observer.statuses.borrow(), vec![ServiceStatus::Active]);

    // Set same status, no notification.
    tracker.set_status(ServiceStatus::Active);
    assert_eq!(observer.statuses.borrow().len(), 1);

    tracker.remove_observer(&observer_dyn);
}

#[test]
fn bridge_status_aggregation() {
    let mut tracker = Tracker::new();
    let (observer, observer_dyn) = observer_pair();
    tracker.add_observer(&observer_dyn);

    // Initial status is kInitializing.
    assert_eq!(tracker.get_service_status(), ServiceStatus::Initializing);

    // One bridge becomes active -> kActive.
    set_bridge_status_for_testing(&mut tracker, DataType::ThemesAndroid, ServiceStatus::Active);
    assert_eq!(tracker.get_service_status(), ServiceStatus::Active);
    assert_eq!(*observer.statuses.borrow(), vec![ServiceStatus::Active]);

    // Other bridge becomes disabled -> still kActive (since Android is active).
    set_bridge_status_for_testing(
        &mut tracker,
        DataType::ThemesIos,
        ServiceStatus::SyncDisabled,
    );
    assert_eq!(tracker.get_service_status(), ServiceStatus::Active);
    assert_eq!(observer.statuses.borrow().len(), 1);

    // Android also becomes disabled -> all disabled -> kSyncDisabled.
    set_bridge_status_for_testing(
        &mut tracker,
        DataType::ThemesAndroid,
        ServiceStatus::SyncDisabled,
    );
    assert_eq!(tracker.get_service_status(), ServiceStatus::SyncDisabled);
    assert_eq!(observer.statuses.borrow()[1], ServiceStatus::SyncDisabled);

    // Android becomes initializing -> kInitializing.
    set_bridge_status_for_testing(
        &mut tracker,
        DataType::ThemesAndroid,
        ServiceStatus::Initializing,
    );
    assert_eq!(tracker.get_service_status(), ServiceStatus::Initializing);
    assert_eq!(observer.statuses.borrow()[2], ServiceStatus::Initializing);

    tracker.remove_observer(&observer_dyn);
}

/// `SetBridgeStatusForTesting`: sets the status of one bridge, then aggregates.
fn set_bridge_status_for_testing(
    tracker: &mut Tracker,
    data_type: DataType,
    status: ServiceStatus,
) {
    tracker.bridge_statuses.insert(data_type, status);
    tracker.update_aggregate_status();
}

#[test]
fn os_type_to_data_type_maps_each_platform() {
    assert_eq!(
        os_type_to_data_type(OsType::Android, FormFactor::Phone),
        DataType::ThemesAndroid
    );
    assert_eq!(
        os_type_to_data_type(OsType::Android, FormFactor::Desktop),
        DataType::Themes
    );
    assert_eq!(
        os_type_to_data_type(OsType::Ios, FormFactor::Phone),
        DataType::ThemesIos
    );
    assert_eq!(
        os_type_to_data_type(OsType::Windows, FormFactor::Desktop),
        DataType::Themes
    );
    assert_eq!(
        os_type_to_data_type(OsType::Mac, FormFactor::Desktop),
        DataType::Themes
    );
    assert_eq!(
        os_type_to_data_type(OsType::Linux, FormFactor::Desktop),
        DataType::Themes
    );
    assert_eq!(
        os_type_to_data_type(OsType::ChromeOsAsh, FormFactor::Desktop),
        DataType::Themes
    );
    assert_eq!(
        os_type_to_data_type(OsType::Unknown, FormFactor::Unknown),
        DataType::Unspecified
    );
}

#[test]
fn on_bridge_sync_disabled_clears_themes_for_data_type() {
    let mut tracker = Tracker::new();
    tracker.on_bridge_sync_started(DataType::Themes);
    tracker.on_bridge_sync_started(DataType::ThemesIos);
    assert_eq!(tracker.get_service_status(), ServiceStatus::Active);

    tracker.update_theme_info("current_theme", info(DataType::Themes, SK_COLOR_BLUE));
    tracker.update_theme_info(
        "current_theme_ios",
        info(DataType::ThemesIos, SK_COLOR_GREEN),
    );
    assert_eq!(tracker.get_other_devices_themes().len(), 2);

    tracker.on_bridge_sync_disabled(DataType::Themes);

    let themes = tracker.get_other_devices_themes();
    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].data_type, DataType::ThemesIos);
}

// ---------------------------------------------------------------------------
// `ThemeTranslationTest`: the tests that are compiled on Linux. The Android
// test `TranslateDesktopAndIosNormalizeNtpBackgroundUrl` is for Android only.

const TEST_COLLECTION_ID: &str = "collection_1";
const BASE_IMAGE_URL: &str = "https://lh3.googleusercontent.com/proxy/image123";
const MOBILE_IMAGE_OPTIONS: &str = "=s2556-k-no-nd";

/// `CreateSpecificsWithNtpBackground` for the Android specifics: the background
/// is always set, with the URL and the collection ID that are given, if any.
fn android_with_ntp_background(
    url: Option<&str>,
    collection_id: Option<&str>,
) -> ThemeAndroidSpecifics {
    ThemeAndroidSpecifics {
        ntp_background: Some(NtpCustomBackground {
            url: url.map(str::to_string),
            collection_id: collection_id.map(str::to_string),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `CreateSpecificsWithNtpBackground` for the iOS specifics.
fn ios_with_ntp_background(url: Option<&str>, collection_id: Option<&str>) -> ThemeIosSpecifics {
    ThemeIosSpecifics {
        ntp_background: Some(NtpCustomBackground {
            url: url.map(str::to_string),
            collection_id: collection_id.map(str::to_string),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `VerifyTranslatedNtpBackground`.
fn verify_translated_ntp_background(
    translated: &DeviceThemeInfo<ThemeSpecifics>,
    expected_url: Option<&str>,
    expected_collection_id: Option<&str>,
) {
    let background = translated
        .theme
        .ntp_background
        .as_ref()
        .expect("the translated theme has an NTP background");
    assert_eq!(background.url.as_deref(), expected_url);
    assert_eq!(background.collection_id.as_deref(), expected_collection_id);
}

#[test]
fn translate_android_and_ios_normalize_ntp_background_url() {
    let mobile_image_url = format!("{BASE_IMAGE_URL}{MOBILE_IMAGE_OPTIONS}");
    let expected_url = format!("{BASE_IMAGE_URL}{}", get_image_options());

    let translated_android = translate_android(&android_with_ntp_background(
        Some(&mobile_image_url),
        Some(TEST_COLLECTION_ID),
    ));
    verify_translated_ntp_background(
        &translated_android,
        Some(&expected_url),
        Some(TEST_COLLECTION_ID),
    );

    let translated_ios = translate_ios(&ios_with_ntp_background(
        Some(&mobile_image_url),
        Some(TEST_COLLECTION_ID),
    ));
    verify_translated_ntp_background(
        &translated_ios,
        Some(&expected_url),
        Some(TEST_COLLECTION_ID),
    );
    assert!(ThemeComparer::<ThemeSpecifics>::equals(
        &translated_android.theme,
        &translated_ios.theme
    ));
}

#[test]
fn translate_handles_empty_or_unset_ntp_background_url() {
    verify_translated_ntp_background(
        &translate_android(&android_with_ntp_background(None, Some(TEST_COLLECTION_ID))),
        None,
        Some(TEST_COLLECTION_ID),
    );
    verify_translated_ntp_background(
        &translate_android(&android_with_ntp_background(
            Some(""),
            Some(TEST_COLLECTION_ID),
        )),
        Some(""),
        Some(TEST_COLLECTION_ID),
    );
}

#[test]
fn translate_leaves_non_http_or_invalid_ntp_background_url_unchanged() {
    let non_http_url = "chrome-search://local-ntp/background.jpg";
    verify_translated_ntp_background(
        &translate_android(&android_with_ntp_background(
            Some(non_http_url),
            Some(TEST_COLLECTION_ID),
        )),
        Some(non_http_url),
        Some(TEST_COLLECTION_ID),
    );

    // Malformed sync data from a remote client is left untouched.
    let invalid_url = "not a valid url=s2556-k-no-nd";
    verify_translated_ntp_background(
        &translate_android(&android_with_ntp_background(
            Some(invalid_url),
            Some(TEST_COLLECTION_ID),
        )),
        Some(invalid_url),
        Some(TEST_COLLECTION_ID),
    );
}

#[test]
fn translate_leaves_ntp_background_url_without_collection_id_unchanged() {
    verify_translated_ntp_background(
        &translate_android(&android_with_ntp_background(Some(BASE_IMAGE_URL), None)),
        Some(BASE_IMAGE_URL),
        None,
    );
    verify_translated_ntp_background(
        &translate_android(&android_with_ntp_background(Some(BASE_IMAGE_URL), Some(""))),
        Some(BASE_IMAGE_URL),
        Some(""),
    );
}
