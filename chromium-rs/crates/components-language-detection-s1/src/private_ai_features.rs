// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/features.{h,cc}`.
//!
//! The C++ `base::FeatureList::IsEnabled` reads the global feature list. Here
//! the feature list is passed to each function.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kPrivateAi`: the feature for Private AI.
pub static PRIVATE_AI: Feature = Feature {
    name: "PrivateAi",
    enabled_by_default: true,
};

/// `kPrivateAiServerAttestation`: enables server attestation.
pub static PRIVATE_AI_SERVER_ATTESTATION: Feature = Feature {
    name: "PrivateAiServerAttestation",
    enabled_by_default: true,
};

/// `kPrivateAiUseTokenAttestation`: enables token attestation.
pub static PRIVATE_AI_USE_TOKEN_ATTESTATION: Feature = Feature {
    name: "PrivateAiUseTokenAttestation",
    enabled_by_default: true,
};

/// `kPrivateAiSendClientMetadata`: enables client metadata collection.
pub static PRIVATE_AI_SEND_CLIENT_METADATA: Feature = Feature {
    name: "PrivateAiSendClientMetadata",
    enabled_by_default: false,
};

/// `kPrivateAiUseTlsSession`: enables Oak TLS-based sessions instead of Oak
/// Noise.
pub static PRIVATE_AI_USE_TLS_SESSION: Feature = Feature {
    name: "PrivateAiUseTlsSession",
    enabled_by_default: false,
};

/// `kPrivateAiApiKey`: the API key for Private AI. Chrome's default API key is
/// used when it is not set.
pub static PRIVATE_AI_API_KEY: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "api-key",
    default: "",
};

/// `kPrivateAiUrl`: endpoint for Private AI.
pub static PRIVATE_AI_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "url",
    default: "privatearatea.pa.googleapis.com/ws/mdi.privatearatea.PrivateArateaService.StartNoiseSession",
};

/// `kPrivateAiProxyServerUrl`: endpoint for the Private AI Proxy Server.
pub static PRIVATE_AI_PROXY_SERVER_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "proxy-url",
    default: "https://proxy.g2.fastly-masque.net:2498",
};

/// `kPrivateAiTokenServerUrl`: name of the Private AI auth token server.
pub static PRIVATE_AI_TOKEN_SERVER_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "token-server-url",
    default: "https://phosphor-pa.googleapis.com",
};

/// `kPrivateAiTokenServerGetInitialDataPath`: path of the initial token signing
/// data on the auth token server.
pub static PRIVATE_AI_TOKEN_SERVER_GET_INITIAL_DATA_PATH: FeatureParam<&'static str> =
    FeatureParam {
        feature: &PRIVATE_AI,
        name: "token-server-get-initial-data-path",
        default: "/v1/privatearateaipp/getInitialData",
    };

/// `kPrivateAiTokenServerGetTokensPath`: path of the blind-signed token request
/// on the auth token server.
pub static PRIVATE_AI_TOKEN_SERVER_GET_TOKENS_PATH: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "token-server-get-tokens-path",
    default: "/v1/privatearateaipp/auth-chrome",
};

/// `kPrivateAiAuthTokenCacheBatchSize`: number of auth tokens requested in each
/// batch.
pub static PRIVATE_AI_AUTH_TOKEN_CACHE_BATCH_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "auth-token-cache-batch-size",
    default: 5,
};

/// `kPrivateAiAuthTokenCacheLowWaterMark`: number of available auth tokens below
/// which a new batch is requested.
pub static PRIVATE_AI_AUTH_TOKEN_CACHE_LOW_WATER_MARK: FeatureParam<i32> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "auth-token-cache-low-water-mark",
    default: 1,
};

/// `kPrivateAiAuthTokenCacheExpirationFuzz`: maximum random duration subtracted
/// from the expiration time of each batch of auth tokens.
pub static PRIVATE_AI_AUTH_TOKEN_CACHE_EXPIRATION_FUZZ: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "auth-token-cache-expiration-fuzz",
    default: TimeDelta::from_minutes(15),
};

/// `kPrivateAiTryGetAuthTokensNotEligibleBackoff`: backoff for fetching auth
/// tokens when the user is not eligible.
pub static PRIVATE_AI_TRY_GET_AUTH_TOKENS_NOT_ELIGIBLE_BACKOFF: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &PRIVATE_AI,
        name: "try-get-auth-tokens-not-eligible-backoff",
        default: TimeDelta::from_hours(1),
    };

