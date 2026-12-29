// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_base.h` and `cookie_base.cc`: the parts of a cookie that
//! decide whether it is sent or may be set.
//!
//! The C++ class has virtual methods that `CanonicalCookie` overrides. Here
//! they are the trait `CookieBaseOps`: `CookieBase` implements it with the C++
//! defaults, and `CanonicalCookie` implements it with its own overrides. The
//! global state of C++ (feature flags and the clock) is passed in a
//! `CookieEnv`.

use chromium_base::time::{Time, TimeDelta};
use net_base_s3::features::COOKIE_REQUIRE_COMPLIANT_HOST;
use net_cookies_s2::cookie_access_params::CookieAccessParams;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    CookieAccessScheme, CookieAccessSemantics, CookieEffectiveSameSite, CookieSameSite,
    CookieScopeSemantics, CookieSourceScheme,
};
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, WarningReason,
};
use net_cookies_s2::cookie_options::{
    ContextDowngradeType, ContextType, CookieOptions, SameSiteCookieContext,
};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::cookie_util::{self, CookieEnv};
use crate::ref_unique_cookie_key::RefUniqueCookieKey;
use crate::unique_cookie_key::UniqueCookieKey;

/// `url::PORT_UNSPECIFIED`.
const PORT_UNSPECIFIED: i32 = -1;
/// `url::PORT_INVALID`.
const PORT_INVALID: i32 = -2;

/// The data of `net::CookieBase`. The fields are the C++ members.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CookieBase {
    name: String,
    domain: String,
    path: String,
    creation_date: Time,
    secure: bool,
    httponly: bool,
    same_site: CookieSameSite,
    // `None` for cookies not set with the Partitioned attribute or without a
    // nonce. See the C++ comments on `partition_key_`.
    partition_key: Option<CookiePartitionKey>,
    source_scheme: CookieSourceScheme,
    // Can be [0,65535], PORT_UNSPECIFIED, or PORT_INVALID.
    source_port: i32,
}

impl Default for CookieBase {
    fn default() -> Self {
        Self {
            name: String::new(),
            domain: String::new(),
            path: String::new(),
            creation_date: Time::default(),
            secure: false,
            httponly: false,
            same_site: CookieSameSite::NoRestriction,
            partition_key: None,
            source_scheme: CookieSourceScheme::Unset,
            source_port: PORT_UNSPECIFIED,
        }
    }
}

