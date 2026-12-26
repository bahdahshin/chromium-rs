// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/common/utils.{h,cc}`, for Linux and
//! ChromeOS.
//!
//! Functions that read global state in C++ take it as a parameter: the clock
//! for `Time::Now()`, the [`Histograms`] for the `UmaHistogram*` calls, and the
//! [`Primitives`] for `crypto::SHA256HashString`.

use chromium_base::metrics::Histograms;
use chromium_base::strings::hex_encode;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ChromeUserPopulation_ProfileManagementStatus as ProfileManagementStatus,
    ClientSideDetectionType,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::threat_enums::{SbThreatType, ThreatSource, ThreatSubtype};
use components_prefs_s2::unsafe_resource::UnsafeResource;
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash_string;
use net_base_s1::ip_address::IPAddress;
use net_base_s1::url_util::is_localhost;
use net_base_s2::net_error_list::{
    ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_INTERNET_DISCONNECTED, ERR_NETWORK_CHANGED, OK,
};
use net_http_s1::http_request_headers::AUTHORIZATION;
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// The bearer token prefix in the authorization header.
const AUTH_HEADER_BEARER: &[u8] = b"Bearer ";

/// `kUnsetHttpResponseCode`: the HTTP response code when it was not set.
const UNSET_HTTP_RESPONSE_CODE: i32 = 0;

/// `policy::BrowserPolicyConnector`, with the one method that this file calls.
/// The class is in no crate, so the caller implements this trait.
pub trait BrowserPolicyConnector {
    /// `BrowserPolicyConnector::IsDeviceEnterpriseManaged()`.
    fn is_device_enterprise_managed(&self) -> bool;
}

/// `safe_browsing::ShortURLForReporting`: shortens a `data:` URL by replacing
/// its payload with the hex SHA-256 of the whole URL. Other URLs are returned
/// unchanged. The result is bytes, since a URL spec is not always UTF-8.
#[must_use]
pub fn short_url_for_reporting(primitives: &dyn Primitives, url: &GURL) -> Vec<u8> {
    let spec = url.spec();
    if url.scheme_is(b"data") {
        if let Some(comma_pos) = spec.iter().position(|&byte| byte == b',') {
            // A comma at the very end has no payload to replace.
            if comma_pos + 1 != spec.len() {
                let hash_value = sha256_hash_string(primitives, spec);
                // Build a new buffer so that the result does not keep the
                // capacity of the payload.
                let hex = hex_encode(&hash_value);
                let mut shortened = Vec::with_capacity(comma_pos + 1 + hex.len());
                shortened.extend_from_slice(&spec[..=comma_pos]);
                shortened.extend_from_slice(hex.as_bytes());
                return shortened;
            }
        }
    }
    spec.to_vec()
}

/// `safe_browsing::GetProfileManagementStatus`. The C++ picks a branch with
/// `BUILDFLAG(IS_CHROMEOS)`. Here `chromeos` selects that branch. On Linux,
/// pass `false`: the answer is always `UNAVAILABLE`, and `bpc` is not used.
/// The Windows and macOS branch is not ported (see the crate documentation).
#[must_use]
pub fn get_profile_management_status(
    chromeos: bool,
    bpc: Option<&dyn BrowserPolicyConnector>,
) -> ProfileManagementStatus {
    if chromeos {
        if bpc.is_some_and(|bpc| bpc.is_device_enterprise_managed()) {
            return ProfileManagementStatus::ENTERPRISE_MANAGED;
        }
        return ProfileManagementStatus::NOT_MANAGED;
    }
    ProfileManagementStatus::UNAVAILABLE
}

/// `safe_browsing::SetDelayInPref`. Stores, in `pref_name`, the time `delay`
/// from now as whole seconds since the Windows epoch. `GetDelayFromPref` reads
/// it back. `clock` stands for `base::Time::Now()`.
pub fn set_delay_in_pref(
    prefs: &PrefService,
    pref_name: &str,
    delay: TimeDelta,
    clock: &dyn Clock,
) {
    let next_event = clock.now() + delay;
    // `InSeconds()` truncates toward zero, as `in_secs` does.
    let seconds_since_epoch = next_event.since_origin().in_secs();
    prefs.set_int64(pref_name, seconds_since_epoch);
}

