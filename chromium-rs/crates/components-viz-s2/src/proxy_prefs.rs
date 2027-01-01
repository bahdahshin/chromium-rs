// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/proxy_config/proxy_prefs.{h,cc}`.

/// `ProxyPrefs::kDirectProxyModeName`. The names are exposed to the proxy
/// extension API.
pub const DIRECT_PROXY_MODE_NAME: &str = "direct";
/// `ProxyPrefs::kAutoDetectProxyModeName`.
pub const AUTO_DETECT_PROXY_MODE_NAME: &str = "auto_detect";
/// `ProxyPrefs::kPacScriptProxyModeName`.
pub const PAC_SCRIPT_PROXY_MODE_NAME: &str = "pac_script";
/// `ProxyPrefs::kFixedServersProxyModeName`.
pub const FIXED_SERVERS_PROXY_MODE_NAME: &str = "fixed_servers";
/// `ProxyPrefs::kSystemProxyModeName`.
pub const SYSTEM_PROXY_MODE_NAME: &str = "system";

/// `ProxyPrefs::kModeCount`: the number of [`ProxyMode`] values.
pub const MODE_COUNT: i32 = 5;

/// `ProxyPrefs::ProxyMode`: the ways to specify proxy settings. The numbers
/// are exposed to users, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProxyMode {
    /// A direct connection. The other proxy preferences are ignored.
    Direct = 0,
    /// Auto-detects the PAC script location. On Linux, only DNS is tried,
    /// and on failure the connection is direct.
    AutoDetect = 1,
    /// Retrieves a PAC script from the PAC URL, or connects directly.
    PacScript = 2,
    /// Uses the fixed proxy servers and bypass list.
    FixedServers = 3,
    /// Uses the system proxy settings. The other preferences are ignored.
    System = 4,
}

/// `ProxyPrefs::ConfigState`: where the proxy configuration comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigState {
    /// The configuration is from the ProxySettings policy.
    Policy,
    /// The configuration is from an extension.
    Extension,
    /// Not from policy or an extension, but it still takes precedence.
    OtherPrecede,
    /// The configuration is from the system.
    System,
    /// The configuration is recommended: there is a fallback configuration.
    Fallback,
    /// The configuration is known to be not set.
    Unset,
    /// The configuration includes rules from the ProxyOverrideRules
    /// preference. They are evaluated first, and the underlying configuration
    /// applies when no rule matches.
    PolicyOverride,
    /// As [`ConfigState::PolicyOverride`], set by an extension.
    ExtensionOverride,
    /// The configuration includes dynamic routing rules from the
    /// ProxyProvisioningDomains policy. Without a match, the proxy is DIRECT
    /// or the system proxy.
    PolicyDynamicRouting,
}

/// `ProxyPrefs::IntToProxyMode`: `None` when the number is not a mode.
pub fn int_to_proxy_mode(in_value: i32) -> Option<ProxyMode> {
    match in_value {
        0 => Some(ProxyMode::Direct),
        1 => Some(ProxyMode::AutoDetect),
        2 => Some(ProxyMode::PacScript),
        3 => Some(ProxyMode::FixedServers),
        4 => Some(ProxyMode::System),
        _ => None,
    }
}

/// `ProxyPrefs::StringToProxyMode`: `None` when the name is not a mode.
pub fn string_to_proxy_mode(in_value: &str) -> Option<ProxyMode> {
    (0..MODE_COUNT)
        .find(|&i| in_value == proxy_mode_name(i))
        .and_then(int_to_proxy_mode)
}

/// `ProxyPrefs::ProxyModeToString`: the name of the mode.
pub fn proxy_mode_to_string(mode: ProxyMode) -> &'static str {
    proxy_mode_name(mode as i32)
}

/// The names, in the order of the [`ProxyMode`] values.
fn proxy_mode_name(index: i32) -> &'static str {
    match index {
        0 => DIRECT_PROXY_MODE_NAME,
        1 => AUTO_DETECT_PROXY_MODE_NAME,
        2 => PAC_SCRIPT_PROXY_MODE_NAME,
        3 => FIXED_SERVERS_PROXY_MODE_NAME,
        4 => SYSTEM_PROXY_MODE_NAME,
        _ => "",
    }
}

/// `ProxyPrefs::ConfigStateToDebugString`.
pub fn config_state_to_debug_string(state: ConfigState) -> String {
    match state {
        ConfigState::Policy => "config_policy",
        ConfigState::Extension => "config_extension",
        ConfigState::OtherPrecede => "config_other_precede",
        ConfigState::System => "config_system",
        ConfigState::Fallback => "config_fallback",
        ConfigState::Unset => "config_unset",
        ConfigState::PolicyOverride => "config_policy_override",
        ConfigState::ExtensionOverride => "config_extension_override",
        ConfigState::PolicyDynamicRouting => "config_policy_dynamic_routing",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_to_proxy_mode_names() {
        assert_eq!(string_to_proxy_mode("direct"), Some(ProxyMode::Direct));
        assert_eq!(
            string_to_proxy_mode("auto_detect"),
            Some(ProxyMode::AutoDetect)
        );
        assert_eq!(
            string_to_proxy_mode("pac_script"),
            Some(ProxyMode::PacScript)
        );
        assert_eq!(string_to_proxy_mode("system"), Some(ProxyMode::System));
        assert_eq!(
            string_to_proxy_mode("fixed_servers"),
            Some(ProxyMode::FixedServers)
        );
        assert_eq!(string_to_proxy_mode("monkey"), None);
    }

    #[test]
    fn int_to_proxy_mode_values() {
        assert_eq!(ProxyMode::Direct as i32, 0);
        assert_eq!(ProxyMode::AutoDetect as i32, 1);
        assert_eq!(ProxyMode::PacScript as i32, 2);
        assert_eq!(ProxyMode::FixedServers as i32, 3);
        assert_eq!(ProxyMode::System as i32, 4);
        // Update the following as necessary, don't change the previous ones.
        assert_eq!(MODE_COUNT, 5);

        assert_eq!(super::int_to_proxy_mode(0), Some(ProxyMode::Direct));
        assert_eq!(super::int_to_proxy_mode(1), Some(ProxyMode::AutoDetect));
        assert_eq!(super::int_to_proxy_mode(2), Some(ProxyMode::PacScript));
        assert_eq!(super::int_to_proxy_mode(3), Some(ProxyMode::FixedServers));
        assert_eq!(super::int_to_proxy_mode(4), Some(ProxyMode::System));
        assert_eq!(super::int_to_proxy_mode(-1), None);
        assert_eq!(super::int_to_proxy_mode(MODE_COUNT), None);
    }

    #[test]
    fn mode_to_string_round_trips() {
        for i in 0..MODE_COUNT {
            let mode = int_to_proxy_mode(i).expect("valid mode");
            assert_eq!(string_to_proxy_mode(proxy_mode_to_string(mode)), Some(mode));
        }
        assert_eq!(proxy_mode_to_string(ProxyMode::System), "system");
    }

    #[test]
    fn config_state_debug_strings() {
        assert_eq!(
            config_state_to_debug_string(ConfigState::PolicyDynamicRouting),
            "config_policy_dynamic_routing"
        );
        assert_eq!(
            config_state_to_debug_string(ConfigState::Unset),
            "config_unset"
        );
    }
}
