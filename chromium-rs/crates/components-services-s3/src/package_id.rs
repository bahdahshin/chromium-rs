// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/package_id.h` and
//! `package_id.cc`.
//!
//! A package id is a package type and a platform-specific identifier, in the
//! canonical form `<package_type_name>:<identifier>`. The identifier is text
//! here: `from_string` takes a `&str`, so input that is not UTF-8 cannot reach
//! it.

use std::fmt;

use components_services_s2::app_types::PackageType;

const UNKNOWN_NAME: &str = "unknown";
const ARC_PLATFORM_NAME: &str = "android";
const BOREALIS_PLATFORM_NAME: &str = "steam";
const CHROME_APP_PLATFORM_NAME: &str = "chromeapp";
const GEFORCE_NOW_PLATFORM_NAME: &str = "gfn";
const SYSTEM_PLATFORM_NAME: &str = "system";
const WEB_PLATFORM_NAME: &str = "web";
const WEB_SHORTCUT_PLATFORM_NAME: &str = "website";

/// `PlatformNameToPackageType`: `Unknown` for a name that is not known.
fn platform_name_to_package_type(platform_name: &str) -> PackageType {
    match platform_name {
        ARC_PLATFORM_NAME => PackageType::Arc,
        BOREALIS_PLATFORM_NAME => PackageType::Borealis,
        CHROME_APP_PLATFORM_NAME => PackageType::ChromeApp,
        GEFORCE_NOW_PLATFORM_NAME => PackageType::GeForceNow,
        SYSTEM_PLATFORM_NAME => PackageType::System,
        WEB_PLATFORM_NAME => PackageType::Web,
        WEB_SHORTCUT_PLATFORM_NAME => PackageType::Website,
        _ => PackageType::Unknown,
    }
}

/// `PackageTypeToPlatformName`.
fn package_type_to_platform_name(package_type: PackageType) -> &'static str {
    match package_type {
        PackageType::Unknown => UNKNOWN_NAME,
        PackageType::Arc => ARC_PLATFORM_NAME,
        PackageType::Borealis => BOREALIS_PLATFORM_NAME,
        PackageType::ChromeApp => CHROME_APP_PLATFORM_NAME,
        PackageType::GeForceNow => GEFORCE_NOW_PLATFORM_NAME,
        PackageType::System => SYSTEM_PLATFORM_NAME,
        PackageType::Web => WEB_PLATFORM_NAME,
        PackageType::Website => WEB_SHORTCUT_PLATFORM_NAME,
    }
}

/// An identifier for an installable app package. Package ids are stable and
/// unique across app platforms.
///
/// | PackageType | Type name   | Example package id string      |
/// |-------------|-------------|--------------------------------|
/// | Arc         | "android"   | "android:com.foo.bar"          |
/// | Borealis    | "steam"     | "steam:123456"                 |
/// | ChromeApp   | "chromeapp" | "chromeapp:mmfbcljfglbok"      |
/// | GeForceNow  | "gfn"       | "gfn:123456"                   |
/// | System      | "system"    | "system:file_manager"          |
/// | Web         | "web"       | "web:https://app.com/id"       |
/// | Website     | "website"   | "website:https://app.co/"      |
///
/// The derived ordering compares the type first, then the identifier, as the
/// C++ defaulted `<=>` does.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackageId {
    package_type: PackageType,
    identifier: String,
}

impl PackageId {
    /// Creates a package id from a supported `package_type` and a non-empty
    /// `identifier`.
    pub fn new(package_type: PackageType, identifier: &str) -> Self {
        debug_assert!(!identifier.is_empty());
        Self {
            package_type,
            identifier: identifier.to_owned(),
        }
    }

    /// Parses a package id in the canonical form. Returns `None` if it cannot
    /// be parsed. Never returns an unknown package id.
    pub fn from_string(package_id_string: &str) -> Option<PackageId> {
        let (platform_name, identifier) = package_id_string.split_once(':')?;
        if identifier.is_empty() {
            return None;
        }
        let package_type = platform_name_to_package_type(platform_name);
        if package_type == PackageType::Unknown {
            return None;
        }
        Some(PackageId::new(package_type, identifier))
    }

    /// The package type. `PackageType::Unknown` for an unknown package.
    pub fn package_type(&self) -> PackageType {
        self.package_type
    }

    /// The platform-specific identifier. Never empty.
    pub fn identifier(&self) -> &str {
        &self.identifier
    }
}

