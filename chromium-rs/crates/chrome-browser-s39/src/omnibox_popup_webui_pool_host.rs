// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/omnibox/omnibox_popup_webui_pool_host.h`.
//!
//! The header is an interface only. The WebUI contents, the content view and
//! the browser widget are associated types, since their classes belong to the
//! views and WebUI layers. `OmniboxPopupState` is from `chrome-browser-s19`.

use chrome_browser_s19::omnibox_popup_state_manager::OmniboxPopupState;

/// `OmniboxPopupWebUIPoolHost::kWebUIPopupMetricPrefix`.
pub const WEB_UI_POPUP_METRIC_PREFIX: &str = "Omnibox.Popup.WebUI";
/// `OmniboxPopupWebUIPoolHost::kAimPopupMetricPrefix`.
pub const AIM_POPUP_METRIC_PREFIX: &str = "Omnibox.Popup.Aim";
/// `OmniboxPopupWebUIPoolHost::kFullWebUIPopupMetricPrefix`.
pub const FULL_WEB_UI_POPUP_METRIC_PREFIX: &str = "Omnibox.Popup.FullWebUI";

/// `OmniboxPopupWebUIPoolHost`: a host of the WebUI popup, which a pool shares
/// between the browser windows of a profile.
pub trait OmniboxPopupWebUiPoolHost {
    /// `WebUIContentsWrapperT<OmniboxPopupUI>`.
    type WebUiContents;
    /// `OmniboxPopupWebUIBaseContent`.
    type Content;
    /// `views::Widget`.
    type Widget;

    /// `GetSharedPopupKind()`: the kind of popup that this host shares with the
    /// profile's other windows, or `None` if it keeps its own.
    fn get_shared_popup_kind(&self) -> OmniboxPopupState;

    /// `GetWebUIContent()`: the WebUI content view, or `None`.
    fn get_web_ui_content(&mut self) -> Option<&mut Self::Content>;

    /// `CanReleaseWebUIContents()`: whether the release functions may move the
    /// popup now. The pool may call this while the host is being destroyed, so
    /// it must not rely on overrides that are already gone.
    fn can_release_web_ui_contents(&mut self) -> bool;

    /// `ReleaseWebUIContents()`: releases the popup's contents, so that another
    /// window's host can adopt them.
    fn release_web_ui_contents(&mut self) -> Option<Box<Self::WebUiContents>>;

    /// `ReleaseWebUIContentsForClose()`: like `release_web_ui_contents`, but it
    /// does not notify the host's delegate. Used while the host is destroyed.
    fn release_web_ui_contents_for_close(&mut self) -> Option<Box<Self::WebUiContents>>;

    /// `AdoptWebUIContents(contents)`: creates this host's content around
    /// `contents`, which another window's host released.
    fn adopt_web_ui_contents(&mut self, contents: Box<Self::WebUiContents>) -> &mut Self::Content;

    /// `GetBrowserWidget()`: the browser window that hosts the popup, or `None`
    /// before the host is in one.
    fn get_browser_widget(&self) -> Option<&Self::Widget>;

    /// `GetPopupMetricPrefix()`: the prefix of the popup's histograms.
    fn get_popup_metric_prefix(&self) -> &'static str;
}