impl CookieBase {
    /// `CookieBase(name, domain, path, creation, secure, httponly, same_site,
    /// partition_key, source_scheme, source_port)`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: String,
        domain: String,
        path: String,
        creation: Time,
        secure: bool,
        httponly: bool,
        same_site: CookieSameSite,
        partition_key: Option<CookiePartitionKey>,
        source_scheme: CookieSourceScheme,
        source_port: i32,
    ) -> Self {
        Self {
            name,
            domain,
            path,
            creation_date: creation,
            secure,
            httponly,
            same_site,
            partition_key,
            source_scheme,
            source_port,
        }
    }

    /// `Name()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `Domain()`. A leading dot marks a domain cookie.
    pub fn domain(&self) -> &str {
        &self.domain
    }

    /// `Path()`.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// `CreationDate()`.
    pub fn creation_date(&self) -> Time {
        self.creation_date
    }

    /// `SetCreationDate()`.
    pub fn set_creation_date(&mut self, date: Time) {
        self.creation_date = date;
    }

    /// `SecureAttribute()`.
    pub fn secure_attribute(&self) -> bool {
        self.secure
    }

    /// `IsHttpOnly()`.
    pub fn is_http_only(&self) -> bool {
        self.httponly
    }

    /// `SameSite()`.
    pub fn same_site(&self) -> CookieSameSite {
        self.same_site
    }

    /// `IsPartitioned()`.
    pub fn is_partitioned(&self) -> bool {
        self.partition_key.is_some()
    }

    /// `PartitionKey()`.
    pub fn partition_key(&self) -> Option<&CookiePartitionKey> {
        self.partition_key.as_ref()
    }

    /// `SourceScheme()`.
    pub fn source_scheme(&self) -> CookieSourceScheme {
        self.source_scheme
    }

    /// `SetSourceScheme()`.
    pub fn set_source_scheme(&mut self, source_scheme: CookieSourceScheme) {
        self.source_scheme = source_scheme;
    }

    /// `SourcePort()`.
    pub fn source_port(&self) -> i32 {
        self.source_port
    }

    /// `SetSourcePort()`. Out of range ports become `PORT_INVALID`.
    pub fn set_source_port(&mut self, port: i32) {
        self.source_port = Self::validate_and_adjust_source_port(port);
    }

    /// `IsDomainCookie()`.
    pub fn is_domain_cookie(&self) -> bool {
        self.domain.starts_with('.')
    }

    /// `IsHostCookie()`.
    pub fn is_host_cookie(&self) -> bool {
        !self.is_domain_cookie()
    }

    /// `IsOnPath()`.
    pub fn is_on_path(&self, url_path: &str) -> bool {
        cookie_util::is_on_path(&self.path, url_path)
    }

    /// `IsDomainMatch()`.
    pub fn is_domain_match(&self, host: &str) -> bool {
        cookie_util::is_domain_match(&self.domain, host)
    }

    /// `DomainWithoutDot()`.
    pub fn domain_without_dot(&self) -> String {
        cookie_util::cookie_domain_as_host(&self.domain)
    }

    /// `IsSecure()`: `Secure`, or a secure source scheme when scheme-bound
    /// cookies are enabled.
    pub fn is_secure<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>) -> bool {
        self.secure_attribute()
            || (cookie_util::is_scheme_bound_cookies_enabled(env.features)
                && self.source_scheme == CookieSourceScheme::Secure)
    }

    /// `StrictlyUniqueKey()`: always includes the source scheme and port.
    pub fn strictly_unique_key(&self) -> UniqueCookieKey {
        UniqueCookieKey::strict(
            self.partition_key.clone(),
            self.name.clone(),
            self.domain.clone(),
            self.path.clone(),
            self.source_scheme,
            self.source_port,
        )
    }

    /// `UniqueKey()`. The source scheme and the port depend on their features.
    pub fn unique_key<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>) -> UniqueCookieKey {
        let source_scheme = cookie_util::is_scheme_bound_cookies_enabled(env.features)
            .then_some(self.source_scheme);
        if self.is_domain_cookie() {
            return UniqueCookieKey::domain_key(
                self.partition_key.clone(),
                self.name.clone(),
                self.domain.clone(),
                self.path.clone(),
                source_scheme,
            );
        }
        let source_port =
            cookie_util::is_port_bound_cookies_enabled(env.features).then_some(self.source_port);
        UniqueCookieKey::host(
            self.partition_key.clone(),
            self.name.clone(),
            self.domain.clone(),
            self.path.clone(),
            source_scheme,
            source_port,
        )
    }

    /// `RefUniqueKey()`. The key borrows from this cookie.
    pub fn ref_unique_key<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
    ) -> RefUniqueCookieKey<'_> {
        let source_scheme = cookie_util::is_scheme_bound_cookies_enabled(env.features)
            .then_some(self.source_scheme);
        if self.is_domain_cookie() {
            return RefUniqueCookieKey::domain_key(
                self.partition_key.as_ref(),
                &self.name,
                &self.domain,
                &self.path,
                source_scheme,
            );
        }
        let source_port =
            cookie_util::is_port_bound_cookies_enabled(env.features).then_some(self.source_port);
        RefUniqueCookieKey::host(
            self.partition_key.as_ref(),
            &self.name,
            &self.domain,
            &self.path,
            source_scheme,
            source_port,
        )
    }

    /// `LegacyUniqueKey()`: no source scheme and no source port.
    pub fn legacy_unique_key(&self) -> UniqueCookieKey {
        UniqueCookieKey::legacy(
            self.partition_key.clone(),
            self.name.clone(),
            self.domain.clone(),
            self.path.clone(),
        )
    }

    /// `ValidateAndAdjustSourcePort()`.
    pub fn validate_and_adjust_source_port(port: i32) -> i32 {
        // 0 would be really weird as it has a special meaning, but it is still
        // a valid TCP/IP port, so it is accepted.
        if (0..=65535).contains(&port) || port == PORT_UNSPECIFIED {
            port
        } else {
            PORT_INVALID
        }
    }

    /// `IsRecentlyCreated()`: created at most `age_threshold` before `now`.
    pub fn is_recently_created(&self, now: Time, age_threshold: TimeDelta) -> bool {
        (now - self.creation_date) <= age_threshold
    }

    /// `IsFirstPartyPartitioned()`: partitioned, without a nonce, and the
    /// partition's site is the site of the cookie's domain.
    pub fn is_first_party_partitioned<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>) -> bool {
        let Some(partition_key) = self.partition_key.as_ref() else {
            return false;
        };
        if partition_key.nonce().is_some() {
            return false;
        }
        let url = GURL::from_bytes(
            env.deps,
            format!("https://{}", self.domain_without_dot()).as_bytes(),
        );
        partition_key
            .site()
            .is_same_site_with_url(env.deps, env.suffixes, &url)
    }

    /// `IsThirdPartyPartitioned()`.
    pub fn is_third_party_partitioned<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>) -> bool {
        self.is_partitioned() && !self.is_first_party_partitioned(env)
    }
}

