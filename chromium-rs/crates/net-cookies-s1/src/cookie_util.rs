// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_util.h` and `cookie_util.cc`: helpers for domains,
//! paths, prefixes, the `Cookie` and `Set-Cookie` lines, and the SameSite
//! context of a request.
//!
//! The C++ reads global state: the feature flags, the public suffix list, the
//! IDNA tables, the URL functions and the clock. They are passed in a
//! `CookieEnv`. The histograms are passed there too.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_as_string_piece, PrivateRegistryFilter, SuffixSet,
};
use net_base_s1::url_util::{canonicalize_host, is_canonicalized_host_compliant, is_localhost};
use net_base_s3::features::{
    COOKIE_DOMAIN_REJECT_NON_ASCII, COOKIE_IGNORE_MAX_AGE_WITH_LEADING_PLUS,
    COOKIE_SAME_SITE_CONSIDERS_REDIRECT_CHAIN, ENABLE_PORT_BOUND_COOKIES,
    ENABLE_SCHEME_BOUND_COOKIES, FORCE_THIRD_PARTY_COOKIE_BLOCKING,
    THIRD_PARTY_STORAGE_PARTITIONING, TIME_LIMITED_INSECURE_COOKIES,
};
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    reduce_port_range_for_cookie_histogram, CookieAccessScheme, CookiePrefix, CookieSourceScheme,
};
use net_cookies_s2::cookie_inclusion_status::CookieInclusionStatus;
use net_cookies_s2::cookie_options::{
    ContextDowngradeType, ContextMetadata, ContextRedirectTypeBug1221316, ContextType, HttpMethod,
    SameSiteCookieContext,
};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use parsed_cookie::ParsedCookie;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s1::url_canon::CanonHostInfo;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

use crate::canonical_cookie::{CanonicalCookie, CookieList, CookieWithAccessResult};

/// `kVlogPerCookieMonster`.
pub const VLOG_PER_COOKIE_MONSTER: i32 = 1;
/// `kVlogSetCookies`.
pub const VLOG_SET_COOKIES: i32 = 7;
/// `kVlogGarbageCollection`.
pub const VLOG_GARBAGE_COLLECTION: i32 = 5;

/// `cookie_util::StorageAccessStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StorageAccessStatus {
    /// The context has no unpartitioned cookie access, and no `storage-access`
    /// permission.
    None = 0,
    /// The context has the `storage-access` permission, but has not opted in
    /// to using it, and has no other unpartitioned cookie access.
    Inactive = 1,
    /// The context has unpartitioned cookie access.
    Active = 2,
}

/// Everything that the C++ takes from globals, for one call.
pub struct CookieEnv<'a, D: UrlFunctions> {
    /// The URL functions, `Url::default()` in the tests.
    pub deps: &'a D,
    /// The IDNA tables, for the canonicalization of hosts.
    pub idna: &'a dyn Idna,
    /// The public suffix list.
    pub suffixes: &'a dyn SuffixSet,
    /// The feature flags.
    pub features: &'a chromium_base::feature::FeatureList,
    /// The current time, `base::Time::Now()`.
    pub now: Time,
    /// The histograms that the code records.
    pub histograms: &'a Histograms,
    /// `base::ShouldRecordSubsampledMetric()`: whether this call records its
    /// subsampled histograms.
    pub should_record_subsampled: &'a dyn Fn() -> bool,
}

/// `base::Time::FromInternalValue(1)`: the earliest time that is not null.
fn min_non_null_time() -> Time {
    Time::from_origin(TimeDelta::from_micros(1))
}

/// `base::Time::kExplodedMinYear` on the platforms other than Windows.
const EXPLODED_MIN_YEAR: i64 = i32::MIN as i64;
/// `base::Time::kExplodedMaxYear` on the platforms other than Windows.
const EXPLODED_MAX_YEAR: i64 = i32::MAX as i64;

/// A broken-down UTC time, as `base::Time::Exploded` (the fields used here).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Exploded {
    year: i64,
    month: i64,
    day_of_month: i64,
    hour: i64,
    minute: i64,
    second: i64,
}

impl Exploded {
    /// `HasValidValues()`.
    fn has_valid_values(&self) -> bool {
        (1..=12).contains(&self.month)
            && (1..=31).contains(&self.day_of_month)
            && (0..=23).contains(&self.hour)
            && (0..=59).contains(&self.minute)
            && (0..=60).contains(&self.second)
    }
}

