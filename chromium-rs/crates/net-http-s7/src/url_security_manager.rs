// Copyright 2010 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/url_security_manager.h` and `net/http/url_security_manager.cc`.
//!
//! The URL security manager says which policy applies to a URL: whether the
//! default credentials may be sent to a server, and whether it may have
//! delegated Kerberos tickets. `URLSecurityManager::Create()` is platform
//! specific in C++. For Linux and ChromeOS it is the allowlist manager, which
//! is what [`create_url_security_manager`] returns.

use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth::auth::Target;
use crate::http_auth_filter::HttpAuthFilter;

/// `URLSecurityManager`: the policies for the URLs.
pub trait URLSecurityManager {
    /// `CanUseDefaultCredentials`: true if the default credentials may be sent
    /// to the server for NTLM or Negotiate.
    fn can_use_default_credentials(&self, auth_scheme_host_port: &SchemeHostPort) -> bool;

    /// `CanDelegate`: true if Kerberos delegation is allowed for the server.
    fn can_delegate(&self, auth_scheme_host_port: &SchemeHostPort) -> bool;

    /// `SetDefaultAllowlist`: the servers that may use the default credentials.
    /// `None` clears it.
    fn set_default_allowlist(&mut self, allowlist_default: Option<Box<dyn HttpAuthFilter>>);

    /// `SetDelegateAllowlist`: the servers that may have delegated tickets.
    /// `None` clears it.
    fn set_delegate_allowlist(&mut self, allowlist_delegate: Option<Box<dyn HttpAuthFilter>>);

    /// `HasDefaultAllowlist`: true if an explicit server allowlist is set.
    fn has_default_allowlist(&self) -> bool;
}

/// `URLSecurityManagerAllowlist`: the policies from the two allowlists. With
/// no allowlist, nothing is allowed.
#[derive(Default)]
pub struct URLSecurityManagerAllowlist {
    allowlist_default: Option<Box<dyn HttpAuthFilter>>,
    allowlist_delegate: Option<Box<dyn HttpAuthFilter>>,
}

impl URLSecurityManagerAllowlist {
    /// `URLSecurityManagerAllowlist()`: both allowlists are empty.
    pub fn new() -> Self {
        Self::default()
    }
}

impl URLSecurityManager for URLSecurityManagerAllowlist {
    fn can_use_default_credentials(&self, auth_scheme_host_port: &SchemeHostPort) -> bool {
        self.allowlist_default
            .as_ref()
            .is_some_and(|filter| filter.is_valid(auth_scheme_host_port, Target::Server))
    }

    fn can_delegate(&self, auth_scheme_host_port: &SchemeHostPort) -> bool {
        self.allowlist_delegate
            .as_ref()
            .is_some_and(|filter| filter.is_valid(auth_scheme_host_port, Target::Server))
    }

    fn set_default_allowlist(&mut self, allowlist_default: Option<Box<dyn HttpAuthFilter>>) {
        self.allowlist_default = allowlist_default;
    }

    fn set_delegate_allowlist(&mut self, allowlist_delegate: Option<Box<dyn HttpAuthFilter>>) {
        self.allowlist_delegate = allowlist_delegate;
    }

    fn has_default_allowlist(&self) -> bool {
        self.allowlist_default.is_some()
    }
}

/// `URLSecurityManager::Create()`. For Linux and ChromeOS this is the allowlist
/// manager, with both allowlists empty.
pub fn create_url_security_manager() -> Box<dyn URLSecurityManager> {
    Box::new(URLSecurityManagerAllowlist::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http_auth_filter::HttpAuthFilterAllowlist;

    /// The allowlist of `url_security_manager_unittest.cc`.
    const TEST_AUTH_ALLOWLIST: &str = "*example.com,*foobar.com,baz";

    fn scheme_host_port(url: &str) -> SchemeHostPort {
        let deps = url_parse_s1::Url::default();
        SchemeHostPort::from_gurl(&deps, &url_parse_s1::gurl(url))
    }

    #[test]
    fn default_manager_allows_nothing() {
        let manager = create_url_security_manager();
        let url = scheme_host_port("http://example.com/");
        assert!(!manager.has_default_allowlist());
        assert!(!manager.can_use_default_credentials(&url));
        assert!(!manager.can_delegate(&url));
    }

    #[test]
    fn default_credentials_follow_the_allowlist() {
        let mut manager = URLSecurityManagerAllowlist::new();
        manager.set_default_allowlist(Some(Box::new(HttpAuthFilterAllowlist::new(
            TEST_AUTH_ALLOWLIST,
        ))));
        assert!(manager.has_default_allowlist());

        let mut delegating = URLSecurityManagerAllowlist::new();
        delegating.set_delegate_allowlist(Some(Box::new(HttpAuthFilterAllowlist::new(
            TEST_AUTH_ALLOWLIST,
        ))));

        // The expected values of url_security_manager_unittest.cc, for the
        // Posix allowlist.
        let cases = [
            ("http://localhost", false),
            ("http://bat", false),
            ("http://www.example.com/", true),
            ("http://example.com/", true),
            ("http://foobar.com/", true),
            ("http://boo.foobar.com/", true),
            ("http://baz/", true),
            ("http://www.exampl.com/", false),
            ("http://example.org/", false),
            ("http://foobar.net/", false),
            ("http://boo.fubar.com/", false),
        ];
        for (url, expected) in cases {
            assert_eq!(
                manager.can_use_default_credentials(&scheme_host_port(url)),
                expected,
                "{url}"
            );
            assert!(!manager.can_delegate(&scheme_host_port(url)), "{url}");
            assert_eq!(
                delegating.can_delegate(&scheme_host_port(url)),
                expected,
                "{url}"
            );
        }
    }

    #[test]
    fn delegate_allowlist_is_separate() {
        let mut manager = URLSecurityManagerAllowlist::new();
        manager.set_default_allowlist(Some(Box::new(HttpAuthFilterAllowlist::new(
            TEST_AUTH_ALLOWLIST,
        ))));
        let url = scheme_host_port("http://example.com/");
        assert!(manager.can_use_default_credentials(&url));
        assert!(!manager.can_delegate(&url));
        manager
            .set_delegate_allowlist(Some(Box::new(HttpAuthFilterAllowlist::new("*example.com"))));
        assert!(manager.can_delegate(&url));
        manager.set_delegate_allowlist(None);
        assert!(!manager.can_delegate(&url));
    }
}
