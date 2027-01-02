// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `device_name_util`, the port of `device_name_util_unittest.cc`.
//!
//! The strings are the English texts of `components/sync_ui_strings.grdp`.
//! The title case follows ICU's word rules for the inputs of these tests: a
//! word is a run of letters, digits, `_` and `'`.

use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_device_info_s1::device_info::{
    DeviceInfo, DeviceType, FormFactor, GlicExperimentalTriggeringState, OsType,
    SendTabReceivingType,
};
use components_sync_s1::base::features::SYNC_DISAMBIGUATE_DEVICE_NAMES_WITH_CHANNEL;

use super::{
    get_device_display_name, get_device_display_names, DeviceNameServices, DeviceNameString,
};

/// The strings and the title case of the tests.
struct FakeServices;

impl FakeServices {
    fn template(id: DeviceNameString) -> &'static str {
        match id {
            DeviceNameString::DesktopFormat => "$1 Desktop",
            DeviceNameString::LaptopFormat => "$1 Laptop",
            DeviceNameString::ComputerFormat => "$1 Computer",
            DeviceNameString::PhoneFormat => "$1 Phone",
            DeviceNameString::TabletFormat => "$1 Tablet",
            DeviceNameString::DeviceFormat => "$1 Device",
            DeviceNameString::WithDisambiguationFormat => "$1 ($2)",
            DeviceNameString::CanaryChannel => "Canary",
            DeviceNameString::DevChannel => "Dev",
            DeviceNameString::BetaChannel => "Beta",
            DeviceNameString::DeveloperBuild => "developer build",
        }
    }
}

impl DeviceNameServices for FakeServices {
    fn get_string(&self, id: DeviceNameString) -> String {
        self.get_string_f(id, &[])
    }

    fn get_string_f(&self, id: DeviceNameString, args: &[&str]) -> String {
        let mut out = String::new();
        let mut chars = Self::template(id).chars().peekable();
        while let Some(c) = chars.next() {
            if c == '$' {
                if let Some(digit) = chars.peek().and_then(|d| d.to_digit(10)) {
                    chars.next();
                    let index = (digit as usize).saturating_sub(1);
                    out.push_str(args.get(index).copied().unwrap_or(""));
                    continue;
                }
            }
            out.push(c);
        }
        out
    }

    fn title_case(&self, text: &str) -> String {
        let is_word_char = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
        let mut out = String::new();
        let mut at_word_start = true;
        for c in text.chars() {
            if is_word_char(c) {
                if at_word_start {
                    out.extend(c.to_uppercase());
                } else {
                    out.extend(c.to_lowercase());
                }
                at_word_start = false;
            } else {
                out.push(c);
                at_word_start = true;
            }
        }
        out
    }
}

/// The builder of the tests, as `TestDeviceInfoBuilder` of
/// `test_device_info_builder.cc`, with the same defaults.
#[derive(Clone)]
struct TestDeviceBuilder {
    os_type: OsType,
    guid: String,
    client_name: String,
    sync_user_agent: String,
    manufacturer_name: String,
    model_name: String,
    device_type: Option<DeviceType>,
    form_factor: Option<FormFactor>,
    server_determined_model_name: Option<String>,
}

fn default_device_type(os_type: OsType) -> DeviceType {
    match os_type {
        OsType::Windows => DeviceType::Windows,
        OsType::Mac => DeviceType::Mac,
        OsType::Linux => DeviceType::Linux,
        OsType::ChromeOsAsh | OsType::ChromeOsLacros => DeviceType::ChromeOs,
        OsType::Android | OsType::Ios => DeviceType::Phone,
        OsType::Fuchsia | OsType::Unknown => DeviceType::Other,
    }
}

fn default_form_factor(os_type: OsType) -> FormFactor {
    match os_type {
        OsType::Windows
        | OsType::Mac
        | OsType::Linux
        | OsType::ChromeOsAsh
        | OsType::ChromeOsLacros => FormFactor::Desktop,
        OsType::Android | OsType::Ios => FormFactor::Phone,
        OsType::Fuchsia | OsType::Unknown => FormFactor::Unknown,
    }
}

impl TestDeviceBuilder {
    fn new(os_type: OsType) -> Self {
        Self {
            os_type,
            guid: "guid".to_owned(),
            client_name: "client_name".to_owned(),
            sync_user_agent: "sync_user_agent".to_owned(),
            manufacturer_name: "manufacturer".to_owned(),
            model_name: "model".to_owned(),
            device_type: None,
            form_factor: None,
            server_determined_model_name: None,
        }
    }