/// Whether `year` is a leap year in the proleptic Gregorian calendar.
fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// `base::Time::FromUTCExploded()`: the time of a broken-down UTC time, or
/// `None` if the fields do not form a date that exists.
fn from_utc_exploded(exploded: &Exploded) -> Option<Time> {
    if !exploded.has_valid_values() {
        return None;
    }
    let days_in_month = match exploded.month {
        2 if is_leap_year(exploded.year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if exploded.day_of_month > days_in_month {
        return None;
    }
    // Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    let y = if exploded.month <= 2 {
        exploded.year - 1
    } else {
        exploded.year
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (exploded.month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + exploded.day_of_month - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days * 86_400 + exploded.hour * 3_600 + exploded.minute * 60 + exploded.second;
    let micros = seconds.checked_mul(1_000_000)?;
    Some(Time::UNIX_EPOCH + TimeDelta::from_micros(micros))
}

/// `SaturatedTimeFromUTCExploded()`: the time of a broken-down UTC time,
/// clipped to the range of the platform. `None` if the fields are invalid.
fn saturated_time_from_utc_exploded(exploded: &Exploded) -> Option<Time> {
    if let Some(out) = from_utc_exploded(exploded) {
        // Do not return the null time on success.
        return Some(if out.is_null() {
            min_non_null_time()
        } else {
            out
        });
    }
    if !exploded.has_valid_values() {
        return None;
    }
    if exploded.year > EXPLODED_MAX_YEAR {
        return Some(Time::MAX);
    }
    if exploded.year < EXPLODED_MIN_YEAR {
        return Some(min_non_null_time());
    }
    None
}

/// `CookieMonster::CookieSorter()`: longest path first, then the oldest.
pub(crate) fn cookie_sorter(cc1: &CanonicalCookie, cc2: &CanonicalCookie) -> bool {
    // Mozilla sorts on the path length (longest first), and then it sorts by
    // creation time (oldest first). The RFC says the sort order for the
    // domain attribute is undefined.
    if cc1.path().len() == cc2.path().len() {
        return cc1.creation_date() < cc2.creation_date();
    }
    cc1.path().len() > cc2.path().len()
}

/// `CookieWithAccessResultSorter()`.
fn cookie_with_access_result_sorter(
    a: &CookieWithAccessResult,
    b: &CookieWithAccessResult,
) -> bool {
    cookie_sorter(&a.cookie, &b.cookie)
}

/// `kPrefixes`: the prefixes in the order they are tried.
const PREFIXES: [(&str, CookiePrefix); 4] = [
    ("__Secure-", CookiePrefix::Secure),
    ("__Host-Http-", CookiePrefix::HostHttp),
    ("__Http-", CookiePrefix::Http),
    ("__Host-", CookiePrefix::Host),
];

/// The result of `ComputeSameSiteContext`.
#[derive(Clone, Copy, Debug, Default)]
struct ComputeSameSiteContextResult {
    context_type: ContextType,
    metadata: ContextMetadata,
}

/// `MakeSameSiteCookieContext()`.
fn make_same_site_cookie_context(
    result: ComputeSameSiteContextResult,
    schemeful_result: ComputeSameSiteContextResult,
) -> SameSiteCookieContext {
    SameSiteCookieContext {
        context: result.context_type,
        schemeful_context: schemeful_result.context_type,
        metadata: result.metadata,
        schemeful_metadata: schemeful_result.metadata,
    }
}

/// `ComputeContextRedirectTypeBug1221316()`.
fn compute_context_redirect_type_bug_1221316(
    url_chain_is_length_one: bool,
    same_site_initiator: bool,
    site_for_cookies_is_same_site: bool,
    same_site_redirect_chain: bool,
) -> ContextRedirectTypeBug1221316 {
    if url_chain_is_length_one {
        return ContextRedirectTypeBug1221316::NoRedirect;
    }
    if !same_site_initiator || !site_for_cookies_is_same_site {
        return ContextRedirectTypeBug1221316::CrossSiteRedirect;
    }
    if !same_site_redirect_chain {
        return ContextRedirectTypeBug1221316::PartialSameSiteRedirect;
    }
    ContextRedirectTypeBug1221316::AllSameSiteRedirect
}

/// `ComputeSameSiteContext()`.
#[allow(clippy::too_many_arguments)]
fn compute_same_site_context<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url_chain: &[GURL],
    site_for_cookies: &SiteForCookies,
    initiator: Option<&Origin>,
    is_http: bool,
    is_main_frame_navigation: bool,
    compute_schemefully: bool,
) -> ComputeSameSiteContextResult {
    debug_assert!(!url_chain.is_empty());
    let request_url = &url_chain[url_chain.len() - 1];
    let is_same_site_with_site_for_cookies = |url: &GURL| {
        site_for_cookies.is_first_party_with_schemeful_mode(
            env.deps,
            env.suffixes,
            url,
            compute_schemefully,
        )
    };
    let site_for_cookies_is_same_site = is_same_site_with_site_for_cookies(request_url);

    // Defaults to a cross-site context type.
    let mut result = ComputeSameSiteContextResult {
        context_type: ContextType::CrossSite,
        metadata: ContextMetadata::default(),
    };

    // Create a SiteForCookies object from the initiator so that
    // `is_first_party_with_schemeful_mode` can be reused.
    let same_site_initiator = match initiator {
        None => true,
        Some(origin) => SiteForCookies::from_origin(env.deps, env.suffixes, origin)
            .is_first_party_with_schemeful_mode(
                env.deps,
                env.suffixes,
                request_url,
                compute_schemefully,
            ),
    };

    // Record when the request had a null initiator.
    result.metadata.has_null_initiator = initiator.is_none();

    // Check that the URLs in the redirect chain are all same-site with the
    // site_for_cookies, and hence same-site with the request URL.
    let same_site_redirect_chain =
        url_chain.len() == 1 || url_chain.iter().all(is_same_site_with_site_for_cookies);

    result.metadata.redirect_type_bug_1221316 = compute_context_redirect_type_bug_1221316(
        url_chain.len() == 1,
        same_site_initiator,
        site_for_cookies_is_same_site,
        same_site_redirect_chain,
    );

    if !site_for_cookies_is_same_site {
        return result;
    }

    // Whether the context would be SameSite=Strict if redirect chains were not
    // considered, but is different after considering them.
    let mut cross_site_redirect_downgraded_from_strict = false;
    // The kCookieSameSiteConsidersRedirectChain feature overrides the result
    // and uses SameSite=Strict.
    let mut use_strict = false;
    if same_site_initiator {
        if same_site_redirect_chain {
            result.context_type = ContextType::SameSiteStrict;
            return result;
        }
        cross_site_redirect_downgraded_from_strict = true;
        // The result is not returned yet: the metadata depends on the rest of
        // the logic below.
        use_strict = !env
            .features
            .is_enabled(&COOKIE_SAME_SITE_CONSIDERS_REDIRECT_CHAIN);
    }

    if !is_http || is_main_frame_navigation {
        if cross_site_redirect_downgraded_from_strict {
            result.metadata.cross_site_redirect_downgrade = ContextDowngradeType::StrictToLax;
        }
        result.context_type = if use_strict {
            ContextType::SameSiteStrict
        } else {
            ContextType::SameSiteLax
        };
        return result;
    }

    if cross_site_redirect_downgraded_from_strict {
        result.metadata.cross_site_redirect_downgrade = ContextDowngradeType::StrictToCross;
    }
    result.context_type = if use_strict {
        ContextType::SameSiteStrict
    } else {
        ContextType::CrossSite
    };
    result
}

/// `NormalizeStrictToLaxForSet()`.
fn normalize_strict_to_lax_for_set(result: &mut ComputeSameSiteContextResult) {
    if result.context_type == ContextType::SameSiteStrict {
        result.context_type = ContextType::SameSiteLax;
    }
    match result.metadata.cross_site_redirect_downgrade {
        ContextDowngradeType::StrictToLax => {
            result.metadata.cross_site_redirect_downgrade = ContextDowngradeType::NoDowngrade;
        }
        ContextDowngradeType::StrictToCross => {
            result.metadata.cross_site_redirect_downgrade = ContextDowngradeType::LaxToCross;
        }
        _ => {}
    }
}

/// `ComputeSameSiteContextForSet()`.
fn compute_same_site_context_for_set<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url_chain: &[GURL],
    site_for_cookies: &SiteForCookies,
    initiator: Option<&Origin>,
    is_http: bool,
    is_main_frame_navigation: bool,
) -> SameSiteCookieContext {
    let mut result = compute_same_site_context(
        env,
        url_chain,
        site_for_cookies,
        initiator,
        is_http,
        is_main_frame_navigation,
        false,
    );
    let mut schemeful_result = compute_same_site_context(
        env,
        url_chain,
        site_for_cookies,
        initiator,
        is_http,
        is_main_frame_navigation,
        true,
    );
    normalize_strict_to_lax_for_set(&mut result);
    normalize_strict_to_lax_for_set(&mut schemeful_result);
    make_same_site_cookie_context(result, schemeful_result)
}

/// The `Set-Cookie` and `Cookie` helpers that do not need the environment.
///
/// `IsCookieUrlHostValid()`.
pub fn is_cookie_url_host_valid<D: UrlFunctions>(env: &CookieEnv<'_, D>, url: &GURL) -> bool {
    let is_webby_scheme = url.scheme_is_http_or_https() || url.scheme_is_ws_or_wss();
    if !is_webby_scheme || url.host_is_ip_address(env.deps) {
        return true;
    }
    is_canonicalized_host_compliant(&String::from_utf8_lossy(url.host()))
}

/// `DomainIsHostOnly()`: a domain without a leading dot.
pub fn domain_is_host_only(domain_string: &str) -> bool {
    domain_string.is_empty() || !domain_string.starts_with('.')
}

/// `CookieDomainAsHost()`: the domain without its leading dot, if it has one.
pub fn cookie_domain_as_host(cookie_domain: &str) -> String {
    if domain_is_host_only(cookie_domain) {
        return cookie_domain.to_owned();
    }
    cookie_domain[1..].to_owned()
}

/// `GetEffectiveDomain()`. For the web schemes, the domain and its registry.
pub fn get_effective_domain<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    scheme: &str,
    host: &str,
) -> String {
    if scheme == "http" || scheme == "https" || scheme == "ws" || scheme == "wss" {
        return get_domain_and_registry_as_string_piece(
            env.deps,
            env.suffixes,
            host,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
        .to_owned();
    }
    cookie_domain_as_host(host)
}

/// `ASCII` test of `base::IsStringASCII`.
fn is_ascii(text: &str) -> bool {
    text.is_ascii()
}

/// `GetCookieDomainWithString()`: the domain of a cookie set from `url`, with
/// its `Domain` attribute `domain_string`. `None` if it is not allowed.
pub fn get_cookie_domain_with_string<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url: &GURL,
    domain_string: &str,
    status: &mut CookieInclusionStatus,
) -> Option<String> {
    use net_cookies_s2::cookie_inclusion_status::{ExclusionReason, WarningReason};

    // Disallow non-ASCII domain names.
    if !is_ascii(domain_string) {
        if env.features.is_enabled(&COOKIE_DOMAIN_REJECT_NON_ASCII) {
            status.add_exclusion_reason(ExclusionReason::DomainNonAscii);
            return None;
        }
        status.add_warning_reason(WarningReason::DomainNonAscii);
    }

    let url_host_bytes = url.host();
    let url_host = String::from_utf8_lossy(url_host_bytes).into_owned();

    // Disallow invalid hostnames containing multiple dots at the end: a name
    // ending in `..` has an empty label in the penultimate position.
    if url_host.ends_with("..") {
        return None;
    }

    let is_host_ip = url.host_is_ip_address(env.deps);
    let domain_matches_host = url_host.eq_ignore_ascii_case(domain_string)
        || (domain_string.starts_with('.') && url_host.eq_ignore_ascii_case(&domain_string[1..]));

    // If no domain was specified, default to a host cookie. An IP address
    // that matches the URL's host is a host cookie as well, and a leading dot
    // is ignored.
    if domain_string.is_empty() || (is_host_ip && domain_matches_host) {
        if url.is_standard() {
            Some(url_host.clone())
        } else {
            // There is no standard for canonicalizing an opaque hostname of a
            // non-special URL, so the host is canonicalized as is.
            let mut ignored = CanonHostInfo::default();
            let result = canonicalize_host(env.idna, &url_host, &mut ignored);
            // A canonical result with a leading dot is not a host.
            if result.starts_with('.') {
                return None;
            }
            if result.is_empty() && !url_host.is_empty() {
                // Non-special domains that cannot be canonicalized are rejected.
                return None;
            }
            debug_assert!(domain_is_host_only(&result));
            Some(result)
        }
    } else if is_host_ip {
        // IP addresses without an empty or matching domain attribute are
        // invalid.
        None
    } else {
        get_cookie_domain_with_string_for_domain(env, url, &url_host, domain_string, status)
    }
}