/// The behavior of `net::CookieBase`, with the virtual methods as overridable
/// hooks. `CookieBase` and every cookie type that embeds it implement this.
pub trait CookieBaseOps {
    /// The `CookieBase` that holds the data of the cookie.
    fn cookie_base(&self) -> &CookieBase;

    /// `GetLaxAllowUnsafeThresholdAge()`. Returns `TimeDelta::MIN`: no cookie
    /// is lax-allow-unsafe.
    fn lax_allow_unsafe_threshold_age<D: UrlFunctions>(
        &self,
        _env: &CookieEnv<'_, D>,
    ) -> TimeDelta {
        TimeDelta::MIN
    }

    /// `PostIncludeForRequestURL()`. Does nothing here: a subclass records
    /// metrics.
    fn post_include_for_request_url<D: UrlFunctions>(
        &self,
        _env: &CookieEnv<'_, D>,
        _access_result: &CookieAccessResult,
        _options_used: &CookieOptions,
    ) {
    }

    /// `PostIsSetPermittedInContext()`. Does nothing here.
    fn post_is_set_permitted_in_context<D: UrlFunctions>(
        &self,
        _env: &CookieEnv<'_, D>,
        _access_result: &CookieAccessResult,
        _options_used: &CookieOptions,
    ) {
    }

