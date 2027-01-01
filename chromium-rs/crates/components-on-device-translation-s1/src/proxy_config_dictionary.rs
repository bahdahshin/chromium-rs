// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/proxy_config/proxy_config_dictionary.{h,cc}`.
//!
//! A factory and a wrapper for the proxy config dictionaries that are stored in
//! the user preferences. The dictionary has the keys `mode`, `server`,
//! `pac_url`, `pac_mandatory` and `bypass_list`.
//!
//! The C++ getters take an output parameter and return whether they found the
//! value. Here they return an `Option`, which is `None` where C++ returns false.

use chromium_base::value::{Dict, Value};
use components_viz_s2::proxy_prefs::{proxy_mode_to_string, string_to_proxy_mode, ProxyMode};
use net_base_s2::proxy_server::ProxyServer;
use net_base_s2::proxy_string_util::proxy_server_to_proxy_uri;

/// Integer to specify the type of proxy settings.
const PROXY_MODE: &str = "mode";
/// String specifying the proxy server.
const PROXY_SERVER: &str = "server";
/// URL to the proxy .pac file.
const PROXY_PAC_URL: &str = "pac_url";
/// Optional boolean flag indicating whether a valid PAC script is mandatory.
const PROXY_PAC_MANDATORY: &str = "pac_mandatory";
/// String containing proxy bypass rules.
const PROXY_BYPASS_LIST: &str = "bypass_list";

/// `ProxyConfigDictionary`: a wrapper of a proxy config dictionary.
#[derive(Clone, Debug, PartialEq)]
pub struct ProxyConfigDictionary {
    dict: Dict,
}

impl ProxyConfigDictionary {
    /// Takes ownership of `dict`.
    pub fn new(dict: Dict) -> Self {
        Self { dict }
    }

    /// `GetMode`: the proxy mode, if it is a known mode name.
    pub fn get_mode(&self) -> Option<ProxyMode> {
        let mode = self.dict.get(PROXY_MODE)?.as_str()?;
        string_to_proxy_mode(mode)
    }

    /// `GetPacUrl`: the URL of the PAC script, if it is a string.
    pub fn get_pac_url(&self) -> Option<String> {
        self.get_string(PROXY_PAC_URL)
    }

    /// `GetPacMandatory`: whether the PAC script is mandatory, if it is a
    /// boolean.
    pub fn get_pac_mandatory(&self) -> Option<bool> {
        self.dict.get(PROXY_PAC_MANDATORY)?.as_bool()
    }

    /// `GetProxyServer`: the proxy server, if it is a string.
    pub fn get_proxy_server(&self) -> Option<String> {
        self.get_string(PROXY_SERVER)
    }

    /// `GetBypassList`: the bypass rules, if they are a string.
    pub fn get_bypass_list(&self) -> Option<String> {
        self.get_string(PROXY_BYPASS_LIST)
    }

    /// `HasBypassList`: whether there is a bypass list, of any type.
    pub fn has_bypass_list(&self) -> bool {
        self.dict.contains_key(PROXY_BYPASS_LIST)
    }

    /// `GetDictionary`: the wrapped dictionary.
    pub fn get_dictionary(&self) -> &Dict {
        &self.dict
    }

    /// `CreateDirect`: a dictionary for a direct connection.
    pub fn create_direct() -> Dict {
        create_dictionary(ProxyMode::Direct, "", false, "", "")
    }

    /// `CreateAutoDetect`: a dictionary that detects the proxy automatically.
    pub fn create_auto_detect() -> Dict {
        create_dictionary(ProxyMode::AutoDetect, "", false, "", "")
    }

    /// `CreatePacScript`: a dictionary that uses the PAC script at `pac_url`.
    pub fn create_pac_script(pac_url: &str, pac_mandatory: bool) -> Dict {
        create_dictionary(ProxyMode::PacScript, pac_url, pac_mandatory, "", "")
    }

    /// `CreateFixedServers`: a dictionary for fixed servers. Without a proxy
    /// server this is a direct connection.
    pub fn create_fixed_servers(proxy_server: &str, bypass_list: &str) -> Dict {
        if !proxy_server.is_empty() {
            create_dictionary(
                ProxyMode::FixedServers,
                "",
                false,
                proxy_server,
                bypass_list,
            )
        } else {
            Self::create_direct()
        }
    }

