// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/net/core/auth_scope_metadata.h` and `.cc`:
//! the OAuth consumer and the allowed destination domains of each token scope.
//!
//! The C++ `version_info::Channel` is not in a crate this file can use (it is
//! only in `chromeos-ash-s16`, which is too large to depend on). The only thing
//! the C++ does with the channel is to ask whether it is UNKNOWN, CANARY or DEV.
//! So the caller passes that answer as `custom_domains_allowed`.

use std::sync::Mutex;

use chromium_base::feature::FeatureList;
use components_enterprise_s1::enterprise_net_features::{
    allowed_auth_domains, is_dynamic_route_fetching_enabled,
};
use components_enterprise_s1::enterprise_net_types::AuthScope;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use net_base_s2::host_port_pair::{Authority, UrlAuthority};
use net_base_s4::scheme_host_port_matcher::SchemeHostPortMatcher;
use net_base_s4::scheme_host_port_matcher_rule::from_untrimmed_raw_string;
use url_4::component::Component;
use url_parse_s1::url_parse::{parse_authority, ParserMode};
use url_s2::gurl::GURL;

/// `kCloudSecureGatewayAllowedDomains`.
pub const CLOUD_SECURE_GATEWAY_ALLOWED_DOMAINS: &[&str] = &["securegateway.goog"];

/// `kAuthScopeCloudSecureGateway`: the string of the scope in policies and
/// configs.
pub const AUTH_SCOPE_CLOUD_SECURE_GATEWAY: &str = "cloud_secure_gateway";

/// `enterprise_net::AuthScopeMetadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthScopeMetadata {
    pub consumer_id: OAuthConsumerId,
    pub policy_string: &'static str,
    pub allowed_domains: &'static [&'static str],
}

/// `GetAuthScopeMetadata`: `None` for an unsupported scope (`AuthScope::kNone`).
pub fn get_auth_scope_metadata(scope: AuthScope) -> Option<AuthScopeMetadata> {
    match scope {
        AuthScope::CloudSecureGateway => Some(AuthScopeMetadata {
            consumer_id: OAuthConsumerId::SecureGatewayService,
            policy_string: AUTH_SCOPE_CLOUD_SECURE_GATEWAY,
            allowed_domains: CLOUD_SECURE_GATEWAY_ALLOWED_DOMAINS,
        }),
        AuthScope::None => None,
    }
}

/// `GetOAuthConsumerIdForScope`.
pub fn get_oauth_consumer_id_for_scope(scope: AuthScope) -> Option<OAuthConsumerId> {
    get_auth_scope_metadata(scope).map(|metadata| metadata.consumer_id)
}

/// `GetExtraAllowedDomainsStorage`: one per process, as the C++ static is.
static EXTRA_ALLOWED_DOMAINS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn lock_extra_allowed_domains() -> std::sync::MutexGuard<'static, Vec<String>> {
    // A poisoned lock still holds the list, which is only replaced as a whole.
    EXTRA_ALLOWED_DOMAINS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `UrlAuthority` of the URL parser, for the rules of the matcher.
struct UrlParseAuthority;

impl UrlAuthority for UrlParseAuthority {
    fn parse_authority(&self, spec: &str) -> Authority {
        let whole = Component {
            begin: 0,
            len: i32::try_from(spec.len()).unwrap_or(i32::MAX),
        };
        let [username, password, hostname, port] =
            parse_authority(spec.as_bytes(), &whole, ParserMode::SpecialUrl);
        Authority {
            username,
            password,
            hostname,
            port,
        }
    }
}

/// `IsDestinationAllowedByFeatureParam`: the patterns of the
/// `allowed_auth_domains` param, when dynamic route fetching is enabled.
fn is_destination_allowed_by_feature_param(
    features: &FeatureList,
    scope: AuthScope,
    destination_url: &GURL,
) -> bool {
    if !destination_url.is_valid()
        || get_auth_scope_metadata(scope).is_none()
        || !is_dynamic_route_fetching_enabled(features)
    {
        return false;
    }

    let param_val = allowed_auth_domains(features);
    if param_val.is_empty() {
        return false;
    }

    let mut extra_matcher = SchemeHostPortMatcher::new();
    for pattern in param_val.split(',') {
        let pattern = chromium_base::strings::trim_ascii_whitespace(pattern);
        if pattern.is_empty() {
            continue;
        }
        if let Some(rule) = from_untrimmed_raw_string(features, &UrlParseAuthority, pattern) {
            extra_matcher.add_as_last_rule(rule);
        }
    }
    extra_matcher.includes(destination_url)
}

/// `SetExtraAllowedDomainsForTesting`.
pub fn set_extra_allowed_domains_for_testing(extra_domains: Vec<String>) {
    *lock_extra_allowed_domains() = extra_domains;
}

/// `GetExtraAllowedDomainsForTesting`. It returns a copy, since the list is
/// behind a lock.
pub fn get_extra_allowed_domains_for_testing() -> Vec<String> {
    lock_extra_allowed_domains().clone()
}

