// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/oobe_screen.h` and `.cc`.

use std::cmp::Ordering;
use std::fmt;

/// `ash::OobeScreenPriority`: the priority of an OOBE screen. The highest
/// priority is at the top. A screen replaces the current one only if its
/// priority is higher or equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum OobeScreenPriority {
    ScreenDeviceDisabled = 1,
    ScreenReset,
    ScreenHardwareError,
    ScreenDeviceDeveloperModification,
    ScreenUpdateRequired,
    Default,
}

/// `ash::StaticOobeScreenId`: an identifier that is known at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StaticOobeScreenId {
    pub name: &'static str,
    pub external_api_prefix: Option<&'static str>,
}

impl StaticOobeScreenId {
    /// `AsId()`. The C++ is `return OobeScreenId(name);`, which uses the
    /// `std::string` constructor, so the external API prefix stays empty.
    pub fn as_id(&self) -> OobeScreenId {
        OobeScreenId::new(self.name)
    }
}

/// `ash::OobeScreenId`: identifies an OOBE screen. Comparisons use the name
/// only.
#[derive(Clone, Debug, Default)]
pub struct OobeScreenId {
    pub name: String,
    pub external_api_prefix: String,
}

impl OobeScreenId {
    /// `explicit OobeScreenId(const std::string& id)`.
    pub fn new(id: &str) -> Self {
        Self {
            name: id.to_string(),
            external_api_prefix: String::new(),
        }
    }
}

/// The C++ `OobeScreenId(const StaticOobeScreenId&)` is implicit.
impl From<StaticOobeScreenId> for OobeScreenId {
    fn from(id: StaticOobeScreenId) -> Self {
        Self {
            name: id.name.to_string(),
            external_api_prefix: id.external_api_prefix.unwrap_or("").to_string(),
        }
    }
}

impl PartialEq for OobeScreenId {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for OobeScreenId {}

impl PartialOrd for OobeScreenId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OobeScreenId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.name.cmp(&other.name)
    }
}

/// `operator<<(std::ostream&, const OobeScreenId&)`: the name.
impl fmt::Display for OobeScreenId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// `ash::ScreenSummary`.
#[derive(Clone, Debug)]
pub struct ScreenSummary {
    pub screen_id: StaticOobeScreenId,
    pub icon_id: String,
    pub title_id: String,
    pub subtitle_resource: Option<String>,
    pub is_synced: bool,
    pub is_revisitable: bool,
    pub is_completed: Option<bool>,
}

impl ScreenSummary {
    /// Creates a summary for `screen_id`. The C++ leaves the flags
    /// uninitialized; they are false here.
    pub fn new(screen_id: StaticOobeScreenId) -> Self {
        Self {
            screen_id,
            icon_id: String::new(),
            title_id: String::new(),
            subtitle_resource: None,
            is_synced: false,
            is_revisitable: false,
            is_completed: None,
        }
    }
}

/// `ash::OOBE_SCREEN_UNKNOWN`.
pub const OOBE_SCREEN_UNKNOWN: StaticOobeScreenId = StaticOobeScreenId {
    name: "unknown",
    external_api_prefix: None,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_compare_by_name_only() {
        let a = OobeScreenId {
            name: "a".to_string(),
            external_api_prefix: "x".to_string(),
        };
        let a_other_prefix = OobeScreenId::new("a");
        assert_eq!(a, a_other_prefix);
        assert!(OobeScreenId::new("a") < OobeScreenId::new("b"));
        assert_eq!(a.to_string(), "a");
    }

    #[test]
    fn static_id_converts_with_and_without_prefix() {
        let id = OOBE_SCREEN_UNKNOWN.as_id();
        assert_eq!(id.name, "unknown");
        assert_eq!(id.external_api_prefix, "");
        let prefixed = StaticOobeScreenId {
            name: "welcome",
            external_api_prefix: Some("welcome-api"),
        };
        assert_eq!(
            OobeScreenId::from(prefixed).external_api_prefix,
            "welcome-api"
        );
        // `AsId()` keeps only the name, as `OobeScreenId(name)` in C++ does.
        let as_id = prefixed.as_id();
        assert_eq!(as_id.name, "welcome");
        assert_eq!(as_id.external_api_prefix, "");
    }

    #[test]
    fn priorities_have_the_cpp_values() {
        assert_eq!(OobeScreenPriority::ScreenDeviceDisabled as i32, 1);
        assert_eq!(OobeScreenPriority::ScreenUpdateRequired as i32, 5);
        assert_eq!(OobeScreenPriority::Default as i32, 6);
    }
}
