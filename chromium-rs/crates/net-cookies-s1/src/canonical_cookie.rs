// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/canonical_cookie.h` and `canonical_cookie.cc`: a cookie that
//! has been checked, with its expiry and its access dates.
//!
//! The value is kept as text. `crypto::ProcessBoundString` only encrypts on
//! Windows, so on Linux the value is not encrypted, and this port does not
//! encrypt it either.

use std::cmp::Ordering;
use std::ops::Deref;

use chromium_base::time::{Time, TimeDelta};
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    CookieAccessSemantics, CookieEffectiveSameSite, CookiePrefix, CookiePriority, CookieSameSite,
    CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, WarningReason,
};
use net_cookies_s2::cookie_options::{ContextRedirectTypeBug1221316, CookieOptions};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use parsed_cookie::ParsedCookie;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::cookie_base::{CookieBase, CookieBaseOps};
use crate::cookie_util::{self, CookieEnv};
use crate::ref_unique_cookie_key::RefUniqueCookieKey;

/// `net::CanonicalCookieFromStorageCallSite`. It only names the caller in the
/// histograms, which are recorded with the name of each variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanonicalCookieFromStorageCallSite {
    AndroidCookiesFetcherRestoreUtil,
    ChromeOsCookieSyncConversions,
    OauthMultiloginResult,
    IosSystemCookieUtil,
    SqlitePersistentCookieStore,
    CookieManager,
    CookieManagerMojomTraits,
    RestrictedCookieManager,
    Tests,
}

/// `CanonicalCookie::CanonicalizationFailure`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanonicalizationFailure {
    InvalidExpiryDate,
    UnparseableName,
    UnparseableValue,
    InvalidName,
    InvalidValue,
    InconsistentCreationAndLastAccessDate,
    NonAsciiCharactersDisallowed,
    InvalidDomain,
    InvalidPath,
    InvalidHostPrefix,
    InvalidSecurePrefix,
    InvalidHttpPrefix,
    InvalidHostHttpPrefix,
    EmptyNameWithHiddenPrefix,
    PartitionedInsecure,
    EmptyNameWithAmbiguousValue,
}

impl CanonicalizationFailure {
    /// The name of the variant, as the `operator<<` of C++ prints it.
    pub fn name(self) -> &'static str {
        match self {
            Self::InvalidExpiryDate => "kInvalidExpiryDate",
            Self::UnparseableName => "kUnparseableName",
            Self::UnparseableValue => "kUnparseableValue",
            Self::InvalidName => "kInvalidName",
            Self::InvalidValue => "kInvalidValue",
            Self::InconsistentCreationAndLastAccessDate => "kInconsistentCreationAndLastAccessDate",
            Self::NonAsciiCharactersDisallowed => "kNonAsciiCharactersDisallowed",
            Self::InvalidDomain => "kInvalidDomain",
            Self::InvalidPath => "kInvalidPath",
            Self::InvalidHostPrefix => "kInvalidHostPrefix",
            Self::InvalidSecurePrefix => "kInvalidSecurePrefix",
            Self::InvalidHttpPrefix => "kInvalidHttpPrefix",
            Self::InvalidHostHttpPrefix => "kInvalidHostHttpPrefix",
            Self::EmptyNameWithHiddenPrefix => "kEmptyNameWithHiddenPrefix",
            Self::PartitionedInsecure => "kPartitionedInsecure",
            Self::EmptyNameWithAmbiguousValue => "kEmptyNameWithAmbiguousValue",
        }
    }
}

/// `CanonicalCookie::CanonicalizationResult`: either a pass or a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanonicalizationResult {
    failure: Option<CanonicalizationFailure>,
}

impl CanonicalizationResult {
    /// `CanonicalizationResult(PassKey, failure)`.
    pub fn new(failure: Option<CanonicalizationFailure>) -> Self {
        Self { failure }
    }

    /// `explicit operator bool()`: true for a pass.
    pub fn is_ok(&self) -> bool {
        self.failure.is_none()
    }

    /// `operator==(CanonicalizationFailure)`.
    pub fn is_failure(&self, failure: CanonicalizationFailure) -> bool {
        self.failure == Some(failure)
    }

    /// The failure, if any.
    pub fn failure(&self) -> Option<CanonicalizationFailure> {
        self.failure
    }

    /// `Pass()`.
    pub(crate) fn pass() -> Self {
        Self::new(None)
    }

    /// `Fail(failure)`.
    pub(crate) fn fail(failure: CanonicalizationFailure) -> Self {
        Self::new(Some(failure))
    }
}

impl std::fmt::Display for CanonicalizationResult {
    /// `operator<<` for `CanonicalizationResult`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.failure {
            None => f.write_str("(ok)"),
            Some(failure) => f.write_str(failure.name()),
        }
    }
}

/// `net::CanonicalCookie`. It derefs to its `CookieBase`, as the C++ class
/// derives from it.
#[derive(Clone, Debug, PartialEq)]
pub struct CanonicalCookie {
    base: CookieBase,
    value: String,
    expiry_date: Time,
    last_access_date: Time,
    last_update_date: Time,
    priority: CookiePriority,
    source_type: CookieSourceType,
}

impl Deref for CanonicalCookie {
    type Target = CookieBase;

    fn deref(&self) -> &CookieBase {
        &self.base
    }
}

impl Default for CanonicalCookie {
    /// `CanonicalCookie()`.
    fn default() -> Self {
        Self {
            base: CookieBase::default(),
            value: String::new(),
            expiry_date: Time::default(),
            last_access_date: Time::default(),
            last_update_date: Time::default(),
            priority: CookiePriority::Medium,
            source_type: CookieSourceType::Other,
        }
    }
}

/// `net::CookieAndLineWithAccessResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct CookieAndLineWithAccessResult {
    pub cookie: Option<CanonicalCookie>,
    pub cookie_string: String,
    pub access_result: CookieAccessResult,
}

/// `net::CookieWithAccessResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct CookieWithAccessResult {
    pub cookie: CanonicalCookie,
    pub access_result: CookieAccessResult,
}

/// `CookieList`.
pub type CookieList = Vec<CanonicalCookie>;
/// `CookieAccessResultList`.
pub type CookieAccessResultList = Vec<CookieWithAccessResult>;
/// `CookieAndLineAccessResultList`.
pub type CookieAndLineAccessResultList = Vec<CookieAndLineWithAccessResult>;