/// `IsDestinationAllowedForScope`. `custom_domains_allowed` is true on the
/// UNKNOWN, CANARY and DEV channels, where the `allowed_auth_domains` param
/// applies. It is false on BETA and STABLE.
pub fn is_destination_allowed_for_scope(
    features: &FeatureList,
    scope: AuthScope,
    destination_url: &GURL,
    custom_domains_allowed: bool,
) -> bool {
    if !destination_url.is_valid() {
        return false;
    }

    for domain in lock_extra_allowed_domains().iter() {
        if destination_url.domain_is(domain.as_bytes()) {
            return true;
        }
    }

    let Some(metadata) = get_auth_scope_metadata(scope) else {
        return false;
    };

    if destination_url.scheme_is(b"https") {
        for domain in metadata.allowed_domains {
            if destination_url.domain_is(domain.as_bytes()) {
                return true;
            }
        }
    }

    // Custom domains from the feature param are for developer testing on the
    // non-stable channels only.
    if custom_domains_allowed {
        return is_destination_allowed_by_feature_param(features, scope, destination_url);
    }
    false
}

/// `AuthScopeToString`: `None` for `AuthScope::kNone`.
pub fn auth_scope_to_string(scope: AuthScope) -> Option<&'static str> {
    get_auth_scope_metadata(scope).map(|metadata| metadata.policy_string)
}

/// `ParseAuthScope`: `AuthScope::None` if the string is not recognized. The
/// match ignores ASCII case.
pub fn parse_auth_scope(scope_str: &str) -> AuthScope {
    let normalized = scope_str.to_ascii_lowercase();
    if normalized == AUTH_SCOPE_CLOUD_SECURE_GATEWAY {
        AuthScope::CloudSecureGateway
    } else {
        AuthScope::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn get_auth_scope_metadata_cloud_secure_gateway() {
        let metadata = get_auth_scope_metadata(AuthScope::CloudSecureGateway);
        let Some(metadata) = metadata else {
            panic!("the metadata of the scope");
        };
        assert_eq!(OAuthConsumerId::SecureGatewayService, metadata.consumer_id);
        assert_eq!(AUTH_SCOPE_CLOUD_SECURE_GATEWAY, metadata.policy_string);
        assert_eq!(
            CLOUD_SECURE_GATEWAY_ALLOWED_DOMAINS.len(),
            metadata.allowed_domains.len()
        );
    }

    #[test]
    fn get_auth_scope_metadata_unsupported() {
        // The C++ test also passes a value outside the enum. Rust has no such
        // value of `AuthScope`, so only the real unsupported scope is tested.
        assert!(get_auth_scope_metadata(AuthScope::None).is_none());
    }

    #[test]
    fn oauth_consumer_id_for_scope_values() {
        assert_eq!(
            Some(OAuthConsumerId::SecureGatewayService),
            get_oauth_consumer_id_for_scope(AuthScope::CloudSecureGateway)
        );
        assert_eq!(None, get_oauth_consumer_id_for_scope(AuthScope::None));
    }

    #[test]
    fn destination_allowed_for_scope_values() {
        let features = FeatureList::default();
        let scope = AuthScope::CloudSecureGateway;
        let allowed =
            |url: &str| is_destination_allowed_for_scope(&features, scope, &gurl(url), false);

        assert!(allowed("https://gateway.securegateway.goog"));
        assert!(allowed("https://sub.gateway.securegateway.goog"));
        assert!(allowed("https://securegateway.goog"));
        assert!(allowed("https://securegateway.goog:443/foo"));

        // Non-HTTPS schemes must be rejected.
        assert!(!allowed("http://securegateway.goog"));
        assert!(!allowed("ws://securegateway.goog"));

        // Non-matching domains must be rejected.
        assert!(!allowed("https://notsecuregateway.goog"));
        assert!(!allowed("https://example.com"));

        // Invalid URLs must be rejected.
        assert!(!is_destination_allowed_for_scope(
            &features,
            scope,
            &gurl(""),
            false
        ));
        assert!(!allowed("invalid-url"));

        // An unsupported scope must be rejected.
        assert!(!is_destination_allowed_for_scope(
            &features,
            AuthScope::None,
            &gurl("https://gateway.securegateway.goog"),
            false
        ));
    }

    #[test]
    fn auth_scope_to_string_values() {
        assert_eq!(
            Some("cloud_secure_gateway"),
            auth_scope_to_string(AuthScope::CloudSecureGateway)
        );
        assert_eq!(None, auth_scope_to_string(AuthScope::None));
    }

    #[test]
    fn parse_auth_scope_values() {
        assert_eq!(
            AuthScope::CloudSecureGateway,
            super::parse_auth_scope("cloud_secure_gateway")
        );
        assert_eq!(
            AuthScope::CloudSecureGateway,
            super::parse_auth_scope("CLOUD_SECURE_GATEWAY")
        );
        assert_eq!(
            AuthScope::CloudSecureGateway,
            super::parse_auth_scope("Cloud_Secure_Gateway")
        );
        assert_eq!(AuthScope::None, super::parse_auth_scope("none"));
        assert_eq!(AuthScope::None, super::parse_auth_scope("NONE"));
        assert_eq!(AuthScope::None, super::parse_auth_scope("unknown_scope"));
        assert_eq!(AuthScope::None, super::parse_auth_scope(""));
    }
}
