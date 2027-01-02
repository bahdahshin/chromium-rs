// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/page_load_metrics/observers/captcha_provider_manager.{h,cc}`.
//!
//! `GetInstance()` is a per-thread instance, since the C++ instance is used
//! on one sequence and the object is not `Send`. The sequence checks of the C++
//! are replaced by that thread affinity.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use net_base_s1::url_util::get_superdomain;
use url_s2::gurl::GURL;

/// `page_load_metrics::CaptchaProvider`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CaptchaProvider {
    #[default]
    Unknown = 0,
    ReCaptcha = 1,
    HCaptcha = 2,
    CloudflareTurnstile = 3,
}

impl CaptchaProvider {
    /// `kMaxValue`.
    pub const MAX_VALUE: CaptchaProvider = CaptchaProvider::CloudflareTurnstile;
}

const RECAPTCHA_URL_SUBSTRING: &str = "google.com/recaptcha/";
const RECAPTCHA_NET_URL_SUBSTRING: &str = "recaptcha.net/recaptcha/";
const HCAPTCHA_URL_SUBSTRING: &str = "hcaptcha.com/";
const CLOUDFLARE_TURNSTILE_URL_SUBSTRING: &str = "challenges.cloudflare.com/";

/// `GetCaptchaProviderForUrlPattern`: the provider of a pattern, by substring.
fn get_captcha_provider_for_url_pattern(url_pattern: &str) -> CaptchaProvider {
    if url_pattern.contains(RECAPTCHA_URL_SUBSTRING) {
        return CaptchaProvider::ReCaptcha;
    }
    if url_pattern.contains(RECAPTCHA_NET_URL_SUBSTRING) {
        return CaptchaProvider::ReCaptcha;
    }
    if url_pattern.contains(HCAPTCHA_URL_SUBSTRING) {
        return CaptchaProvider::HCaptcha;
    }
    if url_pattern.contains(CLOUDFLARE_TURNSTILE_URL_SUBSTRING) {
        return CaptchaProvider::CloudflareTurnstile;
    }
    CaptchaProvider::Unknown
}

/// `CaptchaProviderManager::UrlPattern`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UrlPattern {
    provider: CaptchaProvider,
    host: String,
    path: String,
    has_subdomain_wildcard: bool,
    has_path_wildcard: bool,
}

/// `page_load_metrics::CaptchaProviderManager`: the URL patterns of the captcha
/// providers, set by the component updater.
#[derive(Debug, Default)]
pub struct CaptchaProviderManager {
    captcha_provider_patterns: RefCell<Vec<UrlPattern>>,
    is_loaded: Cell<bool>,
}

thread_local! {
    static INSTANCE: Rc<CaptchaProviderManager> = Rc::new(CaptchaProviderManager::new());
}

impl CaptchaProviderManager {
    /// `GetInstance()`: the instance of the current thread.
    pub fn get_instance() -> Rc<CaptchaProviderManager> {
        INSTANCE.with(Rc::clone)
    }

    /// `CreateForTesting()`: a new manager that is not loaded and empty.
    pub fn create_for_testing() -> CaptchaProviderManager {
        CaptchaProviderManager::new()
    }

    /// `CaptchaProviderManager()`.
    pub fn new() -> CaptchaProviderManager {
        CaptchaProviderManager {
            captcha_provider_patterns: RefCell::new(Vec::new()),
            is_loaded: Cell::new(false),
        }
    }

    /// `SetCaptchaProviders`: replaces the patterns. Each entry is a host with
    /// an optional path, with `*` as a domain wildcard at the start and as a
    /// path wildcard at the end. Entries without a host are skipped.
    pub fn set_captcha_providers(&self, captcha_providers: &[String]) {
        let mut patterns = self.captcha_provider_patterns.borrow_mut();
        patterns.clear();
        for captcha_provider in captcha_providers {
            let mut pattern = UrlPattern {
                provider: get_captcha_provider_for_url_pattern(captcha_provider),
                ..UrlPattern::default()
            };
            // Split the captcha provider url pattern into host and path.
            match captcha_provider.find('/') {
                Some(slash_pos) => {
                    pattern.host = captcha_provider[..slash_pos].to_string();
                    pattern.path = captcha_provider[slash_pos..].to_string();
                }
                None => {
                    pattern.host = captcha_provider.clone();
                }
            }
            // Patterns without a host are invalid.
            if pattern.host.is_empty() {
                continue;
            }
            // Remove the wildcards from the host and path if present and set the
            // corresponding flags.
            if let Some(rest) = pattern.host.strip_prefix('*') {
                pattern.has_subdomain_wildcard = true;
                pattern.host = rest.to_string();
            }
            if pattern.path.ends_with('*') {
                pattern.has_path_wildcard = true;
                pattern.path.pop();
            }
            patterns.push(pattern);
        }
        self.is_loaded.set(true);
    }