    /// `CreateSystem`: a dictionary that uses the system proxy settings.
    pub fn create_system() -> Dict {
        create_dictionary(ProxyMode::System, "", false, "", "")
    }

    /// `EncodeAndAppendProxyServer`: appends `server` to `spec`, as
    /// `<url-scheme>=<proxy-scheme>://<proxy>` when `url_scheme` is not empty.
    /// Entries are separated by `;`. An invalid server appends nothing.
    /// Used to make the `proxy_server` argument of [`Self::create_fixed_servers`].
    pub fn encode_and_append_proxy_server(
        url_scheme: &str,
        server: &ProxyServer,
        spec: &mut String,
    ) {
        if !server.is_valid() {
            return;
        }
        if !spec.is_empty() {
            spec.push(';');
        }
        if !url_scheme.is_empty() {
            spec.push_str(url_scheme);
            spec.push('=');
        }
        spec.push_str(&proxy_server_to_proxy_uri(server).unwrap_or_default());
    }

    /// The text under `key`, if it is a string.
    fn get_string(&self, key: &str) -> Option<String> {
        self.dict.get(key)?.as_str().map(str::to_owned)
    }
}

/// `CreateDictionary`: a dictionary with the mode, and with the other entries
/// when they are not empty. The PAC mandatory flag is only set with a PAC URL.
fn create_dictionary(
    mode: ProxyMode,
    pac_url: &str,
    pac_mandatory: bool,
    proxy_server: &str,
    bypass_list: &str,
) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        PROXY_MODE.to_owned(),
        Value::String(proxy_mode_to_string(mode).to_owned()),
    );
    if !pac_url.is_empty() {
        dict.insert(PROXY_PAC_URL.to_owned(), Value::String(pac_url.to_owned()));
        dict.insert(PROXY_PAC_MANDATORY.to_owned(), Value::Bool(pac_mandatory));
    }
    if !proxy_server.is_empty() {
        dict.insert(
            PROXY_SERVER.to_owned(),
            Value::String(proxy_server.to_owned()),
        );
    }
    if !bypass_list.is_empty() {
        dict.insert(
            PROXY_BYPASS_LIST.to_owned(),
            Value::String(bypass_list.to_owned()),
        );
    }
    dict
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_direct() {
        let dict = ProxyConfigDictionary::new(ProxyConfigDictionary::create_direct());
        assert_eq!(dict.get_mode(), Some(ProxyMode::Direct));
        assert_eq!(dict.get_pac_url(), None);
        assert_eq!(dict.get_proxy_server(), None);
        assert_eq!(dict.get_bypass_list(), None);
    }

    #[test]
    fn create_auto_detect() {
        let dict = ProxyConfigDictionary::new(ProxyConfigDictionary::create_auto_detect());
        assert_eq!(dict.get_mode(), Some(ProxyMode::AutoDetect));
        assert_eq!(dict.get_pac_url(), None);
        assert_eq!(dict.get_proxy_server(), None);
        assert_eq!(dict.get_bypass_list(), None);
    }

    #[test]
    fn create_pac_script() {
        let dict =
            ProxyConfigDictionary::new(ProxyConfigDictionary::create_pac_script("pac", false));
        assert_eq!(dict.get_mode(), Some(ProxyMode::PacScript));
        assert_eq!(dict.get_pac_url().as_deref(), Some("pac"));
        assert_eq!(dict.get_proxy_server(), None);
        assert_eq!(dict.get_bypass_list(), None);
    }

    #[test]
    fn create_fixed_servers() {
        let dict = ProxyConfigDictionary::new(ProxyConfigDictionary::create_fixed_servers(
            "http://1.2.3.4",
            "http://foo",
        ));
        assert_eq!(dict.get_mode(), Some(ProxyMode::FixedServers));
        assert_eq!(dict.get_pac_url(), None);
        assert_eq!(dict.get_proxy_server().as_deref(), Some("http://1.2.3.4"));
        assert_eq!(dict.get_bypass_list().as_deref(), Some("http://foo"));
    }

    #[test]
    fn create_system() {
        let dict = ProxyConfigDictionary::new(ProxyConfigDictionary::create_system());
        assert_eq!(dict.get_mode(), Some(ProxyMode::System));
        assert_eq!(dict.get_pac_url(), None);
        assert_eq!(dict.get_proxy_server(), None);
        assert_eq!(dict.get_bypass_list(), None);
    }
}
