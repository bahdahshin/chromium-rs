// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/gemini_enterprise/geic_url_allowlist.h` and
//! `.cc`: the host allowlists of the Gemini Enterprise web application, and the
//! parsing of the Workforce Identity (BYOID) Auth Portal URLs that wrap a guest
//! URL.
//!
//! The regular expressions of the C++ are written as small matchers, with the
//! same accepted strings. The `base::FeatureList` is not read by any function
//! here, as in the C++.

use net_base_s1::url_util::{
    append_or_replace_query_parameter, get_value_for_key_in_query, QueryIterator,
};
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// Query parameter carrying the Workforce Identity provider resource name on
/// the unwrapped side-panel URL.
pub const WORKFORCE_PROVIDER_QUERY_PARAM: &str = "idp";

/// Query parameter added to the popout sign-in `continueUrl` so the GE web
/// application knows the tab was opened for side-panel authentication.
pub const AUTH_POPOUT_QUERY_PARAM: &str = "auth_popout";

/// Query parameter carrying the Cloud Identity session index (`csesidx`).
pub const SESSION_INDEX_QUERY_PARAM: &str = "csesidx";

/// The URL functions of the ported `url` crates, with the default IDNA setting.
fn deps() -> Url<'static> {
    Url::default()
}

/// The canonical host of `url` as text. Canonical hosts are ASCII.
pub(crate) fn host_of(url: &GURL) -> &str {
    std::str::from_utf8(url.host()).unwrap_or("")
}

/// The canonical path of `url` as text. Canonical paths are ASCII.
pub(crate) fn path_of(url: &GURL) -> &str {
    std::str::from_utf8(url.path()).unwrap_or("")
}

/// A URL from bytes, as `GURL(std::string)` in C++.
pub(crate) fn gurl_from_bytes(bytes: &[u8]) -> GURL {
    GURL::from_bytes(&deps(), bytes)
}

/// Returns true if `url`'s host is one of the production hosts that may serve
/// the Gemini Enterprise web application. This is the only set accepted for the
/// `GeminiEnterpriseUrl` policy. Only the host is checked; callers are
/// responsible for scheme and other URL requirements.
pub fn is_allowed_gemini_enterprise_host(url: &GURL) -> bool {
    // IMPORTANT: Consult Chrome Security / CrAISec before adding any new domains
    // or hostnames to this allowlist. Any origin allowed here can be set through
    // the `GeminiEnterpriseUrl` policy, run in the GEiC side panel and receive
    // Glic Mojo API access.
    //
    // Gemini Enterprise for Googlers, so it can be set through policy (e.g. for
    // dogfood rollouts). Exact host only; other `ucs-*.corp.google.com` hosts
    // are pre-production.
    matches!(
        host_of(url),
        "business.gemini.google"
            | "enterprise.gemini.cloud.google"
            | "enterprise.gemini.cloud.google.com"
            | "enterprise.gemini.google.com"
            | "gemini.cloud.google"
            | "vertexaisearch.cloud.google"
            | "vertexaisearch.cloud.google.com"
            | "vertexaisearch.gemini-us.google"
            | "ucs-widget.corp.google.com"
    )
}

/// Returns true if `host` is `prefix` + one DNS label + `suffix`, where the
/// label is non-empty and has no dot: `geic_url_allowlist::MatchesHostPattern`.
pub(crate) fn matches_host_pattern(host: &str, prefix: &str, suffix: &str) -> bool {
    if host.len() <= prefix.len() + suffix.len()
        || !host.starts_with(prefix)
        || !host.ends_with(suffix)
    {
        return false;
    }
    let label = &host[prefix.len()..host.len() - suffix.len()];
    !label.contains('.')
}

