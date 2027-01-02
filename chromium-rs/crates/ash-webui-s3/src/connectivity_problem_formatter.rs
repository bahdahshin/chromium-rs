// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/diagnostics_ui/backend/system/connectivity_problem_formatter.{h,cc}`:
//! formats Google services connectivity problems as plain text for the session
//! log.
//!
//! The mojom types come from `chrome-browser-s23`, which has the data types of
//! `network_diagnostics.mojom`. The C++ formats times with
//! `base::TimeFormatShortDateAndTime` in the current locale. That function is
//! not in `chromium-base`, so the caller passes a [`ShortDateAndTimeFormatter`].

use chrome_browser_s23::network_diagnostics_mojom::{
    GoogleServicesConnectivityConnectionError, GoogleServicesConnectivityConnectionErrorInfo,
    GoogleServicesConnectivityNoValidProxyError, GoogleServicesConnectivityProblem,
    GoogleServicesConnectivityProblemType, GoogleServicesConnectivityProxyConnectionError,
    GoogleServicesConnectivityProxyProblemType,
};
use chromium_base::time::Time;

/// `base::TimeFormatShortDateAndTime`, in the current locale.
pub trait ShortDateAndTimeFormatter {
    fn format_short_date_and_time(&self, time: Time) -> String;
}

const STATUS_FAIL_PREFIX: &str = "  Status: FAIL - ";
const ERROR_PREFIX: &str = "  Error: ";
const RESOLUTION_PREFIX: &str = "  Resolution: ";
const PROXY_PREFIX: &str = "  Proxy: ";

/// The text of a [`GoogleServicesConnectivityProblemType`] without the mojom `k`
/// prefix, which is what the C++ prints.
fn problem_type_label(problem_type: GoogleServicesConnectivityProblemType) -> &'static str {
    match problem_type {
        GoogleServicesConnectivityProblemType::InternalError => "InternalError",
        GoogleServicesConnectivityProblemType::UnknownError => "UnknownError",
        GoogleServicesConnectivityProblemType::ConnectionFailure => "ConnectionFailure",
        GoogleServicesConnectivityProblemType::ConnectionTimeout => "ConnectionTimeout",
        GoogleServicesConnectivityProblemType::DnsResolutionError => "DnsResolutionError",
        GoogleServicesConnectivityProblemType::SslConnectionError => "SslConnectionError",
        GoogleServicesConnectivityProblemType::PeerCertificateError => "PeerCertificateError",
        GoogleServicesConnectivityProblemType::HttpError => "HttpError",
        GoogleServicesConnectivityProblemType::NoNetworkError => "NoNetworkError",
    }
}

/// The text of a [`GoogleServicesConnectivityProxyProblemType`] without the
/// mojom `k` prefix.
fn proxy_problem_type_label(
    problem_type: GoogleServicesConnectivityProxyProblemType,
) -> &'static str {
    match problem_type {
        GoogleServicesConnectivityProxyProblemType::ProxyDnsResolutionError => {
            "ProxyDnsResolutionError"
        }
        GoogleServicesConnectivityProxyProblemType::ProxyConnectionFailure => {
            "ProxyConnectionFailure"
        }
    }
}

fn format_time(formatter: &dyn ShortDateAndTimeFormatter, time: Time) -> String {
    formatter.format_short_date_and_time(time)
}

fn append_connection_info_lines(
    out: &mut String,
    formatter: &dyn ShortDateAndTimeFormatter,
    info: &GoogleServicesConnectivityConnectionErrorInfo,
) {
    if let Some(start) = info.timestamp_start {
        out.push_str("  Start: ");
        out.push_str(&format_time(formatter, start));
        out.push('\n');
    }
    if let Some(end) = info.timestamp_end {
        out.push_str("  End: ");
        out.push_str(&format_time(formatter, end));
        out.push('\n');
    }
    out.push_str(ERROR_PREFIX);
    out.push_str(&info.error_details.error_message);
    out.push('\n');
    if let Some(resolution) = &info.error_details.resolution_message {
        out.push_str(RESOLUTION_PREFIX);
        out.push_str(resolution);
        out.push('\n');
    }
}