    fn guid(mut self, guid: &str) -> Self {
        self.guid = guid.to_owned();
        self
    }

    fn client_name(mut self, client_name: &str) -> Self {
        self.client_name = client_name.to_owned();
        self
    }

    fn sync_user_agent(mut self, sync_user_agent: &str) -> Self {
        self.sync_user_agent = sync_user_agent.to_owned();
        self
    }

    fn manufacturer_name(mut self, manufacturer_name: &str) -> Self {
        self.manufacturer_name = manufacturer_name.to_owned();
        self
    }

    fn model_name(mut self, model_name: &str) -> Self {
        self.model_name = model_name.to_owned();
        self
    }

    fn device_type(mut self, device_type: DeviceType) -> Self {
        self.device_type = Some(device_type);
        self
    }

    fn form_factor(mut self, form_factor: FormFactor) -> Self {
        self.form_factor = Some(form_factor);
        self
    }

    fn server_determined_model_name(mut self, name: &str) -> Self {
        self.server_determined_model_name = Some(name.to_owned());
        self
    }

    fn build(&self) -> DeviceInfo {
        DeviceInfo::new(
            &self.guid,
            &self.client_name,
            "chrome_version",
            &self.sync_user_agent,
            self.device_type
                .unwrap_or_else(|| default_device_type(self.os_type)),
            self.os_type,
            self.form_factor
                .unwrap_or_else(|| default_form_factor(self.os_type)),
            "signin_scoped_device_id",
            &self.manufacturer_name,
            &self.model_name,
            self.server_determined_model_name.clone(),
            "",
            Time::from_time_t(0),
            TimeDelta::from_secs_f64(86_400.0),
            SendTabReceivingType::ChromeOrUnspecified,
            None,
            None,
            "",
            DataTypeSet::all(),
            None,
            false,
            &BTreeSet::new(),
            GlicExperimentalTriggeringState::Unavailable,
            None,
            BTreeSet::new(),
            None,
            None,
            None,
        )
    }
}

/// `CreateFakeDeviceInfo()` of the C++ test.
fn create_fake_device_info(
    id: &str,
    name: &str,
    os_type: OsType,
    manufacturer_name: &str,
    model_name: &str,
) -> DeviceInfo {
    TestDeviceBuilder::new(os_type)
        .guid(id)
        .client_name(name)
        .manufacturer_name(manufacturer_name)
        .model_name(model_name)
        .build()
}

/// The display name of one device, with the default services.
fn display_name(device: &DeviceInfo) -> String {
    get_device_display_name(&FakeServices, device)
}

/// Display names with `kSyncDisambiguateDeviceNamesWithChannel` disabled or
/// enabled, as `features` says.
fn display_names(
    devices: &[&DeviceInfo],
    local_device: Option<&DeviceInfo>,
    features: &FeatureList,
) -> Vec<String> {
    let devices: Vec<Option<&DeviceInfo>> = devices.iter().map(|d| Some(*d)).collect();
    get_device_display_names(&FakeServices, features, &devices, local_device)
}

/// The feature list with the channel disambiguation enabled, as the fixture
/// `GetDeviceDisplayNamesTest` has it.
fn enabled_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&SYNC_DISAMBIGUATE_DEVICE_NAMES_WITH_CHANNEL, true);
    features
}

/// `GetDisambiguatedDisplayName(target, devices, local_device)` of the C++
/// fixture: the name of `target` among `devices`, or the empty string if
/// `target` is not in `devices`.
fn get_disambiguated_display_name(
    target: &DeviceInfo,
    devices: &[Option<&DeviceInfo>],
    local_device: Option<&DeviceInfo>,
) -> String {
    let names = get_device_display_names(&FakeServices, &enabled_features(), devices, local_device);
    for (i, device) in devices.iter().enumerate() {
        if let Some(device) = device {
            if std::ptr::eq(*device, target) {
                return names[i].clone();
            }
        }
    }
    String::new()
}

// Tests that macOS devices with a model-based `client_name` strip the model
// number suffix in `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_apple_devices_signin_only() {
    let device = create_fake_device_info(
        "guid",
        "MacbookPro1,1",
        OsType::Mac,
        "Apple Inc.",
        "MacbookPro1,1",
    );

    assert_eq!("MacbookPro", display_name(&device));
}