/// `ShouldEncryptCookieValue()`. The result matters only on Windows, where
/// `ProcessBoundString` encrypts; it is computed here as in C++.
pub fn should_encrypt_cookie_value<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    secure: bool,
    httponly: bool,
) -> bool {
    if secure {
        return true;
    }
    if !env
        .features
        .is_enabled(&net_base_s3::features::COOKIE_PROCESS_BOUND_ENCRYPT_ONLY_IMPORTANT)
    {
        return true;
    }
    httponly && net_base_s3::features::COOKIE_PROCESS_BOUND_ENCRYPT_HTTP_ONLY.get(env.features)
}

/// `CanonicalCookieFromStorageCallSiteToString()`.
fn call_site_to_string(call_site: CanonicalCookieFromStorageCallSite) -> &'static str {
    match call_site {
        CanonicalCookieFromStorageCallSite::AndroidCookiesFetcherRestoreUtil => {
            "AndroidCookiesFetcherRestoreUtil"
        }
        CanonicalCookieFromStorageCallSite::ChromeOsCookieSyncConversions => {
            "ChromeOsCookieSyncConversions"
        }
        CanonicalCookieFromStorageCallSite::OauthMultiloginResult => "OauthMultiloginResult",
        // The C++ says NOTREACHED() here; iOS does not use this port.
        CanonicalCookieFromStorageCallSite::IosSystemCookieUtil => "IosSystemCookieUtil",
        CanonicalCookieFromStorageCallSite::SqlitePersistentCookieStore => {
            "SqlitePersistentCookieStore"
        }
        CanonicalCookieFromStorageCallSite::CookieManager => "CookieManager",
        CanonicalCookieFromStorageCallSite::CookieManagerMojomTraits => "CookieManagerMojomTraits",
        CanonicalCookieFromStorageCallSite::RestrictedCookieManager => "RestrictedCookieManager",
        CanonicalCookieFromStorageCallSite::Tests => "Tests",
    }
}

/// `MaybeRecordFromStorageWithValidLengthHistogram()`.
fn maybe_record_from_storage_with_valid_length_histogram<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    call_site: CanonicalCookieFromStorageCallSite,
    valid: bool,
) {
    if !(env.should_record_subsampled)() {
        return;
    }
    env.histograms.record(
        &format!(
            "Cookie.FromStorageWithValidLength.{}.Subsampled",
            call_site_to_string(call_site)
        ),
        i64::from(valid),
    );
}

/// `AppendCookieLineEntry()`.
fn append_cookie_line_entry(cookie: &CanonicalCookie, cookie_line: &mut String) {
    if !cookie_line.is_empty() {
        cookie_line.push_str("; ");
    }
    if !cookie.name().is_empty() {
        cookie_line.push_str(cookie.name());
        cookie_line.push('=');
    }
    cookie_line.push_str(cookie.value());
}

/// `HttpUtil::TimeFormatHTTP()`, which the `http-util` crate does not provide:
/// `Sun, 06 Nov 1994 08:49:37 GMT`, from the UTC fields of `time`.
fn time_format_http(time: Time) -> String {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let seconds = time.to_time_t();
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    // Days since 1970-01-01, which was a Thursday (index 4).
    let weekday = (days + 4).rem_euclid(7) as usize;
    // Civil date from a day count (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        WEEKDAYS[weekday],
        day,
        MONTHS[(month - 1) as usize],
        year,
        second_of_day / 3600,
        second_of_day % 3600 / 60,
        second_of_day % 60,
    )
}

/// `CookieSameSiteToCookieSameSiteForMetrics()`.
fn cookie_same_site_to_cookie_same_site_for_metrics(same_site: CookieSameSite) -> i64 {
    // The C++ adds one to the enum value.
    let value: i64 = match same_site {
        CookieSameSite::Unspecified => -1,
        CookieSameSite::NoRestriction => 0,
        CookieSameSite::LaxMode => 1,
        CookieSameSite::StrictMode => 2,
    };
    value + 1
}