fn format_connection_error(
    formatter: &dyn ShortDateAndTimeFormatter,
    error: &GoogleServicesConnectivityConnectionError,
) -> String {
    let mut out = String::new();
    if !error.connection_info.hostname.is_empty() {
        out.push_str(&error.connection_info.hostname);
        out.push_str(":\n");
    }
    out.push_str(STATUS_FAIL_PREFIX);
    out.push_str(problem_type_label(error.problem_type));
    out.push('\n');
    if let Some(proxy) = &error.proxy {
        out.push_str(PROXY_PREFIX);
        out.push_str(proxy);
        out.push('\n');
    }
    append_connection_info_lines(&mut out, formatter, &error.connection_info);
    out
}

fn format_proxy_connection_error(
    formatter: &dyn ShortDateAndTimeFormatter,
    error: &GoogleServicesConnectivityProxyConnectionError,
) -> String {
    let mut out = String::new();
    out.push_str(&error.connection_info.hostname);
    out.push_str(":\n");
    out.push_str(STATUS_FAIL_PREFIX);
    out.push_str(proxy_problem_type_label(error.problem_type));
    out.push('\n');
    out.push_str(PROXY_PREFIX);
    out.push_str(&error.proxy);
    out.push('\n');
    append_connection_info_lines(&mut out, formatter, &error.connection_info);
    out
}

fn format_no_valid_proxy_error(error: &GoogleServicesConnectivityNoValidProxyError) -> String {
    let mut out = String::new();
    out.push_str(error.proxy.as_deref().unwrap_or("Proxy error"));
    out.push_str(":\n");
    if let Some(hostname) = &error.hostname {
        out.push_str("  Hostname: ");
        out.push_str(hostname);
        out.push('\n');
    }
    out.push_str(STATUS_FAIL_PREFIX);
    out.push_str("No Valid Proxy\n");
    out.push_str(ERROR_PREFIX);
    out.push_str(&error.error_details.error_message);
    out.push('\n');
    if let Some(resolution) = &error.error_details.resolution_message {
        out.push_str(RESOLUTION_PREFIX);
        out.push_str(resolution);
        out.push('\n');
    }
    out
}