// Tests that macOS devices with a custom `client_name` preserve that custom
// name in `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_apple_devices_fully_synced() {
    let device = create_fake_device_info(
        "guid",
        "Bobs-iMac",
        OsType::Mac,
        "Apple Inc.",
        "MacbookPro1,1",
    );

    assert_eq!("Bobs-iMac", display_name(&device));
}

// Tests that iOS devices with a generic `"iPhone"` `client_name` fall back to
// the stripped model prefix in `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_ios_generic_name() {
    let device = create_fake_device_info("guid", "iPhone", OsType::Ios, "Apple Inc.", "iPhone14,5");

    assert_eq!("iPhone", display_name(&device));
}

// Tests that iOS devices with a custom `client_name` preserve that custom name
// in `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_ios_custom_name() {
    let device = create_fake_device_info(
        "guid",
        "John's iPhone",
        OsType::Ios,
        "Apple Inc.",
        "iPhone14,5",
    );

    assert_eq!("John's iPhone", display_name(&device));
}

// Tests that iOS devices with a generic `"iPhone"` or `"iPad"` `client_name`
// and an empty `model_name` fall back to `client_name` instead of returning an
// empty string.
#[test]
fn get_device_display_name_ios_generic_name_with_empty_model() {
    let iphone = create_fake_device_info("guid1", "iPhone", OsType::Ios, "Apple Inc.", "");
    let ipad = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid2")
        .client_name("iPad")
        .manufacturer_name("Apple Inc.")
        .model_name("")
        .device_type(DeviceType::Tablet)
        .form_factor(FormFactor::Tablet)
        .build();

    assert_eq!("iPhone", display_name(&iphone));
    assert_eq!("iPad", display_name(&ipad));
}

// Tests that iOS devices with a generic `"iPad"` `client_name` and a
// digit-prefixed `model_name` fall back to `client_name`.
#[test]
fn get_device_display_name_ios_generic_name_with_digit_prefixed_model() {
    let device = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid")
        .client_name("iPad")
        .manufacturer_name("Apple Inc.")
        .model_name("14,1")
        .device_type(DeviceType::Tablet)
        .form_factor(FormFactor::Tablet)
        .build();

    assert_eq!("iPad", display_name(&device));
}

// Tests that iOS devices with a generic `"iPhone"` `client_name` and a
// comma-prefixed `model_name` fall back to `client_name`.
#[test]
fn get_device_display_name_ios_generic_name_with_comma_prefixed_model() {
    let device = create_fake_device_info("guid", "iPhone", OsType::Ios, "Apple Inc.", ",1");

    assert_eq!("iPhone", display_name(&device));
}

// Tests that iOS devices with a generic `"iPhone"` `client_name` and a
// whitespace-only or leading-space `model_name` fall back to `client_name`.
#[test]
fn get_device_display_name_ios_generic_name_with_whitespace_model() {
    let whitespace_only =
        create_fake_device_info("guid1", "iPhone", OsType::Ios, "Apple Inc.", "   ");
    let leading_space =
        create_fake_device_info("guid2", "iPhone", OsType::Ios, "Apple Inc.", " 14,5");

    assert_eq!("iPhone", display_name(&whitespace_only));
    assert_eq!("iPhone", display_name(&leading_space));
}

// Tests that ASCII whitespace surrounding the stripped Apple model prefix is
// trimmed before returning.
#[test]
fn get_device_display_name_ios_trims_whitespace_around_stripped_model() {
    let space_before_digits =
        create_fake_device_info("guid1", "iPhone", OsType::Ios, "Apple Inc.", "iPhone 14,5");
    let leading_space =
        create_fake_device_info("guid2", "iPhone", OsType::Ios, "Apple Inc.", " iPhone14,5");

    assert_eq!("iPhone", display_name(&space_before_digits));
    assert_eq!("iPhone", display_name(&leading_space));
}

// Tests that macOS devices whose `client_name` matches a digit-prefixed
// `model_name` fall back to `client_name` instead of returning an empty string.
#[test]
fn get_device_display_name_mac_digit_prefixed_model_matches_client_name() {
    // Pass the same value for `client_name` and `model_name` so
    // `IsClientNameHighQuality()` returns false and enters the Apple stripping
    // branch instead of returning `client_name` early.
    let device = create_fake_device_info("guid", "12,1", OsType::Mac, "Apple Inc.", "12,1");

    assert_eq!("12,1", display_name(&device));
}

