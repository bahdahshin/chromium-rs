// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/proxy/proxy_api_constants.{h,cc}`.
//!
//! The string literals of dictionaries that the Chrome Extensions Proxy
//! Settings API uses to talk to extensions.

/// Key of the proxy mode in the configuration dictionary.
pub const PROXY_CONFIG_MODE: &str = "mode";
/// Key of the PAC script in the configuration dictionary.
pub const PROXY_CONFIG_PAC_SCRIPT: &str = "pacScript";
/// Key of the flag that makes the PAC script mandatory.
pub const PROXY_CONFIG_PAC_SCRIPT_MANDATORY: &str = "mandatory";
/// Key of the URL of a PAC script.
pub const PROXY_CONFIG_PAC_SCRIPT_URL: &str = "url";
/// Key of the data of a PAC script.
pub const PROXY_CONFIG_PAC_SCRIPT_DATA: &str = "data";
/// Key of the proxy rules.
pub const PROXY_CONFIG_RULES: &str = "rules";
/// Key of the host in a proxy rule.
pub const PROXY_CONFIG_RULE_HOST: &str = "host";
/// Key of the port in a proxy rule.
pub const PROXY_CONFIG_RULE_PORT: &str = "port";
/// Key of the scheme in a proxy rule.
pub const PROXY_CONFIG_RULE_SCHEME: &str = "scheme";
/// Key of the bypass list.
pub const PROXY_CONFIG_BYPASS_LIST: &str = "bypassList";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_match_the_extension_api() {
        assert_eq!("mode", PROXY_CONFIG_MODE);
        assert_eq!("pacScript", PROXY_CONFIG_PAC_SCRIPT);
        assert_eq!("mandatory", PROXY_CONFIG_PAC_SCRIPT_MANDATORY);
        assert_eq!("url", PROXY_CONFIG_PAC_SCRIPT_URL);
        assert_eq!("data", PROXY_CONFIG_PAC_SCRIPT_DATA);
        assert_eq!("rules", PROXY_CONFIG_RULES);
        assert_eq!("host", PROXY_CONFIG_RULE_HOST);
        assert_eq!("port", PROXY_CONFIG_RULE_PORT);
        assert_eq!("scheme", PROXY_CONFIG_RULE_SCHEME);
        assert_eq!("bypassList", PROXY_CONFIG_BYPASS_LIST);
    }
}
