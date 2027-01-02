// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/router/discovery/dial/parsed_dial_app_info.{h,cc}`.

use std::collections::BTreeMap;

/// `DialAppState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialAppState {
    #[default]
    Unknown = 0,
    /// The application is installed and either starting or running.
    Running,
    /// The application is installed and not running.
    Stopped,
}

/// `DialAppStateToString`.
pub fn dial_app_state_to_string(app_state: DialAppState) -> &'static str {
    match app_state {
        DialAppState::Unknown => "unknown",
        DialAppState::Running => "running",
        DialAppState::Stopped => "stopped",
    }
}

/// `ParsedDialAppInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDialAppInfo {
    /// Identifies the DIAL protocol version associated with the response.
    pub dial_version: String,
    /// The application name. Mandatory.
    pub name: String,
    /// Whether the DELETE operation is supported to stop a running application.
    pub allow_stop: bool,
    /// The reported state of the application.
    pub state: DialAppState,
    /// If the application's state is RUNNING, the resource name for the running
    /// application.
    pub href: String,
    /// Application-specific data, keyed by XML tag name.
    pub extra_data: BTreeMap<String, String>,
}

impl Default for ParsedDialAppInfo {
    fn default() -> Self {
        Self {
            dial_version: String::new(),
            name: String::new(),
            allow_stop: true,
            state: DialAppState::Unknown,
            href: String::new(),
            extra_data: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_strings() {
        assert_eq!(dial_app_state_to_string(DialAppState::Unknown), "unknown");
        assert_eq!(dial_app_state_to_string(DialAppState::Running), "running");
        assert_eq!(dial_app_state_to_string(DialAppState::Stopped), "stopped");
    }

    #[test]
    fn default_allows_stop() {
        let info = ParsedDialAppInfo::default();
        assert!(info.allow_stop);
        assert_eq!(info.state, DialAppState::Unknown);
        assert!(info.extra_data.is_empty());
    }
}