// Tests that Apple devices with both empty `client_name` and empty `model_name`
// return an empty string.
#[test]
fn get_device_display_name_apple_devices_empty_client_and_model() {
    let ios_device = create_fake_device_info("guid1", "", OsType::Ios, "Apple Inc.", "");
    let mac_device = create_fake_device_info("guid2", "", OsType::Mac, "Apple Inc.", "");

    assert!(display_name(&ios_device).is_empty());
    assert!(display_name(&mac_device).is_empty());
}

// Tests that when `client_name` is empty, `GetDeviceDisplayName()` falls back
// to the manufacturer and form factor format.
#[test]
fn get_device_display_name_empty_client_name() {
    let device = create_fake_device_info("guid", "", OsType::Windows, "Dell", "XPS 13");

    assert_eq!("Dell Computer", display_name(&device));
}

// Tests that ChromeOS devices combine the capitalized manufacturer and model
// name in `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_chrome_os_devices() {
    let device = create_fake_device_info(
        "guid",
        "Chromebook",
        OsType::ChromeOsAsh,
        "Google",
        "Chromebook",
    );

    assert_eq!("Google Chromebook", display_name(&device));
}

// Tests that Android phones without a custom `client_name` format the display
// name using the manufacturer and phone form factor.
#[test]
fn get_device_display_name_android_phones() {
    let device = create_fake_device_info("guid", "Pixel 2", OsType::Android, "Google", "Pixel 2");

    assert_eq!("Google Phone", display_name(&device));
}

// Tests that Android tablets without a custom `client_name` format the display
// name using the manufacturer and tablet form factor.
#[test]
fn get_device_display_name_android_tablets() {
    let device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid")
        .client_name("Pixel C")
        .manufacturer_name("Google")
        .model_name("Pixel C")
        .device_type(DeviceType::Tablet)
        .form_factor(FormFactor::Tablet)
        .build();

    assert_eq!("Google Tablet", display_name(&device));
}

// Tests that Windows devices where `client_name` equals `model_name` fall back
// to the manufacturer and computer form factor.
#[test]
fn get_device_display_name_windows_signin_only() {
    let device = create_fake_device_info("guid", "BX123", OsType::Windows, "Dell", "BX123");

    assert_eq!("Dell Computer", display_name(&device));
}

// Tests that Windows devices with a non-autogenerated `client_name` preserve
// that name in `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_windows_fully_synced() {
    let device =
        create_fake_device_info("guid", "BOBS-WINDOWS-1", OsType::Windows, "Dell", "BX123");

    assert_eq!("BOBS-WINDOWS-1", display_name(&device));
}

// Tests that Windows devices with an autogenerated `"DESKTOP-"` `client_name`
// format the display name as `"<Manufacturer> Desktop"`.
#[test]
fn get_device_display_name_windows_generic_desktop() {
    let device =
        create_fake_device_info("guid", "DESKTOP-R5U8O1I", OsType::Windows, "Dell", "XPS 13");

    assert_eq!("Dell Desktop", display_name(&device));
}

// Tests that Windows devices with an autogenerated `"LAPTOP-"` `client_name`
// format the display name as `"<Manufacturer> Laptop"`.
#[test]
fn get_device_display_name_windows_generic_laptop() {
    let device =
        create_fake_device_info("guid", "LAPTOP-R5U8O1IS", OsType::Windows, "Dell", "XPS 13");

    assert_eq!("Dell Laptop", display_name(&device));
}

// Tests that Windows devices with a user-defined `client_name` preserve that
// custom name in `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_windows_custom_name() {
    let device = create_fake_device_info("guid", "My Work PC", OsType::Windows, "Dell", "XPS 13");

    assert_eq!("My Work PC", display_name(&device));
}

