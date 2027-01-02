// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/startup/startup_tab.{h,cc}`.

use url_s2::gurl::GURL;

/// `StartupTab::Type`, named `StartupTabType` because Rust has no nested
/// enums in a struct.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartupTabType {
    #[default]
    Normal,
    /// The tab is pinned.
    Pinned,
    /// The url is from the LAST_AND_URLS startup pref.
    FromLastAndUrlsStartupPref,
}

/// `StartupTab`: tab data at startup.
#[derive(Clone, Debug, Default)]
pub struct StartupTab {
    /// The url to load.
    pub url: GURL,
    /// `type` in C++.
    pub tab_type: StartupTabType,
    /// True if this tab was launched from an untrusted external custom
    /// protocol (e.g., google-chrome://) that was stripped on startup.
    pub is_untrusted_launch: bool,
}

impl StartupTab {
    /// `StartupTab(GURL url, Type type = Type::kNormal)`.
    pub fn new(url: GURL, tab_type: StartupTabType) -> Self {
        Self {
            url,
            tab_type,
            is_untrusted_launch: false,
        }
    }

    /// `StartupTab(GURL url, bool is_untrusted_launch)`. The type is `Normal`.
    pub fn with_untrusted_launch(url: GURL, is_untrusted_launch: bool) -> Self {
        Self {
            url,
            tab_type: StartupTabType::Normal,
            is_untrusted_launch,
        }
    }
}

/// `StartupTabs`.
pub type StartupTabs = Vec<StartupTab>;

/// `CommandLineTabsPresent`: whether the command line includes tabs to be
/// opened on startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CommandLineTabsPresent {
    Unknown = -1,
    No = 0,
    Yes = 1,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_normal_type() {
        let tab = StartupTab::new(GURL::default(), StartupTabType::Pinned);
        assert_eq!(tab.tab_type, StartupTabType::Pinned);
        assert!(!tab.is_untrusted_launch);
        let untrusted = StartupTab::with_untrusted_launch(GURL::default(), true);
        assert_eq!(untrusted.tab_type, StartupTabType::Normal);
        assert!(untrusted.is_untrusted_launch);
    }

    #[test]
    fn command_line_values_match_cpp() {
        assert_eq!(CommandLineTabsPresent::Unknown as i32, -1);
        assert_eq!(CommandLineTabsPresent::No as i32, 0);
        assert_eq!(CommandLineTabsPresent::Yes as i32, 1);
    }
}