/// `kPrivateAiTryGetAuthTokensTransientBackoff`: initial backoff for fetching
/// auth tokens after a transient error.
pub static PRIVATE_AI_TRY_GET_AUTH_TOKENS_TRANSIENT_BACKOFF: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &PRIVATE_AI,
        name: "try-get-auth-tokens-transient-backoff",
        default: TimeDelta::from_secs(5),
    };

/// `kPrivateAiTryGetAuthTokensBugBackoff`: initial backoff for fetching auth
/// tokens after an error that suggests a bug.
pub static PRIVATE_AI_TRY_GET_AUTH_TOKENS_BUG_BACKOFF: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "try-get-auth-tokens-bug-backoff",
    default: TimeDelta::from_minutes(10),
};

/// `kPrivateAiBackoffJitter`: jitter factor applied to backoff durations.
pub static PRIVATE_AI_BACKOFF_JITTER: FeatureParam<f64> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "backoff-jitter",
    default: 0.25,
};

/// `kPrivateAiUnusedConnectionTimeout`: unused timeout for a Private AI
/// connection after creation.
pub static PRIVATE_AI_UNUSED_CONNECTION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PRIVATE_AI,
    name: "unused-connection-timeout",
    default: TimeDelta::from_minutes(1),
};

/// `kPrivateAiTlsUrl`: endpoint for Private AI TLS session.
pub static PRIVATE_AI_TLS_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI_USE_TLS_SESSION,
    name: "tls-url",
    default: "privatearatea.pa.googleapis.com/ws/mdi.privatearatea.PrivateTlsService.TlsSession",
};

/// `kPrivateAiExpectedServerName`: expected server name for TLS SNI and server
/// certificate hostname verification.
pub static PRIVATE_AI_EXPECTED_SERVER_NAME: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI_USE_TLS_SESSION,
    name: "expected-server-name",
    default: "pa-frontend.prod.google.com.prod.google.com.tca.pcit.goog",
};

/// `kPrivateAiTcaRootUrl`: URL to fetch the TCA root certificate.
pub static PRIVATE_AI_TCA_ROOT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI_USE_TLS_SESSION,
    name: "tca-root-url",
    default: "https://www.gstatic.com/oakct.transparentrelease.goog/tca/prod_tca_root_certificate.pem/prod_tca_root_certificate.pem",
};

/// `kPrivateAiOakCtCertUrl`: URL to fetch the OakCT certificate. The `.pem.pem`
/// suffix is intentional: the OakCT certificate chain for `<cert>.pem` is
/// published at `<cert>.pem/<cert>.pem.pem`.
pub static PRIVATE_AI_OAK_CT_CERT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI_USE_TLS_SESSION,
    name: "oakct-cert-url",
    default: "https://www.gstatic.com/oakct.transparentrelease.goog/tca/prod_tca_root_certificate.pem/prod_tca_root_certificate.pem.pem",
};

/// `kPrivateAiOakCtBaseDomain`: base domain for OakCT hostname verification.
pub static PRIVATE_AI_OAK_CT_BASE_DOMAIN: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI_USE_TLS_SESSION,
    name: "oakct-base-domain",
    default: "oakct.transparentrelease.goog",
};

/// `kPrivateAiOakCtNamespace`: namespace for OakCT hostname verification.
pub static PRIVATE_AI_OAK_CT_NAMESPACE: FeatureParam<&'static str> = FeatureParam {
    feature: &PRIVATE_AI_USE_TLS_SESSION,
    name: "oakct-namespace",
    default: "tca",
};