// Tests edge cases of Windows autogenerated `client_name` detection in
// `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_windows_generic_name_edge_cases() {
    let manufacturer = "Dell";
    let model = "XPS 13";

    // Missing hyphen should NOT match.
    let device =
        create_fake_device_info("guid", "DESKTOP123", OsType::Windows, manufacturer, model);
    assert_eq!("DESKTOP123", display_name(&device));

    // Prefix in the middle should NOT match.
    let device = create_fake_device_info(
        "guid",
        "MY-DESKTOP-123",
        OsType::Windows,
        manufacturer,
        model,
    );
    assert_eq!("MY-DESKTOP-123", display_name(&device));

    // Lowercase prefix should NOT match (case-sensitive).
    let device =
        create_fake_device_info("guid", "desktop-123", OsType::Windows, manufacturer, model);
    assert_eq!("desktop-123", display_name(&device));

    // Fits the pattern (up to 7 chars prefix, dash, 7+ chars suffix, all
    // uppercase alnum).
    let device = create_fake_device_info(
        "guid",
        "ABCDEFG-1234567",
        OsType::Windows,
        manufacturer,
        model,
    );
    assert_eq!("Dell Computer", display_name(&device));

    // Too long prefix (8 chars, total 15, suffix 6) -> should NOT match
    // (`hyphen_pos > 7`).
    let device = create_fake_device_info(
        "guid",
        "ABCDEFGH-123456",
        OsType::Windows,
        manufacturer,
        model,
    );
    assert_eq!("ABCDEFGH-123456", display_name(&device));

    // Too short suffix (6 chars, total 14) -> should NOT match (invalid length).
    let device = create_fake_device_info(
        "guid",
        "ABCDEFG-123456",
        OsType::Windows,
        manufacturer,
        model,
    );
    assert_eq!("ABCDEFG-123456", display_name(&device));

    // Total length too long (16 chars: 7 + 1 + 8) -> should NOT match (invalid
    // length).
    let device = create_fake_device_info(
        "guid",
        "ABCDEFG-12345678",
        OsType::Windows,
        manufacturer,
        model,
    );
    assert_eq!("ABCDEFG-12345678", display_name(&device));

    // Special characters in prefix (total 15: 5 prefix + 1 dash + 9 suffix) ->
    // should NOT match (invalid chars).
    let device = create_fake_device_info(
        "guid",
        "AB_CD-123456789",
        OsType::Windows,
        manufacturer,
        model,
    );
    assert_eq!("AB_CD-123456789", display_name(&device));
}

// Tests that a generic Windows auto-generated name (e.g. `"JOHN-R5U8O1I234"`)
// is correctly identified as low quality and simplified.
#[test]
fn get_device_display_name_windows_generic_autogenerated() {
    // `"JOHN-R5U8O1I234"` (15 chars) fits the pattern of auto-generated names.
    let device =
        create_fake_device_info("guid", "JOHN-R5U8O1I234", OsType::Windows, "Dell", "XPS 13");

    assert_eq!("Dell Computer", display_name(&device));
}

// Tests that Linux devices where `client_name` matches `model_name` fall back
// to the manufacturer and computer form factor.
#[test]
fn get_device_display_name_linux_signin_only() {
    let device =
        create_fake_device_info("guid", "30BDS0RA0G", OsType::Linux, "LENOVO", "30BDS0RA0G");

    assert_eq!("Lenovo Computer", display_name(&device));
}

// Tests that Linux devices with a custom hostname preserve `client_name` in
// `GetDeviceDisplayName()`.
#[test]
fn get_device_display_name_linux_fully_synced() {
    let device = create_fake_device_info(
        "guid",
        "bob.chromium.org",
        OsType::Linux,
        "LENOVO",
        "30BDS0RA0G",
    );

    assert_eq!("bob.chromium.org", display_name(&device));
}

// Tests that manufacturer names are title-cased across ASCII and Unicode inputs
// in `GetDeviceDisplayName()`.
#[test]
fn check_manufacturer_name_capitalization() {
    let device = create_fake_device_info("guid", "model", OsType::Windows, "foo bar", "model");
    assert_eq!("Foo Bar Computer", display_name(&device));

    let device = create_fake_device_info("guid", "model", OsType::Windows, "foo1bar", "model");
    assert_eq!("Foo1bar Computer", display_name(&device));

    let device = create_fake_device_info("guid", "model", OsType::Windows, "foo_bar-FOO", "model");
    assert_eq!("Foo_bar-Foo Computer", display_name(&device));

    let device = create_fake_device_info("guid", "model", OsType::Windows, "foo&bar foo", "model");
    assert_eq!("Foo&Bar Foo Computer", display_name(&device));

    // Non-ASCII manufacturer names without casing (e.g. Chinese) should be
    // returned as-is.
    let device = create_fake_device_info("guid", "model", OsType::Windows, "电子产品", "model");
    assert_eq!("电子产品 Computer", display_name(&device));

    // Non-ASCII manufacturer names with casing (e.g. Cyrillic) should be
    // capitalized.
    let device = create_fake_device_info("guid", "model", OsType::Windows, "иван", "model");
    assert_eq!("Иван Computer", display_name(&device));
}