    /// `IsCaptchaUrl`.
    pub fn is_captcha_url(&self, url: &GURL) -> bool {
        self.get_captcha_provider_for_url(url).is_some()
    }

    /// `GetCaptchaProviderForUrl`: the provider of the first pattern that
    /// matches the host and the path of `url`.
    pub fn get_captcha_provider_for_url(&self, url: &GURL) -> Option<CaptchaProvider> {
        let patterns = self.captcha_provider_patterns.borrow();
        for pattern in patterns.iter() {
            // First, check if the host matches the pattern. A host that is not
            // UTF-8 cannot match a pattern, which is UTF-8 text.
            let host_match = match std::str::from_utf8(url.host()) {
                Ok(host) => host_matches(pattern, host),
                Err(_) => false,
            };
            if !host_match {
                continue;
            }
            // Second, check if the path matches the pattern.
            let path = url.path();
            let path_exact_match = pattern.path.as_bytes() == path;
            let path_wildcard_match =
                pattern.has_path_wildcard && path.starts_with(pattern.path.as_bytes());
            if pattern.path.is_empty() || path_exact_match || path_wildcard_match {
                return Some(pattern.provider);
            }
        }
        None
    }

    /// `loaded()`: true after `set_captcha_providers` ran.
    pub fn loaded(&self) -> bool {
        self.is_loaded.get()
    }

    /// `empty()`: true if there are no patterns.
    pub fn empty(&self) -> bool {
        self.captcha_provider_patterns.borrow().is_empty()
    }
}

