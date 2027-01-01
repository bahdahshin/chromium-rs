// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/blocked_content/popup_navigation_delegate.h`.
//!
//! An interface. The frames, contents and window features belong to the
//! browser, so they are associated types.

use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use url_s2::gurl::GURL;

/// `blocked_content::PopupNavigationDelegate::NavigateResult`.
#[derive(Debug)]
pub struct NavigateResult<WebContents> {
    /// The contents that were navigated or inserted, or `None`.
    pub navigated_or_inserted_contents: Option<WebContents>,
    /// How the navigation was performed.
    pub disposition: WindowOpenDisposition,
}

/// `blocked_content::PopupNavigationDelegate`.
pub trait PopupNavigationDelegate {
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;
    /// `content::WebContents`, the handle that a navigation returns.
    type WebContents;
    /// `blink::mojom::WindowFeatures`.
    type WindowFeatures: ?Sized;

    /// `GetOpener()`: the frame that opened the popup, or `None`.
    fn get_opener(&mut self) -> Option<&mut Self::RenderFrameHost>;

    /// `GetOriginalUserGesture()`.
    fn get_original_user_gesture(&mut self) -> bool;

    /// `GetURL()`.
    fn get_url(&mut self) -> GURL;

    /// `NavigateWithGesture(window_features, updated_disposition)`.
    fn navigate_with_gesture(
        &mut self,
        window_features: &Self::WindowFeatures,
        updated_disposition: Option<WindowOpenDisposition>,
    ) -> NavigateResult<Self::WebContents>;

    /// `OnPopupBlocked(web_contents, total_popups_blocked_on_page)`.
    fn on_popup_blocked(
        &mut self,
        web_contents: &mut Self::WebContents,
        total_popups_blocked_on_page: i32,
    );
}