/// Returns true if `url`'s host is a pre-production or internal corp Gemini
/// Enterprise host. These hosts are accepted from Finch or the command line.
/// Policy accepts only hosts allowed by [`is_allowed_gemini_enterprise_host`],
/// which may include a host that also matches here (e.g.
/// `ucs-widget.corp.google.com`). Hosts are matched either against an exact
/// pre-production host allowlist or by product-prefixed patterns (e.g.
/// `business-<label>.gemini.google` or `ucs-<label>.corp.google.com`), where
/// `<label>` is a single DNS label. Only the host is checked; callers are
/// responsible for scheme and other URL requirements.
pub fn is_allowed_gemini_enterprise_pre_production_host(url: &GURL) -> bool {
    // IMPORTANT: Consult Chrome Security / CrAISec before adding or widening any
    // host or pattern.
    //
    // Exact pre-production Gemini Enterprise hosts on `.corp.google.com` and
    // `.corp.cloud.google`. These are enumerated explicitly rather than using a
    // `gemini-*` prefix pattern so unrelated internal services on the same
    // parent domains are not allowed.
    let host = host_of(url);
    if matches!(
        host,
        "gemini-autopush.corp.cloud.google"
            | "gemini-autopush.corp.google.com"
            | "gemini-preprod.corp.cloud.google"
            | "gemini-preprod.corp.google.com"
            | "gemini-staging.corp.cloud.google"
            | "gemini-staging.corp.google.com"
    ) {
        return true;
    }

    // Each pattern is anchored to a Gemini Enterprise product prefix so that
    // other services on the same parent domain are not allowed.
    const PATTERNS: [(&str, &str); 5] = [
        // e.g. business-staging.gemini.google
        ("business-", ".gemini.google"),
        // e.g. enterprise-autopush.gemini.google.com
        ("enterprise-", ".gemini.google.com"),
        // e.g. vertexaisearch-staging.gemini-us.google
        ("vertexaisearch-", ".gemini-us.google"),
        // e.g. ucs-widget-staging.corp.google.com, ucs-app-autopush.corp.google.com
        ("ucs-", ".corp.google.com"),
        // e.g. ucs-widget-staging.corp.cloud.google
        ("ucs-", ".corp.cloud.google"),
    ];
    PATTERNS
        .iter()
        .any(|(prefix, suffix)| matches_host_pattern(host, prefix, suffix))
}

/// The parts of a Workforce Identity Auth Portal URL that the guest URL needs.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkforceAuthPortalInfo {
    /// The `continueUrl` of the portal, without a stale `idp`.
    pub inner_url: GURL,
    /// Empty when `/signin` does not pin a single provider.
    pub workforce_provider: String,
}

/// Why a Workforce Identity Auth Portal URL was not unwrapped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkforceAuthPortalUrlError {
    NotWorkforceAuthPortal,
    InvalidUrl,
    InnerUrlNotHttps,
    DisallowedInnerHost,
}

/// Returns the production BYOID Gemini Enterprise parent domain paired with
/// `url`'s Workforce Auth Portal host, or `None` if `url` is not on an allowed
/// production portal. `.google.com` hosts use 1P Gaia auth rather than
/// Workforce Identity. Consult Chrome Security / CrAISec before adding hosts.
fn get_paired_workforce_auth_domain(url: &GURL) -> Option<&'static str> {
    match host_of(url) {
        "auth.cloud.google" => Some("cloud.google"),
        "auth.business.gemini.google" => Some("business.gemini.google"),
        "auth.gemini-us.google" => Some("gemini-us.google"),
        _ => None,
    }
}

/// Returns the pre-production BYOID Gemini Enterprise parent domain paired with
/// `url`'s pre-production Workforce Auth Portal host, or `None` if `url` does
/// not match an allowed pattern. Consult Chrome Security / CrAISec before adding
/// or widening patterns.
fn get_paired_pre_production_workforce_auth_domain(url: &GURL) -> Option<&str> {
    let host = host_of(url);
    // e.g. auth-staging.corp.cloud.google, auth-autopush.corp.cloud.google
    if matches_host_pattern(host, "auth-", ".corp.cloud.google") {
        return Some("corp.cloud.google");
    }
    // e.g. auth-staging.business-staging.gemini.google,
    // auth-autopush.business-autopush.gemini.google
    if let Some(dot) = host.find('.') {
        let (first, rest) = (&host[..dot], &host[dot + 1..]);
        if matches_host_pattern(first, "auth-", "")
            && matches_host_pattern(rest, "business-", ".gemini.google")
        {
            return Some(rest);
        }
    }
    // e.g. auth-staging.gemini-us.google, auth-autopush.gemini-us.google
    if matches_host_pattern(host, "auth-", ".gemini-us.google") {
        return Some("gemini-us.google");
    }
    None
}

/// Matches the path `/signin[/]`, or `/signin/<provider>[/]` where `<provider>`
/// is `locations/global/workforcePools/<pool>/providers/<id>`. Returns the
/// provider (empty for `/signin`), or `None` if the path does not match.
fn match_sign_in_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/signin")?;
    if rest.is_empty() || rest == "/" {
        return Some("");
    }
    let body = rest.strip_prefix('/')?;
    let body = body.strip_suffix('/').unwrap_or(body);
    is_workforce_provider_path(body).then_some(body)
}

/// `locations/global/workforcePools/[a-z][a-z0-9-]{4,61}[a-z0-9]/providers/[a-z0-9-]{4,32}`.
fn is_workforce_provider_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let [locations, global, pools, pool, providers, provider] = parts.as_slice() else {
        return false;
    };
    *locations == "locations"
        && *global == "global"
        && *pools == "workforcePools"
        && *providers == "providers"
        && is_workforce_pool_id(pool)
        && is_workforce_provider_id(provider)
}