const SAMSUNG_MANUFACTURER: &str = "Samsung";
const GALAXY_S22_ULTRA_MARKETING_NAME: &str = "Galaxy S22 Ultra";
const GALAXY_S22_ULTRA_MODEL: &str = "SM-S908U";

const GOOGLE_MANUFACTURER: &str = "Google";
const PIXEL_9_NAME: &str = "Pixel 9";

const APPLE_MANUFACTURER: &str = "Apple Inc.";
const IPHONE_13_MARKETING_NAME: &str = "iPhone 13";
const IPHONE_13_MODEL: &str = "iPhone14,5";

// Tests that if a server-determined marketing name is available, it is used as
// the display name, bypassing platform-specific fallback rules (such as
// Android's generic `"Manufacturer Phone"` fallback and iOS's model-prefix
// parsing).
#[test]
fn get_device_display_name_with_server_determined_name() {
    // Case 1: Android Phone where model differs from marketing name.
    let device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name(GALAXY_S22_ULTRA_MODEL)
        .manufacturer_name(SAMSUNG_MANUFACTURER)
        .model_name(GALAXY_S22_ULTRA_MODEL)
        .server_determined_model_name(GALAXY_S22_ULTRA_MARKETING_NAME)
        .build();
    assert_eq!(GALAXY_S22_ULTRA_MARKETING_NAME, display_name(&device));

    // Case 2: Android Phone where model is the same as marketing name.
    let device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid2")
        .client_name(PIXEL_9_NAME)
        .manufacturer_name(GOOGLE_MANUFACTURER)
        .model_name(PIXEL_9_NAME)
        .server_determined_model_name(PIXEL_9_NAME)
        .build();
    assert_eq!(PIXEL_9_NAME, display_name(&device));

    // Case 3: iOS Phone. Bypasses Apple prefix parsing.
    let device = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid3")
        .client_name("iPhone")
        .manufacturer_name(APPLE_MANUFACTURER)
        .model_name(IPHONE_13_MODEL)
        .server_determined_model_name(IPHONE_13_MARKETING_NAME)
        .build();
    assert_eq!(IPHONE_13_MARKETING_NAME, display_name(&device));
}

// Tests that server-determined marketing names always take precedence over
// user-defined custom names (high quality client names).
#[test]
fn get_device_display_name_server_determined_name_overrides_custom_name() {
    let device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("My Work Phone") // Custom high-quality name
        .manufacturer_name(SAMSUNG_MANUFACTURER)
        .model_name(GALAXY_S22_ULTRA_MODEL)
        .server_determined_model_name(GALAXY_S22_ULTRA_MARKETING_NAME)
        .build();

    assert_eq!(GALAXY_S22_ULTRA_MARKETING_NAME, display_name(&device));
}

// Tests that if the server-determined name is missing (`std::nullopt`),
// `GetDeviceDisplayName()` falls back to the standard naming logic.
#[test]
fn get_device_display_name_no_server_determined_name() {
    let device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name(GALAXY_S22_ULTRA_MODEL)
        .manufacturer_name(SAMSUNG_MANUFACTURER)
        .model_name(GALAXY_S22_ULTRA_MODEL)
        .build();

    assert_eq!("Samsung Phone", display_name(&device));
}

// Tests that if the server-determined name is empty, `GetDeviceDisplayName()`
// safely falls back to the standard naming logic.
#[test]
fn get_device_display_name_empty_server_determined_name() {
    let device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name(GALAXY_S22_ULTRA_MODEL)
        .manufacturer_name(SAMSUNG_MANUFACTURER)
        .model_name(GALAXY_S22_ULTRA_MODEL)
        .server_determined_model_name("")
        .build();

    assert_eq!("Samsung Phone", display_name(&device));
}

// Tests that `GetDeviceDisplayNames()` returns base display names without
// channel labels when `kSyncDisambiguateDeviceNamesWithChannel` is disabled.
#[test]
fn get_device_display_names_channel_disambiguation_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&SYNC_DISAMBIGUATE_DEVICE_NAMES_WITH_CHANNEL, false);

    let stable_device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary_device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid2")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    assert_eq!(
        vec!["Google Phone", "Google Phone"],
        display_names(&[&stable_device, &canary_device], None, &features)
    );
}