/// The text of an optional attribute, or "" if it is missing.
fn attribute_text(value: Option<&[u8]>) -> String {
    value
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

/// The text of a cookie part, from bytes.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `ParsedCookie::ParseTokenString(s) == s`.
fn is_token_string(name: &str) -> bool {
    ParsedCookie::parse_token_string(name.as_bytes()) == name.as_bytes()
}

/// `ParsedCookie::ParseValueString(s) == s`.
fn is_value_string(value: &str) -> bool {
    ParsedCookie::parse_value_string(value.as_bytes()) == value.as_bytes()
}

/// The SameSite attribute, as the cookie types of this crate name it.
fn same_site_from_parsed(same_site: parsed_cookie::CookieSameSite) -> CookieSameSite {
    match same_site {
        parsed_cookie::CookieSameSite::Unspecified => CookieSameSite::Unspecified,
        parsed_cookie::CookieSameSite::NoRestriction => CookieSameSite::NoRestriction,
        parsed_cookie::CookieSameSite::Lax => CookieSameSite::LaxMode,
        parsed_cookie::CookieSameSite::Strict => CookieSameSite::StrictMode,
    }
}

/// The priority attribute, as the cookie types of this crate name it.
fn priority_from_parsed(priority: parsed_cookie::CookiePriority) -> CookiePriority {
    match priority {
        parsed_cookie::CookiePriority::Low => CookiePriority::Low,
        parsed_cookie::CookiePriority::Medium => CookiePriority::Medium,
        parsed_cookie::CookiePriority::High => CookiePriority::High,
    }
}

/// `HasNonce(partition_key)` for an optional key.
fn has_nonce(partition_key: Option<&CookiePartitionKey>) -> bool {
    partition_key.is_some_and(|key| key.nonce().is_some())
}

/// Adds the exclusions and warnings that the parser recorded in `parsed`.
fn apply_parse_status(parsed: &ParsedCookie, status: &mut CookieInclusionStatus) {
    use parsed_cookie as parse_status;
    if let Some(reason) = parsed.status().exclusion_reason() {
        status.add_exclusion_reason(match reason {
            parse_status::ExclusionReason::NoCookieContent => ExclusionReason::NoCookieContent,
            parse_status::ExclusionReason::NameValuePairExceedsMaxSize => {
                ExclusionReason::NameValuePairExceedsMaxSize
            }
            parse_status::ExclusionReason::DisallowedCharacter => {
                ExclusionReason::DisallowedCharacter
            }
        });
    }
    if parsed
        .status()
        .has_warning(parse_status::WarningReason::AttributeValueExceedsMaxSize)
    {
        status.add_warning_reason(WarningReason::AttributeValueExceedsMaxSize);
    }
}

/// `GetCookiePrefix` for a name, as the prefix type.
fn prefix_of(name: &str) -> CookiePrefix {
    cookie_util::get_cookie_prefix(name)
}

impl CanonicalCookie {
    /// The constructor with `base::PassKey<CanonicalCookie>`. Only this module
    /// and its tests build cookies that were not checked.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        name: String,
        value: String,
        domain: String,
        path: String,
        creation: Time,
        expiration: Time,
        last_access: Time,
        last_update: Time,
        secure: bool,
        httponly: bool,
        same_site: CookieSameSite,
        priority: CookiePriority,
        partition_key: Option<CookiePartitionKey>,
        source_scheme: CookieSourceScheme,
        source_port: i32,
        source_type: CookieSourceType,
    ) -> Self {
        Self {
            base: CookieBase::new(
                name,
                domain,
                path,
                creation,
                secure,
                httponly,
                same_site,
                partition_key,
                source_scheme,
                source_port,
            ),
            value,
            expiry_date: expiration,
            last_access_date: last_access,
            last_update_date: last_update,
            priority,
            source_type,
        }
    }

    /// `Create()`: parses a `Set-Cookie` line received from `url`. Returns
    /// `None` if the cookie cannot be stored, and `status` says why.
    /// `status` may be `None`, as the C++ default `nullptr`.
    #[allow(clippy::too_many_arguments)]
    pub fn create<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        url: &GURL,
        cookie_line: &str,
        creation_time: Time,
        server_time: Option<Time>,
        cookie_partition_key: Option<CookiePartitionKey>,
        source_type: CookieSourceType,
        status: Option<&mut CookieInclusionStatus>,
    ) -> Option<Self> {
        let mut blank_status = CookieInclusionStatus::default();
        let status = status.unwrap_or(&mut blank_status);
        *status = CookieInclusionStatus::default();
        if !url.is_valid() {
            status.add_exclusion_reason(ExclusionReason::FailureToStore);
            return None;
        }
        let parsed_cookie = ParsedCookie::new(cookie_line.as_bytes());
        apply_parse_status(&parsed_cookie, status);
        let collect_metrics = (env.should_record_subsampled)();
        if !parsed_cookie.is_valid() {
            return None;
        }
        let name = text(parsed_cookie.name());
        let value = text(parsed_cookie.value());
        let name_is_empty = name.is_empty();
        env.histograms
            .record("Cookie.Parse.EmptyName", i64::from(name_is_empty));
        if name_is_empty {
            env.histograms.record(
                "Cookie.Parse.EmptyNameAmbiguousValue",
                i64::from(value.contains('=')),
            );
            if env
                .features
                .is_enabled(&net_base_s3::features::COOKIE_PARSE_REJECT_EMPTY_NAME_AMBIGUOUS)
                && value.contains('=')
            {
                status.add_exclusion_reason(ExclusionReason::AmbiguousSerialization);
            }
        }

        let cookie_domain = cookie_util::get_cookie_domain_with_string(
            env,
            url,
            &attribute_text(parsed_cookie.domain()),
            status,
        );
        if cookie_domain.is_none() {
            status.add_exclusion_reason(ExclusionReason::InvalidDomain);
        }
        let cookie_path =
            cookie_util::canon_path_with_string(url, &attribute_text(parsed_cookie.path()));

        let cookie_server_time = match server_time {
            Some(server) if !server.is_null() => server,
            _ => creation_time,
        };

        let prefix = prefix_of(&name);
        let mut is_cookie_prefix_valid = cookie_util::is_cookie_prefix_valid(
            env.deps,
            prefix,
            Some(url),
            parsed_cookie.is_secure(),
            parsed_cookie.is_http_only(),
            &attribute_text(parsed_cookie.domain()),
            &attribute_text(parsed_cookie.path()),
        );
        if name.is_empty() {
            is_cookie_prefix_valid = !cookie_util::has_hidden_prefix_name(&value);
        }
        if !is_cookie_prefix_valid {
            status.add_exclusion_reason(ExclusionReason::InvalidPrefix);
        }

        let partitioned_key = if parsed_cookie.is_partitioned() {
            cookie_partition_key.as_ref()
        } else {
            None
        };
        let is_partitioned_valid = cookie_util::is_cookie_partitioned_valid(
            Some(url),
            parsed_cookie.is_secure(),
            partitioned_key,
        );
        if !is_partitioned_valid {
            status.add_exclusion_reason(ExclusionReason::InvalidPartitioned);
        }
        let partition_has_nonce = has_nonce(cookie_partition_key.as_ref());
        let mut cookie_partition_key = cookie_partition_key;
        if parsed_cookie.is_partitioned() {
            if !partition_has_nonce && collect_metrics {
                env.histograms
                    .record("Cookie.IsPartitionedValid", i64::from(is_partitioned_valid));
            }
        } else if !partition_has_nonce {
            cookie_partition_key = None;
        }

        if !status.is_include() {
            return None;
        }

        let source_scheme;
        if parsed_cookie.is_secure() || url.scheme_is_cryptographic() {
            source_scheme = CookieSourceScheme::Secure;
            if !url.scheme_is_cryptographic() {
                status.add_warning_reason(WarningReason::TentativelyAllowingSecureSourceScheme);
            }
        } else {
            source_scheme = CookieSourceScheme::NonSecure;
        }
        let source_port = Self::get_and_adjust_port_for_trustworthy_urls(
            env.deps,
            url,
            parsed_cookie.is_secure(),
        );

        let mut cookie_expires =
            Self::parse_expiration(env, &parsed_cookie, creation_time, cookie_server_time);
        cookie_expires = Self::validate_and_adjust_expiry_date(
            env,
            cookie_expires,
            creation_time,
            source_scheme,
        );

        if env
            .features
            .is_enabled(&net_base_s3::features::DISALLOW_NON_ASCII_COOKIES)
            && (!name.is_ascii() || !value.is_ascii())
        {
            status.add_exclusion_reason(ExclusionReason::DisallowedCharacter);
        }

        let cookie_domain_text = cookie_domain.clone().unwrap_or_default();
        if !Self::is_canonical_static(
            env,
            &name,
            &value,
            &cookie_domain_text,
            &cookie_path,
            creation_time,
            cookie_expires,
            creation_time,
            parsed_cookie.is_secure(),
            parsed_cookie.is_http_only(),
            cookie_partition_key.as_ref(),
            source_scheme,
        )
        .is_ok()
        {
            status.add_exclusion_reason(ExclusionReason::FailureToStore);
            return None;
        }

        if let Some(nameless_parse_type) = parsed_cookie.nameless_cookie_line_parse_type() {
            env.histograms.record(
                "Cookie.Parse.EmptyNameParseType",
                nameless_parse_type as i64,
            );
            if source_type == CookieSourceType::HTTP {
                env.histograms.record(
                    "Cookie.Parse.EmptyNameParseType.Http",
                    nameless_parse_type as i64,
                );
            } else if source_type == CookieSourceType::Script {
                env.histograms.record(
                    "Cookie.Parse.EmptyNameParseType.Script",
                    nameless_parse_type as i64,
                );
            }
        }

        if collect_metrics {
            let name_prefixed_with_underscores =
                prefix == CookiePrefix::None && name.starts_with("__");
            env.histograms.record(
                "Cookie.DoubleUnderscorePrefixedName.Subsampled",
                i64::from(name_prefixed_with_underscores),
            );
        }

        Some(Self::new(
            name,
            value,
            cookie_domain.unwrap_or_default(),
            cookie_path,
            creation_time,
            cookie_expires,
            creation_time,
            // `last_update` is the current time.
            env.now,
            parsed_cookie.is_secure(),
            parsed_cookie.is_http_only(),
            same_site_from_parsed(parsed_cookie.same_site().0),
            priority_from_parsed(parsed_cookie.priority()),
            cookie_partition_key,
            source_scheme,
            source_port,
            source_type,
        ))
    }

    /// `CreateSanitizedCookie()`: builds a cookie from attributes that were
    /// already split apart, as the extensions and the cookie manager do.
    #[allow(clippy::too_many_arguments)]
    pub fn create_sanitized_cookie<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        url: &GURL,
        name: &str,
        value: &str,
        domain: &str,
        path: &str,
        creation_time: Time,
        expiration_time: Time,
        last_access_time: Time,
        secure: bool,
        http_only: bool,
        same_site: CookieSameSite,
        priority: CookiePriority,
        partition_key: Option<CookiePartitionKey>,
        status: Option<&mut CookieInclusionStatus>,
    ) -> Option<Self> {
        let mut blank_status = CookieInclusionStatus::default();
        let status = status.unwrap_or(&mut blank_status);
        *status = CookieInclusionStatus::default();

        if !is_token_string(name) || !is_value_string(value) || !is_value_string(path) {
            status.add_exclusion_reason(ExclusionReason::DisallowedCharacter);
        }

        if env
            .features
            .is_enabled(&net_base_s3::features::DISALLOW_NON_ASCII_COOKIES)
            && (!name.is_ascii() || !value.is_ascii())
        {
            status.add_exclusion_reason(ExclusionReason::DisallowedCharacter);
        }

        if let Err(reason) =
            ParsedCookie::is_valid_cookie_name_value_pair(name.as_bytes(), value.as_bytes())
        {
            status.add_exclusion_reason(match reason {
                parsed_cookie::ExclusionReason::NoCookieContent => ExclusionReason::NoCookieContent,
                parsed_cookie::ExclusionReason::NameValuePairExceedsMaxSize => {
                    ExclusionReason::NameValuePairExceedsMaxSize
                }
                parsed_cookie::ExclusionReason::DisallowedCharacter => {
                    ExclusionReason::DisallowedCharacter
                }
            });
        }

        let mut domain_is_valid = true;
        if !is_value_string(domain) {
            status.add_exclusion_reason(ExclusionReason::InvalidDomain);
            domain_is_valid = false;
        }
        if !ParsedCookie::cookie_attribute_value_has_valid_char_set(domain.as_bytes()) {
            status.add_exclusion_reason(ExclusionReason::InvalidDomain);
            domain_is_valid = false;
        }
        if !ParsedCookie::cookie_attribute_value_has_valid_size(domain.as_bytes()) {
            status.add_exclusion_reason(ExclusionReason::AttributeValueExceedsMaxSize);
            domain_is_valid = false;
        }
        let domain_attribute = if domain_is_valid { domain } else { "" };

        let mut cookie_domain: Option<String> = None;
        let url_host = String::from_utf8_lossy(&url.get_host()).into_owned();
        if !cookie_util::domain_is_host_only(&url_host) {
            status.add_exclusion_reason(ExclusionReason::InvalidDomain);
        } else {
            cookie_domain =
                cookie_util::get_cookie_domain_with_string(env, url, domain_attribute, status);
            if cookie_domain.is_none() {
                status.add_exclusion_reason(ExclusionReason::InvalidDomain);
            }
        }

        let mut source_scheme = CookieSourceScheme::NonSecure;
        if !url.is_valid() {
            status.add_exclusion_reason(ExclusionReason::InvalidDomain);
        } else {
            source_scheme = if secure || url.scheme_is_cryptographic() {
                CookieSourceScheme::Secure
            } else {
                CookieSourceScheme::NonSecure
            };
            if source_scheme == CookieSourceScheme::Secure && !url.scheme_is_cryptographic() {
                status.add_warning_reason(WarningReason::TentativelyAllowingSecureSourceScheme);
            }
        }

        let source_port = Self::get_and_adjust_port_for_trustworthy_urls(env.deps, url, secure);
        let cookie_path = cookie_util::canon_path_with_string(url, path);
        let encoded_cookie_path = cookie_util::canonicalize_path_text(&cookie_path);
        if !path.is_empty() {
            if cookie_path != path {
                status.add_exclusion_reason(ExclusionReason::InvalidPath);
            } else if !ParsedCookie::cookie_attribute_value_has_valid_size(
                encoded_cookie_path.as_bytes(),
            ) {
                status.add_exclusion_reason(ExclusionReason::AttributeValueExceedsMaxSize);
            }
        }

        let prefix = prefix_of(name);
        if !cookie_util::is_cookie_prefix_valid(
            env.deps,
            prefix,
            Some(url),
            secure,
            http_only,
            domain_attribute,
            &cookie_path,
        ) {
            status.add_exclusion_reason(ExclusionReason::InvalidPrefix);
        }
        if name.is_empty() && cookie_util::has_hidden_prefix_name(value) {
            status.add_exclusion_reason(ExclusionReason::InvalidPrefix);
        }
        if name.is_empty()
            && env
                .features
                .is_enabled(&net_base_s3::features::COOKIE_PARSE_REJECT_EMPTY_NAME_AMBIGUOUS)
            && value.contains('=')
        {
            status.add_exclusion_reason(ExclusionReason::AmbiguousSerialization);
        }
        if !cookie_util::is_cookie_partitioned_valid(Some(url), secure, partition_key.as_ref()) {
            status.add_exclusion_reason(ExclusionReason::InvalidPartitioned);
        }
        if !last_access_time.is_null() && creation_time.is_null() {
            status.add_exclusion_reason(ExclusionReason::FailureToStore);
        }

        let expiration_time = Self::validate_and_adjust_expiry_date(
            env,
            expiration_time,
            creation_time,
            source_scheme,
        );

        if !status.is_include() {
            return None;
        }

        Some(Self::new(
            name.to_owned(),
            value.to_owned(),
            cookie_domain.unwrap_or_default(),
            encoded_cookie_path,
            creation_time,
            expiration_time,
            last_access_time,
            // `last_update` is the current time.
            env.now,
            secure,
            http_only,
            same_site,
            priority,
            partition_key,
            source_scheme,
            source_port,
            CookieSourceType::Other,
        ))
    }

    /// `FromStorage()`: rebuilds a cookie from the database. Returns `None`
    /// if the stored data is not canonical.
    #[allow(clippy::too_many_arguments)]
    pub fn from_storage<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        name: String,
        value: String,
        domain: String,
        path: String,
        creation: Time,
        expiration: Time,
        last_access: Time,
        last_update: Time,
        secure: bool,
        httponly: bool,
        same_site: CookieSameSite,
        priority: CookiePriority,
        partition_key: Option<CookiePartitionKey>,
        source_scheme: CookieSourceScheme,
        source_port: i32,
        source_type: CookieSourceType,
        call_site: CanonicalCookieFromStorageCallSite,
    ) -> Option<Self> {
        if !Self::is_canonical_for_from_storage_inner(
            env,
            &name,
            &value,
            &domain,
            &path,
            creation,
            last_access,
            secure,
            httponly,
            partition_key.as_ref(),
        )
        .is_ok()
        {
            return None;
        }
        let valid_cookie_name_value_pair =
            ParsedCookie::is_valid_cookie_name_value_pair(name.as_bytes(), value.as_bytes())
                .is_ok();
        if call_site == CanonicalCookieFromStorageCallSite::IosSystemCookieUtil {
            if !valid_cookie_name_value_pair {
                return None;
            }
        } else {
            maybe_record_from_storage_with_valid_length_histogram(
                env,
                call_site,
                valid_cookie_name_value_pair,
            );
        }
        let validated_port = CookieBase::validate_and_adjust_source_port(source_port);
        Some(Self::new(
            name,
            value,
            domain,
            path,
            creation,
            expiration,
            last_access,
            last_update,
            secure,
            httponly,
            same_site,
            priority,
            partition_key,
            source_scheme,
            validated_port,
            source_type,
        ))
    }

    /// `CreateUnsafeCookieForTesting()`: nothing is checked.
    #[allow(clippy::too_many_arguments)]
    pub fn create_unsafe_cookie_for_testing(
        name: &str,
        value: &str,
        domain: &str,
        path: &str,
        creation: Time,
        expiration: Time,
        last_access: Time,
        last_update: Time,
        secure: bool,
        httponly: bool,
        same_site: CookieSameSite,
        priority: CookiePriority,
        source_type: CookieSourceType,
        partition_key: Option<CookiePartitionKey>,
        source_scheme: CookieSourceScheme,
        source_port: i32,
    ) -> Self {
        Self::new(
            name.to_owned(),
            value.to_owned(),
            domain.to_owned(),
            path.to_owned(),
            creation,
            expiration,
            last_access,
            last_update,
            secure,
            httponly,
            same_site,
            priority,
            partition_key,
            source_scheme,
            source_port,
            source_type,
        )
    }

    /// `CreateForTesting()`: the same as `create`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_for_testing<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        url: &GURL,
        cookie_line: &str,
        creation_time: Time,
        source_type: CookieSourceType,
        server_time: Option<Time>,
        cookie_partition_key: Option<CookiePartitionKey>,
        status: Option<&mut CookieInclusionStatus>,
    ) -> Option<Self> {
        Self::create(
            env,
            url,
            cookie_line,
            creation_time,
            server_time,
            cookie_partition_key,
            source_type,
            status,
        )
    }

    /// `Value()`.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// `ValueSize()`, in bytes.
    pub fn value_size(&self) -> usize {
        self.value.len()
    }

    /// `ExpiryDate()`.
    pub fn expiry_date(&self) -> Time {
        self.expiry_date
    }

    /// `LastAccessDate()`.
    pub fn last_access_date(&self) -> Time {
        self.last_access_date
    }

    /// `LastUpdateDate()`.
    pub fn last_update_date(&self) -> Time {
        self.last_update_date
    }

    /// `IsPersistent()`.
    pub fn is_persistent(&self) -> bool {
        !self.expiry_date.is_null()
    }

    /// `Priority()`.
    pub fn priority(&self) -> CookiePriority {
        self.priority
    }

    /// `SourceType()`.
    pub fn source_type(&self) -> CookieSourceType {
        self.source_type
    }

    /// `IsExpired()`.
    pub fn is_expired(&self, current: Time) -> bool {
        !self.expiry_date.is_null() && current >= self.expiry_date
    }

    /// `IsValueEqual(cc)`.
    pub fn is_value_equal_to_cookie(&self, cc: &CanonicalCookie) -> bool {
        self.value_size() == cc.value_size() && self.value == cc.value
    }

    /// `IsValueEqual(value_string)`.
    pub fn is_value_equal(&self, value_string: &str) -> bool {
        self.value_size() == value_string.len() && self.value == value_string
    }

    /// `IsEquivalent(ecc)`: the same key.
    pub fn is_equivalent<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>, ecc: &Self) -> bool {
        self.ref_unique_key(env) == ecc.ref_unique_key(env)
    }

    /// `operator<=>`: orders the cookies by their keys.
    pub fn unique_cmp<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>, other: &Self) -> Ordering {
        self.ref_unique_key(env).cmp(&other.ref_unique_key(env))
    }

    /// `operator==`: true if the keys are equal.
    pub fn unique_eq<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>, other: &Self) -> bool {
        self.ref_unique_key(env) == other.ref_unique_key(env)
    }

    /// `IsEquivalentForSecureCookieMatching()`.
    pub fn is_equivalent_for_secure_cookie_matching<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        secure_cookie: &Self,
    ) -> bool {
        let same_partition_key = self.partition_key() == secure_cookie.partition_key();
        let same_name = self.name() == secure_cookie.name();
        let domain_match = net_base_s1::url_util::is_subdomain_of(
            &self.domain_without_dot(),
            &secure_cookie.domain_without_dot(),
        ) || net_base_s1::url_util::is_subdomain_of(
            &secure_cookie.domain_without_dot(),
            &self.domain_without_dot(),
        );
        let path_match = secure_cookie.is_on_path(self.path());
        let equivalent = same_partition_key && same_name && domain_match && path_match;
        let _ = env;
        equivalent
    }

    /// `IsProbablyEquivalentTo()`: the same data, except the value.
    pub fn is_probably_equivalent_to(&self, other: &Self) -> bool {
        self.last_update_date == other.last_update_date
            && self.last_access_date == other.last_access_date
            && self.expiry_date == other.expiry_date
            && self.creation_date() == other.creation_date()
            && self.secure_attribute() == other.secure_attribute()
            && self.is_http_only() == other.is_http_only()
            && self.same_site() == other.same_site()
            && self.priority == other.priority
            && self.partition_key() == other.partition_key()
            && self.name() == other.name()
            && self.domain() == other.domain()
            && self.path() == other.path()
            && self.source_scheme() == other.source_scheme()
            && self.source_port() == other.source_port()
            && self.source_type == other.source_type
    }

    /// `HasEquivalentDataMembers()`.
    pub fn has_equivalent_data_members(&self, other: &Self) -> bool {
        self.is_probably_equivalent_to(other) && self.is_value_equal_to_cookie(other)
    }

    /// `IsWebEquivalentTo()`.
    pub fn is_web_equivalent_to<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        other: &Self,
    ) -> bool {
        self.is_equivalent(env, other)
            && self.is_secure(env) == other.is_secure(env)
            && self.same_site() == other.same_site()
            && self.is_http_only() == other.is_http_only()
            && self.expiry_date == other.expiry_date
            && self.is_value_equal_to_cookie(other)
    }

    /// `SetLastAccessDate()`.
    pub fn set_last_access_date(&mut self, date: Time) {
        self.last_access_date = date;
    }

    /// `DebugString()`.
    pub fn debug_string(&self) -> String {
        format!(
            "name: {} value: {} domain: {} path: {} creation: {}",
            self.name(),
            self.value(),
            self.domain(),
            self.path(),
            self.creation_date().to_time_t()
        )
    }

    /// `ParseExpiration()`: the expiry date of a parsed `Set-Cookie` line.
    pub fn parse_expiration<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        pc: &ParsedCookie,
        current: Time,
        server_time: Time,
    ) -> Time {
        if let Some(max_age_bytes) = pc.max_age() {
            let max_age_str = text(max_age_bytes);
            env.histograms.record(
                "Cookie.Parse.MaxAgeHasLeadingPlus",
                i64::from(max_age_str.starts_with('+')),
            );
            if let Some(max_age) = cookie_util::parse_cookie_max_age(env.features, &max_age_str) {
                if max_age <= TimeDelta::ZERO {
                    return Time::from_origin(TimeDelta::MIN);
                }
                return current + max_age;
            }
        }
        let expires = match pc.expires() {
            Some(expires) if !expires.is_empty() => text(expires),
            _ => return Time::default(),
        };
        let parsed_expiry = cookie_util::parse_cookie_expiration_time(&expires);
        if parsed_expiry.is_null() {
            return Time::default();
        }
        parsed_expiry + (current - server_time)
    }

    /// `ValidateAndAdjustExpiryDate()`: clips the expiry to the maximum age
    /// of the cookie.
    pub fn validate_and_adjust_expiry_date<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        expiry_date: Time,
        creation_date: Time,
        scheme: CookieSourceScheme,
    ) -> Time {
        if expiry_date.is_null() {
            return expiry_date;
        }
        let fixed_creation_date = if creation_date.is_null() {
            env.now
        } else {
            creation_date
        };
        let maximum_expiry_date =
            if !cookie_util::is_time_limited_insecure_cookies_enabled(env.features)
                || scheme == CookieSourceScheme::Secure
            {
                fixed_creation_date + TimeDelta::from_days(400)
            } else {
                fixed_creation_date + TimeDelta::from_hours(3)
            };
        if expiry_date > maximum_expiry_date {
            return maximum_expiry_date;
        }
        expiry_date
    }

    /// `IsCanonical()`: whether the cookie data is consistent.
    pub fn is_canonical<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>) -> CanonicalizationResult {
        Self::is_canonical_static(
            env,
            self.name(),
            self.value(),
            self.domain(),
            self.path(),
            self.creation_date(),
            self.expiry_date,
            self.last_access_date,
            self.secure_attribute(),
            self.is_http_only(),
            self.partition_key(),
            self.source_scheme(),
        )
    }

    /// `IsCanonicalForFromStorage()`.
    pub fn is_canonical_for_from_storage<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
    ) -> CanonicalizationResult {
        Self::is_canonical_for_from_storage_inner(
            env,
            self.name(),
            self.value(),
            self.domain(),
            self.path(),
            self.creation_date(),
            self.last_access_date,
            self.secure_attribute(),
            self.is_http_only(),
            self.partition_key(),
        )
    }

    /// The private `IsCanonical` with all the data, including the expiry date.
    #[allow(clippy::too_many_arguments)]
    fn is_canonical_static<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        name: &str,
        value: &str,
        domain: &str,
        path: &str,
        creation_date: Time,
        expiry_date: Time,
        last_access_date: Time,
        is_secure: bool,
        is_http_only: bool,
        partition_key: Option<&CookiePartitionKey>,
        source_scheme: CookieSourceScheme,
    ) -> CanonicalizationResult {
        if Self::validate_and_adjust_expiry_date(env, expiry_date, creation_date, source_scheme)
            != expiry_date
        {
            return CanonicalizationResult::fail(CanonicalizationFailure::InvalidExpiryDate);
        }
        Self::is_canonical_for_from_storage_inner(
            env,
            name,
            value,
            domain,
            path,
            creation_date,
            last_access_date,
            is_secure,
            is_http_only,
            partition_key,
        )
    }

    /// `IsCanonicalForFromStorage()` for the given data.
    #[allow(clippy::too_many_arguments)]
    fn is_canonical_for_from_storage_inner<D: UrlFunctions>(
        env: &CookieEnv<'_, D>,
        name: &str,
        value: &str,
        domain: &str,
        path: &str,
        creation_date: Time,
        last_access_date: Time,
        is_secure: bool,
        is_http_only: bool,
        partition_key: Option<&CookiePartitionKey>,
    ) -> CanonicalizationResult {
        if !is_token_string(name) {
            return CanonicalizationResult::fail(CanonicalizationFailure::UnparseableName);
        }
        if !ParsedCookie::value_matches_parsed_value(value.as_bytes()) {
            return CanonicalizationResult::fail(CanonicalizationFailure::UnparseableValue);
        }
        if !ParsedCookie::is_valid_cookie_name(name.as_bytes()) {
            return CanonicalizationResult::fail(CanonicalizationFailure::InvalidName);
        }
        if !ParsedCookie::is_valid_cookie_value(value.as_bytes()) {
            return CanonicalizationResult::fail(CanonicalizationFailure::InvalidValue);
        }
        if !last_access_date.is_null() && creation_date.is_null() {
            return CanonicalizationResult::fail(
                CanonicalizationFailure::InconsistentCreationAndLastAccessDate,
            );
        }
        if env
            .features
            .is_enabled(&net_base_s3::features::DISALLOW_NON_ASCII_COOKIES)
            && (!name.is_ascii() || !value.is_ascii())
        {
            return CanonicalizationResult::fail(
                CanonicalizationFailure::NonAsciiCharactersDisallowed,
            );
        }
        let canonical_domain = net_base_s1::url_util::canonicalize_host(
            env.idna,
            domain,
            &mut url_s1::url_canon::CanonHostInfo::default(),
        );
        if canonical_domain != domain {
            return CanonicalizationResult::fail(CanonicalizationFailure::InvalidDomain);
        }
        if path.is_empty() || !path.starts_with('/') {
            return CanonicalizationResult::fail(CanonicalizationFailure::InvalidPath);
        }
        let prefix = prefix_of(name);
        if !cookie_util::is_cookie_prefix_valid(
            env.deps,
            prefix,
            None,
            is_secure,
            is_http_only,
            domain,
            path,
        ) {
            match prefix {
                CookiePrefix::Host => {
                    return CanonicalizationResult::fail(CanonicalizationFailure::InvalidHostPrefix)
                }
                CookiePrefix::Secure => {
                    return CanonicalizationResult::fail(
                        CanonicalizationFailure::InvalidSecurePrefix,
                    )
                }
                CookiePrefix::Http => {
                    return CanonicalizationResult::fail(CanonicalizationFailure::InvalidHttpPrefix)
                }
                CookiePrefix::HostHttp => {
                    return CanonicalizationResult::fail(
                        CanonicalizationFailure::InvalidHostHttpPrefix,
                    )
                }
                CookiePrefix::None => {}
            }
        }
        if name.is_empty() && cookie_util::has_hidden_prefix_name(value) {
            return CanonicalizationResult::fail(
                CanonicalizationFailure::EmptyNameWithHiddenPrefix,
            );
        }
        if name.is_empty()
            && env
                .features
                .is_enabled(&net_base_s3::features::COOKIE_PARSE_REJECT_EMPTY_NAME_AMBIGUOUS)
            && value.contains('=')
        {
            return CanonicalizationResult::fail(
                CanonicalizationFailure::EmptyNameWithAmbiguousValue,
            );
        }
        if partition_key.is_some() && !has_nonce(partition_key) && !is_secure {
            return CanonicalizationResult::fail(CanonicalizationFailure::PartitionedInsecure);
        }
        CanonicalizationResult::pass()
    }

    /// `IsEffectivelySameSiteNone()`.
    pub fn is_effectively_same_site_none<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        access_semantics: CookieAccessSemantics,
    ) -> bool {
        self.get_effective_same_site(env, access_semantics)
            == CookieEffectiveSameSite::NoRestriction
    }

    /// `GetEffectiveSameSiteForTesting()`.
    pub fn get_effective_same_site_for_testing<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        access_semantics: CookieAccessSemantics,
    ) -> CookieEffectiveSameSite {
        self.get_effective_same_site(env, access_semantics)
    }

    /// `BuildCookieLine()` for a list of cookies.
    pub fn build_cookie_line(cookies: &[CanonicalCookie]) -> String {
        let mut cookie_line = String::new();
        for cookie in cookies {
            append_cookie_line_entry(cookie, &mut cookie_line);
        }
        cookie_line
    }

    /// `BuildCookieLine()` for a list of cookies with access results.
    pub fn build_cookie_line_for_access_results(cookies: &[CookieWithAccessResult]) -> String {
        let mut cookie_line = String::new();
        for cookie_with_access_result in cookies {
            append_cookie_line_entry(&cookie_with_access_result.cookie, &mut cookie_line);
        }
        cookie_line
    }

    /// `BuildCookieAttributesLine()`: the cookie with its attributes, as
    /// written in a `Set-Cookie` header.
    pub fn build_cookie_attributes_line(cookie: &CanonicalCookie) -> String {
        let mut cookie_line = String::new();
        // In Mozilla, if you set a cookie like "AAA", it will have an empty token
        // and a value of "AAA". When it sends the cookie back, it will send "AAA",
        // so we need to avoid sending "=AAA" for a blank token value.
        if !cookie.name().is_empty() {
            cookie_line.push_str(cookie.name());
            cookie_line.push('=');
        }
        cookie_line.push_str(cookie.value());
        if !cookie.domain().is_empty() {
            cookie_line.push_str("; domain=");
            cookie_line.push_str(cookie.domain());
        }
        if !cookie.path().is_empty() {
            cookie_line.push_str("; path=");
            cookie_line.push_str(cookie.path());
        }
        if cookie.expiry_date() != Time::default() {
            cookie_line.push_str("; expires=");
            cookie_line.push_str(&time_format_http(cookie.expiry_date()));
        }
        if cookie.secure_attribute() {
            cookie_line.push_str("; secure");
        }
        if cookie.is_http_only() {
            cookie_line.push_str("; httponly");
        }
        if cookie.is_partitioned() && !has_nonce(cookie.partition_key()) {
            cookie_line.push_str("; partitioned");
        }
        match cookie.same_site() {
            CookieSameSite::NoRestriction => cookie_line.push_str("; samesite=none"),
            CookieSameSite::LaxMode => cookie_line.push_str("; samesite=lax"),
            CookieSameSite::StrictMode => cookie_line.push_str("; samesite=strict"),
            // Nothing is appended if the samesite attribute was not set.
            CookieSameSite::Unspecified => {}
        }
        cookie_line
    }

    /// `GetAndAdjustPortForTrustworthyUrls()`.
    fn get_and_adjust_port_for_trustworthy_urls<D: UrlFunctions>(
        deps: &D,
        source_url: &GURL,
        url_is_trustworthy: bool,
    ) -> i32 {
        if !url_is_trustworthy || source_url.scheme_is_cryptographic() {
            return source_url.effective_int_port(deps);
        }
        if (source_url.scheme_is(b"http") || source_url.scheme_is(b"ws"))
            && source_url.effective_int_port(deps) == 80
        {
            return 443;
        }
        source_url.effective_int_port(deps)
    }

    /// `ref_unique_key()`: the key of the cookie, which borrows from it.
    pub fn ref_unique_key<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
    ) -> RefUniqueCookieKey<'_> {
        self.base.ref_unique_key(env)
    }
}

