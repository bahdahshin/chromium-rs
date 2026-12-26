// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_preferences.h` and `net/http/http_auth_preferences.cc`.
//!
//! The preferences of HTTP authentication. The C++ class has virtual methods
//! that tests override. Here the state is in plain fields, which the setters
//! change, and the getters read them.
//!
//! The `Android` account type is not ported. It is only compiled for Android.
//! The NTLMv2 and GSSAPI preferences are on Linux and ChromeOS, which is the
//! platform of this port.

use std::collections::BTreeSet;

use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth::auth::{DelegationType, Target};
use crate::http_auth_filter::{HttpAuthFilter, HttpAuthFilterAllowlist};
use crate::url_security_manager::{create_url_security_manager, URLSecurityManager};

/// `HttpAuthPreferences::DefaultCredentials`: whether the default credentials
/// may be used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DefaultCredentials {
    /// `DISALLOW_DEFAULT_CREDENTIALS`.
    Disallow = 0,
    /// `ALLOW_DEFAULT_CREDENTIALS`.
    #[default]
    Allow = 1,
}

/// The filter that the embedder sets for all schemes: it says whether the
/// scheme may be used for the origin and target.
pub type HttpAuthSchemeFilter = Box<dyn Fn(&SchemeHostPort, Target) -> bool + Send + Sync>;

/// `HttpAuthPreferences`: the preferences of HTTP authentication, with the
/// URL security manager.
pub struct HttpAuthPreferences {
    delegate_by_kdc_policy: bool,
    negotiate_disable_cname_lookup: bool,
    negotiate_enable_port: bool,
    basic_over_http_enabled: bool,
    allow_default_credentials: DefaultCredentials,
    ntlm_v2_enabled: bool,
    allow_gssapi_library_load: bool,
    allowed_schemes: Option<BTreeSet<String>>,
    http_auth_scheme_filter: Option<HttpAuthSchemeFilter>,
    security_manager: Box<dyn URLSecurityManager>,
}

impl Default for HttpAuthPreferences {
    /// `HttpAuthPreferences()`: basic over HTTP is on, NTLMv2 is on, and the
    /// default credentials may be used, with empty allowlists.
    fn default() -> Self {
        Self {
            delegate_by_kdc_policy: false,
            negotiate_disable_cname_lookup: false,
            negotiate_enable_port: false,
            basic_over_http_enabled: true,
            allow_default_credentials: DefaultCredentials::Allow,
            ntlm_v2_enabled: true,
            allow_gssapi_library_load: true,
            allowed_schemes: None,
            http_auth_scheme_filter: None,
            security_manager: create_url_security_manager(),
        }
    }
}

impl HttpAuthPreferences {
    /// `HttpAuthPreferences()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `NegotiateDisableCnameLookup()`.
    pub fn negotiate_disable_cname_lookup(&self) -> bool {
        self.negotiate_disable_cname_lookup
    }

    /// `NegotiateEnablePort()`.
    pub fn negotiate_enable_port(&self) -> bool {
        self.negotiate_enable_port
    }

    /// `NtlmV2Enabled()`.
    pub fn ntlm_v2_enabled(&self) -> bool {
        self.ntlm_v2_enabled
    }

    /// `AllowGssapiLibraryLoad()`.
    pub fn allow_gssapi_library_load(&self) -> bool {
        self.allow_gssapi_library_load
    }

    /// `CanUseDefaultCredentials()`: the default credentials may be used, and
    /// the security manager allows them for the server.
    pub fn can_use_default_credentials(&self, auth_scheme_host_port: &SchemeHostPort) -> bool {
        self.allow_default_credentials == DefaultCredentials::Allow
            && self
                .security_manager
                .can_use_default_credentials(auth_scheme_host_port)
    }

    /// `HasDefaultAllowlist()`: an explicit server allowlist is configured.
    pub fn has_default_allowlist(&self) -> bool {
        self.security_manager.has_default_allowlist()
    }

    /// `GetDelegationType()`. Delegation needs the security manager's approval.
    /// Otherwise it is by KDC policy, or unconstrained.
    pub fn get_delegation_type(&self, auth_scheme_host_port: &SchemeHostPort) -> DelegationType {
        if !self.security_manager.can_delegate(auth_scheme_host_port) {
            return DelegationType::None;
        }
        if self.delegate_by_kdc_policy() {
            return DelegationType::ByKdcPolicy;
        }
        DelegationType::Unconstrained
    }

    /// `set_delegate_by_kdc_policy()`.
    pub fn set_delegate_by_kdc_policy(&mut self, delegate_by_kdc_policy: bool) {
        self.delegate_by_kdc_policy = delegate_by_kdc_policy;
    }

    /// `delegate_by_kdc_policy()`.
    pub fn delegate_by_kdc_policy(&self) -> bool {
        self.delegate_by_kdc_policy
    }