// Tests that unique devices return their base display names without any release
// channel labels, even if they are on a non-stable release channel.
#[test]
fn get_disambiguated_display_name_unique_devices_returns_base_name() {
    let phone = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();
    let laptop = TestDeviceBuilder::new(OsType::Mac)
        .guid("guid2")
        .client_name("")
        .manufacturer_name("Apple")
        .model_name("MacBook Pro")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();

    assert_eq!(
        "Google Phone",
        get_disambiguated_display_name(&phone, &[Some(&phone), Some(&laptop)], None)
    );
    assert_eq!(
        "MacBook Pro",
        get_disambiguated_display_name(&laptop, &[Some(&phone), Some(&laptop)], None)
    );
}

// Tests that devices sharing a base display name on different channels receive
// channel disambiguation labels.
#[test]
fn get_disambiguated_display_name_duplicate_base_name_different_channels() {
    let stable_device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary_device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid2")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let devices = [Some(&stable_device), Some(&canary_device)];
    // Stable channel devices omit the channel label, while non-stable channels
    // append their release channel name when disambiguating duplicates.
    assert_eq!(
        "Google Phone",
        get_disambiguated_display_name(&stable_device, &devices, None)
    );
    assert_eq!(
        "Google Phone (Canary)",
        get_disambiguated_display_name(&canary_device, &devices, None)
    );
}

// Tests that remote devices colliding with the active local device's display
// name return the base name when on the Stable channel, but receive a release
// channel label if on a non-stable channel.
#[test]
fn remote_collides_with_local_stable_device_returns_base_name_or_label() {
    let local_device = TestDeviceBuilder::new(OsType::Android)
        .guid("local_guid")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let remote_stable_device = TestDeviceBuilder::new(OsType::Android)
        .guid("remote_stable_guid")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let remote_canary_device = TestDeviceBuilder::new(OsType::Android)
        .guid("remote_canary_guid")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let devices = [Some(&remote_stable_device), Some(&remote_canary_device)];
    assert_eq!(
        "Google Phone",
        get_disambiguated_display_name(&remote_stable_device, &devices, Some(&local_device))
    );
    assert_eq!(
        "Google Phone (Canary)",
        get_disambiguated_display_name(&remote_canary_device, &devices, Some(&local_device))
    );
}

// Tests that a mix of non-stable channel duplicates and stable-channel
// duplicates correctly disambiguates non-stable channels while returning the
// base name for stable-channel duplicates.
#[test]
fn multiple_channels_and_profiles_disambiguates_correctly() {
    let stable_profile1 = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let stable_profile2 = TestDeviceBuilder::new(OsType::Android)
        .guid("guid2")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary_device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid3")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let devices = [
        Some(&stable_profile1),
        Some(&stable_profile2),
        Some(&canary_device),
    ];
    // Since the base name "Google Phone" has multiple occurrences across devices,
    // the Canary device receives its release channel label.
    assert_eq!(
        "Google Phone (Canary)",
        get_disambiguated_display_name(&canary_device, &devices, None)
    );
    // Stable channel devices omit the release channel label.
    assert_eq!(
        "Google Phone",
        get_disambiguated_display_name(&stable_profile1, &devices, None)
    );
    assert_eq!(
        "Google Phone",
        get_disambiguated_display_name(&stable_profile2, &devices, None)
    );
}

// Tests that devices with an empty or unrecognized user agent return clean
// display names without empty label parentheses.
#[test]
fn empty_user_agent_returns_base_name() {
    let device = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 6")
        .sync_user_agent("")
        .build();

    assert_eq!(
        "Google Phone",
        get_disambiguated_display_name(&device, &[Some(&device)], None)
    );
}

// Tests that colliding devices on a non-stable release channel receive
// the release channel label.
#[test]
fn colliding_non_stable_profiles_returns_channel_label() {
    let canary1 = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 7")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();
    let canary2 = TestDeviceBuilder::new(OsType::Android)
        .guid("guid2")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 7")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let devices = [Some(&canary1), Some(&canary2)];
    assert_eq!(
        "Google Phone (Canary)",
        get_disambiguated_display_name(&canary1, &devices, None)
    );
    assert_eq!(
        "Google Phone (Canary)",
        get_disambiguated_display_name(&canary2, &devices, None)
    );
}