impl CookieBaseOps for CanonicalCookie {
    fn cookie_base(&self) -> &CookieBase {
        &self.base
    }

    /// `GetLaxAllowUnsafeThresholdAge()`.
    fn lax_allow_unsafe_threshold_age<D: UrlFunctions>(&self, env: &CookieEnv<'_, D>) -> TimeDelta {
        use net_base_s3::features::{
            SAME_SITE_DEFAULT_CHECKS_METHOD_RIGOROUSLY, SHORT_LAX_ALLOW_UNSAFE_THRESHOLD,
        };
        use net_cookies_s2::cookie_constants::{
            LAX_ALLOW_UNSAFE_MAX_AGE, SHORT_LAX_ALLOW_UNSAFE_MAX_AGE,
        };
        if env
            .features
            .is_enabled(&SAME_SITE_DEFAULT_CHECKS_METHOD_RIGOROUSLY)
        {
            TimeDelta::MIN
        } else if env.features.is_enabled(&SHORT_LAX_ALLOW_UNSAFE_THRESHOLD) {
            SHORT_LAX_ALLOW_UNSAFE_MAX_AGE
        } else {
            LAX_ALLOW_UNSAFE_MAX_AGE
        }
    }

    /// `PostIncludeForRequestURL()`: the subsampled histograms of the result.
    fn post_include_for_request_url<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        access_result: &CookieAccessResult,
        options_used: &CookieOptions,
    ) {
        if !(env.should_record_subsampled)() {
            return;
        }
        if access_result.status.is_include() {
            env.histograms.record(
                "Cookie.IncludedRequestEffectiveSameSite.Subsampled",
                access_result.effective_same_site as i64,
            );
        }
        let redirect_type_for_metrics = options_used
            .same_site_cookie_context
            .get_metadata_for_current_schemeful_mode()
            .redirect_type_bug_1221316;
        if redirect_type_for_metrics != ContextRedirectTypeBug1221316::Unset {
            env.histograms.record(
                "Cookie.CrossSiteRedirectType.Read.Subsampled",
                redirect_type_for_metrics as i64,
            );
        }
        if access_result
            .status
            .has_warning_reason(WarningReason::CrossSiteRedirectDowngradeChangesInclusion)
        {
            env.histograms.record(
                "Cookie.CrossSiteRedirectDowngradeChangesInclusion2.Read",
                cookie_same_site_to_cookie_same_site_for_metrics(self.same_site()),
            );
        }
    }

    /// `PostIsSetPermittedInContext()`: the subsampled histograms of the result.
    fn post_is_set_permitted_in_context<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        access_result: &CookieAccessResult,
        options_used: &CookieOptions,
    ) {
        if !(env.should_record_subsampled)() {
            return;
        }
        let redirect_type_for_metrics = options_used
            .same_site_cookie_context
            .get_metadata_for_current_schemeful_mode()
            .redirect_type_bug_1221316;
        if redirect_type_for_metrics != ContextRedirectTypeBug1221316::Unset {
            env.histograms.record(
                "Cookie.CrossSiteRedirectType.Write.Subsampled",
                redirect_type_for_metrics as i64,
            );
        }
        if access_result
            .status
            .has_warning_reason(WarningReason::CrossSiteRedirectDowngradeChangesInclusion)
        {
            env.histograms.record(
                "Cookie.CrossSiteRedirectDowngradeChangesInclusion2.Write.Subsampled",
                cookie_same_site_to_cookie_same_site_for_metrics(self.same_site()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::Time;
    use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
    use url_parse_s1::gurl;

    use super::*;
    use crate::test_support::Fixture;

    // The cookie time of the tests: the C++ tests use base::Time::Now().
    fn test_now() -> Time {
        Time::from_time_t(1_700_000_000)
    }

    // Ported from canonical_cookie_unittest.cc: BuildCookieAttributesLine.
    #[test]
    fn build_cookie_attributes_line() {
        let mut fixture = Fixture::new(test_now());
        let url = gurl("https://example.com/");
        let create = |fixture: &Fixture, line: &str, key: Option<CookiePartitionKey>| {
            CanonicalCookie::create_for_testing(
                &fixture.env(),
                &url,
                line,
                test_now(),
                CookieSourceType::Other,
                None,
                key,
                None,
            )
            .expect("the cookie is valid")
        };
        let cookie = create(&fixture, "A=B", None);
        assert_eq!(
            CanonicalCookie::build_cookie_attributes_line(&cookie),
            "A=B; domain=example.com; path=/"
        );
        // Nameless cookies are sent back without a prefixed '='.
        let cookie = create(&fixture, "C", None);
        assert_eq!(
            CanonicalCookie::build_cookie_attributes_line(&cookie),
            "C; domain=example.com; path=/"
        );
        // An empty name with a value that contains '=' is written as the spec
        // says, when the feature that rejects it is disabled.
        fixture.features.set_enabled(
            &net_base_s3::features::COOKIE_PARSE_REJECT_EMPTY_NAME_AMBIGUOUS,
            false,
        );
        let cookie = create(&fixture, "=H=I", None);
        assert_eq!(
            CanonicalCookie::build_cookie_attributes_line(&cookie),
            "H=I; domain=example.com; path=/"
        );
        fixture.features = chromium_base::feature::FeatureList::default();
        // All attributes.
        let key = CookiePartitionKey::from_url_for_testing(
            fixture.env().deps,
            fixture.env().suffixes,
            &url,
            AncestorChainBit::SameSite,
            None,
        );
        let cookie = create(
            &fixture,
            "A=B; domain=.example.com; path=/; secure; httponly; partitioned; samesite=lax",
            Some(key),
        );
        assert_eq!(
            CanonicalCookie::build_cookie_attributes_line(&cookie),
            "A=B; domain=.example.com; path=/; secure; httponly; partitioned; samesite=lax"
        );
    }
}
