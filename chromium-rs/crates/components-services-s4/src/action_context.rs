// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/data_controls/core/browser/action_context.{h,cc}`.
//!
//! The C++ `component` field exists only on ChromeOS. Here it exists on every
//! platform, and `ActionDestination::empty` checks it. No caller on Linux sets
//! it, so on Linux it is always `Component::UnknownComponent`, and the result
//! is the same as the Linux branch of the C++ `empty`.

use components_enterprise_s1::data_controls_component::Component;
use url_s2::gurl::GURL;

/// `data_controls::ActionSource`: where the data of an action comes from.
#[derive(Clone, Debug, Default)]
pub struct ActionSource {
    pub url: GURL,
    pub incognito: bool,
    /// The source is the OS clipboard. The browser fields are then ignored.
    pub os_clipboard: bool,
    /// The source is a separate Chrome profile from the receiving one.
    pub other_profile: bool,
    /// The source is the integrated Gemini agent (Glic).
    pub gemini_in_chrome: bool,
    /// Byte size of the clipboard content or file transfer. `None` if unknown
    /// or if the action does not involve sized data.
    pub content_size: Option<i64>,
}

impl ActionSource {
    /// `ActionSource::empty`: true if all fields have their default values.
    pub fn empty(&self) -> bool {
        self.url.is_empty()
            && !self.incognito
            && !self.other_profile
            && !self.os_clipboard
            && !self.gemini_in_chrome
            && self.content_size.is_none()
    }
}

/// `data_controls::ActionDestination`: where the data of an action goes.
#[derive(Clone, Debug)]
pub struct ActionDestination {
    pub url: GURL,
    pub incognito: bool,
    /// The destination is the OS clipboard. The browser fields are then ignored.
    pub os_clipboard: bool,
    /// The destination is a separate Chrome profile from the providing one.
    pub other_profile: bool,
    /// The destination is the integrated Gemini agent (Glic).
    pub gemini_in_chrome: bool,
    /// The separate application of the destination (ChromeOS only in C++).
    pub component: Component,
}

impl Default for ActionDestination {
    fn default() -> Self {
        Self {
            url: GURL::default(),
            incognito: false,
            os_clipboard: false,
            other_profile: false,
            gemini_in_chrome: false,
            component: Component::UnknownComponent,
        }
    }
}

impl ActionDestination {
    /// `ActionDestination::empty`: true if all fields have their default values.
    /// The component is checked too, as in the ChromeOS branch of the C++.
    pub fn empty(&self) -> bool {
        self.url.is_empty()
            && !self.incognito
            && !self.other_profile
            && !self.os_clipboard
            && !self.gemini_in_chrome
            && self.component == Component::UnknownComponent
    }
}

/// `data_controls::ActionContext`.
#[derive(Clone, Debug, Default)]
pub struct ActionContext {
    pub source: ActionSource,
    pub destination: ActionDestination,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_source_and_destination_are_empty() {
        assert!(ActionSource::default().empty());
        assert!(ActionDestination::default().empty());
    }

    #[test]
    fn content_size_makes_source_not_empty() {
        let source = ActionSource {
            content_size: Some(0),
            ..Default::default()
        };
        assert!(!source.empty());
    }

    #[test]
    fn os_clipboard_makes_destination_not_empty() {
        let destination = ActionDestination {
            os_clipboard: true,
            ..Default::default()
        };
        assert!(!destination.empty());
    }
}