/// The host part of `GetCaptchaProviderForUrl`.
fn host_matches(pattern: &UrlPattern, url_host: &str) -> bool {
    let mut host = url_host.to_string();
    if pattern.has_subdomain_wildcard {
        while !host.is_empty() {
            if host == pattern.host {
                return true;
            }
            host = get_superdomain(&host);
        }
        false
    } else {
        host == pattern.host
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn is_captcha_url() {
        let manager = CaptchaProviderManager::create_for_testing();
        // The manager is initially not loaded and empty.
        assert!(!manager.loaded());
        assert!(manager.empty());
        assert!(!manager.is_captcha_url(&gurl("https://example.com")));

        // Set the list of captcha providers.
        let providers = strings(&[
            "provider1.com",
            "provider2.com/captcha",
            "provider3.com/page/*",
            "*provider4.com/captcha",
            "*sub.provider5.com/*",
        ]);
        manager.set_captcha_providers(&providers);
        assert!(manager.loaded());
        assert!(!manager.empty());

        // Provider 1: match all URL paths on the host. No subdomain match.
        assert!(manager.is_captcha_url(&gurl("https://provider1.com")));
        assert!(manager.is_captcha_url(&gurl("https://provider1.com/")));
        assert!(manager.is_captcha_url(&gurl("https://provider1.com/page")));
        assert!(manager.is_captcha_url(&gurl("https://provider1.com/page?query=1")));
        assert!(manager.is_captcha_url(&gurl("https://provider1.com/page#ref")));
        assert!(manager.is_captcha_url(&gurl("https://PROVIDER1.com")));
        assert!(manager.is_captcha_url(&gurl("http://provider1.com/page")));
        assert!(!manager.is_captcha_url(&gurl("http://www.provider1.com/page")));
        assert!(!manager.is_captcha_url(&gurl("http://sub.provider1.com/page")));
        assert!(!manager.is_captcha_url(&gurl("https://notprovider1.com/page")));
        assert!(!manager.is_captcha_url(&gurl("https://provider1.com.evil.com/")));

        // Provider 2: match specific URL path on the host. No subdomain match.
        assert!(!manager.is_captcha_url(&gurl("https://provider2.com")));
        assert!(!manager.is_captcha_url(&gurl("https://provider2.com/")));
        assert!(manager.is_captcha_url(&gurl("https://provider2.com/captcha")));
        assert!(!manager.is_captcha_url(&gurl("https://provider2.com/captcha/subpage")));
        assert!(!manager.is_captcha_url(&gurl("https://provider2.com/another")));
        assert!(!manager.is_captcha_url(&gurl("https://sub.provider2.com/captcha")));

        // Provider 3: match all URL paths with a specific prefix on the host. No
        // subdomain match.
        assert!(!manager.is_captcha_url(&gurl("https://provider3.com")));
        assert!(!manager.is_captcha_url(&gurl("https://provider3.com/")));
        assert!(!manager.is_captcha_url(&gurl("https://provider3.com/page")));
        assert!(manager.is_captcha_url(&gurl("https://provider3.com/page/subpage")));
        assert!(manager.is_captcha_url(&gurl("https://provider3.com/page/subpage?query=1")));
        assert!(manager.is_captcha_url(&gurl("https://provider3.com/page/subpage/more")));
        assert!(manager.is_captcha_url(&gurl("https://provider3.com/page/other")));
        assert!(!manager.is_captcha_url(&gurl("https://sub.provider3.com/page/subpage")));
        assert!(!manager.is_captcha_url(&gurl("https://notprovider3.com/page/subpage")));

        // Provider 4: match specific URL path on the host. Match all subdomains.
        assert!(!manager.is_captcha_url(&gurl("https://provider4.com")));
        assert!(!manager.is_captcha_url(&gurl("https://provider4.com/")));
        assert!(manager.is_captcha_url(&gurl("https://provider4.com/captcha")));
        assert!(!manager.is_captcha_url(&gurl("https://provider4.com/captcha/subpage")));
        assert!(!manager.is_captcha_url(&gurl("https://provider4.com/another")));
        assert!(manager.is_captcha_url(&gurl("https://sub.provider4.com/captcha")));
        assert!(manager.is_captcha_url(&gurl("https://other.provider4.com/captcha")));
        assert!(manager.is_captcha_url(&gurl("https://sub.other.provider4.com/captcha")));
        assert!(!manager.is_captcha_url(&gurl("https://notprovider4.com/captcha")));

        // Provider 5: match all URL paths on the host. Match all subdomains.
        assert!(!manager.is_captcha_url(&gurl("https://provider5.com")));
        assert!(!manager.is_captcha_url(&gurl("https://provider5.com/")));
        assert!(!manager.is_captcha_url(&gurl("https://provider5.com/page")));
        assert!(manager.is_captcha_url(&gurl("https://sub.provider5.com")));
        assert!(manager.is_captcha_url(&gurl("https://sub.provider5.com/")));
        assert!(manager.is_captcha_url(&gurl("https://sub.provider5.com/page")));
        assert!(manager.is_captcha_url(&gurl("https://sub.provider5.com/other")));
        assert!(manager.is_captcha_url(&gurl("https://sub.provider5.com/page/more")));
        assert!(manager.is_captcha_url(&gurl("https://other.sub.provider5.com/page")));
        assert!(manager.is_captcha_url(&gurl("https://other.sub.provider5.com/page/more")));
        assert!(!manager.is_captcha_url(&gurl("https://notsub.provider5.com/page")));
        assert!(!manager.is_captcha_url(&gurl("https://other.provider5.com/page")));
    }

    #[test]
    fn get_captcha_provider_for_url() {
        let manager = CaptchaProviderManager::create_for_testing();
        // The manager is initially not loaded and empty.
        assert!(!manager.loaded());
        assert!(manager.empty());

        // Set the list of captcha providers.
        let providers = strings(&[
            "*google.com/recaptcha/api2/anchor",
            "*recaptcha.net/recaptcha/api2/anchor",
            "*hcaptcha.com/captcha/*",
            "*challenges.cloudflare.com/*",
            "*other.com/captcha/*",
        ]);
        manager.set_captcha_providers(&providers);
        assert!(manager.loaded());
        assert!(!manager.empty());

        // Verify that the captcha provider is correctly identified for each URL.
        assert_eq!(
            manager.get_captcha_provider_for_url(&gurl(
                "https://www.google.com/recaptcha/api2/anchor?query=1"
            )),
            Some(CaptchaProvider::ReCaptcha)
        );
        assert_eq!(
            manager.get_captcha_provider_for_url(&gurl(
                "https://www.recaptcha.net/recaptcha/api2/anchor"
            )),
            Some(CaptchaProvider::ReCaptcha)
        );
        assert_eq!(
            manager
                .get_captcha_provider_for_url(&gurl("https://www.hcaptcha.com/captcha/index.html")),
            Some(CaptchaProvider::HCaptcha)
        );
        assert_eq!(
            manager.get_captcha_provider_for_url(&gurl(
                "https://challenges.cloudflare.com/turnstile/index.html"
            )),
            Some(CaptchaProvider::CloudflareTurnstile)
        );
        assert_eq!(
            manager.get_captcha_provider_for_url(&gurl("https://other.com/captcha/index.html")),
            Some(CaptchaProvider::Unknown)
        );
        assert_eq!(
            manager.get_captcha_provider_for_url(&gurl("https://not.captcha.com/index.html")),
            None
        );
        assert_eq!(
            manager.get_captcha_provider_for_url(&gurl(
                "https://example.com/google.com/recaptcha/api2/anchor"
            )),
            None
        );
    }
}
