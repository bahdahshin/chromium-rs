// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/url_utils.h` and `.cc`.
//!
//! The C++ looks up the registry of a host in the global public suffix list.
//! That list is not in a crate, so each function takes the graph as its first
//! argument. Pass the same graph that the C++ would use.

use net_base_s1::registry_controlled_domain::{
    get_registry, PrivateRegistryFilter, SuffixSet, UnknownRegistryFilter,
};
use url_s2::gurl::GURL;
use url_s2::url_util::domain_is;

/// Checks if `domain` is a sub-domain of `url`.
///
/// A host without a registry is never a sub-domain, except that `localhost`
/// is a sub-domain of `localhost`.
///
/// # Panics
///
/// Panics if the registry of the host is not shorter than the host minus a
/// dot, which the C++ `CHECK_GT` also rejects.
pub fn is_sub_domain(graph: &dyn SuffixSet, url: &GURL, domain: &str) -> bool {
    let Some(registry) = get_registry(
        graph,
        url,
        UnknownRegistryFilter::ExcludeUnknownRegistries,
        PrivateRegistryFilter::ExcludePrivateRegistries,
    ) else {
        return false;
    };

    // Localhost is valid and we want to deny features on it but has not
    // registry.
    if registry.is_empty() && domain != "localhost" {
        return false;
    }

    let host = url.host();
    if !registry.is_empty() {
        // Host should consist of more than just the registry and a dot.
        assert!(host.len() > registry.len() + 1);
    }

    let url_domain: &[u8] = if registry.is_empty() {
        host
    } else {
        host.get(..host.len() - registry.len() - 1)
            .unwrap_or_default()
    };
    domain_is(url_domain, domain.as_bytes())
}

/// Checks if `url` belongs to `domain` and has the `path_prefix`.
pub fn is_sub_domain_with_path_prefix(
    graph: &dyn SuffixSet,
    url: &GURL,
    domain: &str,
    path_prefix: &str,
) -> bool {
    is_sub_domain(graph, url, domain)
        && url.has_path()
        && url.get_path().starts_with(path_prefix.as_bytes())
}