/// The part of `GetCookieDomainWithString()` for a `Domain` attribute that
/// names a domain and not an IP address.
fn get_cookie_domain_with_string_for_domain<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url: &GURL,
    url_host: &str,
    domain_string: &str,
    status: &mut CookieInclusionStatus,
) -> Option<String> {
    use net_cookies_s2::cookie_inclusion_status::ExclusionReason;

    // Disallow domain names with %-escaped characters.
    if domain_string.contains('%') {
        return None;
    }

    let mut ignored = CanonHostInfo::default();
    let mut cookie_domain = canonicalize_host(env.idna, domain_string, &mut ignored);
    // The normalized domain from the cookie line.
    if cookie_domain.is_empty() {
        return None;
    }
    if !cookie_domain.starts_with('.') {
        cookie_domain = format!(".{cookie_domain}");
    }

    // The URL and the cookie domain must have the same domain and registry.
    let url_scheme = String::from_utf8_lossy(url.scheme()).into_owned();
    let url_domain_and_registry = get_effective_domain(env, &url_scheme, url_host);
    if url_domain_and_registry.is_empty() {
        // An exact match between the normalized domain attribute and the
        // request host is treated as a host cookie, as IE and Firefox do.
        let normalized_domain_string = if let Some(rest) = domain_string.strip_prefix('.') {
            rest.to_ascii_lowercase()
        } else {
            domain_string.to_ascii_lowercase()
        };
        if url_host == normalized_domain_string {
            debug_assert!(domain_is_host_only(&normalized_domain_string));
            return Some(normalized_domain_string);
        }
        // IP addresses, intranet hosts and public suffixes cannot set domain
        // cookies.
        return None;
    }

    let cookie_domain_and_registry = get_effective_domain(env, &url_scheme, &cookie_domain);
    if url_domain_and_registry != cookie_domain_and_registry {
        // A cookie cannot be set on a different domain and registry.
        status.add_exclusion_reason(ExclusionReason::DomainMismatch);
        return None;
    }

    // The URL host must be the cookie domain, or one of its subdomains. With
    // the same domain and registry, this is a suffix check.
    let is_suffix = if url_host.len() < cookie_domain.len() {
        !cookie_domain.starts_with('.') || &cookie_domain[1..] != url_host
    } else {
        !url_host.ends_with(cookie_domain.as_str())
    };
    if is_suffix {
        return None;
    }
    Some(cookie_domain)
}