    /// `set_negotiate_disable_cname_lookup()`.
    pub fn set_negotiate_disable_cname_lookup(&mut self, negotiate_disable_cname_lookup: bool) {
        self.negotiate_disable_cname_lookup = negotiate_disable_cname_lookup;
    }

    /// `set_negotiate_enable_port()`.
    pub fn set_negotiate_enable_port(&mut self, negotiate_enable_port: bool) {
        self.negotiate_enable_port = negotiate_enable_port;
    }

    /// `basic_over_http_enabled()`: whether Basic may be used on plain HTTP.
    pub fn basic_over_http_enabled(&self) -> bool {
        self.basic_over_http_enabled
    }

    /// `set_basic_over_http_enabled()`.
    pub fn set_basic_over_http_enabled(&mut self, allow_http: bool) {
        self.basic_over_http_enabled = allow_http;
    }

    /// `set_ntlm_v2_enabled()`.
    pub fn set_ntlm_v2_enabled(&mut self, ntlm_v2_enabled: bool) {
        self.ntlm_v2_enabled = ntlm_v2_enabled;
    }

    /// `set_allow_gssapi_library_load()`.
    pub fn set_allow_gssapi_library_load(&mut self, allow_gssapi_library_load: bool) {
        self.allow_gssapi_library_load = allow_gssapi_library_load;
    }

    /// `allowed_schemes()`: the schemes that are allowed, in lower case. `None`
    /// when there is no policy, which means the default schemes.
    pub fn allowed_schemes(&self) -> Option<&BTreeSet<String>> {
        self.allowed_schemes.as_ref()
    }

    /// `SetAllowedSchemes`. The schemes are lower-cased, and duplicates merge.
    pub fn set_allowed_schemes(&mut self, allowed_schemes: Option<&BTreeSet<String>>) {
        self.allowed_schemes = allowed_schemes.map(|schemes| {
            schemes
                .iter()
                .map(|scheme| scheme.to_ascii_lowercase())
                .collect()
        });
    }

    /// `set_http_auth_scheme_filter()`. `None` removes the filter.
    pub fn set_http_auth_scheme_filter(&mut self, filter: Option<HttpAuthSchemeFilter>) {
        self.http_auth_scheme_filter = filter;
    }

    /// `IsAllowedToUseAllHttpAuthSchemes()`: an auth scheme is allowed if the
    /// filter says so. Without a filter, every scheme is allowed.
    pub fn is_allowed_to_use_all_http_auth_schemes(
        &self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
    ) -> bool {
        match &self.http_auth_scheme_filter {
            None => true,
            Some(filter) => filter(scheme_host_port, target),
        }
    }

    /// `SetServerAllowlist()`. An empty list removes the default allowlist.
    pub fn set_server_allowlist(&mut self, server_allowlist: &str) {
        let allowlist: Option<Box<dyn HttpAuthFilter>> = if server_allowlist.is_empty() {
            None
        } else {
            Some(Box::new(HttpAuthFilterAllowlist::new(server_allowlist)))
        };
        self.security_manager.set_default_allowlist(allowlist);
    }

    /// `SetDelegateAllowlist()`. An empty list removes the delegate allowlist.
    pub fn set_delegate_allowlist(&mut self, delegate_allowlist: &str) {
        let allowlist: Option<Box<dyn HttpAuthFilter>> = if delegate_allowlist.is_empty() {
            None
        } else {
            Some(Box::new(HttpAuthFilterAllowlist::new(delegate_allowlist)))
        };
        self.security_manager.set_delegate_allowlist(allowlist);
    }

