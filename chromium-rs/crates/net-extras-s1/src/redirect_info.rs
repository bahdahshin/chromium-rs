// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::RedirectInfo` from `net/url_request/redirect_info.h` and `.cc`.

use crate::referrer_policy::{referrer_policy_from_header, ReferrerPolicy};
use chromium_base::time::TimeTicks;
use chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The services that `RedirectInfo::ComputeRedirectInfo` needs from other
/// files, which are not in this crate.
pub trait RedirectInfoDeps: UrlFunctions {
    /// `URLRequestJob::ComputeReferrerForPolicy` (`url_request_job.cc`). It
    /// returns the referrer to send to `destination`, for `policy`.
    fn compute_referrer_for_policy(
        &self,
        policy: ReferrerPolicy,
        referrer: &GURL,
        destination: &GURL,
    ) -> GURL;

    /// `SiteForCookies::FromUrl` (`net/cookies/site_for_cookies.cc`).
    fn site_for_cookies_from_url(&self, url: &GURL) -> SiteForCookies;
}

/// `RedirectInfo::FirstPartyURLPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstPartyURLPolicy {
    /// The first-party URL for cookies does not change on server redirects.
    NeverChangeUrl,
    /// The first-party URL is set to the redirect URL, for a top-level
    /// first-party request.
    UpdateUrlOnRedirect,
}

/// The arguments of `RedirectInfo::ComputeRedirectInfo`, with the properties
/// of the original request and the redirect response.
#[derive(Clone, Debug)]
pub struct RedirectRequest<'a> {
    /// The original request's method.
    pub original_method: &'a str,
    /// The original request's URL.
    pub original_url: &'a GURL,
    /// The original request's site for cookies.
    pub original_site_for_cookies: &'a SiteForCookies,
    /// How the first-party URL changes on redirect.
    pub original_first_party_url_policy: FirstPartyURLPolicy,
    /// The original request's referrer policy.
    pub original_referrer_policy: ReferrerPolicy,
    /// The original request's referrer header.
    pub original_referrer: &'a [u8],
    /// The original request's initiator.
    pub original_initiator: Option<&'a Origin>,
    /// The HTTP status code of the redirect response.
    pub http_status_code: i32,
    /// The new location URL of the redirect response.
    pub new_location: &'a GURL,
    /// The `Referrer-Policy` header of the redirect response.
    pub referrer_policy_header: Option<&'a [u8]>,
    /// Whether the URL was upgraded to HTTPS by upgrade-insecure-requests.
    pub insecure_scheme_was_upgraded: bool,
    /// Whether the URL fragment of the original URL is copied to the new URL.
    /// C++ defaults this to true.
    pub copy_fragment: bool,
    /// Whether the redirect comes from a failed signed exchange load.
    /// C++ defaults this to false.
    pub is_signed_exchange_fallback_redirect: bool,
}

/// `net::RedirectInfo`: what a request needs to follow a redirect.
#[derive(Clone, Debug, PartialEq)]
pub struct RedirectInfo {
    /// The original request's initiator. It is used to check if a redirect is
    /// safe.
    pub original_initiator: Option<Origin>,
    /// The status code of the redirect response. Some jobs emit redirects
    /// without headers, so this is kept apart from the headers.
    pub status_code: i32,
    /// The new request method. It may change with the response code.
    pub new_method: String,
    /// The new request URL.
    pub new_url: GURL,
    /// The new site for cookies.
    pub new_site_for_cookies: SiteForCookies,
    /// The new HTTP referrer header, as bytes.
    pub new_referrer: Vec<u8>,
    /// Whether this redirect was upgraded to HTTPS.
    pub insecure_scheme_was_upgraded: bool,
    /// Whether this redirect is from a signed exchange to its fallback URL.
    pub is_signed_exchange_fallback_redirect: bool,
    /// The referrer policy for any later redirects.
    pub new_referrer_policy: ReferrerPolicy,
    /// When a navigation restarts for a Critical-CH header, the time of the
    /// restart.
    pub critical_ch_restart_time: TimeTicks,
}

impl Default for RedirectInfo {
    /// `RedirectInfo()`: no redirect yet, with status -1.
    fn default() -> Self {
        Self {
            original_initiator: None,
            status_code: -1,
            new_method: String::new(),
            new_url: GURL::default(),
            new_site_for_cookies: SiteForCookies::default(),
            new_referrer: Vec::new(),
            insecure_scheme_was_upgraded: false,
            is_signed_exchange_fallback_redirect: false,
            new_referrer_policy: ReferrerPolicy::ClearOnTransitionFromSecureToInsecure,
            critical_ch_restart_time: TimeTicks::default(),
        }
    }
}

/// `ComputeMethodForRedirect`. A 303 turns every method except HEAD into GET.
/// A 301 or 302 turns POST into GET, as most browsers do.
fn compute_method_for_redirect(method: &str, http_status_code: i32) -> String {
    if (http_status_code == 303 && method != "HEAD")
        || ((http_status_code == 301 || http_status_code == 302) && method == "POST")
    {
        return "GET".to_string();
    }
    method.to_string()
}