/// `ParseCookieMaxAge()`: the `Max-Age` attribute, if it is valid.
pub fn parse_cookie_max_age(
    features: &chromium_base::feature::FeatureList,
    max_age_string: &str,
) -> Option<TimeDelta> {
    // RFC 6265bis section 5.6.2 requires ignoring Max-Age values whose first
    // character is neither a DIGIT nor a '-' followed by a DIGIT. Leading '+'
    // is excluded explicitly, as `StringToInt64` accepts it.
    if max_age_string.starts_with('+')
        && features.is_enabled(&COOKIE_IGNORE_MAX_AGE_WITH_LEADING_PLUS)
    {
        return None;
    }
    match parse_int64_strict(max_age_string) {
        Ok(max_age) => Some(TimeDelta::from_secs(max_age)),
        Err(saturated) => {
            // If the conversion was not perfect, but the best-effort value
            // overflowed, the saturated value is used.
            match saturated {
                Some(i64::MIN) => Some(TimeDelta::MIN),
                Some(i64::MAX) => Some(TimeDelta::MAX),
                _ => None,
            }
        }
    }
}

/// `base::StringToInt64()`: the whole string must be a number, with an
/// optional sign. On failure, the best-effort value is returned, saturated
/// when the text is a number that does not fit.
fn parse_int64_strict(text: &str) -> Result<i64, Option<i64>> {
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() {
        return Err(None);
    }
    // Stops at the first digit that overflows, before looking at the rest of the
    // text, as `base::StringToInt64()` does.
    let limit = if negative { i64::MIN } else { i64::MAX };
    let mut value: i64 = 0;
    for byte in digits.bytes() {
        if !byte.is_ascii_digit() {
            return Err(Some(value));
        }
        let digit = i64::from(byte - b'0');
        let next = value.checked_mul(10).and_then(|v| {
            if negative {
                v.checked_sub(digit)
            } else {
                v.checked_add(digit)
            }
        });
        match next {
            Some(next) => value = next,
            None => return Err(Some(limit)),
        }
    }
    Ok(value)
}

/// `base::StringToUint()`, for the digits of a time.
fn parse_uint(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok()
}

/// `base::StringToInt()`, for a token that starts with a digit.
fn parse_int(text: &str) -> Option<i64> {
    match parse_int64_strict(text) {
        Ok(value) => i32::try_from(value).ok().map(i64::from),
        Err(_) => None,
    }
}

/// `ParseCookieExpirationTime()`: the expiry date of an `Expires` attribute.
/// The date is liberal: its fields can be in any order, separated by most
/// punctuation. Returns the null time if a field is missing.
pub fn parse_cookie_expiration_time(time_string: &str) -> Time {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    // Most non-ASCII and non-digit characters delimit the fields. A colon is
    // not a delimiter, as it separates the fields of hh:mm:ss. `-` and `+`
    // are delimiters, as they can prefix numbers. Quotes and `\` are too.
    const DELIMITERS: &str = "\t !\"#$%&'()*+,-./;<=>?@[\\]^_`{|}~";

    let mut exploded = Exploded::default();
    let mut found_day_of_month = false;
    let mut found_month = false;
    let mut found_time = false;
    let mut found_year = false;

    for token in time_string
        .split(|c: char| DELIMITERS.contains(c))
        .filter(|token| !token.is_empty())
    {
        let numerical = token.as_bytes()[0].is_ascii_digit();
        if !numerical {
            // A string field: the month, found by the prefix of its name. A
            // second string field is the time zone, which is ignored.
            if !found_month {
                let lower = token.to_ascii_lowercase();
                for (index, month) in MONTHS.iter().enumerate() {
                    if lower.starts_with(month) {
                        exploded.month = index as i64 + 1;
                        found_month = true;
                        break;
                    }
                }
            }
        } else if token.contains(':') {
            // A numeric field with a colon is the time, hh:mm:ss. Only the
            // first one is kept.
            let parts: Vec<&str> = token.split(':').collect();
            if !found_time && parts.len() == 3 {
                if let (Some(hour), Some(minute), Some(second)) = (
                    parse_uint(parts[0]),
                    parse_uint(parts[1]),
                    parse_uint(parts[2]),
                ) {
                    exploded.hour = i64::from(hour);
                    exploded.minute = i64::from(minute);
                    exploded.second = i64::from(second);
                    found_time = true;
                }
            }
        } else if !found_day_of_month && token.len() <= 2 {
            // The day of the month: at most two characters.
            if let Some(day) = parse_int(token) {
                exploded.day_of_month = day;
                found_day_of_month = true;
            }
        } else if !found_year && token.len() <= 5 {
            // The year: at most five characters.
            if let Some(year) = parse_int(token) {
                exploded.year = year;
                found_year = true;
            }
        }
    }

    if !found_day_of_month || !found_month || !found_time || !found_year {
        return Time::default();
    }

    // Abbreviated years are expanded to the full year.
    if (70..=99).contains(&exploded.year) {
        exploded.year += 1900;
    }
    if (0..=69).contains(&exploded.year) {
        exploded.year += 2000;
    }

    // Clipping the date to the platform range is permitted by RFC 6265
    // section 5.2.1.
    saturated_time_from_utc_exploded(&exploded).unwrap_or_default()
}

/// `CanonPathWithString()`: the path of a cookie set from `url`, with its
/// `Path` attribute `path_string`.
pub fn canon_path_with_string(url: &GURL, path_string: &str) -> String {
    // The path was supplied in the cookie: it is taken.
    if path_string.starts_with('/') {
        return path_string.to_owned();
    }
    // Otherwise it defaults to the path of the request URL, up to, but not
    // including, the right-most '/'.
    let url_path = String::from_utf8_lossy(url.path()).into_owned();
    match url_path.rfind('/') {
        None | Some(0) => "/".to_owned(),
        Some(index) => url_path[..index].to_owned(),
    }
}

/// `CookieDomainAndPathToURL()` with the scheme as text.
pub fn cookie_domain_and_path_to_url_for_scheme(
    domain: &str,
    path: &str,
    source_scheme: &str,
) -> GURL {
    // The domain can be empty, for example for file cookies.
    let domain_no_dot = cookie_domain_as_host(domain);
    if domain_no_dot.is_empty() || source_scheme.is_empty() {
        return gurl("");
    }
    gurl(&format!("{source_scheme}://{domain_no_dot}{path}"))
}