    /// `SetAllowDefaultCredentials()`.
    pub fn set_allow_default_credentials(&mut self, creds: DefaultCredentials) {
        self.allow_default_credentials = creds;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheme_host_port(url: &str) -> SchemeHostPort {
        let deps = url_parse_s1::Url::default();
        SchemeHostPort::from_gurl(&deps, &url_parse_s1::gurl(url))
    }

    #[test]
    fn defaults_match_linux() {
        let prefs = HttpAuthPreferences::new();
        assert!(!prefs.negotiate_disable_cname_lookup());
        assert!(!prefs.negotiate_enable_port());
        assert!(prefs.basic_over_http_enabled());
        assert!(prefs.ntlm_v2_enabled());
        assert!(prefs.allow_gssapi_library_load());
        assert!(!prefs.delegate_by_kdc_policy());
        assert!(prefs.allowed_schemes().is_none());
        assert!(!prefs.has_default_allowlist());
        assert!(prefs.is_allowed_to_use_all_http_auth_schemes(
            &scheme_host_port("http://example.com/"),
            Target::Server
        ));
    }

    #[test]
    fn allowed_schemes_are_lower_cased() {
        let mut prefs = HttpAuthPreferences::new();
        let schemes: BTreeSet<String> = ["Basic", "NTLM"].iter().map(|s| s.to_string()).collect();
        prefs.set_allowed_schemes(Some(&schemes));
        let allowed = prefs.allowed_schemes().cloned().unwrap_or_default();
        assert!(allowed.contains("basic"));
        assert!(allowed.contains("ntlm"));
        assert!(!allowed.contains("Basic"));
        prefs.set_allowed_schemes(None);
        assert!(prefs.allowed_schemes().is_none());
    }

    #[test]
    fn empty_allowlist_clears_the_default() {
        let mut prefs = HttpAuthPreferences::new();
        prefs.set_server_allowlist("*example.com");
        assert!(prefs.has_default_allowlist());
        prefs.set_server_allowlist("");
        assert!(!prefs.has_default_allowlist());
    }

    #[test]
    fn delegation_type_needs_the_delegate_allowlist() {
        let mut prefs = HttpAuthPreferences::new();
        let url = scheme_host_port("http://example.com/");
        assert_eq!(prefs.get_delegation_type(&url), DelegationType::None);
        prefs.set_delegate_allowlist("*example.com");
        assert_eq!(
            prefs.get_delegation_type(&url),
            DelegationType::Unconstrained
        );
        prefs.set_delegate_by_kdc_policy(true);
        assert_eq!(prefs.get_delegation_type(&url), DelegationType::ByKdcPolicy);
    }

    #[test]
    fn default_credentials_need_the_setting_and_the_allowlist() {
        let mut prefs = HttpAuthPreferences::new();
        let url = scheme_host_port("http://example.com/");
        prefs.set_server_allowlist("*example.com");
        assert!(prefs.can_use_default_credentials(&url));
        prefs.set_allow_default_credentials(DefaultCredentials::Disallow);
        assert!(!prefs.can_use_default_credentials(&url));
    }

    #[test]
    fn scheme_filter_decides_for_all_schemes() {
        let mut prefs = HttpAuthPreferences::new();
        prefs.set_http_auth_scheme_filter(Some(Box::new(|_, target| target == Target::Proxy)));
        let url = scheme_host_port("http://example.com/");
        assert!(prefs.is_allowed_to_use_all_http_auth_schemes(&url, Target::Proxy));
        assert!(!prefs.is_allowed_to_use_all_http_auth_schemes(&url, Target::Server));
    }

    // The tests of http_auth_preferences_unittest.cc.

    #[test]
    fn auth_server_allowlist() {
        let mut prefs = HttpAuthPreferences::new();
        assert!(!prefs.can_use_default_credentials(&scheme_host_port("abc")));
        prefs.set_server_allowlist("*");
        assert!(prefs.can_use_default_credentials(&scheme_host_port("abc")));
    }

    #[test]
    fn delegation_type() {
        let mut prefs = HttpAuthPreferences::new();
        let url = scheme_host_port("abc");
        assert_eq!(prefs.get_delegation_type(&url), DelegationType::None);
        prefs.set_delegate_allowlist("*");
        assert_eq!(
            prefs.get_delegation_type(&url),
            DelegationType::Unconstrained
        );
        prefs.set_delegate_by_kdc_policy(true);
        assert_eq!(prefs.get_delegation_type(&url), DelegationType::ByKdcPolicy);
        prefs.set_delegate_allowlist("");
        assert_eq!(prefs.get_delegation_type(&url), DelegationType::None);
    }

    #[test]
    fn http_auth_schemes_filter() {
        let mut prefs = HttpAuthPreferences::new();
        prefs.set_http_auth_scheme_filter(Some(Box::new(|scheme_host_port, target| {
            scheme_host_port.serialize() == b"https://www.google.com" && target == Target::Server
        })));
        let google = scheme_host_port("https://www.google.com");
        let example = scheme_host_port("https://www.example.com");
        assert!(prefs.is_allowed_to_use_all_http_auth_schemes(&google, Target::Server));
        assert!(!prefs.is_allowed_to_use_all_http_auth_schemes(&google, Target::Proxy));
        assert!(!prefs.is_allowed_to_use_all_http_auth_schemes(&example, Target::Server));
    }

    #[test]
    fn setters_change_the_defaults() {
        let mut prefs = HttpAuthPreferences::new();
        prefs.set_negotiate_disable_cname_lookup(true);
        assert!(prefs.negotiate_disable_cname_lookup());
        prefs.set_negotiate_enable_port(true);
        assert!(prefs.negotiate_enable_port());
        prefs.set_ntlm_v2_enabled(false);
        assert!(!prefs.ntlm_v2_enabled());
        prefs.set_allow_gssapi_library_load(false);
        assert!(!prefs.allow_gssapi_library_load());
    }
}