/// `ProcessReferrerPolicyHeaderOnRedirect`. A `Referrer-Policy` header that
/// has no known value keeps the original policy.
fn process_referrer_policy_header_on_redirect(
    original_referrer_policy: ReferrerPolicy,
    referrer_policy_header: Option<&[u8]>,
) -> ReferrerPolicy {
    match referrer_policy_header {
        Some(header) => referrer_policy_from_header(header).unwrap_or(original_referrer_policy),
        None => original_referrer_policy,
    }
}

/// `RedirectInfo::ComputeRedirectInfo`.
pub fn compute_redirect_info<D: RedirectInfoDeps>(
    deps: &D,
    request: &RedirectRequest<'_>,
) -> RedirectInfo {
    let mut redirect_info = RedirectInfo {
        original_initiator: request.original_initiator.cloned(),
        status_code: request.http_status_code,
        // The method may change with the status code. See step 12 of the
        // HTTP-redirect fetch in the Fetch standard. The headers and the body
        // are changed later, for requests whose method changed to GET.
        new_method: compute_method_for_redirect(request.original_method, request.http_status_code),
        insecure_scheme_was_upgraded: request.insecure_scheme_was_upgraded,
        is_signed_exchange_fallback_redirect: request.is_signed_exchange_fallback_redirect,
        ..RedirectInfo::default()
    };

    // Move the fragment of the old location to the new one, if the new one
    // has none. This is what Mozilla does.
    if request.original_url.is_valid()
        && request.original_url.has_ref()
        && !request.new_location.has_ref()
        && request.copy_fragment
    {
        let mut replacements = Replacements::default();
        replacements.set_ref_str(request.original_url.r#ref());
        redirect_info.new_url = request.new_location.replace_components(deps, &replacements);
    } else {
        redirect_info.new_url = request.new_location.clone();
    }

    // Update the first-party URL if that is the policy.
    redirect_info.new_site_for_cookies = match request.original_first_party_url_policy {
        FirstPartyURLPolicy::UpdateUrlOnRedirect => {
            deps.site_for_cookies_from_url(&redirect_info.new_url)
        }
        FirstPartyURLPolicy::NeverChangeUrl => request.original_site_for_cookies.clone(),
    };

    // Step 19 of the HTTP-redirect fetch.
    redirect_info.new_referrer_policy = process_referrer_policy_header_on_redirect(
        request.original_referrer_policy,
        request.referrer_policy_header,
    );

    // Change the referrer when the redirect is cross-origin, especially from
    // HTTP to HTTPS.
    let original_referrer = GURL::from_bytes(deps, request.original_referrer);
    redirect_info.new_referrer = deps
        .compute_referrer_for_policy(
            redirect_info.new_referrer_policy,
            &original_referrer,
            &redirect_info.new_url,
        )
        .spec()
        .to_vec();

    redirect_info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_status_minus_one() {
        let info = RedirectInfo::default();
        assert_eq!(info.status_code, -1);
        assert_eq!(
            info.new_referrer_policy,
            ReferrerPolicy::ClearOnTransitionFromSecureToInsecure
        );
        assert!(info.original_initiator.is_none());
    }

    #[test]
    fn method_for_redirect() {
        // The cases of `MethodForRedirect` in `redirect_info_unittest.cc`.
        let cases: [(&str, i32, &str); 20] = [
            ("GET", 301, "GET"),
            ("GET", 302, "GET"),
            ("GET", 303, "GET"),
            ("GET", 307, "GET"),
            ("GET", 308, "GET"),
            ("HEAD", 301, "HEAD"),
            ("HEAD", 302, "HEAD"),
            ("HEAD", 303, "HEAD"),
            ("HEAD", 307, "HEAD"),
            ("HEAD", 308, "HEAD"),
            ("POST", 301, "GET"),
            ("POST", 302, "GET"),
            ("POST", 303, "GET"),
            ("POST", 307, "POST"),
            ("POST", 308, "POST"),
            ("PUT", 301, "PUT"),
            ("PUT", 302, "PUT"),
            ("PUT", 303, "GET"),
            ("PUT", 307, "PUT"),
            ("PUT", 308, "PUT"),
        ];
        for (original_method, status, expected) in cases {
            assert_eq!(
                compute_method_for_redirect(original_method, status),
                expected,
                "original_method: {original_method} http_status_code: {status}"
            );
        }
    }

    #[test]
    fn policy_header_keeps_original_when_unknown() {
        let original = ReferrerPolicy::Origin;
        assert_eq!(
            process_referrer_policy_header_on_redirect(original, None),
            ReferrerPolicy::Origin
        );
        assert_eq!(
            process_referrer_policy_header_on_redirect(original, Some(b"bogus")),
            ReferrerPolicy::Origin
        );
        assert_eq!(
            process_referrer_policy_header_on_redirect(original, Some(b"no-referrer")),
            ReferrerPolicy::NoReferrer
        );
    }
}
