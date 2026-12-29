// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/cookie_access_delegate_impl.{h,cc}`.
//!
//! `CookieAccessDelegateImpl` answers the cookie store's questions about
//! SameSite and secure cookies from the `CookieSettings` of the cookie manager.
//!
//! Differences from the C++:
//! - The C++ `IsUrlPotentiallyTrustworthy` reads the global secure origin
//!   allowlist. The URL parser and the suffix list it needs are given by the
//!   caller as `D: TrustworthyDeps`, so the struct is generic over `D`.
//! - The C++ `raw_ptr` to the `CookieSettings` is an `Option<&CookieSettings>`.
//!   The C++ constructor DCHECKs that `USE_CONTENT_SETTINGS` has settings. Here
//!   that is an `assert!`, which panics.
//! - The C++ `GetAccessSemantics` switch has no default. The `None` branch of
//!   the settings lookup in the `USE_CONTENT_SETTINGS` case is unreachable,
//!   since the constructor checks it.

use chromium_mojom::services::network::public::mojom::cookie_manager::CookieAccessDelegateType;
use net_base_s6::is_potentially_trustworthy::{is_url_potentially_trustworthy, TrustworthyDeps};
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_constants::{CookieAccessSemantics, CookieScopeSemantics};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_disk_cache_s2::cookie_access_delegate::CookieAccessDelegate;
use services_network_s8::cookie_settings::CookieSettings;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `network::CookieAccessDelegateImpl`.
pub struct CookieAccessDelegateImpl<'a, D: TrustworthyDeps> {
    ty: CookieAccessDelegateType,
    cookie_settings: Option<&'a CookieSettings>,
    deps: D,
}

impl<'a, D: TrustworthyDeps> CookieAccessDelegateImpl<'a, D> {
    /// The C++ constructor. `cookie_settings` must be set for
    /// `USE_CONTENT_SETTINGS`, and it must outlive the delegate.
    ///
    /// # Panics
    ///
    /// Panics if `ty` is `USE_CONTENT_SETTINGS` and `cookie_settings` is `None`,
    /// as the C++ DCHECK says it must not be.
    pub fn new(
        ty: CookieAccessDelegateType,
        cookie_settings: Option<&'a CookieSettings>,
        deps: D,
    ) -> Self {
        if ty == CookieAccessDelegateType::USE_CONTENT_SETTINGS {
            assert!(
                cookie_settings.is_some(),
                "USE_CONTENT_SETTINGS needs cookie settings"
            );
        }
        Self {
            ty,
            cookie_settings,
            deps,
        }
    }
}

impl<D: TrustworthyDeps> CookieAccessDelegate for CookieAccessDelegateImpl<'_, D> {
    fn should_treat_url_as_trustworthy(&self, url: &GURL) -> bool {
        is_url_potentially_trustworthy(&self.deps, url)
    }

    fn get_access_semantics(&self, cookie: &CanonicalCookie) -> CookieAccessSemantics {
        match self.ty {
            CookieAccessDelegateType::ALWAYS_LEGACY => CookieAccessSemantics::Legacy,
            CookieAccessDelegateType::ALWAYS_NONLEGACY => CookieAccessSemantics::Nonlegacy,
            CookieAccessDelegateType::USE_CONTENT_SETTINGS => match self.cookie_settings {
                Some(settings) => settings.get_cookie_access_semantics_for_domain(cookie.domain()),
                // The constructor makes sure that there are settings here.
                None => CookieAccessSemantics::Unknown,
            },
        }
    }

    fn get_scope_semantics(&self, domain: &str) -> CookieScopeSemantics {
        match self.cookie_settings {
            None => CookieScopeSemantics::Unknown,
            Some(settings) => settings.get_cookie_scope_semantics_for_domain(domain),
        }
    }

    fn should_ignore_same_site_restrictions(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_level_origin: &Origin,
    ) -> bool {
        match self.cookie_settings {
            Some(settings) => settings.should_ignore_same_site_restrictions(
                url,
                site_for_cookies,
                top_level_origin,
            ),
            None => false,
        }
    }
}
