// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/net/network_diagnostics/google_services_connectivity_routine_util.{h,cc}`.
//!
//! The C++ `hosts_connectivity_diagnostics::ConnectivityResultCode` is generated
//! from a file that is not in the source tree, so its numbers are not known.
//! The enum here has the names only, with no numbers. The two
//! `chromeos::network_diagnostics::mojom` enums are copied from
//! `network_diagnostics.mojom`, with their numbers.

/// `kGoogleServicesConnectivityFailedToExecuteError`.
pub const GOOGLE_SERVICES_CONNECTIVITY_FAILED_TO_EXECUTE_ERROR: &str =
    "Failed to execute the connectivity test.";

/// `kGoogleServicesConnectivityInvalidProtobufError`.
pub const GOOGLE_SERVICES_CONNECTIVITY_INVALID_PROTOBUF_ERROR: &str =
    "Invalid protobuf response from connectivity test.";

/// `hosts_connectivity_diagnostics::ConnectivityResultCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectivityResultCode {
    Unspecified,
    Success,
    InternalError,
    NoValidHostname,
    UnknownError,
    ConnectionFailure,
    ConnectionTimeout,
    DnsResolutionError,
    ProxyDnsResolutionError,
    ProxyConnectionFailure,
    SslConnectionError,
    PeerCertificateError,
    HttpError,
    NoNetworkError,
    NoValidProxy,
}

/// `GoogleServicesConnectivityProblemType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoogleServicesConnectivityProblemType {
    InternalError = 0,
    UnknownError = 1,
    ConnectionFailure = 2,
    ConnectionTimeout = 3,
    DnsResolutionError = 4,
    SslConnectionError = 5,
    PeerCertificateError = 6,
    HttpError = 7,
    NoNetworkError = 8,
}

/// `GoogleServicesConnectivityProxyProblemType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoogleServicesConnectivityProxyProblemType {
    ProxyDnsResolutionError = 0,
    ProxyConnectionFailure = 1,
}

/// The hosts that the Google services connectivity check tests, in C++ order.
const GOOGLE_SERVICES_HOSTNAMES: &[&str] = &[
    "m.google.com",
    "chromeos-ca.gstatic.com",
    "clients3.google.com",
    "www.googleapis.com",
    "accounts.google.com",
    "www.google.com",
    "www.gstatic.com",
    "ssl.gstatic.com",
    "oauthaccountmanager.googleapis.com",
    "tools.google.com",
    "dl.google.com",
    "dl-ssl.google.com",
    "edgedl.me.gvt1.com",
    "cros-omahaproxy.appspot.com",
    "omahaproxy.appspot.com",
    "remotedesktop.google.com",
    "remotedesktop-pa.googleapis.com",
    "instantmessaging-pa.googleapis.com",
    "chrome.google.com",
    "clients2.google.com",
    "clients2.googleusercontent.com",
    "update.googleapis.com",
    "lh3.ggpht.com",
    "lh4.ggpht.com",
    "lh5.ggpht.com",
    "lh6.ggpht.com",
    "play.google.com",
    "android.googleapis.com",
    "android.apis.google.com",
    "android.clients.google.com",
    "gcm-http.googleapis.com",
    "fcm.googleapis.com",
    "gmscompliance-pa.googleapis.com",
    "connectivitycheck.android.com",
    "connectivitycheck.gstatic.com",
    "clients5.google.com",
    "clients6.google.com",
    "pki.google.com",
    "drive.google.com",
    "docs.google.com",
    "maps.googleapis.com",
];

/// `GetGoogleServicesHostnames`.
pub fn get_google_services_hostnames() -> &'static [&'static str] {
    GOOGLE_SERVICES_HOSTNAMES
}

