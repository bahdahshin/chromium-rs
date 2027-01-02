// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/log/net_log_heavily_redacted_allowlist.h`.
//!
//! The parameters that the heavily redacted NetLog capture mode keeps. Only
//! parameters that reveal nothing privacy-sensitive belong here: timing,
//! protocol details, predefined error codes and sizes, and not addresses,
//! host names, URLs, header values or credentials.
//!
//! The C++ set is built with `base::MakeFixedFlatSet`, which sorts it at
//! compile time. Here the slice is kept in the same order and searched with a
//! plain `contains`, so the lookup result is the same.

/// `kNetLogHeavilyRedactedParamAllowlist`: the names of the parameters that the
/// heavily redacted capture mode keeps.
pub const NET_LOG_HEAVILY_REDACTED_PARAM_ALLOWLIST: &[&str] = &[
    "allow_cached_response",
    "allow_dns_over_https_upgrade",
    "append_to_multi_label_name",
    "attempts",
    "backup_job",
    "byte_count",
    "cached",
    "can_use_insecure_dns_transactions",
    "can_use_secure_dns_transactions",
    "cert_status",
    "dns_over_tls_active",
    "dns_query_type",
    "doh_attempts",
    "elapsed",
    "error_ttl_sec",
    "expect_spdy",
    "extraction_error",
    "from_peer",
    "get_address_net_error",
    "get_sts_state_result",
    "host_found_in_hsts_bypass_list",
    "ipv6_available",
    "is_preconnect",
    "is_speculative",
    "load_flags",
    "method",
    "ndots",
    "net_error",
    "num_hosts",
    "os_error",
    "priority",
    "privacy_mode",
    "queued_transactions",
    "quic_error",
    "quic_rst_stream_error",
    "request_type",
    "resolve_error",
    "rotate",
    "secure_dns_mode",
    "secure_dns_policy",
    "secure",
    "should_upgrade_to_ssl",
    "should_wait",
    "source_dependency",
    "ssl_error",
    "started_transactions",
    "thread_number",
    "timedout",
    "timeout",
    "transactions_needed",
    "type",
    "unhandled_options",
    "use_local_ipv6",
    "using_quic",
];

/// Returns true if a parameter called `name` is kept by the heavily redacted
/// capture mode.
pub fn is_net_log_heavily_redacted_param_allowed(name: &str) -> bool {
    NET_LOG_HEAVILY_REDACTED_PARAM_ALLOWLIST.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_has_the_expected_entries() {
        assert_eq!(NET_LOG_HEAVILY_REDACTED_PARAM_ALLOWLIST.len(), 54);
        assert!(is_net_log_heavily_redacted_param_allowed("net_error"));
        assert!(is_net_log_heavily_redacted_param_allowed("using_quic"));
        assert!(!is_net_log_heavily_redacted_param_allowed("host"));
        assert!(!is_net_log_heavily_redacted_param_allowed(""));
    }
}