/// `safe_browsing::GetDelayFromPref`. Returns how much time is left until the
/// alarm stored in `pref_name` by [`set_delay_in_pref`]. The result is zero if
/// the pref is not set, is not positive, or has passed.
#[must_use]
pub fn get_delay_from_pref(prefs: &PrefService, pref_name: &str, clock: &dyn Clock) -> TimeDelta {
    let zero_delay = TimeDelta::ZERO;
    if !prefs.has_pref_path(pref_name) {
        return zero_delay;
    }

    let seconds_since_epoch = prefs.get_int64(pref_name);
    if seconds_since_epoch <= 0 {
        return zero_delay;
    }

    let next_event = Time::from_origin(TimeDelta::from_secs(seconds_since_epoch));
    let now = clock.now();
    if now > next_event {
        zero_delay
    } else {
        next_event - now
    }
}

/// `safe_browsing::CanGetReputationOfUrl`. Safe Browsing cannot give a reliable
/// reputation for a URL that is not `http` or `https`, that maps to a local host,
/// whose host is a private IP literal, a dotless domain, or shorter than four
/// characters. `deps` is the URL parser, as for [`GURL::host_is_ip_address`].
#[must_use]
pub fn can_get_reputation_of_url<D: UrlFunctions>(deps: &D, url: &GURL) -> bool {
    // net::IsLocalhost(url) includes: "//localhost/", "//127.0.0.1/"
    if !url.is_valid() || !url.scheme_is_http_or_https() || is_localhost(url) {
        return false;
    }
    let hostname = url.get_host();
    // There is no reason to send URLs with very short or single-label hosts.
    // The Safe Browsing server does not check them.
    if hostname.len() < 4 || !hostname.contains(&b'.') {
        return false;
    }

    let mut ip_address = IPAddress::default();
    if url.host_is_ip_address(deps) {
        // A host that is not UTF-8 cannot be an IP literal.
        if let Ok(literal) = std::str::from_utf8(&hostname) {
            if ip_address.assign_from_ip_literal(literal) && !ip_address.is_publicly_routable() {
                // Includes: "//192.168.1.1/", "//172.16.2.2/", "//10.1.1.1/"
                return false;
            }
        }
    }

    true
}

/// `safe_browsing::SetAccessToken`. Sets the `Authorization` header to
/// `Bearer <access_token>`.
pub fn set_access_token(resource_request: &mut ResourceRequest, access_token: &[u8]) {
    let mut value = Vec::with_capacity(AUTH_HEADER_BEARER.len() + access_token.len());
    value.extend_from_slice(AUTH_HEADER_BEARER);
    value.extend_from_slice(access_token);
    resource_request.headers.set_header(AUTHORIZATION, &value);
}

/// `safe_browsing::RecordHttpResponseOrErrorCode`. Records the HTTP response code
/// when there is no error, and the net error code when there is one, and records
/// that sample under `metric_name`. C++ calls `base::UmaHistogramSparse`. The
/// [`Histograms`] type has no sparse kind, so the sample is recorded as it is.
pub fn record_http_response_or_error_code(
    histograms: &Histograms,
    metric_name: &str,
    net_error: i32,
    response_code: i32,
) {
    let sample = if net_error == OK || net_error == ERR_HTTP_RESPONSE_CODE_FAILURE {
        response_code
    } else {
        net_error
    };
    histograms.record(metric_name, i64::from(sample));
}

/// `safe_browsing::ErrorIsRetriable`. A network change or a disconnect without an
/// HTTP error is not a fault of the server, so it does not count against the
/// backoff.
#[must_use]
pub fn error_is_retriable(net_error: i32, http_error: i32) -> bool {
    (net_error == ERR_INTERNET_DISCONNECTED || net_error == ERR_NETWORK_CHANGED)
        && (http_error == UNSET_HTTP_RESPONSE_CODE || http_error == HttpStatusCode::HTTP_OK.0)
}