/// `CookieDomainAndPathToURL()` with `is_https`.
pub fn cookie_domain_and_path_to_url_for_is_https(
    domain: &str,
    path: &str,
    is_https: bool,
) -> GURL {
    cookie_domain_and_path_to_url_for_scheme(domain, path, if is_https { "https" } else { "http" })
}

/// `CookieDomainAndPathToURL()` with a `CookieSourceScheme`.
pub fn cookie_domain_and_path_to_url_for_source_scheme(
    domain: &str,
    path: &str,
    source_scheme: CookieSourceScheme,
) -> GURL {
    cookie_domain_and_path_to_url_for_is_https(
        domain,
        path,
        source_scheme == CookieSourceScheme::Secure,
    )
}

/// `CookieOriginToURL()`.
pub fn cookie_origin_to_url(domain: &str, is_https: bool) -> GURL {
    cookie_domain_and_path_to_url_for_is_https(domain, "/", is_https)
}

/// `SimulatedCookieSource()`: the URL that a cookie would come from.
pub fn simulated_cookie_source(cookie: &CanonicalCookie, source_scheme: &str) -> GURL {
    cookie_domain_and_path_to_url_for_scheme(cookie.domain(), cookie.path(), source_scheme)
}

/// `ProvisionalAccessScheme()`: how the URL may access secure cookies.
pub fn provisional_access_scheme(source_url: &GURL) -> CookieAccessScheme {
    if source_url.scheme_is_cryptographic() {
        CookieAccessScheme::Cryptographic
    } else if is_localhost(source_url) {
        CookieAccessScheme::Trustworthy
    } else {
        CookieAccessScheme::NonCryptographic
    }
}

/// `IsDomainMatch()`: whether a cookie with `domain` applies to `host`.
pub fn is_domain_match(domain: &str, host: &str) -> bool {
    // A cookie with a host-only domain matches its host exactly.
    if host == domain {
        return true;
    }
    // A domain cookie must start with a dot. It matches when the host, with
    // the dot prefixed, is the domain, or when the domain is a suffix of the
    // host.
    if !domain.starts_with('.') {
        return false;
    }
    if host.len() + 1 == domain.len() && domain[1..] == *host {
        return true;
    }
    host.len() > domain.len() && host.ends_with(domain)
}

/// `IsOnPath()`: whether `url_path` path-matches `cookie_path`.
pub fn is_on_path(cookie_path: &str, url_path: &str) -> bool {
    // An empty cookie path would be unsafe for the trailing '/' checks, and
    // matches nothing.
    if cookie_path.is_empty() {
        return false;
    }
    // The cookie path must be a prefix of the URL path.
    if !url_path.starts_with(cookie_path) {
        return false;
    }
    // Identical paths match. Otherwise the prefix must end at a '/', so that
    // "/blah" does not match "/blahblah/".
    if cookie_path.len() != url_path.len()
        && !cookie_path.ends_with('/')
        && url_path.as_bytes()[cookie_path.len()] != b'/'
    {
        return false;
    }
    true
}

/// `GetCookiePrefix()`: the prefix of a cookie name, ignoring case.
pub fn get_cookie_prefix(name: &str) -> CookiePrefix {
    for (prefix, prefix_type) in PREFIXES {
        if starts_with_ignore_ascii_case(name, prefix) {
            return prefix_type;
        }
    }
    CookiePrefix::None
}

/// `base::StartsWith(..., INSENSITIVE_ASCII)`.
fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// `HasHiddenPrefixName()`: whether a value starts with a prefix, after its
/// leading white space.
pub fn has_hidden_prefix_name(cookie_value: &str) -> bool {
    // Skip BWS as defined by HTTPSEM: SP or HTAB.
    let value_without_bws = cookie_value.trim_start_matches([' ', '\t']);
    PREFIXES
        .iter()
        .any(|(prefix, _)| starts_with_ignore_ascii_case(value_without_bws, prefix))
}

/// `HasValidSecurePrefixAttributes()`.
fn has_valid_secure_prefix_attributes(url: Option<&GURL>, secure: bool) -> bool {
    if !secure {
        return false;
    }
    // With a URL, the scheme must be cryptographic or localhost. Without one,
    // requiring `Secure` is enough.
    match url {
        Some(url) => provisional_access_scheme(url) != CookieAccessScheme::NonCryptographic,
        None => true,
    }
}

/// `HasValidHostPrefixAttributes()`.
fn has_valid_host_prefix_attributes<D: UrlFunctions>(
    deps: &D,
    url: Option<&GURL>,
    secure: bool,
    domain: &str,
    path: &str,
) -> bool {
    if !has_valid_secure_prefix_attributes(url, secure) || path != "/" {
        return false;
    }
    if let Some(url) = url {
        // With a URL, the domain is the raw attribute. Empty means there was
        // no Domain attribute, which is valid for `__Host-`. A non-empty
        // domain is valid only for an IP address that matches the host.
        return domain.is_empty()
            || (url.host_is_ip_address(deps) && String::from_utf8_lossy(url.host()) == domain);
    }
    // Without a URL, the domain is normalized: it must not be empty (a host
    // cookie has the host as its domain) and must not start with a dot.
    !domain.is_empty() && !domain.starts_with('.')
}

/// `HasValidHttpPrefixAttributes()`.
fn has_valid_http_prefix_attributes(url: Option<&GURL>, secure: bool, http_only: bool) -> bool {
    has_valid_secure_prefix_attributes(url, secure) && http_only
}

/// `IsCookiePrefixValid()` for the attributes of a cookie. `url` is `None`
/// when the cookie comes from storage.
#[allow(clippy::too_many_arguments)]
pub fn is_cookie_prefix_valid<D: UrlFunctions>(
    deps: &D,
    prefix: CookiePrefix,
    url: Option<&GURL>,
    secure: bool,
    http_only: bool,
    domain: &str,
    path: &str,
) -> bool {
    match prefix {
        CookiePrefix::None => true,
        CookiePrefix::Secure => has_valid_secure_prefix_attributes(url, secure),
        CookiePrefix::Host => has_valid_host_prefix_attributes(deps, url, secure, domain, path),
        CookiePrefix::Http => has_valid_http_prefix_attributes(url, secure, http_only),
        CookiePrefix::HostHttp => {
            has_valid_http_prefix_attributes(url, secure, http_only)
                && has_valid_host_prefix_attributes(deps, url, secure, domain, path)
        }
    }
}