    /// `GetEffectiveSameSite()`. The SameSite mode to apply to the cookie.
    fn get_effective_same_site<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        access_semantics: CookieAccessSemantics,
    ) -> CookieEffectiveSameSite {
        let base = self.cookie_base();
        let lax_allow_unsafe_threshold_age = self.lax_allow_unsafe_threshold_age(env);
        match base.same_site() {
            // Without a SameSite attribute, the mode depends on the access
            // semantics and on whether the cookie is recently created.
            CookieSameSite::Unspecified => {
                if access_semantics == CookieAccessSemantics::Legacy {
                    CookieEffectiveSameSite::NoRestriction
                } else if base.is_recently_created(env.now, lax_allow_unsafe_threshold_age) {
                    CookieEffectiveSameSite::LaxModeAllowUnsafe
                } else {
                    CookieEffectiveSameSite::LaxMode
                }
            }
            CookieSameSite::NoRestriction => CookieEffectiveSameSite::NoRestriction,
            CookieSameSite::LaxMode => CookieEffectiveSameSite::LaxMode,
            CookieSameSite::StrictMode => CookieEffectiveSameSite::StrictMode,
        }
    }

    /// `IncludeForRequestURL()`. Returns whether the cookie should be included
    /// in a request for `url` (and if not, why). It does not check expiry.
    fn include_for_request_url<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        url: &GURL,
        options: &CookieOptions,
        params: &CookieAccessParams,
    ) -> CookieAccessResult {
        let base = self.cookie_base();
        let scope_legacy = params.scope_semantics == CookieScopeSemantics::Legacy;
        let mut status = CookieInclusionStatus::default();
        // Filter out HttpOnly cookies, per options.
        if options.exclude_httponly && base.is_http_only() {
            status.add_exclusion_reason(ExclusionReason::HttpOnly);
        }
        // Secure cookies are not included in requests for URLs with an
        // insecure scheme, unless the URL is localhost, or the delegate says
        // it is trustworthy (`delegate_treats_url_as_trustworthy`).
        let mut is_allowed_to_access_secure_cookies = false;
        let mut cookie_access_scheme = cookie_util::provisional_access_scheme(url);
        if cookie_access_scheme == CookieAccessScheme::NonCryptographic
            && params.delegate_treats_url_as_trustworthy
        {
            cookie_access_scheme = CookieAccessScheme::Trustworthy;
        }
        match cookie_access_scheme {
            CookieAccessScheme::NonCryptographic => {
                if base.secure_attribute() {
                    status.add_exclusion_reason(ExclusionReason::SecureOnly);
                }
            }
            CookieAccessScheme::Trustworthy => {
                is_allowed_to_access_secure_cookies = true;
                if base.secure_attribute()
                    || (cookie_util::is_scheme_bound_cookies_enabled(env.features)
                        && base.source_scheme() == CookieSourceScheme::Secure
                        && !scope_legacy)
                {
                    status.add_warning_reason(WarningReason::SecureAccessGrantedNonCryptographic);
                }
            }
            CookieAccessScheme::Cryptographic => {
                is_allowed_to_access_secure_cookies = true;
            }
        }

        // A cookie with a source scheme of kSecure is not accessible by
        // kNonCryptographic URLs. A cookie already blocked by its `Secure`
        // attribute gets no extra status.
        let source_scheme = base.source_scheme();
        // A cookie with a source scheme of kSecure is not accessible by
        // kNonCryptographic URLs. A cookie already blocked by its `Secure`
        // attribute gets no extra status. A cookie with a source scheme of
        // kNonSecure is not accessible by kCryptographic URLs.
        let scheme_mismatch = (source_scheme == CookieSourceScheme::Secure
            && cookie_access_scheme == CookieAccessScheme::NonCryptographic
            && !status.has_exclusion_reason(ExclusionReason::SecureOnly))
            || (source_scheme == CookieSourceScheme::NonSecure
                && cookie_access_scheme == CookieAccessScheme::Cryptographic);
        if scheme_mismatch {
            if cookie_util::is_scheme_bound_cookies_enabled(env.features) && !scope_legacy {
                status.add_exclusion_reason(ExclusionReason::SchemeMismatch);
            } else {
                status.add_warning_reason(WarningReason::SchemeMismatch);
            }
        }

        let url_port = url.effective_int_port(env.deps);
        // The cookie's source port must match the URL's port, be
        // PORT_UNSPECIFIED, or the cookie must be a domain cookie.
        let port_matches = url_port == base.source_port()
            || base.source_port() == PORT_UNSPECIFIED
            || base.is_domain_cookie();
        // A trustworthy URL also matches 443, to get secure cookies.
        let trustworthy_and_443 =
            cookie_access_scheme == CookieAccessScheme::Trustworthy && base.source_port() == 443;
        if !port_matches && !trustworthy_and_443 {
            if cookie_util::is_port_bound_cookies_enabled(env.features) && !scope_legacy {
                status.add_exclusion_reason(ExclusionReason::PortMismatch);
            } else {
                status.add_warning_reason(WarningReason::PortMismatch);
            }
        }

        // Do not include cookies for requests that have an invalid host.
        if !cookie_util::is_cookie_url_host_valid(env, url) {
            if env.features.is_enabled(&COOKIE_REQUIRE_COMPLIANT_HOST) {
                status.add_exclusion_reason(ExclusionReason::InvalidHost);
            } else {
                status.add_warning_reason(WarningReason::InvalidHost);
            }
        }
        // Do not include cookies for requests that do not apply to the cookie
        // domain.
        let host = String::from_utf8_lossy(url.host());
        if !base.is_domain_match(&host) {
            status.add_exclusion_reason(ExclusionReason::DomainMismatch);
        }
        // Do not include cookies for requests with a URL path that does not
        // path-match the cookie-path.
        let path = String::from_utf8_lossy(url.path());
        if !base.is_on_path(&path) {
            status.add_exclusion_reason(ExclusionReason::NotOnPath);
        }

        // For legacy cookies, the schemeless context is always used. Otherwise
        // `get_context_for_cookie_inclusion` decides.
        let cookie_inclusion_context = if params.access_semantics == CookieAccessSemantics::Legacy {
            options.same_site_cookie_context.context
        } else {
            options
                .same_site_cookie_context
                .get_context_for_cookie_inclusion()
        };

        // Do not include same-site cookies for cross-site requests.
        let effective_same_site = self.get_effective_same_site(env, params.access_semantics);
        match effective_same_site {
            CookieEffectiveSameSite::StrictMode => {
                if cookie_inclusion_context < ContextType::SameSiteStrict {
                    status.add_exclusion_reason(ExclusionReason::SamesiteStrict);
                }
            }
            CookieEffectiveSameSite::LaxMode => {
                if cookie_inclusion_context < ContextType::SameSiteLax {
                    status.add_exclusion_reason(
                        if base.same_site() == CookieSameSite::Unspecified {
                            ExclusionReason::SamesiteUnspecifiedTreatedAsLax
                        } else {
                            ExclusionReason::SamesiteLax
                        },
                    );
                }
            }
            // A browsertest for this behavior is still needed (crbug.com/40638805).
            CookieEffectiveSameSite::LaxModeAllowUnsafe
                if cookie_inclusion_context < ContextType::SameSiteLaxMethodUnsafe =>
            {
                status.add_exclusion_reason(ExclusionReason::SamesiteUnspecifiedTreatedAsLax);
            }
            _ => {}
        }

        // Unless legacy access semantics are in effect, SameSite=None cookies
        // without the Secure attribute are ignored. Such cookies may predate
        // "SameSite=None requires Secure".
        if params.access_semantics != CookieAccessSemantics::Legacy
            && base.same_site() == CookieSameSite::NoRestriction
            && !base.secure_attribute()
        {
            status.add_exclusion_reason(ExclusionReason::SamesiteNoneInsecure);
        }

        apply_same_site_cookie_warning_to_status(
            base.same_site(),
            effective_same_site,
            base.secure_attribute(),
            &options.same_site_cookie_context,
            &mut status,
            false, /* is_cookie_being_set */
        );

        let result = CookieAccessResult {
            status,
            effective_same_site,
            access_semantics: params.access_semantics,
            scope_semantics: params.scope_semantics,
            is_allowed_to_access_secure_cookies,
        };

        self.post_include_for_request_url(env, &result, options);

        result
    }

    /// `IsSetPermittedInContext()`. Returns whether the cookie may be set from
    /// `source_url` in the context described by `options` and `params`, and
    /// if not, why. `cookie_access_result` is an optional input status, so
    /// that callers can chain the status of a cookie with warnings.
    fn is_set_permitted_in_context<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        source_url: &GURL,
        options: &CookieOptions,
        params: &CookieAccessParams,
        cookieable_schemes: &[String],
        cookie_access_result: Option<CookieAccessResult>,
    ) -> CookieAccessResult {
        let base = self.cookie_base();
        let mut access_result = cookie_access_result.unwrap_or_default();

        let scheme = source_url.scheme();
        if !cookieable_schemes
            .iter()
            .any(|cookieable| cookieable.as_bytes() == scheme)
        {
            access_result
                .status
                .add_exclusion_reason(ExclusionReason::NoncookieableScheme);
        }

        if !cookie_util::is_cookie_url_host_valid(env, source_url) {
            if env.features.is_enabled(&COOKIE_REQUIRE_COMPLIANT_HOST) {
                access_result
                    .status
                    .add_exclusion_reason(ExclusionReason::InvalidHost);
            } else {
                access_result
                    .status
                    .add_warning_reason(WarningReason::InvalidHost);
            }
        }
        let host = String::from_utf8_lossy(source_url.host());
        if !base.is_domain_match(&host) {
            access_result
                .status
                .add_exclusion_reason(ExclusionReason::DomainMismatch);
        }

        let mut access_scheme = cookie_util::provisional_access_scheme(source_url);
        if access_scheme == CookieAccessScheme::NonCryptographic
            && params.delegate_treats_url_as_trustworthy
        {
            access_scheme = CookieAccessScheme::Trustworthy;
        }

        match access_scheme {
            CookieAccessScheme::NonCryptographic => {
                access_result.is_allowed_to_access_secure_cookies = false;
                if base.secure_attribute() {
                    access_result
                        .status
                        .add_exclusion_reason(ExclusionReason::SecureOnly);
                }
            }
            CookieAccessScheme::Cryptographic => {
                access_result.is_allowed_to_access_secure_cookies = true;
            }
            CookieAccessScheme::Trustworthy => {
                access_result.is_allowed_to_access_secure_cookies = true;
                if base.secure_attribute() {
                    // Allowed, but the developer should know about it.
                    access_result
                        .status
                        .add_warning_reason(WarningReason::SecureAccessGrantedNonCryptographic);
                }
            }
        }

        access_result.access_semantics = params.access_semantics;
        if options.exclude_httponly && base.is_http_only() {
            access_result
                .status
                .add_exclusion_reason(ExclusionReason::HttpOnly);
        }

        // Unless legacy access semantics are in effect, SameSite=None cookies
        // without the Secure attribute are rejected.
        if params.access_semantics != CookieAccessSemantics::Legacy
            && base.same_site() == CookieSameSite::NoRestriction
            && !base.secure_attribute()
        {
            access_result
                .status
                .add_exclusion_reason(ExclusionReason::SamesiteNoneInsecure);
        }

        // For legacy cookies, the schemeless context is always used. Otherwise
        // `get_context_for_cookie_inclusion` decides.
        let cookie_inclusion_context = if params.access_semantics == CookieAccessSemantics::Legacy {
            options.same_site_cookie_context.context
        } else {
            options
                .same_site_cookie_context
                .get_context_for_cookie_inclusion()
        };

        access_result.effective_same_site =
            self.get_effective_same_site(env, params.access_semantics);
        match access_result.effective_same_site {
            // Intentionally `< SameSiteLax`: `SameSite=Strict` cookies may be
            // set for top-level navigations that qualify for `SameSite=Lax`.
            CookieEffectiveSameSite::StrictMode => {
                if cookie_inclusion_context < ContextType::SameSiteLax {
                    access_result
                        .status
                        .add_exclusion_reason(ExclusionReason::SamesiteStrict);
                }
            }
            CookieEffectiveSameSite::LaxMode | CookieEffectiveSameSite::LaxModeAllowUnsafe
                if cookie_inclusion_context < ContextType::SameSiteLax =>
            {
                if base.same_site() == CookieSameSite::Unspecified {
                    access_result
                        .status
                        .add_exclusion_reason(ExclusionReason::SamesiteUnspecifiedTreatedAsLax);
                } else {
                    access_result
                        .status
                        .add_exclusion_reason(ExclusionReason::SamesiteLax);
                }
            }
            _ => {}
        }

        apply_same_site_cookie_warning_to_status(
            base.same_site(),
            access_result.effective_same_site,
            base.secure_attribute(),
            &options.same_site_cookie_context,
            &mut access_result.status,
            true, /* is_cookie_being_set */
        );

        self.post_is_set_permitted_in_context(env, &access_result, options);

        access_result
    }
}