/// `ToOptionalStrIfNonEmpty`: `None` for the empty string.
pub fn to_optional_str_if_non_empty(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// `IsSuccessfulOrUnspecifiedResult`.
pub fn is_successful_or_unspecified_result(result_code: ConnectivityResultCode) -> bool {
    matches!(
        result_code,
        ConnectivityResultCode::Success | ConnectivityResultCode::Unspecified
    )
}

/// `IsProxyConnectionError`.
pub fn is_proxy_connection_error(result_code: ConnectivityResultCode) -> bool {
    matches!(
        result_code,
        ConnectivityResultCode::ProxyDnsResolutionError
            | ConnectivityResultCode::ProxyConnectionFailure
    )
}

/// `IsNoValidProxyError`.
pub fn is_no_valid_proxy_error(result_code: ConnectivityResultCode) -> bool {
    result_code == ConnectivityResultCode::NoValidProxy
}

/// `ToConnectivityProblemType`. A code with no entry gives `InternalError`.
pub fn to_connectivity_problem_type(
    result_code: ConnectivityResultCode,
) -> GoogleServicesConnectivityProblemType {
    use GoogleServicesConnectivityProblemType as Problem;
    match result_code {
        ConnectivityResultCode::InternalError | ConnectivityResultCode::NoValidHostname => {
            Problem::InternalError
        }
        ConnectivityResultCode::UnknownError => Problem::UnknownError,
        ConnectivityResultCode::ConnectionFailure => Problem::ConnectionFailure,
        ConnectivityResultCode::ConnectionTimeout => Problem::ConnectionTimeout,
        ConnectivityResultCode::DnsResolutionError => Problem::DnsResolutionError,
        ConnectivityResultCode::SslConnectionError => Problem::SslConnectionError,
        ConnectivityResultCode::PeerCertificateError => Problem::PeerCertificateError,
        ConnectivityResultCode::HttpError => Problem::HttpError,
        ConnectivityResultCode::NoNetworkError => Problem::NoNetworkError,
        _ => Problem::InternalError,
    }
}

/// `ToProxyProblemType`. A code with no entry gives `ProxyConnectionFailure`.
pub fn to_proxy_problem_type(
    result_code: ConnectivityResultCode,
) -> GoogleServicesConnectivityProxyProblemType {
    use GoogleServicesConnectivityProxyProblemType as Problem;
    match result_code {
        ConnectivityResultCode::ProxyDnsResolutionError => Problem::ProxyDnsResolutionError,
        _ => Problem::ProxyConnectionFailure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_RESULT_CODES: [ConnectivityResultCode; 15] = [
        ConnectivityResultCode::Unspecified,
        ConnectivityResultCode::Success,
        ConnectivityResultCode::InternalError,
        ConnectivityResultCode::NoValidHostname,
        ConnectivityResultCode::UnknownError,
        ConnectivityResultCode::ConnectionFailure,
        ConnectivityResultCode::ConnectionTimeout,
        ConnectivityResultCode::DnsResolutionError,
        ConnectivityResultCode::ProxyDnsResolutionError,
        ConnectivityResultCode::ProxyConnectionFailure,
        ConnectivityResultCode::SslConnectionError,
        ConnectivityResultCode::PeerCertificateError,
        ConnectivityResultCode::HttpError,
        ConnectivityResultCode::NoNetworkError,
        ConnectivityResultCode::NoValidProxy,
    ];

    #[test]
    fn to_optional_str_if_non_empty_test() {
        assert_eq!(None, to_optional_str_if_non_empty(""));
        assert_eq!(
            Some("test".to_owned()),
            to_optional_str_if_non_empty("test")
        );
    }

    #[test]
    fn hostnames_are_listed() {
        let hostnames = get_google_services_hostnames();
        assert_eq!(Some(&"m.google.com"), hostnames.first());
        assert_eq!(Some(&"maps.googleapis.com"), hostnames.last());
    }

    #[test]
    fn is_successful_or_unspecified_result_test() {
        for code in ALL_RESULT_CODES {
            let expected = code == ConnectivityResultCode::Success
                || code == ConnectivityResultCode::Unspecified;
            assert_eq!(expected, is_successful_or_unspecified_result(code));
        }
    }

    #[test]
    fn is_proxy_connection_error_test() {
        for code in ALL_RESULT_CODES {
            let expected = code == ConnectivityResultCode::ProxyDnsResolutionError
                || code == ConnectivityResultCode::ProxyConnectionFailure;
            assert_eq!(expected, is_proxy_connection_error(code));
        }
    }

    #[test]
    fn is_no_valid_proxy_error_test() {
        for code in ALL_RESULT_CODES {
            let expected = code == ConnectivityResultCode::NoValidProxy;
            assert_eq!(expected, is_no_valid_proxy_error(code));
        }
    }

    #[test]
    fn to_connectivity_problem_type_test() {
        use GoogleServicesConnectivityProblemType as Problem;
        let mappings = [
            (
                ConnectivityResultCode::InternalError,
                Problem::InternalError,
            ),
            (
                ConnectivityResultCode::NoValidHostname,
                Problem::InternalError,
            ),
            (ConnectivityResultCode::UnknownError, Problem::UnknownError),
            (
                ConnectivityResultCode::ConnectionFailure,
                Problem::ConnectionFailure,
            ),
            (
                ConnectivityResultCode::ConnectionTimeout,
                Problem::ConnectionTimeout,
            ),
            (
                ConnectivityResultCode::DnsResolutionError,
                Problem::DnsResolutionError,
            ),
            (
                ConnectivityResultCode::SslConnectionError,
                Problem::SslConnectionError,
            ),
            (
                ConnectivityResultCode::PeerCertificateError,
                Problem::PeerCertificateError,
            ),
            (ConnectivityResultCode::HttpError, Problem::HttpError),
            (
                ConnectivityResultCode::NoNetworkError,
                Problem::NoNetworkError,
            ),
        ];
        for (code, expected) in mappings {
            assert_eq!(expected, to_connectivity_problem_type(code));
        }
        // A code that is not in the table gives the fallback.
        assert_eq!(
            Problem::InternalError,
            to_connectivity_problem_type(ConnectivityResultCode::Unspecified)
        );
    }

    #[test]
    fn to_proxy_problem_type_test() {
        use GoogleServicesConnectivityProxyProblemType as Problem;
        assert_eq!(
            Problem::ProxyDnsResolutionError,
            to_proxy_problem_type(ConnectivityResultCode::ProxyDnsResolutionError)
        );
        assert_eq!(
            Problem::ProxyConnectionFailure,
            to_proxy_problem_type(ConnectivityResultCode::ProxyConnectionFailure)
        );
    }

    #[test]
    fn to_proxy_problem_type_invalid_code_returns_fallback() {
        assert_eq!(
            GoogleServicesConnectivityProxyProblemType::ProxyConnectionFailure,
            to_proxy_problem_type(ConnectivityResultCode::DnsResolutionError)
        );
    }
}