/// `safe_browsing::GetExtraMetricsSuffix`: the suffix that separates a threat
/// source in the interstitial metrics.
///
/// # Panics
///
/// When the threat source is `Unknown`. The C++ code reaches `NOTREACHED()`.
#[must_use]
pub fn get_extra_metrics_suffix<M>(unsafe_resource: &UnsafeResource<M>) -> &'static str {
    match unsafe_resource.threat_source {
        ThreatSource::LocalPver4 => "from_device_v4",
        ThreatSource::LocalPver5LocalBlocklist => "from_local_blocklist_v5",
        ThreatSource::ClientSideDetection => "from_client_side_detection",
        ThreatSource::UrlRealTimeCheck => "from_real_time_check",
        ThreatSource::NativePver5RealTime => "from_hash_prefix_real_time_check_v5",
        ThreatSource::AndroidSafebrowsingRealTime => "from_android_safebrowsing_real_time",
        ThreatSource::AndroidSafebrowsing => "from_android_safebrowsing",
        ThreatSource::GlicCounterAbuse => "from_glic_counter_abuse",
        ThreatSource::Unknown => panic!("GetExtraMetricsSuffix: unknown threat source"),
    }
}

/// `safe_browsing::GetExtraExtraMetricsSuffixes`: the subtype and notification
/// suffixes of a client-side detection warning.
///
/// # Panics
///
/// When the threat source is not `ClientSideDetection`. The C++ code has a
/// `CHECK_EQ` on it.
#[must_use]
pub fn get_extra_extra_metrics_suffixes<M>(unsafe_resource: &UnsafeResource<M>) -> Vec<String> {
    assert_eq!(
        unsafe_resource.threat_source,
        ThreatSource::ClientSideDetection,
        "GetExtraExtraMetricsSuffixes needs a client-side detection threat"
    );
    let mut suffixes = Vec::new();
    match unsafe_resource.threat_subtype {
        ThreatSubtype::ScamExperimentVerdict1 => suffixes.push("scam_experiment_verdict_1"),
        ThreatSubtype::ScamExperimentVerdict2 => suffixes.push("scam_experiment_verdict_2"),
        ThreatSubtype::ScamExperimentVerdict3 => suffixes.push("scam_experiment_verdict_3"),
        ThreatSubtype::ScamExperimentVerdict4 => suffixes.push("scam_experiment_verdict_4"),
        ThreatSubtype::ScamExperimentCatchAllEnforcement => {
            suffixes.push("scam_experiment_catch_all")
        }
        ThreatSubtype::ScamExperimentVerdictBilling => {
            suffixes.push("scam_experiment_verdict_billing")
        }
        ThreatSubtype::Unknown => {}
    }

    // `CLIENT_SIDE_DETECTION` can also produce `SB_THREAT_TYPE_BILLING`, which
    // does not split by notification prompt.
    if unsafe_resource.threat_type == SbThreatType::UrlClientSidePhishing {
        if let Some(from_notification_prompt) =
            unsafe_resource.is_from_notification_permission_prompt
        {
            suffixes.push(if from_notification_prompt {
                "notification_permission_prompt"
            } else {
                "non_notification_permission_prompt"
            });
        }
    }
    suffixes.into_iter().map(str::to_owned).collect()
}

/// `safe_browsing::GetThreatTypeStringForInterstitial`: the threat type string
/// that the interstitial shows.
///
/// # Panics
///
/// For a threat type that never reaches an interstitial. The C++ code reaches
/// `NOTREACHED()` for each of them.
#[must_use]
pub fn get_threat_type_string_for_interstitial(threat_type: SbThreatType) -> String {
    let text = match threat_type {
        SbThreatType::UrlPhishing | SbThreatType::UrlClientSidePhishing => "SOCIAL_ENGINEERING",
        SbThreatType::UrlMalware => "MALWARE",
        SbThreatType::UrlUnwanted => "UNWANTED_SOFTWARE",
        SbThreatType::Billing => "THREAT_TYPE_UNSPECIFIED",
        SbThreatType::ManagedPolicyWarn => "MANAGED_POLICY_WARN",
        SbThreatType::ManagedPolicyBlock => "MANAGED_POLICY_BLOCK",
        SbThreatType::Unused
        | SbThreatType::Safe
        | SbThreatType::UrlBinaryMalware
        | SbThreatType::Extension
        | SbThreatType::ApiAbuse
        | SbThreatType::SubresourceFilter
        | SbThreatType::CsdAllowlist
        | SbThreatType::DeprecatedUrlPasswordProtectionPhishing
        | SbThreatType::DeprecatedUrlClientSideMalware
        | SbThreatType::DeprecatedBlockedAdPopup
        | SbThreatType::DeprecatedBlockedAdRedirect
        | SbThreatType::SavedPasswordReuse
        | SbThreatType::SignedInSyncPasswordReuse
        | SbThreatType::SignedInNonSyncPasswordReuse
        | SbThreatType::AdSample
        | SbThreatType::SuspiciousSite
        | SbThreatType::EnterprisePasswordReuse
        | SbThreatType::ApkDownload
        | SbThreatType::HighConfidenceAllowlist
        | SbThreatType::CsdDownloadAllowlist
        | SbThreatType::WarnableSuspiciousSite => {
            panic!("GetThreatTypeStringForInterstitial: threat type has no interstitial")
        }
    };
    text.to_owned()
}