/// `IsCookiePrefixValid()` for a parsed `Set-Cookie` line and its URL.
pub fn is_cookie_prefix_valid_for_parsed_cookie<D: UrlFunctions>(
    deps: &D,
    prefix: CookiePrefix,
    url: &GURL,
    parsed_cookie: &ParsedCookie,
) -> bool {
    let domain = parsed_cookie
        .domain()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default();
    let path = parsed_cookie
        .path()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default();
    is_cookie_prefix_valid(
        deps,
        prefix,
        Some(url),
        parsed_cookie.is_secure(),
        parsed_cookie.is_http_only(),
        &domain,
        &path,
    )
}

/// `IsCookiePartitionedValid()`. A partitioned cookie must be secure, unless
/// its partition key has a nonce.
pub fn is_cookie_partitioned_valid(
    url: Option<&GURL>,
    secure: bool,
    partition_key: Option<&CookiePartitionKey>,
) -> bool {
    let has_nonce = partition_key.is_some_and(|key| key.nonce().is_some());
    if partition_key.is_none() || has_nonce {
        return true;
    }
    let scheme_ok = match url {
        None => true,
        Some(url) => provisional_access_scheme(url) != CookieAccessScheme::NonCryptographic,
    };
    scheme_ok && secure
}

/// `ParseRequestCookieLine()`: the name and value pairs of a `Cookie` header.
pub fn parse_request_cookie_line(header_value: &str) -> Vec<(String, String)> {
    let bytes = header_value.as_bytes();
    let mut parsed_cookies = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        // Here is the beginning of a cookie. Eat the spaces.
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        if i == bytes.len() {
            return parsed_cookies;
        }
        // The name runs up to '='.
        let name_start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        let cookie_name = String::from_utf8_lossy(&bytes[name_start..i]).into_owned();

        // The value. A cookie may have no value, with or without the '='.
        let mut cookie_value = String::new();
        if i < bytes.len() && i + 1 != bytes.len() {
            i += 1; // Skip '='.
            let value_start = i;
            if bytes[i] == b'"' {
                i += 1; // Skip the opening quote.
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
                if i == bytes.len() {
                    return parsed_cookies;
                }
                i += 1; // Skip the closing quote.
                cookie_value = String::from_utf8_lossy(&bytes[value_start..i]).into_owned();
            } else {
                while i < bytes.len() && bytes[i] != b';' {
                    i += 1;
                }
                cookie_value = String::from_utf8_lossy(&bytes[value_start..i]).into_owned();
            }
        }
        parsed_cookies.push((cookie_name, cookie_value));
        // Eat the ';'.
        if i < bytes.len() {
            i += 1;
        }
    }
    parsed_cookies
}

/// `SerializeRequestCookieLine()`: the `Cookie` header for name and value
/// pairs.
pub fn serialize_request_cookie_line(parsed_cookies: &[(String, String)]) -> String {
    let mut buffer = String::new();
    for (name, value) in parsed_cookies {
        if !buffer.is_empty() {
            buffer.push_str("; ");
        }
        buffer.push_str(name);
        buffer.push('=');
        buffer.push_str(value);
    }
    buffer
}

/// `ComputeSameSiteContextForRequest()`.
#[allow(clippy::too_many_arguments)]
pub fn compute_same_site_context_for_request<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    http_method: &str,
    url_chain: &[GURL],
    site_for_cookies: &SiteForCookies,
    initiator: Option<&Origin>,
    is_main_frame_navigation: bool,
    force_ignore_site_for_cookies: bool,
    ignore_unsafe_method_for_same_site_lax: bool,
) -> SameSiteCookieContext {
    // Lax cookies are sent for a safe top-level cross-site navigation, and
    // strict cookies for a same-site request. The rules are those of the
    // draft RFC 6265bis.
    if force_ignore_site_for_cookies {
        return SameSiteCookieContext::make_inclusive();
    }
    let mut result = compute_same_site_context(
        env,
        url_chain,
        site_for_cookies,
        initiator,
        true,
        is_main_frame_navigation,
        false,
    );
    let mut schemeful_result = compute_same_site_context(
        env,
        url_chain,
        site_for_cookies,
        initiator,
        true,
        is_main_frame_navigation,
        true,
    );

    // A safe method, or an ignored method, gives a lax context. Otherwise, the
    // context notes that the method is unsafe.
    if !ignore_unsafe_method_for_same_site_lax && !http_util::is_method_safe(http_method.as_bytes())
    {
        if result.context_type == ContextType::SameSiteLax {
            result.context_type = ContextType::SameSiteLaxMethodUnsafe;
        }
        if schemeful_result.context_type == ContextType::SameSiteLax {
            schemeful_result.context_type = ContextType::SameSiteLaxMethodUnsafe;
        }
    }
    make_same_site_cookie_context(result, schemeful_result)
}

/// `ComputeSameSiteContextForScriptGet()`.
pub fn compute_same_site_context_for_script_get<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    initiator: Option<&Origin>,
    force_ignore_site_for_cookies: bool,
) -> SameSiteCookieContext {
    if force_ignore_site_for_cookies {
        return SameSiteCookieContext::make_inclusive();
    }
    // Script access considers only the URL itself, not the redirect chain.
    let url_chain = std::slice::from_ref(url);
    let result = compute_same_site_context(
        env,
        url_chain,
        site_for_cookies,
        initiator,
        false,
        false,
        false,
    );
    let schemeful_result = compute_same_site_context(
        env,
        url_chain,
        site_for_cookies,
        initiator,
        false,
        false,
        true,
    );
    make_same_site_cookie_context(result, schemeful_result)
}

/// `ComputeSameSiteContextForResponse()`.
pub fn compute_same_site_context_for_response<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url_chain: &[GURL],
    site_for_cookies: &SiteForCookies,
    initiator: Option<&Origin>,
    is_main_frame_navigation: bool,
    force_ignore_site_for_cookies: bool,
) -> SameSiteCookieContext {
    if force_ignore_site_for_cookies {
        return SameSiteCookieContext::make_inclusive_for_set();
    }
    debug_assert!(!url_chain.is_empty());
    if is_main_frame_navigation && !site_for_cookies.is_null() {
        // For a main frame navigation, the site for cookies is null or
        // same-site with the request URL, in both modes.
        let request_url = &url_chain[url_chain.len() - 1];
        let mut result = SameSiteCookieContext::make_inclusive_for_set();
        for compute_schemefully in [false, true] {
            let same_site_initiator = match initiator {
                None => true,
                Some(origin) => SiteForCookies::from_origin(env.deps, env.suffixes, origin)
                    .is_first_party_with_schemeful_mode(
                        env.deps,
                        env.suffixes,
                        request_url,
                        compute_schemefully,
                    ),
            };
            let same_site_redirect_chain = url_chain.len() == 1
                || url_chain.iter().all(|url| {
                    site_for_cookies.is_first_party_with_schemeful_mode(
                        env.deps,
                        env.suffixes,
                        url,
                        compute_schemefully,
                    )
                });
            let result_metadata = if compute_schemefully {
                &mut result.schemeful_metadata
            } else {
                &mut result.metadata
            };
            result_metadata.has_null_initiator = initiator.is_none();
            result_metadata.redirect_type_bug_1221316 = compute_context_redirect_type_bug_1221316(
                url_chain.len() == 1,
                same_site_initiator,
                true,
                same_site_redirect_chain,
            );
        }
        return result;
    }
    compute_same_site_context_for_set(
        env,
        url_chain,
        site_for_cookies,
        initiator,
        true,
        is_main_frame_navigation,
    )
}