/// `FormatConnectivityProblems`: one block per problem, blocks separated by an
/// empty line. Returns the empty string for no problems.
pub fn format_connectivity_problems(
    formatter: &dyn ShortDateAndTimeFormatter,
    problems: &[GoogleServicesConnectivityProblem],
) -> String {
    let blocks: Vec<String> = problems
        .iter()
        .map(|problem| match problem {
            GoogleServicesConnectivityProblem::ConnectionError(error) => {
                format_connection_error(formatter, error)
            }
            GoogleServicesConnectivityProblem::ProxyConnectionError(error) => {
                format_proxy_connection_error(formatter, error)
            }
            GoogleServicesConnectivityProblem::NoValidProxyError(error) => {
                format_no_valid_proxy_error(error)
            }
        })
        .collect();
    blocks.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s23::network_diagnostics_mojom::GoogleServicesConnectivityErrorDetails;

    /// Stands in for the locale formatter. The tests only check that a time is
    /// printed.
    struct FixedFormatter;

    impl ShortDateAndTimeFormatter for FixedFormatter {
        fn format_short_date_and_time(&self, time: Time) -> String {
            format!("TIME{}", time.to_time_t())
        }
    }

    const TEST_HOSTNAME: &str = "clients1.google.com";
    const TEST_PROXY: &str = "proxy.corp:8080";
    const TEST_ERROR_MSG: &str = "Connection refused";

    fn make_connection_error(
        hostname: &str,
        problem_type: GoogleServicesConnectivityProblemType,
        error_message: &str,
        proxy: Option<&str>,
        timestamp_start: Option<Time>,
        timestamp_end: Option<Time>,
        resolution_message: Option<&str>,
    ) -> GoogleServicesConnectivityProblem {
        GoogleServicesConnectivityProblem::ConnectionError(
            GoogleServicesConnectivityConnectionError {
                problem_type,
                proxy: proxy.map(str::to_string),
                connection_info: GoogleServicesConnectivityConnectionErrorInfo {
                    hostname: hostname.to_string(),
                    error_details: GoogleServicesConnectivityErrorDetails {
                        error_message: error_message.to_string(),
                        resolution_message: resolution_message.map(str::to_string),
                    },
                    timestamp_start,
                    timestamp_end,
                },
            },
        )
    }

    fn make_proxy_connection_error(
        hostname: &str,
        proxy: &str,
        problem_type: GoogleServicesConnectivityProxyProblemType,
        error_message: &str,
    ) -> GoogleServicesConnectivityProblem {
        GoogleServicesConnectivityProblem::ProxyConnectionError(
            GoogleServicesConnectivityProxyConnectionError {
                problem_type,
                proxy: proxy.to_string(),
                connection_info: GoogleServicesConnectivityConnectionErrorInfo {
                    hostname: hostname.to_string(),
                    error_details: GoogleServicesConnectivityErrorDetails {
                        error_message: error_message.to_string(),
                        resolution_message: None,
                    },
                    timestamp_start: None,
                    timestamp_end: None,
                },
            },
        )
    }

    fn make_no_valid_proxy_error(
        error_message: &str,
        hostname: Option<&str>,
        proxy: Option<&str>,
        resolution_message: Option<&str>,
    ) -> GoogleServicesConnectivityProblem {
        GoogleServicesConnectivityProblem::NoValidProxyError(
            GoogleServicesConnectivityNoValidProxyError {
                hostname: hostname.map(str::to_string),
                proxy: proxy.map(str::to_string),
                error_details: GoogleServicesConnectivityErrorDetails {
                    error_message: error_message.to_string(),
                    resolution_message: resolution_message.map(str::to_string),
                },
            },
        )
    }

    /// The expected label of a problem type: its name without the `k` prefix.
    fn expected_label(problem_type: GoogleServicesConnectivityProblemType) -> String {
        format!("{problem_type:?}")
    }

    fn expected_proxy_label(problem_type: GoogleServicesConnectivityProxyProblemType) -> String {
        format!("{problem_type:?}")
    }

    fn format(problems: &[GoogleServicesConnectivityProblem]) -> String {
        format_connectivity_problems(&FixedFormatter, problems)
    }

    #[test]
    fn empty_problems() {
        assert_eq!("", format(&[]));
    }

    #[test]
    fn connection_error_minimal() {
        let problems = [make_connection_error(
            TEST_HOSTNAME,
            GoogleServicesConnectivityProblemType::ConnectionFailure,
            TEST_ERROR_MSG,
            None,
            None,
            None,
            None,
        )];
        let result = format(&problems);

        let expected = "clients1.google.com:\n\
                        \x20 Status: FAIL - ConnectionFailure\n\
                        \x20 Error: Connection refused\n";
        assert_eq!(expected, result);
    }

    #[test]
    fn connection_error_all_fields() {
        // 2026-02-19 10:29:40 UTC and 10:29:41 UTC.
        let start_time = Time::from_time_t(1_771_496_980);
        let end_time = Time::from_time_t(1_771_496_981);

        let problems = [make_connection_error(
            TEST_HOSTNAME,
            GoogleServicesConnectivityProblemType::DnsResolutionError,
            "DNS lookup failed",
            Some(TEST_PROXY),
            Some(start_time),
            Some(end_time),
            Some("Check DNS settings"),
        )];
        let result = format(&problems);

        assert!(result.contains("clients1.google.com:\n"));
        assert!(result.contains("  Status: FAIL - DnsResolutionError\n"));
        assert!(result.contains("  Proxy: proxy.corp:8080\n"));
        assert!(result.contains("  Start: "));
        assert!(result.contains("  End: "));
        assert!(result.contains("  Error: DNS lookup failed\n"));
        assert!(result.contains("  Resolution: Check DNS settings\n"));
        // Verify absence of fields not expected.
        assert!(!result.contains("Hostname:"));
    }

    #[test]
    fn proxy_connection_error() {
        let problems = [make_proxy_connection_error(
            TEST_HOSTNAME,
            "squid.corp:3128",
            GoogleServicesConnectivityProxyProblemType::ProxyConnectionFailure,
            "Proxy connection refused",
        )];
        let result = format(&problems);

        let expected = "clients1.google.com:\n\
                        \x20 Status: FAIL - ProxyConnectionFailure\n\
                        \x20 Proxy: squid.corp:3128\n\
                        \x20 Error: Proxy connection refused\n";
        assert_eq!(expected, result);
    }

    #[test]
    fn no_valid_proxy_error_with_proxy() {
        let problems = [make_no_valid_proxy_error(
            "Invalid proxy URL",
            None,
            Some("bad-proxy:9999"),
            Some("Fix proxy configuration"),
        )];
        let result = format(&problems);

        let expected = "bad-proxy:9999:\n\
                        \x20 Status: FAIL - No Valid Proxy\n\
                        \x20 Error: Invalid proxy URL\n\
                        \x20 Resolution: Fix proxy configuration\n";
        assert_eq!(expected, result);
    }

    #[test]
    fn no_valid_proxy_error_with_hostname() {
        let problems = [make_no_valid_proxy_error(
            "No proxy available for host",
            Some("clients3.google.com"),
            None,
            None,
        )];
        let result = format(&problems);

        let expected = "Proxy error:\n\
                        \x20 Hostname: clients3.google.com\n\
                        \x20 Status: FAIL - No Valid Proxy\n\
                        \x20 Error: No proxy available for host\n";
        assert_eq!(expected, result);
    }

    #[test]
    fn mixed_errors() {
        let problems = [
            make_connection_error(
                "host-a.example.com",
                GoogleServicesConnectivityProblemType::ConnectionTimeout,
                "Timed out",
                None,
                None,
                None,
                None,
            ),
            make_proxy_connection_error(
                "host-b.example.com",
                "squid:3128",
                GoogleServicesConnectivityProxyProblemType::ProxyDnsResolutionError,
                "Cannot resolve proxy",
            ),
            make_no_valid_proxy_error("No proxy available", None, Some("bad-proxy"), None),
        ];
        let result = format(&problems);

        // Blocks are separated by "\n" (from JoinString).
        assert!(result.contains(
            "host-a.example.com:\n\
             \x20 Status: FAIL - ConnectionTimeout\n\
             \x20 Error: Timed out\n"
        ));
        assert!(result.contains(
            "host-b.example.com:\n\
             \x20 Status: FAIL - ProxyDnsResolutionError\n\
             \x20 Proxy: squid:3128\n\
             \x20 Error: Cannot resolve proxy\n"
        ));
        assert!(result.contains(
            "bad-proxy:\n\
             \x20 Status: FAIL - No Valid Proxy\n\
             \x20 Error: No proxy available\n"
        ));
    }

    #[test]
    fn all_problem_type_labels() {
        let all_types = [
            GoogleServicesConnectivityProblemType::InternalError,
            GoogleServicesConnectivityProblemType::UnknownError,
            GoogleServicesConnectivityProblemType::ConnectionFailure,
            GoogleServicesConnectivityProblemType::ConnectionTimeout,
            GoogleServicesConnectivityProblemType::DnsResolutionError,
            GoogleServicesConnectivityProblemType::SslConnectionError,
            GoogleServicesConnectivityProblemType::PeerCertificateError,
            GoogleServicesConnectivityProblemType::HttpError,
            GoogleServicesConnectivityProblemType::NoNetworkError,
        ];
        for problem_type in all_types {
            let problems = [make_connection_error(
                "host",
                problem_type,
                "err",
                None,
                None,
                None,
                None,
            )];
            let result = format(&problems);
            let expected_label = format!("  Status: FAIL - {}\n", expected_label(problem_type));
            assert!(
                result.contains(&expected_label),
                "Expected label: {expected_label}\nGot: {result}"
            );
        }
    }

    #[test]
    fn all_proxy_problem_type_labels() {
        let all_proxy_types = [
            GoogleServicesConnectivityProxyProblemType::ProxyDnsResolutionError,
            GoogleServicesConnectivityProxyProblemType::ProxyConnectionFailure,
        ];
        for problem_type in all_proxy_types {
            let problems = [make_proxy_connection_error(
                "host",
                "proxy:8080",
                problem_type,
                "err",
            )];
            let result = format(&problems);
            let expected_label =
                format!("  Status: FAIL - {}\n", expected_proxy_label(problem_type));
            assert!(
                result.contains(&expected_label),
                "Expected label: {expected_label}\nGot: {result}"
            );
        }
    }

    #[test]
    fn connection_error_empty_hostname() {
        let error_message = "Failed to execute the connectivity test.";
        let expected = "  Status: FAIL - InternalError\n\
                        \x20 Error: Failed to execute the connectivity test.\n";

        let problems = [make_connection_error(
            "",
            GoogleServicesConnectivityProblemType::InternalError,
            error_message,
            None,
            None,
            None,
            None,
        )];
        let result = format(&problems);

        // Empty hostname should not produce a leading ":\n" line.
        assert!(!result.contains(":\n"));
        assert_eq!(expected, result);
    }
}
