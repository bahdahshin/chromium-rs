// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/phone_model_test_util.h` and `.cc`,
//! for the tests of this crate only. The notification part of that file is not
//! needed here.

use chromium_base::time::Time;
use ui_gfx_s1::image::Image;

use super::browser_tabs_model::{BrowserTabMetadata, BrowserTabsModel};
use super::phone_status_model::{
    BatterySaverState, ChargingState, MobileConnectionMetadata, MobileStatus, PhoneStatusModel,
    SignalStrength,
};

/// `kFakeMobileProviderName`.
pub const FAKE_MOBILE_PROVIDER_NAME: &str = "Fake Mobile Provider";

/// `CreateFakeMobileConnectionMetadata`.
pub fn create_fake_mobile_connection_metadata() -> MobileConnectionMetadata {
    MobileConnectionMetadata {
        signal_strength: SignalStrength::FourBars,
        mobile_provider: FAKE_MOBILE_PROVIDER_NAME.to_string(),
    }
}

/// `CreateFakePhoneStatusModel`.
pub fn create_fake_phone_status_model() -> PhoneStatusModel {
    PhoneStatusModel::new(
        MobileStatus::SimWithReception,
        Some(create_fake_mobile_connection_metadata()),
        ChargingState::NotCharging,
        BatterySaverState::Off,
        100,
    )
}

/// `kFakeBrowserTabUrl1`.
pub const FAKE_BROWSER_TAB_URL1: &str = "https://www.example.com/tab1";
/// `kFakeBrowserTabName1`.
pub const FAKE_BROWSER_TAB_NAME1: &str = "Tab 1";
/// `kFakeBrowserTabUrl2`.
pub const FAKE_BROWSER_TAB_URL2: &str = "https://www.example.com/tab2";
/// `kFakeBrowserTabName2`.
pub const FAKE_BROWSER_TAB_NAME2: &str = "Tab 2";

/// `kFakeBrowserTabLastAccessedTimestamp1`, four seconds after the Unix epoch.
pub fn fake_browser_tab_last_accessed_timestamp1() -> Time {
    Time::from_time_t(4)
}

/// `kFakeBrowserTabLastAccessedTimestamp2`, three seconds after the Unix epoch.
pub fn fake_browser_tab_last_accessed_timestamp2() -> Time {
    Time::from_time_t(3)
}

/// `CreateFakeBrowserTabMetadata`.
pub fn create_fake_browser_tab_metadata() -> BrowserTabMetadata {
    BrowserTabMetadata::new(
        url_parse_s1::gurl(FAKE_BROWSER_TAB_URL1),
        FAKE_BROWSER_TAB_NAME1.to_string(),
        fake_browser_tab_last_accessed_timestamp1(),
        Image::default(),
    )
}

/// `CreateFakeBrowserTabsModel`.
pub fn create_fake_browser_tabs_model() -> BrowserTabsModel {
    let second = BrowserTabMetadata::new(
        url_parse_s1::gurl(FAKE_BROWSER_TAB_URL2),
        FAKE_BROWSER_TAB_NAME2.to_string(),
        fake_browser_tab_last_accessed_timestamp2(),
        Image::default(),
    );
    BrowserTabsModel::new(true, vec![create_fake_browser_tab_metadata(), second])
}