fn is_workforce_pool_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    let Some((&last, middle)) = rest.split_last() else {
        return false;
    };
    (6..=63).contains(&bytes.len())
        && first.is_ascii_lowercase()
        && (last.is_ascii_lowercase() || last.is_ascii_digit())
        && middle
            .iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn is_workforce_provider_id(id: &str) -> bool {
    (4..=32).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Parses a Workforce Identity Auth Portal URL whose paired domain is
/// `paired_domain`, and whose `continueUrl` must be an allowed inner host.
fn parse_workforce_auth_portal_url_internal(
    url: &GURL,
    paired_domain: Option<&str>,
    is_allowed_inner_host: fn(&GURL) -> bool,
) -> Result<WorkforceAuthPortalInfo, WorkforceAuthPortalUrlError> {
    let Some(paired_domain) = paired_domain else {
        return Err(WorkforceAuthPortalUrlError::NotWorkforceAuthPortal);
    };

    if !url.is_valid()
        || !url.scheme_is(b"https")
        || url.has_port()
        || url.has_username()
        || url.has_password()
    {
        return Err(WorkforceAuthPortalUrlError::InvalidUrl);
    }

    // Matches `/signin[/]` (multi-provider pool; `provider` is empty) or
    // `/signin/locations/global/workforcePools/<pool>/providers/<provider>[/]`.
    let Some(provider) = match_sign_in_path(path_of(url)) else {
        return Err(WorkforceAuthPortalUrlError::InvalidUrl);
    };

    // Require a single non-empty `continueUrl` query parameter.
    let mut continue_url_spec: Option<Vec<u8>> = None;
    let mut iterator = QueryIterator::new(url);
    while !iterator.is_at_end() {
        if iterator.get_key() == b"continueUrl" {
            if continue_url_spec.is_some() {
                return Err(WorkforceAuthPortalUrlError::InvalidUrl);
            }
            continue_url_spec = Some(iterator.get_unescaped_value().to_vec());
        }
        iterator.advance();
    }
    let Some(continue_url_spec) = continue_url_spec.filter(|spec| !spec.is_empty()) else {
        return Err(WorkforceAuthPortalUrlError::InvalidUrl);
    };

    let mut inner_url = gurl_from_bytes(&continue_url_spec);
    if !inner_url.is_valid()
        || inner_url.has_port()
        || inner_url.has_username()
        || inner_url.has_password()
    {
        return Err(WorkforceAuthPortalUrlError::InvalidUrl);
    }
    if !inner_url.scheme_is(b"https") {
        return Err(WorkforceAuthPortalUrlError::InnerUrlNotHttps);
    }
    if !is_allowed_inner_host(&inner_url) || !inner_url.domain_is(paired_domain.as_bytes()) {
        return Err(WorkforceAuthPortalUrlError::DisallowedInnerHost);
    }

    // The outer Auth Portal path is authoritative for `idp`; strip any
    // pre-existing `idp` on `continueUrl` so a multi-provider `/signin/` URL does
    // not preserve a stale provider.
    if get_value_for_key_in_query(&inner_url, WORKFORCE_PROVIDER_QUERY_PARAM).is_some() {
        inner_url = append_or_replace_query_parameter(
            &deps(),
            &inner_url,
            WORKFORCE_PROVIDER_QUERY_PARAM,
            None,
        );
        if inner_url.query().is_empty() {
            let mut replacements = Replacements::<u8>::default();
            replacements.clear_query();
            inner_url = inner_url.replace_components(&deps(), &replacements);
        }
    }

    Ok(WorkforceAuthPortalInfo {
        inner_url,
        workforce_provider: provider.to_string(),
    })
}

/// Parses a production Workforce Identity (BYOID) Auth Portal sign-in URL
/// (`https://auth.<domain>.google/signin[/<provider>]?continueUrl=<inner>`)
/// whose `continueUrl` targets an allowed production Gemini Enterprise host on
/// the paired domain. Only a single Auth Portal redirect hop is unwrapped
/// (nested wrapper URLs are rejected). Safe to call before `base::FeatureList`
/// is initialized.
pub fn parse_workforce_auth_portal_url(
    url: &GURL,
) -> Result<WorkforceAuthPortalInfo, WorkforceAuthPortalUrlError> {
    parse_workforce_auth_portal_url_internal(
        url,
        get_paired_workforce_auth_domain(url),
        is_allowed_gemini_enterprise_host,
    )
}

/// Parses a pre-production Workforce Identity Auth Portal sign-in URL
/// (`https://auth-<label>.<domain>.google/signin[/<provider>]?continueUrl=<inner>`)
/// whose `continueUrl` targets an allowed pre-production Gemini Enterprise host
/// on the paired domain. Only a single Auth Portal redirect hop is unwrapped.
/// Accepted from Finch or `--geic-guest-url`, not policy.
pub fn parse_pre_production_workforce_auth_portal_url(
    url: &GURL,
) -> Result<WorkforceAuthPortalInfo, WorkforceAuthPortalUrlError> {
    parse_workforce_auth_portal_url_internal(
        url,
        get_paired_pre_production_workforce_auth_domain(url),
        is_allowed_gemini_enterprise_pre_production_host,
    )
}

/// Returns true if `candidate_origin` is the HTTPS Workforce Identity (BYOID)
/// Auth Portal origin paired with `guest_url`'s host.
pub fn is_paired_workforce_auth_portal_origin(candidate_origin: &Origin, guest_url: &GURL) -> bool {
    if candidate_origin.opaque()
        || candidate_origin.scheme() != b"https"
        || candidate_origin.port() != 443
        || !guest_url.is_valid()
        || !guest_url.scheme_is(b"https")
    {
        return false;
    }

    let candidate_url = candidate_origin.get_url(&deps());
    if let Some(prod_domain) = get_paired_workforce_auth_domain(&candidate_url) {
        return is_allowed_gemini_enterprise_host(guest_url)
            && guest_url.domain_is(prod_domain.as_bytes());
    }

    if let Some(preprod_domain) = get_paired_pre_production_workforce_auth_domain(&candidate_url) {
        return is_allowed_gemini_enterprise_pre_production_host(guest_url)
            && guest_url.domain_is(preprod_domain.as_bytes());
    }

    false
}

/// Returns true if `url`'s host is any known production or pre-production
/// Workforce Identity (BYOID) Auth Portal host, regardless of pairing with a
/// specific guest URL.
pub fn is_workforce_auth_portal_host(url: &GURL) -> bool {
    get_paired_workforce_auth_domain(url).is_some()
        || get_paired_pre_production_workforce_auth_domain(url).is_some()
}

/// Returns true if `path` is `prefix` itself, or `prefix` followed by `/` or
/// `?`: `MatchesPathPrefixOrSegment` in C++.
fn matches_path_prefix_or_segment(path: &str, prefix: &str) -> bool {
    path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?'))
}

/// Returns true if `path` on a Workforce Auth Portal host is an interactive
/// sign-in endpoint (`/signin*`, `/login*`, `/reauth*`) that cannot silently
/// `302` back to the Gemini Enterprise host without interactive authentication.
pub fn is_workforce_auth_portal_interactive_sign_in_path(path: &str) -> bool {
    matches_path_prefix_or_segment(path, "/signin")
        || matches_path_prefix_or_segment(path, "/login")
        || matches_path_prefix_or_segment(path, "/reauth")
}

/// Builds the URL to open in a foreground browser tab when the user clicks
/// Sign-In on the side panel overlay.
///
/// The provider of the guest URL is read as text: a value that is not UTF-8 is
/// treated as absent.
pub fn build_workforce_sign_in_tab_url(guest_url: &GURL, intercepted_url: &GURL) -> GURL {
    if !guest_url.is_valid() {
        return GURL::default();
    }
    let mut popout_continue_url =
        append_or_replace_query_parameter(&deps(), guest_url, SESSION_INDEX_QUERY_PARAM, None);
    popout_continue_url = append_or_replace_query_parameter(
        &deps(),
        &popout_continue_url,
        AUTH_POPOUT_QUERY_PARAM,
        Some("1"),
    );

    let workforce_provider = get_value_for_key_in_query(guest_url, WORKFORCE_PROVIDER_QUERY_PARAM)
        .and_then(|value| String::from_utf8(value).ok())
        .unwrap_or_default();
    let popout_spec = String::from_utf8_lossy(popout_continue_url.spec()).into_owned();

    if intercepted_url.is_valid()
        && intercepted_url.scheme_is(b"https")
        && is_paired_workforce_auth_portal_origin(
            &Origin::create(&deps(), intercepted_url),
            guest_url,
        )
    {
        let mut result = append_or_replace_query_parameter(
            &deps(),
            intercepted_url,
            "continueUrl",
            Some(&popout_spec),
        );
        if !workforce_provider.is_empty() {
            let path = path_of(&result).to_string();
            if path == "/signin" || path == "/signin/" {
                let provider_signin_path = format!("/signin/{workforce_provider}");
                let mut replacements = Replacements::<u8>::default();
                replacements.set_path_str(provider_signin_path.as_bytes());
                result = result.replace_components(&deps(), &replacements);
            } else if path == "/select-session" || path == "/submit" {
                let existing_provider =
                    get_value_for_key_in_query(&result, "provider_name").unwrap_or_default();
                if existing_provider.is_empty() {
                    result = append_or_replace_query_parameter(
                        &deps(),
                        &result,
                        "provider_name",
                        Some(&workforce_provider),
                    );
                }
            }
        }
        return result;
    }

    popout_continue_url
}