/// `private_ai::GetPrivateAiServiceUrl`: the Private AI service URL for the
/// active session protocol. `kPrivateAiTlsUrl` when `kPrivateAiUseTlsSession`
/// is enabled, `kPrivateAiUrl` otherwise.
pub fn get_private_ai_service_url(features: &FeatureList) -> String {
    if features.is_enabled(&PRIVATE_AI_USE_TLS_SESSION) {
        PRIVATE_AI_TLS_URL.get_string(features)
    } else {
        PRIVATE_AI_URL.get_string(features)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&PRIVATE_AI));
        assert!(features.is_enabled(&PRIVATE_AI_SERVER_ATTESTATION));
        assert!(features.is_enabled(&PRIVATE_AI_USE_TOKEN_ATTESTATION));
        assert!(!features.is_enabled(&PRIVATE_AI_SEND_CLIENT_METADATA));
        assert!(!features.is_enabled(&PRIVATE_AI_USE_TLS_SESSION));
    }

    #[test]
    fn feature_names() {
        assert_eq!("PrivateAi", PRIVATE_AI.name);
        assert_eq!("PrivateAiUseTlsSession", PRIVATE_AI_USE_TLS_SESSION.name);
    }

    #[test]
    fn param_defaults() {
        let features = FeatureList::default();
        assert_eq!("", PRIVATE_AI_API_KEY.get_string(&features));
        assert_eq!(
            "privatearatea.pa.googleapis.com/ws/mdi.privatearatea.PrivateArateaService.StartNoiseSession",
            PRIVATE_AI_URL.get_string(&features)
        );
        assert_eq!(
            "https://proxy.g2.fastly-masque.net:2498",
            PRIVATE_AI_PROXY_SERVER_URL.get_string(&features)
        );
        assert_eq!(
            "https://phosphor-pa.googleapis.com",
            PRIVATE_AI_TOKEN_SERVER_URL.get_string(&features)
        );
        assert_eq!(
            "/v1/privatearateaipp/getInitialData",
            PRIVATE_AI_TOKEN_SERVER_GET_INITIAL_DATA_PATH.get_string(&features)
        );
        assert_eq!(
            "/v1/privatearateaipp/auth-chrome",
            PRIVATE_AI_TOKEN_SERVER_GET_TOKENS_PATH.get_string(&features)
        );
        assert_eq!(5, PRIVATE_AI_AUTH_TOKEN_CACHE_BATCH_SIZE.get(&features));
        assert_eq!(1, PRIVATE_AI_AUTH_TOKEN_CACHE_LOW_WATER_MARK.get(&features));
        assert_eq!(
            TimeDelta::from_minutes(15),
            PRIVATE_AI_AUTH_TOKEN_CACHE_EXPIRATION_FUZZ.get(&features)
        );
        assert_eq!(
            TimeDelta::from_hours(1),
            PRIVATE_AI_TRY_GET_AUTH_TOKENS_NOT_ELIGIBLE_BACKOFF.get(&features)
        );
        assert_eq!(
            TimeDelta::from_secs(5),
            PRIVATE_AI_TRY_GET_AUTH_TOKENS_TRANSIENT_BACKOFF.get(&features)
        );
        assert_eq!(
            TimeDelta::from_minutes(10),
            PRIVATE_AI_TRY_GET_AUTH_TOKENS_BUG_BACKOFF.get(&features)
        );
        assert_eq!(0.25, PRIVATE_AI_BACKOFF_JITTER.get(&features));
        assert_eq!(
            TimeDelta::from_minutes(1),
            PRIVATE_AI_UNUSED_CONNECTION_TIMEOUT.get(&features)
        );
        assert_eq!("tca", PRIVATE_AI_OAK_CT_NAMESPACE.get_string(&features));
    }

    #[test]
    fn tls_params_are_default_while_their_feature_is_off() {
        let features = FeatureList::default();
        // The TLS parameters belong to kPrivateAiUseTlsSession, which is off.
        // A value set for them has no effect while the feature is off.
        let mut overridden = FeatureList::default();
        overridden.set_param(&PRIVATE_AI_USE_TLS_SESSION, "tls-url", "other");
        assert_eq!(
            "privatearatea.pa.googleapis.com/ws/mdi.privatearatea.PrivateTlsService.TlsSession",
            PRIVATE_AI_TLS_URL.get_string(&features)
        );
        assert_eq!(
            "privatearatea.pa.googleapis.com/ws/mdi.privatearatea.PrivateTlsService.TlsSession",
            PRIVATE_AI_TLS_URL.get_string(&overridden)
        );
        overridden.set_enabled(&PRIVATE_AI_USE_TLS_SESSION, true);
        assert_eq!("other", PRIVATE_AI_TLS_URL.get_string(&overridden));
    }

    #[test]
    fn service_url_follows_the_tls_session_feature() {
        let mut features = FeatureList::default();
        assert_eq!(
            "privatearatea.pa.googleapis.com/ws/mdi.privatearatea.PrivateArateaService.StartNoiseSession",
            get_private_ai_service_url(&features)
        );
        features.set_enabled(&PRIVATE_AI_USE_TLS_SESSION, true);
        assert_eq!(
            "privatearatea.pa.googleapis.com/ws/mdi.privatearatea.PrivateTlsService.TlsSession",
            get_private_ai_service_url(&features)
        );
    }

    #[test]
    fn oak_ct_cert_url_keeps_double_pem_suffix() {
        let features = FeatureList::default();
        assert!(PRIVATE_AI_OAK_CT_CERT_URL
            .get_string(&features)
            .ends_with("prod_tca_root_certificate.pem.pem"));
    }
}