/// `safe_browsing::GetClientSideDetectionTypeTier`: the priority tier of a
/// client-side detection type. Information on the buckets is in
/// go/crca-csd-trigger-priority.
///
/// # Panics
///
/// For a type that has no tier. The C++ code reaches `NOTREACHED()` for each of
/// them.
#[must_use]
pub fn get_client_side_detection_type_tier(r#type: ClientSideDetectionType) -> i32 {
    match r#type {
        ClientSideDetectionType::NOTIFICATION_PERMISSION_PROMPT => 0,
        ClientSideDetectionType::FORCE_REQUEST
        | ClientSideDetectionType::KEYBOARD_LOCK_REQUESTED
        | ClientSideDetectionType::USER_REPORT => 1,
        ClientSideDetectionType::VIBRATION_API
        | ClientSideDetectionType::CLIPBOARD_COPY_API
        | ClientSideDetectionType::CREDIT_CARD_FORM
        | ClientSideDetectionType::UNFAMILIAR_LOGIN_PAGE => 2,
        ClientSideDetectionType::TRIGGER_MODELS
        | ClientSideDetectionType::IMAGE_EMBEDDING_MATCH => 3,
        _ => panic!("GetClientSideDetectionTypeTier: type has no tier"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use url_parse_s1::gurl;

    #[test]
    fn short_url_for_reporting_non_data_urls() {
        let primitives = ReferencePrimitives;
        assert_eq!(
            short_url_for_reporting(&primitives, &GURL::default()),
            Vec::<u8>::new()
        );
        assert_eq!(
            short_url_for_reporting(&primitives, &gurl("https://example.com/path?q=1")),
            b"https://example.com/path?q=1".to_vec()
        );
        // data: URLs without a comma or with an empty payload are left unchanged.
        assert_eq!(
            short_url_for_reporting(&primitives, &gurl("data:text/plain;base64")),
            b"data:text/plain;base64".to_vec()
        );
        assert_eq!(
            short_url_for_reporting(&primitives, &gurl("data:text/plain,")),
            b"data:text/plain,".to_vec()
        );
    }

    #[test]
    fn short_url_for_reporting_data_url() {
        // The payload is replaced by the hex SHA-256 of the full URL spec.
        let primitives = ReferencePrimitives;
        assert_eq!(
            short_url_for_reporting(&primitives, &gurl("data:text/plain,hello")),
            b"data:text/plain,\
              E5DD724E20159BCB2C3DCF70ECA829E7B39DECB6C72BEFF5AA37AE885DF61F51"
                .to_vec()
        );
    }

    #[test]
    fn short_url_for_reporting_does_not_retain_payload_capacity() {
        let prefix = "data:text/plain;base64,";
        let payload = "A".repeat(100 * 1024);
        let data_url = gurl(&format!("{prefix}{payload}"));
        assert!(data_url.is_valid());

        let primitives = ReferencePrimitives;
        let shortened = short_url_for_reporting(&primitives, &data_url);
        assert_eq!(shortened.len(), prefix.len() + 64);
        assert!(shortened.starts_with(prefix.as_bytes()));
        // The result is moved into long-lived protos, so it must not keep the
        // allocation of the original 100 KiB payload.
        assert!(shortened.capacity() < 256);
    }
}
