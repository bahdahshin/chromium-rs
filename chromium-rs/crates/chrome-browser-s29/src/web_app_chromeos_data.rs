// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/web_app_chromeos_data.{h,cc}`.

use chromium_base::value::{Dict, Value};

/// `WebAppChromeOsData`: the ChromeOS settings of a web app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WebAppChromeOsData {
    /// By default an app is shown everywhere.
    pub show_in_launcher: bool,
    pub show_in_search_and_shelf: bool,
    pub show_in_management: bool,
    /// By default the app is not disabled. Disabling the app means having a
    /// blocked logo on top of the app icon, and the user can't launch the app.
    pub is_disabled: bool,
    /// True if the app was installed by the device OEM and should be shown
    /// in an OEM folder in the app launcher. This could also be stored as a
    /// Source on the WebApp, which would require refactoring
    /// PreinstalledWebAppManager to manage multiple Sources for a single app.
    pub oem_installed: bool,
    pub handles_file_open_intents: bool,
}

impl Default for WebAppChromeOsData {
    fn default() -> Self {
        let show_in_launcher = true;
        Self {
            show_in_launcher,
            show_in_search_and_shelf: true,
            show_in_management: true,
            is_disabled: false,
            oem_installed: false,
            handles_file_open_intents: show_in_launcher,
        }
    }
}

impl WebAppChromeOsData {
    /// `AsDebugValue()`: the fields as a dictionary.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        root.insert(
            "show_in_launcher".to_owned(),
            Value::Bool(self.show_in_launcher),
        );
        root.insert(
            "show_in_search_and_shelf".to_owned(),
            Value::Bool(self.show_in_search_and_shelf),
        );
        root.insert(
            "show_in_management".to_owned(),
            Value::Bool(self.show_in_management),
        );
        root.insert("is_disabled".to_owned(), Value::Bool(self.is_disabled));
        root.insert("oem_installed".to_owned(), Value::Bool(self.oem_installed));
        root.insert(
            "handles_file_open_intents".to_owned(),
            Value::Bool(self.handles_file_open_intents),
        );
        Value::Dict(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_show_the_app_everywhere() {
        let data = WebAppChromeOsData::default();
        assert!(data.show_in_launcher);
        assert!(data.show_in_search_and_shelf);
        assert!(data.show_in_management);
        assert!(!data.is_disabled);
        assert!(!data.oem_installed);
        assert!(data.handles_file_open_intents);
    }

    #[test]
    fn debug_value_has_every_field() {
        let data = WebAppChromeOsData {
            is_disabled: true,
            ..WebAppChromeOsData::default()
        };
        let Value::Dict(dict) = data.as_debug_value() else {
            panic!("the debug value is a dictionary");
        };
        assert_eq!(dict.len(), 6);
        assert_eq!(dict.get("is_disabled"), Some(&Value::Bool(true)));
        assert_eq!(dict.get("show_in_launcher"), Some(&Value::Bool(true)));
    }
}