impl Default for PackageId {
    /// `PackageId()`: an unknown package.
    fn default() -> Self {
        Self::new(PackageType::Unknown, UNKNOWN_NAME)
    }
}

/// `PackageId::ToString()` and `operator<<`: the canonical form.
impl fmt::Display for PackageId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "{}:{}",
            package_type_to_platform_name(self.package_type),
            self.identifier
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_string_valid_web() {
        let id = PackageId::from_string("web:https://www.app.com/");
        assert!(id
            .as_ref()
            .is_some_and(|id| id.package_type() == PackageType::Web));
        assert_eq!(
            id.map(|id| id.identifier().to_owned()).as_deref(),
            Some("https://www.app.com/")
        );
    }

    #[test]
    fn from_string_valid_android() {
        let id = PackageId::from_string("android:com.google.android.apps.photos");
        assert!(id
            .as_ref()
            .is_some_and(|id| id.package_type() == PackageType::Arc));
        assert_eq!(
            id.map(|id| id.identifier().to_owned()).as_deref(),
            Some("com.google.android.apps.photos")
        );
    }

    #[test]
    fn from_string_valid_chrome_app() {
        let id = PackageId::from_string("chromeapp:mmfbcljfglbokpmkimbfghdkjmjhdgbg");
        assert!(id
            .as_ref()
            .is_some_and(|id| id.package_type() == PackageType::ChromeApp));
        assert_eq!(
            id.map(|id| id.identifier().to_owned()).as_deref(),
            Some("mmfbcljfglbokpmkimbfghdkjmjhdgbg")
        );
    }

    #[test]
    fn from_string_valid_website() {
        let id = PackageId::from_string("website:https://www.example.com/");
        assert!(id
            .as_ref()
            .is_some_and(|id| id.package_type() == PackageType::Website));
        assert_eq!(
            id.map(|id| id.identifier().to_owned()).as_deref(),
            Some("https://www.example.com/")
        );
    }

    #[test]
    fn from_string_invalid_format() {
        assert!(PackageId::from_string("foobar").is_none());
        assert!(PackageId::from_string("web:").is_none());
        assert!(PackageId::from_string("").is_none());
        assert!(PackageId::from_string(":").is_none());
    }

    #[test]
    fn from_string_invalid_type() {
        assert!(PackageId::from_string("coolplatform:myapp").is_none());
    }

    #[test]
    fn from_string_unknown_type() {
        assert!(PackageId::from_string("unknown:foo").is_none());
    }

    #[test]
    fn from_string_keeps_colons_in_identifier() {
        let id = PackageId::from_string("web:https://a.com:8080/");
        assert_eq!(
            id.map(|id| id.to_string()).as_deref(),
            Some("web:https://a.com:8080/")
        );
    }

    #[test]
    fn to_string_web() {
        let id = PackageId::new(PackageType::Web, "https://www.app.com/");
        assert_eq!(id.to_string(), "web:https://www.app.com/");
    }

    #[test]
    fn to_string_android() {
        let id = PackageId::new(PackageType::Arc, "com.google.android.apps.photos");
        assert_eq!(id.to_string(), "android:com.google.android.apps.photos");
    }

    #[test]
    fn to_string_chrome_app() {
        let id = PackageId::new(PackageType::ChromeApp, "mmfbcljfglbokpmkimbfghdkjmjhdgbg");
        assert_eq!(id.to_string(), "chromeapp:mmfbcljfglbokpmkimbfghdkjmjhdgbg");
    }

    #[test]
    fn to_string_website() {
        let id = PackageId::new(PackageType::Website, "https://www.example.com/");
        assert_eq!(id.to_string(), "website:https://www.example.com/");
    }

    #[test]
    fn to_string_unknown() {
        let id = PackageId::new(PackageType::Unknown, "someapp");
        assert_eq!(id.to_string(), "unknown:someapp");
    }

    #[test]
    fn default_is_unknown_and_does_not_round_trip() {
        let id = PackageId::default();
        assert_eq!(id.package_type(), PackageType::Unknown);
        assert_eq!(id.to_string(), "unknown:unknown");
        assert!(PackageId::from_string(&id.to_string()).is_none());
    }

    #[test]
    fn ordering_compares_type_then_identifier() {
        let a = PackageId::new(PackageType::Arc, "z");
        let w = PackageId::new(PackageType::Web, "a");
        assert!(a < w);
        assert!(PackageId::new(PackageType::Web, "a") < PackageId::new(PackageType::Web, "b"));
    }
}
