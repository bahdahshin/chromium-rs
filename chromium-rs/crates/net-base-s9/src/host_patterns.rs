// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/device_bound_sessions/host_patterns.h` and `.cc`: the host patterns of
//! device bound session scopes.

use url_s2::url_util::host_is_ip_address;

/// Returns whether `host_pattern` is valid, that is it can match hosts. The
/// pattern is a full host name, exactly `*`, or a `*.` followed by the rest of
/// a domain. A `*` is allowed only at the start.
pub fn is_valid_host_pattern(host_pattern: &str) -> bool {
    if host_pattern.is_empty() {
        return false;
    }
    if host_pattern == "*" {
        return true;
    }
    let host_part = host_pattern.strip_prefix("*.").unwrap_or(host_pattern);
    // No `*` is allowed except in the initial position.
    !host_part.contains('*')
}

/// Returns whether `host_pattern` matches `host`. A `*` matches any host. A
/// `*.` pattern matches every host that ends with the rest of the pattern,
/// unless `host` is an IP address. Any other pattern must be equal to `host`.
pub fn matches_host_pattern(host_pattern: &str, host: &str) -> bool {
    if host_pattern == "*" {
        return true;
    }
    // `host_pattern.substr(1)` of C++: the pattern without its `*`.
    if host_pattern.starts_with("*.")
        && host.ends_with(&host_pattern[1..])
        && !host_is_ip_address(&url_parse_s1::Url::default(), host.as_bytes())
    {
        return true;
    }
    host == host_pattern
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The host of `spec`, as text. Hosts of valid URLs are ASCII.
    fn host_of(spec: &str) -> String {
        let url = url_parse_s1::gurl(spec);
        String::from_utf8_lossy(url.host()).into_owned()
    }

    #[test]
    fn is_valid_host_pattern_cases() {
        assert!(!is_valid_host_pattern(""));
        assert!(!is_valid_host_pattern("a.*.test"));
        assert!(!is_valid_host_pattern("*a.test"));
        assert!(is_valid_host_pattern("*"));
        assert!(is_valid_host_pattern("example.test"));
        assert!(is_valid_host_pattern("*.example.test"));
        assert!(is_valid_host_pattern("[1:abcd::3:4:ff]"));
    }

    #[test]
    fn matches_host_pattern_cases() {
        assert!(super::matches_host_pattern(
            "*",
            &host_of("https://example.test")
        ));
        assert!(super::matches_host_pattern(
            "example.test",
            &host_of("https://example.test")
        ));
        assert!(!super::matches_host_pattern(
            "*.example.test",
            &host_of("https://example.test")
        ));
        assert!(super::matches_host_pattern(
            "*.example.test",
            &host_of("https://subdomain.example.test")
        ));
        assert!(!super::matches_host_pattern(
            "notexample.test",
            &host_of("https://example.test/")
        ));
        assert!(super::matches_host_pattern(
            "[1:abcd::3:4:ff]",
            &host_of("https://[1:abcd::3:4:ff]/")
        ));
        // Only `*.` starts a wildcard: `*a.test` is a plain host name.
        assert!(!super::matches_host_pattern("*a.test", "xa.test"));
    }
}
