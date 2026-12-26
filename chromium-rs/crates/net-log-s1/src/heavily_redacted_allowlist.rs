// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/log/net_log_heavily_redacted_allowlist.h`: the parameters that the
//! heavily redacted capture mode keeps.
//!
//! No slice lists this header, so it is ported here with `net::NetLog`, which
//! needs it. The C++ set is sorted at compile time, so the order here does not
//! matter, and the lookup is a plain search.

/// `kNetLogHeavilyRedactedParamAllowlist`.
pub const HEAVILY_REDACTED_PARAM_ALLOWLIST: &[&str] = &[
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

/// Whether the heavily redacted mode keeps the parameter `name`.
pub fn is_heavily_redacted_param_allowed(name: &str) -> bool {
    HEAVILY_REDACTED_PARAM_ALLOWLIST.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_has_the_cpp_entries() {
        assert_eq!(HEAVILY_REDACTED_PARAM_ALLOWLIST.len(), 54);
        assert!(is_heavily_redacted_param_allowed("method"));
        assert!(!is_heavily_redacted_param_allowed("should_be_stripped"));
    }
}