/// Checks if `url` is a file with a matching extension. The comparison of the
/// extension ignores ASCII case.
pub fn has_file_extension(url: &GURL, extension: &str) -> bool {
    let path = url.get_path();
    let suffix = format!(".{extension}");
    let suffix = suffix.as_bytes();
    path.len() >= suffix.len()
        && path
            .get(path.len() - suffix.len()..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;

    /// The public suffixes that these tests need, from the public suffix list
    /// (`effective_tld_names.dat`). The full list is not in a crate.
    fn graph() -> RuleList {
        RuleList::new(
            &["com", "org", "uk", "co.uk", "au", "com.au", "jp", "co.jp"],
            &[],
        )
    }

    fn g(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn is_sub_domain_handles_standard_domains() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(is_sub_domain(graph, &g("https://google.com"), "google"));
        assert!(is_sub_domain(graph, &g("https://amazon.com"), "amazon"));
        assert!(is_sub_domain(graph, &g("http://example.org"), "example"));
        assert!(!is_sub_domain(graph, &g("https://google.com"), "amazon"));
        assert!(!is_sub_domain(graph, &g("https://notgoogle.com"), "google"));
        assert!(!is_sub_domain(
            graph,
            &g("https://fake-google.com"),
            "google"
        ));
        assert!(!is_sub_domain(
            graph,
            &g("https://google.fake.com"),
            "google"
        ));
    }

    #[test]
    fn is_sub_domain_handles_sub_domains() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(is_sub_domain(
            graph,
            &g("https://mail.google.com"),
            "google"
        ));
        assert!(is_sub_domain(
            graph,
            &g("https://mail.google.com"),
            "mail.google"
        ));
        assert!(is_sub_domain(
            graph,
            &g("https://sub.mail.google.com"),
            "mail.google"
        ));
        assert!(is_sub_domain(
            graph,
            &g("https://sub.mail.google.com"),
            "google"
        ));
        assert!(is_sub_domain(
            graph,
            &g("https://b.corp.google.com"),
            "b.corp.google"
        ));
        assert!(is_sub_domain(
            graph,
            &g("https://b.corp.google.com"),
            "corp.google"
        ));
        assert!(is_sub_domain(
            graph,
            &g("https://b.corp.google.com"),
            "google"
        ));
        assert!(is_sub_domain(
            graph,
            &g("http://smile.amazon.com"),
            "amazon"
        ));
        assert!(!is_sub_domain(
            graph,
            &g("https://mail.google.com"),
            "docs.google"
        ));
        assert!(!is_sub_domain(
            graph,
            &g("https://amazon.domain.com"),
            "amazon"
        ));
        assert!(!is_sub_domain(
            graph,
            &g("https://smile.amazon.foo.com"),
            "amazon"
        ));
    }

    #[test]
    fn is_sub_domain_handles_multi_part_registries() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(is_sub_domain(graph, &g("https://amazon.co.uk"), "amazon"));
        assert!(is_sub_domain(
            graph,
            &g("https://smile.amazon.co.uk"),
            "amazon"
        ));
        assert!(is_sub_domain(graph, &g("https://amazon.com.au"), "amazon"));
        assert!(is_sub_domain(
            graph,
            &g("http://www.abc.smile.amazon.com.au/path"),
            "amazon"
        ));
        assert!(is_sub_domain(
            graph,
            &g("https://mail.google.co.jp"),
            "mail.google"
        ));
        assert!(!is_sub_domain(graph, &g("https://amazon.co.uk"), "co.uk"));
        assert!(!is_sub_domain(
            graph,
            &g("https://notamazon.co.uk"),
            "amazon"
        ));
    }

    #[test]
    fn is_sub_domain_handles_localhost() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(is_sub_domain(graph, &g("http://localhost"), "localhost"));
        assert!(is_sub_domain(
            graph,
            &g("http://localhost:8080"),
            "localhost"
        ));
        assert!(is_sub_domain(
            graph,
            &g("http://localhost/test"),
            "localhost"
        ));
        assert!(is_sub_domain(
            graph,
            &g("http://sub.localhost:3000"),
            "localhost"
        ));
        assert!(!is_sub_domain(graph, &g("http://localhost"), "google"));
        assert!(!is_sub_domain(graph, &g("http://localhost"), ""));
        assert!(!is_sub_domain(
            graph,
            &g("http://notlocalhost"),
            "localhost"
        ));
    }

    #[test]
    fn is_sub_domain_handles_non_registry_and_ip_addresses() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(!is_sub_domain(graph, &g("http://127.0.0.1"), "127.0.0.1"));
        assert!(!is_sub_domain(
            graph,
            &g("http://192.168.1.1:8080"),
            "192.168.1.1"
        ));
        assert!(!is_sub_domain(graph, &g("http://127.0.0.1"), "localhost"));
        assert!(!is_sub_domain(graph, &g("http://[::1]"), "localhost"));
        assert!(!is_sub_domain(
            graph,
            &g("http://intranet_server"),
            "intranet_server"
        ));
    }

    #[test]
    fn is_sub_domain_handles_invalid_urls_and_missing_hosts() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(!is_sub_domain(graph, &g("invalid"), "google"));
        assert!(!is_sub_domain(graph, &g(""), "google"));
        assert!(!is_sub_domain(graph, &g("http://"), "google"));
        assert!(!is_sub_domain(
            graph,
            &g("file:///home/chronos/user/file.pdf"),
            "google"
        ));
        assert!(!is_sub_domain(graph, &g("about:blank"), "google"));
        assert!(!is_sub_domain(graph, &g("data:text/html,Hello"), "google"));
        assert!(!is_sub_domain(graph, &g("javascript:void(0)"), "google"));
        assert!(!is_sub_domain(graph, &g("invalid"), ""));
        assert!(!is_sub_domain(graph, &g(""), ""));
        assert!(!is_sub_domain(graph, &g("http://"), ""));
        assert!(!is_sub_domain(
            graph,
            &g("file:///home/chronos/user/file.pdf"),
            ""
        ));
        assert!(!is_sub_domain(graph, &g("about:blank"), ""));
        assert!(!is_sub_domain(graph, &g("https://google.com"), ""));
    }

    #[test]
    fn is_sub_domain_with_path_prefix_matches_sub_domain_and_path_prefix() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(is_sub_domain_with_path_prefix(
            graph,
            &g("https://mail.google.com/chat"),
            "mail.google",
            "/chat"
        ));
        assert!(is_sub_domain_with_path_prefix(
            graph,
            &g("https://mail.google.com/chat/123"),
            "mail.google",
            "/chat"
        ));
        assert!(is_sub_domain_with_path_prefix(
            graph,
            &g("https://mail.google.com/chat?key=val"),
            "mail.google",
            "/chat"
        ));
        assert!(is_sub_domain_with_path_prefix(
            graph,
            &g("https://docs.google.com/document/d/123/edit"),
            "docs.google",
            "/document"
        ));
        assert!(is_sub_domain_with_path_prefix(
            graph,
            &g("https://b.corp.google.com/134"),
            "b.corp.google",
            "/134"
        ));
        assert!(is_sub_domain_with_path_prefix(
            graph,
            &g("http://localhost:8080/app/test"),
            "localhost",
            "/app"
        ));
    }

    #[test]
    fn is_sub_domain_with_path_prefix_rejects_non_matching_path_prefix() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("https://mail.google.com/mail/u/0"),
            "mail.google",
            "/chat"
        ));
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("https://docs.google.com/spreadsheets/d/123"),
            "docs.google",
            "/document"
        ));
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("https://mail.google.com/"),
            "mail.google",
            "/chat"
        ));
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("https://mail.google.com"),
            "mail.google",
            "/chat"
        ));
    }

    #[test]
    fn is_sub_domain_with_path_prefix_rejects_non_matching_domain() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("https://other.com/chat"),
            "mail.google",
            "/chat"
        ));
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("https://evilgoogle.com/chat"),
            "mail.google",
            "/chat"
        ));
    }

    #[test]
    fn is_sub_domain_with_path_prefix_handles_invalid_urls_and_missing_hosts() {
        let graph = graph();
        let graph: &dyn SuffixSet = &graph;
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("invalid"),
            "google",
            "/test"
        ));
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g(""),
            "google",
            "/test"
        ));
        assert!(!is_sub_domain_with_path_prefix(
            graph,
            &g("file:///path/to/file"),
            "google",
            "/path"
        ));
    }

    #[test]
    fn has_file_extension_matches_extensions() {
        assert!(has_file_extension(
            &g("https://example.com/file.pdf"),
            "pdf"
        ));
        assert!(has_file_extension(
            &g("file:///home/chronos/user/file.pdf"),
            "pdf"
        ));
        assert!(has_file_extension(
            &g("https://example.com/docs/file.docx"),
            "docx"
        ));
    }

    #[test]
    fn has_file_extension_is_case_insensitive() {
        assert!(has_file_extension(
            &g("https://example.com/file.PDF"),
            "pdf"
        ));
        assert!(has_file_extension(
            &g("https://example.com/file.pdf"),
            "PDF"
        ));
        assert!(has_file_extension(
            &g("https://example.com/file.PdF"),
            "pDf"
        ));
    }

    #[test]
    fn has_file_extension_ignores_query_and_fragment() {
        assert!(has_file_extension(
            &g("https://example.com/file.pdf?query=1"),
            "pdf"
        ));
        assert!(has_file_extension(
            &g("https://example.com/file.pdf#section"),
            "pdf"
        ));
        assert!(has_file_extension(
            &g("https://example.com/file.pdf?query=1#section"),
            "pdf"
        ));
    }

    #[test]
    fn has_file_extension_rejects_non_matching_extensions() {
        assert!(!has_file_extension(
            &g("https://example.com/file.txt"),
            "pdf"
        ));
        assert!(!has_file_extension(
            &g("https://example.com/filepdf"),
            "pdf"
        ));
        assert!(!has_file_extension(
            &g("https://example.com/file.pdf.bak"),
            "pdf"
        ));
        assert!(!has_file_extension(&g("https://example.com/pdf"), "pdf"));
        assert!(!has_file_extension(
            &g("https://example.com/file.pdf/other"),
            "pdf"
        ));
        assert!(!has_file_extension(&g("https://example.com/"), "pdf"));
        assert!(!has_file_extension(&g("invalid"), "pdf"));
        assert!(!has_file_extension(&g(""), "pdf"));
    }
}
