// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_switches.{h,cc}`.
//!
//! The C++ declares `char[]` constants that name command-line switches. Here
//! they are `&str` constants with the same switch names.
//!
//! The constants are only names. This port does not read the command line.

/// `switches::kForceEffectiveConnectionType`. Forces Network Quality Estimator
/// (NQE) to return a specific effective connection type.
pub const FORCE_EFFECTIVE_CONNECTION_TYPE: &str = "force-effective-connection-type";

/// `switches::kForcePermissionPolicyUnloadDefaultEnabled`. If set, the unload
/// event cannot be disabled by default by Permissions-Policy.
pub const FORCE_PERMISSION_POLICY_UNLOAD_DEFAULT_ENABLED: &str =
    "force-permission-policy-unload-default-enabled";

/// `switches::kHostResolverRules`. These mappings only apply to the host
/// resolver.
pub const HOST_RESOLVER_RULES: &str = "host-resolver-rules";

/// `switches::kHostRules`. Deprecated alias for backwards compatibility, now
/// does the same thing as `--host-resolver-rules`, which should be used
/// instead.
pub const HOST_RULES: &str = "host-rules";

/// `switches::kIgnoreCertificateErrorsSPKIList`. A set of public key hashes for
/// which to ignore certificate-related errors. The switch value is a
/// comma-separated list of Base64-encoded SHA-256 SPKI Fingerprints.
pub const IGNORE_CERTIFICATE_ERRORS_SPKI_LIST: &str = "ignore-certificate-errors-spki-list";

/// `switches::kLogNetLogDuration`. Duration, in seconds, for network logging.
pub const LOG_NET_LOG_DURATION: &str = "net-log-duration";

/// `switches::kNetLogCaptureMode`. Granularity of events to capture in the
/// network log: "Default", "IncludeSensitive" or "Everything".
pub const NET_LOG_CAPTURE_MODE: &str = "net-log-capture-mode";

/// `switches::kNetLogFileFormat`. Format of the network log file: "json" or
/// "ndjson".
pub const NET_LOG_FILE_FORMAT: &str = "net-log-file-format";

/// `switches::kNetLogMaxSizeMb`. Maximum size, in megabytes, of the network
/// log file.
pub const NET_LOG_MAX_SIZE_MB: &str = "net-log-max-size-mb";

/// `switches::kSSLKeyLogFile`. File to which SSL key material is logged.
pub const SSL_KEY_LOG_FILE: &str = "ssl-key-log-file";

/// `switches::kTestThirdPartyCookiePhaseout`.
pub const TEST_THIRD_PARTY_COOKIE_PHASEOUT: &str = "test-third-party-cookie-phaseout";

/// `switches::kUnsafelyTreatInsecureOriginAsSecure`. Treat given (insecure)
/// origins as secure origins, as a comma-separated list.
pub const UNSAFELY_TREAT_INSECURE_ORIGIN_AS_SECURE: &str =
    "unsafely-treat-insecure-origin-as-secure";

/// `switches::kAdditionalTrustTokenKeyCommitments`. Additional Private State
/// Tokens key commitments, as a JSON dictionary.
pub const ADDITIONAL_TRUST_TOKEN_KEY_COMMITMENTS: &str =
    "additional-private-state-token-key-commitments";

/// `switches::kIpAddressSpaceOverrides`. Manual overrides to the IP endpoint
/// to IP address space mapping, as a comma-separated list of
/// `<endpoint|ip-range>=<address space>` pairs.
pub const IP_ADDRESS_SPACE_OVERRIDES: &str = "ip-address-space-overrides";

/// `switches::kLocalNetworkAccessPermissionsPolicyDefaultEnabled`. If set,
/// Local Network Access permissions policy features are default enabled in all
/// frames.
pub const LOCAL_NETWORK_ACCESS_PERMISSIONS_POLICY_DEFAULT_ENABLED: &str =
    "local-network-access-permissions-policy-default-enabled";

/// `switches::kDisableSharedDictionaryStorageCleanupForTesting`. Disables the
/// shared dictionary storage clean up task. Only for testing.
pub const DISABLE_SHARED_DICTIONARY_STORAGE_CLEANUP_FOR_TESTING: &str =
    "disable-shared-dictionary-storage-cleanup-for-testing";

/// `switches::kIgnoreBadMessageForTesting`. Ignores bad mojo message reports.
/// Only for testing.
pub const IGNORE_BAD_MESSAGE_FOR_TESTING: &str = "ignore-bad-message-for-testing";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names_are_the_chromium_names() {
        assert_eq!(
            FORCE_EFFECTIVE_CONNECTION_TYPE,
            "force-effective-connection-type"
        );
        assert_eq!(HOST_RULES, "host-rules");
        assert_eq!(LOG_NET_LOG_DURATION, "net-log-duration");
        assert_eq!(
            ADDITIONAL_TRUST_TOKEN_KEY_COMMITMENTS,
            "additional-private-state-token-key-commitments"
        );
        assert_eq!(
            IGNORE_BAD_MESSAGE_FOR_TESTING,
            "ignore-bad-message-for-testing"
        );
    }
}
