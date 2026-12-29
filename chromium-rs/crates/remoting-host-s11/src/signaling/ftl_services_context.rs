// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_services_context.h` and `.cc`.

use std::time::Duration;

use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
    ApiVersion_Value, ClientInfo, Id, IdType_Type, Platform_Type, RequestHeader,
};
use net_base_s3::backoff_entry::Policy;
use remoting_base_s4::service_urls::ServiceUrls;

/// `FtlServicesContext::kBackoffInitialDelay`.
pub const BACKOFF_INITIAL_DELAY: Duration = Duration::from_secs(1);

/// `FtlServicesContext::kBackoffMaxDelay`.
pub const BACKOFF_MAX_DELAY: Duration = Duration::from_secs(60);

const CHROMOTING_APP_IDENTIFIER: &str = "CRD";

/// The build values that `CreateRequestHeader()` reads from the C++ macros
/// `VERSION_MAJOR`, `VERSION_BUILD`, `VERSION_PATCH` and the platform of the
/// build configuration. `chrome/version.h` and `build/build_config.h` are not
/// in any slice, so the caller supplies them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildInfo {
    pub version_major: i32,
    pub version_build: i32,
    pub version_patch: i32,
    pub platform_type: Platform_Type,
}

/// Returns the backoff policy for the FTL requests.
pub fn get_backoff_policy() -> &'static Policy {
    static BACKOFF_POLICY: Policy = Policy {
        // Number of initial errors (in sequence) to ignore before applying
        // exponential back-off rules.
        num_errors_to_ignore: 0,
        // Initial delay for exponential back-off in ms.
        initial_delay_ms: 1000,
        // Factor by which the waiting time will be multiplied.
        multiply_factor: 2.0,
        // Fuzzing percentage. ex: 10% will spread requests randomly between
        // 90%-100% of the calculated time.
        jitter_factor: 0.5,
        // Maximum amount of time we are willing to delay our request in ms.
        maximum_backoff_ms: 60_000,
        // Time to keep an entry from being discarded even when it has no
        // significant state, -1 to never discard.
        entry_lifetime_ms: -1,
        // Starts with initial delay.
        always_use_initial_delay: false,
    };
    &BACKOFF_POLICY
}

/// Returns the endpoint of the FTL server.
pub fn get_server_endpoint() -> String {
    ServiceUrls::get_instance(None)
        .ftl_server_endpoint()
        .to_string()
}

/// Returns the identifier of this app, `CRD`, for the FTL services.
pub fn get_chromoting_app_identifier() -> String {
    CHROMOTING_APP_IDENTIFIER.to_string()
}

/// Creates the FTL identifier of `ftl_id`, which is an e-mail address.
pub fn create_id_from_string(ftl_id: &str) -> Id {
    Id {
        id: ftl_id.to_string(),
        app: get_chromoting_app_identifier(),
        // The C++ still uses the e-mail type. Its note says to move to the
        // chromoting ID type.
        r#type: IdType_Type::EMAIL,
        ..Id::default()
    }
}

/// Creates the header of an FTL request, with `ftl_auth_token` if it is not
/// empty. `build_info` supplies the version and platform of this build.
pub fn create_request_header(ftl_auth_token: &[u8], build_info: &BuildInfo) -> RequestHeader {
    let mut header = RequestHeader {
        request_id: generate_random_v4_uuid(),
        app: CHROMOTING_APP_IDENTIFIER.to_string(),
        ..RequestHeader::default()
    };
    if !ftl_auth_token.is_empty() {
        header.auth_token_payload = ftl_auth_token.to_vec();
    }
    // Chrome's version has four number components, and the VERSION_MINOR is
    // always 0, like X.0.X.X. The FTL server requires three-component version
    // numbers, so the VERSION_MINOR is skipped and VERSION_BUILD is used.
    header.client_info = Some(ClientInfo {
        api_version: ApiVersion_Value::V4,
        version_major: build_info.version_major,
        version_minor: build_info.version_build,
        version_point: build_info.version_patch,
        platform_type: build_info.platform_type,
        ..ClientInfo::default()
    });
    header
}

/// Returns a random version 4 UUID in lowercase, as `base::Uuid` does.
fn generate_random_v4_uuid() -> String {
    let token = UnguessableToken::create(&SystemRandom).token();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&token.high.to_be_bytes());
    bytes[8..].copy_from_slice(&token.low.to_be_bytes());
    // Version 4, and the RFC 4122 variant.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_BUILD_INFO: BuildInfo = BuildInfo {
        version_major: 1,
        version_build: 2,
        version_patch: 3,
        platform_type: Platform_Type::FTL_DESKTOP,
    };

    #[test]
    fn get_backoff_policy() {
        let policy = super::get_backoff_policy();
        assert_eq!(policy.num_errors_to_ignore, 0);
        assert_eq!(
            i128::from(policy.initial_delay_ms),
            BACKOFF_INITIAL_DELAY.as_millis() as i128
        );
        assert_eq!(policy.multiply_factor, 2.0);
        assert_eq!(policy.jitter_factor, 0.5);
        assert_eq!(
            i128::from(policy.maximum_backoff_ms),
            BACKOFF_MAX_DELAY.as_millis() as i128
        );
        assert_eq!(policy.entry_lifetime_ms, -1);
        assert!(!policy.always_use_initial_delay);
    }

    #[test]
    fn get_chromoting_app_identifier() {
        assert_eq!(super::get_chromoting_app_identifier(), "CRD");
    }

    #[test]
    fn create_id_from_string() {
        let id = super::create_id_from_string("test_id");
        assert_eq!(id.id, "test_id");
        assert_eq!(id.app, "CRD");
        assert_eq!(id.r#type, IdType_Type::EMAIL);
    }

    #[test]
    fn create_request_header() {
        let header = super::create_request_header(b"test_token", &TEST_BUILD_INFO);
        assert!(!header.request_id.is_empty());
        assert_eq!(header.app, "CRD");
        assert_eq!(header.auth_token_payload, b"test_token");
        let client_info = header.client_info.as_ref();
        assert!(client_info.is_some());
        assert_eq!(
            client_info.map(|info| info.api_version),
            Some(ApiVersion_Value::V4)
        );
    }

    #[test]
    fn create_request_header_empty_token() {
        let header = super::create_request_header(b"", &TEST_BUILD_INFO);
        assert!(header.auth_token_payload.is_empty());
    }

    #[test]
    fn create_request_header_uses_build_versions() {
        let header = super::create_request_header(b"", &TEST_BUILD_INFO);
        let client_info = header.client_info.unwrap_or_default();
        assert_eq!(client_info.version_major, 1);
        assert_eq!(client_info.version_minor, 2);
        assert_eq!(client_info.version_point, 3);
        assert_eq!(client_info.platform_type, Platform_Type::FTL_DESKTOP);
    }

    #[test]
    fn request_id_is_a_lowercase_v4_uuid() {
        let id = generate_random_v4_uuid();
        assert_eq!(id.len(), 36);
        let parts: Vec<&str> = id.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(id
            .chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert!(parts[2].starts_with('4'));
        assert!(matches!(
            parts[3].chars().next(),
            Some('8' | '9' | 'a' | 'b')
        ));
    }
}
