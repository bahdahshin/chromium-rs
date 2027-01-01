// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/topics/topics_feedback_url_util.h` and
//! `topics_feedback_url_util.cc`.

use chromium_base::escape::{unescape_binary_url_component, unescape_rule};
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `kTopicsFeedbackRedactedValue`: the value that replaces a secret query
/// parameter value.
pub const TOPICS_FEEDBACK_REDACTED_VALUE: &str = "REDACTED";

/// `kSecretQueryParams`: lowercase names of query parameters whose values are
/// treated as secrets. `is_secret_query_param` scans the list linearly.
const SECRET_QUERY_PARAMS: &[&[u8]] = &[
    b"access_token",
    b"api_key",
    b"apikey",
    b"auth",
    b"code",
    b"id_token",
    b"key",
    b"passwd",
    b"password",
    b"refresh_token",
    b"secret",
    b"session",
    b"session_id",
    b"sessionid",
    b"sig",
    b"signature",
    b"token",
];

/// `kExcludedHosts`: hosts excluded by default, matched exactly.
const EXCLUDED_HOSTS: &[&[u8]] = &[
    b"calendar.google.com",
    b"chat.google.com",
    b"colab.research.google.com",
    b"docs.google.com",
    b"drive.google.com",
    b"goto.google.com",
    b"mail.google.com",
    b"meet.google.com",
];

/// `kExcludedDomainSuffixes`: domains excluded by default along with all of
/// their subdomains.
const EXCLUDED_DOMAIN_SUFFIXES: &[&[u8]] = &[b"corp.google.com", b"googleplex.com"];

/// `kQueryParamSeparators` is "&;". ';' is not standard, but some servers
/// (including some internal Google ones) accept it in place of '&'.
fn is_query_param_separator(byte: &u8) -> bool {
    *byte == b'&' || *byte == b';'
}

/// `IsSecretQueryParam`: the name, unescaped and lowercased, is a secret name.
fn is_secret_query_param(escaped_name: &[u8]) -> bool {
    // Unescape everything, so no escaping can disguise a secret name.
    let mut name =
        unescape_binary_url_component(escaped_name, unescape_rule::REPLACE_PLUS_WITH_SPACE);
    name.make_ascii_lowercase();
    SECRET_QUERY_PARAMS.contains(&name.as_slice())
}

/// `RedactSecretQueryValues`: returns `query` with the value of every secret
/// parameter replaced by `TOPICS_FEEDBACK_REDACTED_VALUE`, leaving everything
/// else, including which separator each parameter is followed by, byte-for-byte
/// intact.
fn redact_secret_query_values(query: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(query.len());
    let mut rest = query;
    loop {
        let (param, separators) = match rest.iter().position(is_query_param_separator) {
            Some(index) => rest.split_at(index),
            None => (rest, &[][..]),
        };
        let eq = param.iter().position(|&byte| byte == b'=');
        match eq {
            Some(eq) if is_secret_query_param(param.get(..eq).unwrap_or(&[])) => {
                result.extend_from_slice(param.get(..=eq).unwrap_or(param));
                result.extend_from_slice(TOPICS_FEEDBACK_REDACTED_VALUE.as_bytes());
            }
            _ => result.extend_from_slice(param),
        }
        match separators.split_first() {
            None => return result,
            Some((&separator, tail)) => {
                result.push(separator);
                rest = tail;
            }
        }
    }
}

/// `MinimizeUrlForTopicsFeedback`: returns `url` reduced to what the Topics
/// fishfood feedback export may contain, or `None` if the visit must be
/// dropped from the export entirely.
///
/// Drops invalid URLs and any scheme other than http and https. Removes the
/// username, password and fragment. Replaces the value of well-known secret
/// query parameters with `TOPICS_FEEDBACK_REDACTED_VALUE`. All other query
/// parameters, including their order and encoding, are kept.
pub fn minimize_url_for_topics_feedback(url: &GURL) -> Option<GURL> {
    if !url.is_valid() || !url.scheme_is_http_or_https() {
        return None;
    }

    let query = if url.has_query() {
        Some(redact_secret_query_values(url.query()))
    } else {
        None
    };
    let mut replacements = Replacements::<u8>::default();
    replacements.clear_username();
    replacements.clear_password();
    replacements.clear_ref();
    if let Some(query) = &query {
        replacements.set_query_str(query);
    }
    Some(url.replace_components(&Url::default(), &replacements))
}