/// `ComputeSameSiteContextForScriptSet()`.
pub fn compute_same_site_context_for_script_set<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    force_ignore_site_for_cookies: bool,
) -> SameSiteCookieContext {
    if force_ignore_site_for_cookies {
        return SameSiteCookieContext::make_inclusive_for_set();
    }
    // The initiator does not matter: the context is same-site if the site for
    // cookies is same-site with the URL.
    compute_same_site_context_for_set(
        env,
        std::slice::from_ref(url),
        site_for_cookies,
        None,
        false,
        false,
    )
}

/// `ComputeSameSiteContextForSubresource()`.
pub fn compute_same_site_context_for_subresource<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    force_ignore_site_for_cookies: bool,
) -> SameSiteCookieContext {
    if force_ignore_site_for_cookies {
        return SameSiteCookieContext::make_inclusive();
    }
    // If the URL is same-site with the site for cookies, it is same-site with
    // every frame from the initiator up to and including it.
    if !site_for_cookies.is_first_party_with_schemeful_mode(env.deps, env.suffixes, url, false) {
        return SameSiteCookieContext {
            context: ContextType::CrossSite,
            schemeful_context: ContextType::CrossSite,
            ..SameSiteCookieContext::default()
        };
    }
    // Schemeful check.
    if !site_for_cookies.is_first_party_with_schemeful_mode(env.deps, env.suffixes, url, true) {
        return SameSiteCookieContext {
            context: ContextType::SameSiteStrict,
            schemeful_context: ContextType::CrossSite,
            ..SameSiteCookieContext::default()
        };
    }
    SameSiteCookieContext::make_inclusive()
}

/// `IsPortBoundCookiesEnabled()`.
pub fn is_port_bound_cookies_enabled(features: &chromium_base::feature::FeatureList) -> bool {
    features.is_enabled(&ENABLE_PORT_BOUND_COOKIES)
}

/// `IsSchemeBoundCookiesEnabled()`.
pub fn is_scheme_bound_cookies_enabled(features: &chromium_base::feature::FeatureList) -> bool {
    features.is_enabled(&ENABLE_SCHEME_BOUND_COOKIES)
}

/// `IsOriginBoundCookiesPartiallyEnabled()`.
pub fn is_origin_bound_cookies_partially_enabled(
    features: &chromium_base::feature::FeatureList,
) -> bool {
    is_port_bound_cookies_enabled(features) || is_scheme_bound_cookies_enabled(features)
}

/// `IsTimeLimitedInsecureCookiesEnabled()`.
pub fn is_time_limited_insecure_cookies_enabled(
    features: &chromium_base::feature::FeatureList,
) -> bool {
    is_scheme_bound_cookies_enabled(features) && features.is_enabled(&TIME_LIMITED_INSECURE_COOKIES)
}

/// `HttpMethodStringToEnum()`.
pub fn http_method_string_to_enum(input: &str) -> HttpMethod {
    match input {
        "GET" => HttpMethod::Get,
        "HEAD" => HttpMethod::Head,
        "POST" => HttpMethod::Post,
        "PUT" => HttpMethod::Put,
        "DELETE" => HttpMethod::Delete,
        "CONNECT" => HttpMethod::Connect,
        "OPTIONS" => HttpMethod::Options,
        "TRACE" => HttpMethod::Trace,
        "PATCH" => HttpMethod::Patch,
        _ => HttpMethod::Unknown,
    }
}

/// `IsCookieAccessResultInclude()`.
pub fn is_cookie_access_result_include(cookie_access_result: &CookieAccessResult) -> bool {
    cookie_access_result.status.is_include()
}

/// `StripAccessResults()`: the cookies, without their access results.
pub fn strip_access_results(cookie_access_result_list: &[CookieWithAccessResult]) -> CookieList {
    cookie_access_result_list
        .iter()
        .map(|cookie_with_access_result| cookie_with_access_result.cookie.clone())
        .collect()
}

/// `RecordCookiePortOmniboxHistograms()`.
pub fn record_cookie_port_omnibox_histograms<D: UrlFunctions>(env: &CookieEnv<'_, D>, url: &GURL) {
    let port = url.effective_int_port(env.deps);
    if port == -1 {
        return;
    }
    let reduced = reduce_port_range_for_cookie_histogram(port) as i64;
    if is_localhost(url) {
        env.histograms
            .record("Cookie.Port.OmniboxURLNavigation.Localhost", reduced);
    } else {
        env.histograms
            .record("Cookie.Port.OmniboxURLNavigation.RemoteHost", reduced);
    }
}

/// `DCheckIncludedAndExcludedCookieLists()`: checks the lists in debug
/// builds.
pub fn dcheck_included_and_excluded_cookie_lists(
    included_cookies: &[CookieWithAccessResult],
    excluded_cookies: &[CookieWithAccessResult],
) {
    debug_assert!(included_cookies
        .iter()
        .all(|cookie| cookie.access_result.status.is_include()));
    debug_assert!(excluded_cookies
        .iter()
        .all(|cookie| !cookie.access_result.status.is_include()));
    // The included cookies are still in the right order.
    debug_assert!(included_cookies
        .windows(2)
        .all(|pair| !cookie_with_access_result_sorter(&pair[1], &pair[0])));
}

/// `IsForceThirdPartyCookieBlockingEnabled()`.
pub fn is_force_third_party_cookie_blocking_enabled(
    features: &chromium_base::feature::FeatureList,
) -> bool {
    features.is_enabled(&FORCE_THIRD_PARTY_COOKIE_BLOCKING)
        && features.is_enabled(&THIRD_PARTY_STORAGE_PARTITIONING)
}

