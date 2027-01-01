// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/activity.h` and `activity.cc`: the kinds of
//! activity that keep an extension alive, and the constants for their extra
//! data.

/// `Activity::Type`: what kind of activity is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActivityType {
    /// The activity is for accessibility. The extra data is an empty string.
    Accessibility,
    /// The activity is an Extensions API function call. The extra data is the
    /// function name.
    ApiFunction,
    /// The activity is for the Developer Tools client. The extra data is an
    /// empty string.
    DevTools,
    /// The activity is an event. The extra data is the event name.
    Event,
    /// The activity is meant to keep the background page alive during an IPC
    /// call or during page creation. Use the constants [`Activity::IPC`] or
    /// [`Activity::CREATE_PAGE`].
    LifecycleManagement,
    /// The activity is related to the media manager. Use the constant
    /// [`Activity::PICTURE_IN_PICTURE`].
    Media,
    /// The activity is a message. The extra data is the port ID.
    Message,
    /// The activity is a message port opening. The extra data is the port ID.
    MessagePort,
    /// The activity is meant to keep the background page alive while a modal
    /// dialog box is visible. The extra data is the URL of the calling page.
    ModalDialog,
    /// The activity is a Mojo API function call. The extra data is an empty
    /// string.
    Mojo,
    /// The activity is a network request. The extra data is the request ID.
    Network,
    /// The activity is a Pepper API function call. The extra data is an empty
    /// string.
    PepperApi,
    /// The activity is internal ProcessManager bookkeeping. The extra data is
    /// one of [`Activity::CANCEL_SUSPEND`] or [`Activity::RENDER_FRAME`].
    ProcessManager,
    /// The activity is an attached debugger session (the chrome.debugger API).
    /// This is distinct from `DevTools`, which indicates the user is debugging
    /// the extension.
    Debugger,
}

impl ActivityType {
    /// `Activity::ToString(Type)`: the name of the activity type.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accessibility => "ACCESSIBILITY",
            Self::ApiFunction => "API_FUNCTION",
            Self::DevTools => "DEV_TOOLS",
            Self::Event => "EVENT",
            Self::LifecycleManagement => "LIFECYCLE_MANAGEMENT",
            Self::Media => "MEDIA",
            Self::Message => "MESSAGE",
            Self::MessagePort => "MESSAGE_PORT",
            Self::ModalDialog => "MODAL_DIALOG",
            Self::Mojo => "MOJO",
            Self::Network => "NETWORK",
            Self::PepperApi => "PEPPER_API",
            Self::ProcessManager => "PROCESS_MANAGER",
            Self::Debugger => "DEBUGGER",
        }
    }
}

/// `struct Activity`: holds the constants for the extra data of activities.
pub struct Activity;

impl Activity {
    pub const CANCEL_SUSPEND: &'static str = "cancel-suspend";
    pub const CREATE_PAGE: &'static str = "create-page";
    pub const IPC: &'static str = "IPC";
    pub const PICTURE_IN_PICTURE: &'static str = "picture-in-picture";
    pub const RENDER_FRAME: &'static str = "render-frame";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_names() {
        assert_eq!(ActivityType::Accessibility.as_str(), "ACCESSIBILITY");
        assert_eq!(ActivityType::PepperApi.as_str(), "PEPPER_API");
        assert_eq!(ActivityType::Debugger.as_str(), "DEBUGGER");
        assert_eq!(ActivityType::ProcessManager.as_str(), "PROCESS_MANAGER");
    }

    #[test]
    fn extra_data_constants() {
        assert_eq!(Activity::CANCEL_SUSPEND, "cancel-suspend");
        assert_eq!(Activity::CREATE_PAGE, "create-page");
        assert_eq!(Activity::IPC, "IPC");
        assert_eq!(Activity::PICTURE_IN_PICTURE, "picture-in-picture");
        assert_eq!(Activity::RENDER_FRAME, "render-frame");
    }
}
