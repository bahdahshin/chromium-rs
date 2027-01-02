// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the declarations of `chrome/browser/glic/host/guest_util_internal.h`.
//!
//! The header has no `.cc` in the slice. Its functions take `content::` and
//! `Profile` objects, and their bodies are in other files. So the functions
//! are the trait [`GuestUtilInternal`], which the caller implements, with the
//! object types as associated types. The data that the header declares is
//! ported here: [`BlockedGuestNavigation`], and [`GuestPageType`], which is the
//! part of `glic_webui.mojom` that the header uses.

use chrome_browser_s5::glic_enums::{BlockedGoogleDomain, ClientLoadErrorReason};
use chromium_base::observers::Subscription;
use url_s2::gurl::GURL;

/// `mojom::GuestPageType` of `glic_webui.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestPageType {
    Regular = 0,
    Login = 1,
    GuestError = 2,
    /// The navigation committed a network error page other than
    /// `net::ERR_INTERNET_DISCONNECTED`.
    LoadError = 3,
    DisabledByAdmin = 4,
    SecurityInterstitial = 5,
    /// The navigation was cancelled because its origin is not an allowed guest
    /// origin.
    OriginBlocked = 6,
    /// The navigation committed an error page with
    /// `net::ERR_INTERNET_DISCONNECTED`.
    Offline = 7,
    /// The navigation committed an HTTP 4xx response.
    HttpClientError = 8,
    /// The navigation committed an HTTP 5xx response.
    HttpServerError = 9,
    /// The navigation was cancelled before commit because it requires
    /// interactive sign-in in a browser tab.
    SignInRequired = 10,
}

/// `BlockedGuestNavigation`: the page type of a blocked guest navigation, and
/// the URL that goes with it. The URL is the last paired Workforce Auth Portal
/// URL for `SignInRequired`, the blocked navigation's URL for `OriginBlocked`,
/// and empty otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockedGuestNavigation {
    pub page_type: GuestPageType,
    pub blocked_url: GURL,
}

/// The functions of `guest_util_internal.h`, whose bodies are in other files.
pub trait GuestUtilInternal {
    /// `content::NavigationHandle`.
    type NavigationHandle: ?Sized;
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;
    /// `Profile`.
    type Profile: ?Sized;

    /// `GetLastWorkforceAuthPortalUrl`: the last paired Workforce Auth Portal
    /// URL in the redirect chain of the navigation, or an empty URL if the
    /// navigation has not visited the paired portal.
    fn get_last_workforce_auth_portal_url(
        &self,
        navigation_handle: &mut Self::NavigationHandle,
    ) -> GURL;

    /// `ClassifyBlockedGuestNavigation`: classifies a guest navigation that is
    /// blocked before commit.
    fn classify_blocked_guest_navigation(
        &self,
        navigation_handle: &mut Self::NavigationHandle,
    ) -> BlockedGuestNavigation;

    /// `GetGuestOriginBlockedReason`: the reason for a navigation to
    /// `blocked_url` that was cancelled as `GuestPageType::OriginBlocked`.
    fn get_guest_origin_blocked_reason(
        &self,
        blocked_url: &GURL,
        browser_context: &Self::BrowserContext,
    ) -> ClientLoadErrorReason;

    /// `ClassifyBlockedGoogleDomain`: the coarse bucket of a blocked
    /// Google-associated URL, for telemetry.
    fn classify_blocked_google_domain(&self, blocked_url: &GURL) -> BlockedGoogleDomain;

    /// `RegisterGlicSignInCompletedCallback`: runs `on_geic_sign_in_completed`
    /// whenever profile-wide GEiC sign-in completes with a resolved `csesidx`.
    /// The callback runs until the subscription is dropped.
    fn register_glic_sign_in_completed_callback(
        &self,
        profile: &Self::Profile,
        on_geic_sign_in_completed: Box<dyn Fn()>,
    ) -> Subscription;

    /// `StartGlicSignIn`: starts the interactive sign-in flow when the user
    /// clicks "Sign in" on the Glic overlay.
    fn start_glic_sign_in(
        &self,
        profile: &Self::Profile,
        contents: &Self::WebContents,
        on_geic_sign_in_completed: Box<dyn FnOnce()>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_type_values_match_the_mojom_enum() {
        assert_eq!(GuestPageType::Regular as i32, 0);
        assert_eq!(GuestPageType::OriginBlocked as i32, 6);
        assert_eq!(GuestPageType::Offline as i32, 7);
        assert_eq!(GuestPageType::SignInRequired as i32, 10);
    }

    #[test]
    fn blocked_navigation_keeps_its_url() {
        let blocked = BlockedGuestNavigation {
            page_type: GuestPageType::OriginBlocked,
            blocked_url: GURL::default(),
        };
        assert_eq!(blocked.clone(), blocked);
        assert!(blocked.blocked_url.is_empty());
    }
}