/// `ShouldAddInitialStorageAccessApiOverride()`.
pub fn should_add_initial_storage_access_api_override<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    url: &GURL,
    api_status: net_log_s1::status::StorageAccessApiStatus,
    request_initiator: Option<&Origin>,
) -> bool {
    api_status == net_log_s1::status::StorageAccessApiStatus::AccessViaApi
        && request_initiator
            .is_some_and(|initiator| initiator.is_same_origin_with_url(env.deps, url))
}

/// `NameValueSizeBytes()`: the size of the name and value of a cookie.
pub fn name_value_size_bytes(cc: &CanonicalCookie) -> usize {
    cc.name().len() + cc.value_size()
}

/// `CanonicalizePath()` of a cookie path: the canonical text of `path`.
pub fn canonicalize_path_text(path: &str) -> String {
    let mut output = url_s1::url_canon::CanonOutput::default();
    let mut component = url_4::component::Component::default();
    ui_gfx_s5::url_canon_path::canonicalize_path_from_spec(
        path.as_bytes(),
        &url_4::component::Component::new(0, path.len() as i32),
        &mut output,
        &mut component,
    );
    let bytes = output.view();
    let start = component.begin.max(0) as usize;
    let len = component.len.max(0) as usize;
    String::from_utf8_lossy(&bytes[start.min(bytes.len())..(start + len).min(bytes.len())])
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported from cookie_util_unittest.cc: TestDomainIsHostOnly.
    #[test]
    fn test_domain_is_host_only() {
        let tests = [("", true), ("www.foo.com", true), (".foo.com", false)];
        for (input, is_host_only) in tests {
            assert_eq!(is_host_only, domain_is_host_only(input), "{input}");
        }
    }

    // Ported from cookie_util_unittest.cc: ParseCookieMaxAge.
    #[test]
    fn test_parse_cookie_max_age() {
        let features = chromium_base::feature::FeatureList::default();
        let parse = |text: &str| parse_cookie_max_age(&features, text);
        let seconds = |n: i64| Some(TimeDelta::from_secs(n));
        assert_eq!(parse("0"), seconds(0));
        assert_eq!(parse("60"), seconds(60));
        assert_eq!(parse("-1"), seconds(-1));
        assert_eq!(parse("-20"), seconds(-20));
        assert_eq!(parse("9223372036854775807"), Some(TimeDelta::MAX));
        assert_eq!(parse("-9223372036854775808"), Some(TimeDelta::MIN));

        assert_eq!(
            parse("999999999999999999999999999999"),
            Some(TimeDelta::MAX)
        );
        assert_eq!(
            parse("-999999999999999999999999999999"),
            Some(TimeDelta::MIN)
        );
        // Not in the C++ test: an overflow is found before the wrong character.
        assert_eq!(
            parse("999999999999999999999999999999a"),
            Some(TimeDelta::MAX)
        );

        for invalid in [
            "", "-", "+", "abcd", " 60", "60 ", "60a", "50,399", "2.63", "$60", "#60", "~60",
            "--60", "++60", "0x10",
        ] {
            assert_eq!(parse(invalid), None, "{invalid}");
        }

        assert_eq!(parse("+0"), None);
        assert_eq!(parse("+60"), None);
        assert_eq!(parse("+999999999999999999999999999999"), None);

        let mut features = chromium_base::feature::FeatureList::default();
        features.set_enabled(&COOKIE_IGNORE_MAX_AGE_WITH_LEADING_PLUS, false);
        let parse = |text: &str| parse_cookie_max_age(&features, text);
        assert_eq!(parse("+0"), seconds(0));
        assert_eq!(parse("+60"), seconds(60));
        assert_eq!(
            parse("+999999999999999999999999999999"),
            Some(TimeDelta::MAX)
        );
        assert_eq!(parse("+"), None);
    }

    // Ported from cookie_util_unittest.cc: TestIsDomainMatch.
    #[test]
    fn test_is_domain_match() {
        assert!(is_domain_match("example.com", "example.com"));
        assert!(!is_domain_match("www.example.com", "example.com"));

        assert!(is_domain_match(".example.com", "example.com"));
        assert!(is_domain_match(".example.com", "www.example.com"));
        assert!(!is_domain_match(".www.example.com", "example.com"));

        assert!(!is_domain_match("example.com", "example.de"));
        assert!(!is_domain_match(".example.com", "example.de"));
        assert!(!is_domain_match(".example.de", "example.de.vu"));
    }

    // Ported from cookie_util_unittest.cc: TestIsOnPath.
    #[test]
    fn test_is_on_path() {
        assert!(is_on_path("/", "/"));
        assert!(is_on_path("/", "/test"));
        assert!(is_on_path("/", "/test/bar.html"));

        // The empty string edge case.
        assert!(!is_on_path("/", ""));

        assert!(!is_on_path("/test", "/"));

        assert!(is_on_path("/test", "/test"));
        assert!(!is_on_path("/test", "/testtest/"));

        assert!(is_on_path("/test", "/test/bar.html"));
        assert!(is_on_path("/test", "/test/sample/bar.html"));
    }

    // Ported from cookie_util_unittest.cc: TestIsOnPathCaseSensitive.
    #[test]
    fn test_is_on_path_case_sensitive() {
        assert!(is_on_path("/test", "/test"));
        assert!(!is_on_path("/test", "/TEST"));
        assert!(!is_on_path("/TEST", "/test"));
    }

    // Ported from cookie_util_unittest.cc: TestRequestCookieParsing (the
    // parse and serialize cases of the first, and the quoted value case).
    #[test]
    fn test_request_cookie_parsing() {
        let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let tests: Vec<(&str, Vec<(String, String)>)> = vec![
            ("key=value", vec![pair("key", "value")]),
            (
                "key1=value1; key2=value2",
                vec![pair("key1", "value1"), pair("key2", "value2")],
            ),
            (
                "key=; otherkey=1234",
                vec![pair("key", ""), pair("otherkey", "1234")],
            ),
            (
                "key=; a2=s=(./&t=:&u=a#$; a3=+~",
                vec![
                    pair("key", ""),
                    pair("a2", "s=(./&t=:&u=a#$"),
                    pair("a3", "+~"),
                ],
            ),
            (
                "key=\"abcdef\"; otherkey=1234",
                vec![pair("key", "\"abcdef\""), pair("otherkey", "1234")],
            ),
        ];
        for (input, parsed) in tests {
            assert_eq!(parse_request_cookie_line(input), parsed, "{input}");
            assert_eq!(serialize_request_cookie_line(&parsed), input, "{input}");
        }
    }
}