/// `IsDefaultExcludedDomain`: true if visits to `host` are excluded from the
/// export by default: internal Google hosts and Google Workspace surfaces.
/// `host` must be canonical, e.g. `GURL::host()`. A trailing dot is ignored.
pub fn is_default_excluded_domain(host: &[u8]) -> bool {
    // GURL keeps the trailing dot of a fully qualified host, e.g.
    // "docs.google.com.", which refers to the same host as "docs.google.com".
    // TrimEndingDot removes one trailing dot, if the host is longer than one
    // byte.
    let trimmed = match host.split_last() {
        Some((&b'.', _)) if host.len() > 1 => host.get(..host.len() - 1).unwrap_or(host),
        _ => host,
    };
    if EXCLUDED_HOSTS.contains(&trimmed) {
        return true;
    }
    EXCLUDED_DOMAIN_SUFFIXES
        .iter()
        .any(|domain| is_subdomain_of_bytes(trimmed, domain))
}

/// `net::IsSubdomainOf` on bytes: true if `subdomain` is `superdomain` or a
/// subdomain of it, with a dot before the superdomain.
fn is_subdomain_of_bytes(subdomain: &[u8], superdomain: &[u8]) -> bool {
    if subdomain.len() <= superdomain.len() {
        return subdomain == superdomain;
    }
    if !subdomain.ends_with(superdomain) {
        return false;
    }
    let prefix_len = subdomain.len() - superdomain.len();
    subdomain.get(prefix_len - 1) == Some(&b'.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    /// `Minimize(url)`: the minimized URL of `url`, parsed as a GURL.
    fn minimize(url: &str) -> Option<GURL> {
        minimize_url_for_topics_feedback(&gurl(url))
    }

    /// `Optional(GURL(expected))`: the minimized URL of `url` is `expected`.
    fn assert_minimizes_to(url: &str, expected: &str) {
        let got = minimize(url).expect("URL was dropped");
        assert_eq!(got, gurl(expected), "minimizing {url}");
    }

    #[test]
    fn keeps_plain_web_urls() {
        assert_minimizes_to("https://example.com/path", "https://example.com/path");
        assert_minimizes_to("http://example.com:8080/a/b", "http://example.com:8080/a/b");
    }

    #[test]
    fn drops_non_web_schemes() {
        assert_eq!(minimize("chrome://settings"), None);
        assert_eq!(
            minimize("chrome-extension://abcdefghijklmnop/page.html"),
            None
        );
        assert_eq!(minimize("file:///home/user/secret.txt"), None);
        assert_eq!(minimize("data:text/plain,hello"), None);
        assert_eq!(minimize("about:blank"), None);
        assert_eq!(minimize("ftp://example.com/file"), None);
    }

    #[test]
    fn drops_invalid_urls() {
        assert_eq!(minimize_url_for_topics_feedback(&GURL::default()), None);
        assert_eq!(minimize("not a url"), None);
    }

    #[test]
    fn strips_credentials_and_fragment() {
        assert_minimizes_to(
            "https://user:pass@example.com/path#section",
            "https://example.com/path",
        );
        assert_minimizes_to("https://user@example.com/", "https://example.com/");
    }

    #[test]
    fn redacts_secret_query_values() {
        assert_minimizes_to(
            "https://example.com/cb?code=abc123&state=xyz",
            "https://example.com/cb?code=REDACTED&state=xyz",
        );
        assert_minimizes_to(
            "https://example.com/?access_token=t&id_token=i&\
             refresh_token=r&api_key=k&apikey=k2&sig=s&signature=s2",
            "https://example.com/?access_token=REDACTED&\
             id_token=REDACTED&refresh_token=REDACTED&\
             api_key=REDACTED&apikey=REDACTED&sig=REDACTED&\
             signature=REDACTED",
        );
        assert_minimizes_to(
            "https://example.com/?session=1&session_id=2&sessionid=3&\
             auth=4&key=5&password=6&passwd=7&secret=8&token=9",
            "https://example.com/?session=REDACTED&\
             session_id=REDACTED&sessionid=REDACTED&auth=REDACTED&\
             key=REDACTED&password=REDACTED&passwd=REDACTED&\
             secret=REDACTED&token=REDACTED",
        );
    }

    #[test]
    fn matches_secret_names_case_insensitively() {
        assert_minimizes_to(
            "https://example.com/?Token=a&API_KEY=b",
            "https://example.com/?Token=REDACTED&API_KEY=REDACTED",
        );
    }

    #[test]
    fn matches_percent_encoded_secret_names() {
        // "%74oken" decodes to "token".
        assert_minimizes_to(
            "https://example.com/?%74oken=a",
            "https://example.com/?%74oken=REDACTED",
        );
    }

    #[test]
    fn preserves_non_secret_query_params() {
        // Search queries and video ids are useful signal and must be kept verbatim.
        assert_minimizes_to(
            "https://www.google.com/search?q=hiking+boots&hl=en",
            "https://www.google.com/search?q=hiking+boots&hl=en",
        );
        assert_minimizes_to(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42",
        );
        // Only exact names match, not names that merely contain a secret word.
        assert_minimizes_to(
            "https://example.com/?monkey=1&tokens=2&keyword=3",
            "https://example.com/?monkey=1&tokens=2&keyword=3",
        );
    }

    #[test]
    fn treats_semicolon_as_separator() {
        // A secret after a ';' is redacted, and parameters after a redacted value
        // are kept. Each parameter keeps the separator that followed it.
        assert_minimizes_to(
            "https://example.com/?data=1;token=secret&q=2",
            "https://example.com/?data=1;token=REDACTED&q=2",
        );
        assert_minimizes_to(
            "https://example.com/?token=secret;other=1",
            "https://example.com/?token=REDACTED;other=1",
        );
    }

    #[test]
    fn matches_secret_names_with_escaped_separators() {
        // "%2F" and "%5C" are not separators, so these names are not secrets, but
        // every escape is decoded before matching.
        assert_minimizes_to(
            "https://example.com/?%2Ftoken=a&to%6Ben=b",
            "https://example.com/?%2Ftoken=a&to%6Ben=REDACTED",
        );
    }

    #[test]
    fn leaves_valueless_and_empty_params_alone() {
        assert_minimizes_to(
            "https://example.com/?token&a=1&&b=",
            "https://example.com/?token&a=1&&b=",
        );
    }

    #[test]
    fn redacts_and_strips_together() {
        assert_minimizes_to(
            "https://u:p@example.com/p?q=cats&token=abc#frag",
            "https://example.com/p?q=cats&token=REDACTED",
        );
    }

    #[test]
    fn excludes_corp_hosts_and_subdomains() {
        assert!(is_default_excluded_domain(b"corp.google.com"));
        assert!(is_default_excluded_domain(b"buganizer.corp.google.com"));
        assert!(is_default_excluded_domain(b"a.b.corp.google.com"));
        assert!(is_default_excluded_domain(b"googleplex.com"));
        assert!(is_default_excluded_domain(b"sites.googleplex.com"));
        assert!(is_default_excluded_domain(b"goto.google.com"));
    }

    #[test]
    fn ignores_trailing_dot() {
        assert!(is_default_excluded_domain(b"docs.google.com."));
        assert!(is_default_excluded_domain(b"buganizer.corp.google.com."));
        assert!(is_default_excluded_domain(
            gurl("https://docs.google.com./document").host()
        ));
        assert!(!is_default_excluded_domain(b"www.google.com."));
    }

    #[test]
    fn excludes_workspace_hosts() {
        assert!(is_default_excluded_domain(b"docs.google.com"));
        assert!(is_default_excluded_domain(b"drive.google.com"));
        assert!(is_default_excluded_domain(b"mail.google.com"));
        assert!(is_default_excluded_domain(b"chat.google.com"));
        assert!(is_default_excluded_domain(b"meet.google.com"));
        assert!(is_default_excluded_domain(b"calendar.google.com"));
        assert!(is_default_excluded_domain(b"colab.research.google.com"));
    }

    #[test]
    fn does_not_exclude_other_hosts() {
        assert!(!is_default_excluded_domain(b"www.google.com"));
        assert!(!is_default_excluded_domain(b"google.com"));
        assert!(!is_default_excluded_domain(b"research.google.com"));
        assert!(!is_default_excluded_domain(b"example.com"));
        // Suffix matches require a label boundary.
        assert!(!is_default_excluded_domain(b"notcorp.google.com"));
        assert!(!is_default_excluded_domain(b"evilgoogleplex.com"));
        // Exact-match hosts do not extend to subdomains.
        assert!(!is_default_excluded_domain(b"foo.docs.google.com"));
        // Lookalikes on other registrable domains are not excluded.
        assert!(!is_default_excluded_domain(b"corp.google.com.evil.com"));
        assert!(!is_default_excluded_domain(b""));
    }
}