impl CookieBaseOps for CookieBase {
    fn cookie_base(&self) -> &CookieBase {
        self
    }
}

/// `ApplySameSiteCookieWarningToStatus()`: adds the warnings about SameSite
/// that apply to a cookie with the given attributes and context.
fn apply_same_site_cookie_warning_to_status(
    samesite: CookieSameSite,
    effective_samesite: CookieEffectiveSameSite,
    is_secure: bool,
    same_site_context: &SameSiteCookieContext,
    status: &mut CookieInclusionStatus,
    is_cookie_being_set: bool,
) {
    let inclusion_context = same_site_context.get_context_for_cookie_inclusion();
    if samesite == CookieSameSite::Unspecified && inclusion_context < ContextType::SameSiteLax {
        status.add_warning_reason(WarningReason::SamesiteUnspecifiedCrossSiteContext);
    }
    if effective_samesite == CookieEffectiveSameSite::LaxModeAllowUnsafe
        && inclusion_context == ContextType::SameSiteLaxMethodUnsafe
    {
        // This warning is more specific, so the general one is removed.
        status.remove_warning_reason(WarningReason::SamesiteUnspecifiedCrossSiteContext);
        status.add_warning_reason(WarningReason::SamesiteUnspecifiedLaxAllowUnsafe);
    }
    if samesite == CookieSameSite::NoRestriction && !is_secure {
        status.add_warning_reason(WarningReason::SamesiteNoneInsecure);
    }

    // Warn if the inclusion changed when redirects were considered for the
    // SameSite context. This looks only at whether the inclusion differs, not
    // at the actual inclusion or exclusion.
    let metadata = same_site_context.get_metadata_for_current_schemeful_mode();
    let apply_cross_site_redirect_downgrade_warning = match effective_samesite {
        // Strict contexts are all normalized to lax for cookie writes, so a
        // strict-to-{lax,cross} downgrade cannot occur for response cookies.
        CookieEffectiveSameSite::StrictMode => {
            if is_cookie_being_set {
                metadata.cross_site_redirect_downgrade == ContextDowngradeType::LaxToCross
            } else {
                metadata.cross_site_redirect_downgrade == ContextDowngradeType::StrictToLax
                    || metadata.cross_site_redirect_downgrade == ContextDowngradeType::StrictToCross
            }
        }
        // A laxly same-site context with a cross-site redirect can only be a
        // lax-to-cross downgrade for response cookies.
        CookieEffectiveSameSite::LaxMode | CookieEffectiveSameSite::LaxModeAllowUnsafe => {
            metadata.cross_site_redirect_downgrade
                == if is_cookie_being_set {
                    ContextDowngradeType::LaxToCross
                } else {
                    ContextDowngradeType::StrictToCross
                }
        }
        _ => false,
    };
    if apply_cross_site_redirect_downgrade_warning {
        status.add_warning_reason(WarningReason::CrossSiteRedirectDowngradeChangesInclusion);
        if metadata.has_null_initiator {
            status.add_warning_reason(
                WarningReason::CrossSiteRedirectDowngradeChangesInclusionNoInitiator,
            );
        }
    }

    // If there are reasons to exclude the cookie other than SameSite, do not
    // warn about the cookie at all.
    status.maybe_clear_same_site_warning();
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{Time, TimeDelta};
    use net_cookies_s2::cookie_constants::{CookieAccessSemantics, CookieEffectiveSameSite};
    use net_cookies_s2::cookie_constants::{CookieSameSite, CookieSourceScheme};
    use url_s2::url_util::UrlFunctions;

    use super::{CookieBase, CookieBaseOps};
    use crate::cookie_util::CookieEnv;
    use crate::test_support::Fixture;

    /// `TestCookie` of `cookie_base_unittest.cc`: a `CookieBase` whose
    /// lax-allow-unsafe threshold age can be set.
    struct TestCookie {
        base: CookieBase,
        lax_unsafe_age: Option<TimeDelta>,
    }

    impl TestCookie {
        /// The `Builder` defaults: name "name", domain "www.example.test", path
        /// "/foo", created now, not secure, not HttpOnly, unspecified SameSite,
        /// no partition key, unset source scheme and PORT_UNSPECIFIED.
        fn new(
            fixture: &Fixture,
            lax_unsafe_age: Option<TimeDelta>,
            same_site: CookieSameSite,
        ) -> Self {
            Self {
                base: CookieBase::new(
                    "name".to_owned(),
                    "www.example.test".to_owned(),
                    "/foo".to_owned(),
                    fixture.now,
                    false,
                    false,
                    same_site,
                    None,
                    CookieSourceScheme::Unset,
                    -1,
                ),
                lax_unsafe_age,
            }
        }

        fn effective_same_site(
            &self,
            env: &CookieEnv<'_, impl UrlFunctions>,
            access_semantics: CookieAccessSemantics,
        ) -> CookieEffectiveSameSite {
            self.get_effective_same_site(env, access_semantics)
        }

        fn is_recently_created_for_testing(&self, env: &CookieEnv<'_, impl UrlFunctions>) -> bool {
            self.base
                .is_recently_created(env.now, self.lax_allow_unsafe_threshold_age(env))
        }
    }

    impl CookieBaseOps for TestCookie {
        fn cookie_base(&self) -> &CookieBase {
            &self.base
        }

        // The override of the C++ test class: the base class returns MIN.
        fn lax_allow_unsafe_threshold_age<D: UrlFunctions>(
            &self,
            _env: &CookieEnv<'_, D>,
        ) -> TimeDelta {
            self.lax_unsafe_age.unwrap_or(TimeDelta::MIN)
        }
    }

    // Ported from cookie_base_unittest.cc: GetLaxAllowUnsafeThresholdAge.
    #[test]
    fn get_lax_allow_unsafe_threshold_age() {
        let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
        let env = fixture.env();
        // With no override, this is the base class's value.
        let cookie = TestCookie::new(&fixture, None, CookieSameSite::Unspecified);
        assert_eq!(cookie.lax_allow_unsafe_threshold_age(&env), TimeDelta::MIN);
    }

    // Ported from cookie_base_unittest.cc: GetEffectiveSameSite.
    #[test]
    fn get_effective_same_site() {
        use CookieAccessSemantics::{Legacy, Nonlegacy};
        use CookieEffectiveSameSite::{LaxMode, NoRestriction, StrictMode};
        // Cases whose behavior does not depend on the cookie's age.
        let cases = [
            (CookieSameSite::Unspecified, Legacy, NoRestriction),
            (CookieSameSite::NoRestriction, Nonlegacy, NoRestriction),
            (CookieSameSite::NoRestriction, Legacy, NoRestriction),
            (CookieSameSite::LaxMode, Nonlegacy, LaxMode),
            (CookieSameSite::LaxMode, Legacy, LaxMode),
            (CookieSameSite::StrictMode, Nonlegacy, StrictMode),
            (CookieSameSite::StrictMode, Legacy, StrictMode),
        ];
        for (same_site, access_semantics, expected) in cases {
            let mut fixture = Fixture::new(Time::from_time_t(1_700_000_000));
            let cookie = TestCookie::new(&fixture, Some(TimeDelta::from_secs(60)), same_site);
            {
                let env = fixture.env();
                assert_eq!(
                    cookie.lax_allow_unsafe_threshold_age(&env),
                    TimeDelta::from_secs(60)
                );
                assert!(cookie.is_recently_created_for_testing(&env));
                assert_eq!(cookie.effective_same_site(&env, access_semantics), expected);
            }
            // Fast forward time so the cookie is now older than the threshold.
            fixture.now = fixture.now + TimeDelta::from_secs(300);
            let env = fixture.env();
            assert_eq!(
                cookie.lax_allow_unsafe_threshold_age(&env),
                TimeDelta::from_secs(60)
            );
            assert!(!cookie.is_recently_created_for_testing(&env));
            assert_eq!(cookie.effective_same_site(&env, access_semantics), expected);
        }
    }

    // Ported from cookie_base_unittest.cc: GetEffectiveSameSiteAgeThreshold.
    #[test]
    fn get_effective_same_site_age_threshold() {
        let mut fixture = Fixture::new(Time::from_time_t(1_700_000_000));
        let cookie = TestCookie::new(
            &fixture,
            Some(TimeDelta::from_secs(60)),
            CookieSameSite::Unspecified,
        );
        {
            let env = fixture.env();
            assert_eq!(
                cookie.lax_allow_unsafe_threshold_age(&env),
                TimeDelta::from_secs(60)
            );
            assert!(cookie.is_recently_created_for_testing(&env));
            assert_eq!(
                cookie.effective_same_site(&env, CookieAccessSemantics::Nonlegacy),
                CookieEffectiveSameSite::LaxModeAllowUnsafe
            );
        }
        // Fast forward time so the cookie is now older than the threshold.
        fixture.now = fixture.now + TimeDelta::from_secs(300);
        let env = fixture.env();
        assert!(!cookie.is_recently_created_for_testing(&env));
        assert_eq!(
            cookie.effective_same_site(&env, CookieAccessSemantics::Nonlegacy),
            CookieEffectiveSameSite::LaxMode
        );
    }
}