// Tests that nullptr entries in the device list do not crash or corrupt counts.
#[test]
fn null_device_pointers_in_list_safely_ignored() {
    let phone = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 7")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();

    assert_eq!(
        "Google Phone",
        get_disambiguated_display_name(&phone, &[Some(&phone), None], None)
    );
}

// Tests that `GetDeviceDisplayNames()` resolves duplicate names across
// different release channels and preserves order.
#[test]
fn duplicate_devices_returns_disambiguated_names() {
    let stable1 = TestDeviceBuilder::new(OsType::Android)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 7")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let stable2 = TestDeviceBuilder::new(OsType::Android)
        .guid("guid2")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 7")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary = TestDeviceBuilder::new(OsType::Android)
        .guid("guid3")
        .client_name("")
        .manufacturer_name("Google")
        .model_name("Pixel 7")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let result = display_names(&[&stable1, &stable2, &canary], None, &enabled_features());

    assert_eq!(
        vec!["Google Phone", "Google Phone", "Google Phone (Canary)"],
        result
    );
}

// Tests that duplicate iOS devices with empty `model_name` fall back to
// `client_name` and are disambiguated by release channel.
#[test]
fn duplicate_ios_devices_with_empty_model_returns_disambiguated_names() {
    let stable = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid1")
        .client_name("iPhone")
        .manufacturer_name("Apple Inc.")
        .model_name("")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid2")
        .client_name("iPhone")
        .manufacturer_name("Apple Inc.")
        .model_name("")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let result = display_names(&[&stable, &canary], None, &enabled_features());

    assert_eq!(vec!["iPhone", "iPhone (Canary)"], result);
}

// Tests that an iOS device with an empty `model_name` falls back to
// `client_name` and collides with another iOS device whose `model_name` strips
// to the same display name, triggering channel disambiguation.
#[test]
fn duplicate_ios_devices_with_empty_and_populated_models_returns_disambiguated_names() {
    let stable = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid1")
        .client_name("iPhone")
        .manufacturer_name("Apple Inc.")
        .model_name("iPhone14,5")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid2")
        .client_name("iPhone")
        .manufacturer_name("Apple Inc.")
        .model_name("")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let result = display_names(&[&stable, &canary], None, &enabled_features());

    assert_eq!(vec!["iPhone", "iPhone (Canary)"], result);
}

// Tests that a local iOS device with an empty `model_name` falls back to
// `client_name` and still triggers channel disambiguation for a remote iOS
// device sharing that display name.
#[test]
fn local_ios_device_with_empty_model_disambiguates_remote_device() {
    let local_device = TestDeviceBuilder::new(OsType::Ios)
        .guid("local_guid")
        .client_name("iPhone")
        .manufacturer_name("Apple Inc.")
        .model_name("")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let remote_canary = TestDeviceBuilder::new(OsType::Ios)
        .guid("remote_guid")
        .client_name("iPhone")
        .manufacturer_name("Apple Inc.")
        .model_name("iPhone14,5")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let result = display_names(&[&remote_canary], Some(&local_device), &enabled_features());

    assert_eq!(vec!["iPhone (Canary)"], result);
}

// Tests that colliding empty display names are never formatted with a dangling
// release channel label such as `" (Canary)"`.
#[test]
fn duplicate_empty_display_names_does_not_append_channel_label() {
    let stable = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid1")
        .client_name("")
        .manufacturer_name("Apple Inc.")
        .model_name("")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid2")
        .client_name("")
        .manufacturer_name("Apple Inc.")
        .model_name("")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let result = display_names(&[&stable, &canary], None, &enabled_features());

    assert_eq!(vec!["", ""], result);
}

// Tests that colliding whitespace-only display names are never formatted with a
// dangling release channel label such as `" (Canary)"`.
#[test]
fn duplicate_whitespace_display_names_does_not_append_channel_label() {
    let stable = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid1")
        .client_name("   ")
        .manufacturer_name("Apple Inc.")
        .model_name("   ")
        .sync_user_agent("Mozilla/5.0 channel(stable)")
        .build();
    let canary = TestDeviceBuilder::new(OsType::Ios)
        .guid("guid2")
        .client_name("   ")
        .manufacturer_name("Apple Inc.")
        .model_name("   ")
        .sync_user_agent("Mozilla/5.0 channel(canary)")
        .build();

    let result = display_names(&[&stable, &canary], None, &enabled_features());

    assert_eq!(vec!["   ", "   "], result);
}
