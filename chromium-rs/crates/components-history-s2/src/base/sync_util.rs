// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/base/sync_util.{h,cc}`.
//!
//! The version calls of `version_info`, the `GaiaConfig` singleton and the
//! operating system are taken as arguments. `SYNC_USER_AGENT_PRODUCT` is
//! `"Chrome"`, as the sync BUILD.gn file sets it.
//!
//! The C++ `GetSystemString()` has branches for Windows, macOS, Android, iOS,
//! FreeBSD and OpenBSD. They are not ported. Only the Linux and ChromeOS
//! strings are here, in [`SyncSystem`].

use chromium_base::command_line::CommandLine;
use components_feature_engagement_s1::version_info_with_user_agent::BaseVersionInfo;
use components_sync_s1::base::command_line_switches::SYNC_SERVICE_URL;
use components_variations_s2::channel::Channel;
use url_s2::gurl::GURL;

/// `SYNC_USER_AGENT_PRODUCT`, set by the sync BUILD.gn file.
pub const SYNC_USER_AGENT_PRODUCT: &str = "Chrome";

/// The operating system part of the user agent, `GetSystemString()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncSystem {
    /// ChromeOS: `"CROS "`.
    ChromeOs,
    /// Linux: `"LINUX "`.
    Linux,
}

impl SyncSystem {
    /// The system string of the user agent, with its trailing space.
    pub fn system_string(self) -> &'static str {
        match self {
            SyncSystem::ChromeOs => "CROS ",
            SyncSystem::Linux => "LINUX ",
        }
    }
}

/// The `version_info` calls that the user agent needs. The version number comes
/// from [`BaseVersionInfo`].
pub trait VersionInfo: BaseVersionInfo {
    /// `version_info::GetLastChange()`.
    fn last_change(&self) -> String;
    /// `version_info::IsOfficialBuild()`.
    fn is_official_build(&self) -> bool;
    /// `version_info::GetChannelString(channel)`.
    fn channel_string(&self, channel: Channel) -> String;
}

/// The `GaiaConfig` lookup that `GetSyncServiceURL()` uses. C++ reads the
/// singleton `GaiaConfig::GetInstance()`, which may be null.
pub trait GaiaConfig {
    /// `GaiaConfig::GetURLIfExists(key, &url)`: the URL under `key`, if it is
    /// set.
    fn get_url_if_exists(&self, key: &str) -> Option<GURL>;
}

/// `syncer::internal`.
pub mod internal {
    use super::VersionInfo;
    use components_variations_s2::channel::Channel;

    /// `kSyncServerUrl`. Visible for testing.
    pub const SYNC_SERVER_URL: &str = "https://clients4.google.com/chrome-sync";

    /// `kSyncDevServerUrl`. Visible for testing.
    pub const SYNC_DEV_SERVER_URL: &str = "https://clients4.google.com/chrome-sync/dev";

    /// `FormatUserAgentForSync(system, channel)`. Visible for testing.
    pub fn format_user_agent_for_sync(
        version: &dyn VersionInfo,
        system: &str,
        channel: Channel,
    ) -> String {
        let suffix = if version.is_official_build() {
            format!(" channel({})", version.channel_string(channel))
        } else {
            "-devel".to_owned()
        };
        format!(
            "{} {}{} ({}){}",
            super::SYNC_USER_AGENT_PRODUCT,
            system,
            version.version_number(),
            version.last_change(),
            suffix
        )
    }
}

/// `GetSyncServiceURL()`: the sync server URL. The priorities are the
/// `--sync-url` switch, then the `GaiaConfig` `sync_url`, then the default for
/// the channel.
///
/// An invalid `--sync-url` value is skipped. C++ logs a warning for it, and
/// this port does not log.
pub fn get_sync_service_url(
    command_line: &CommandLine,
    channel: Channel,
    gaia_config: Option<&dyn GaiaConfig>,
) -> GURL {
    // 1. Explicitly specified --sync-url.
    if command_line.has_switch(SYNC_SERVICE_URL) {
        // C++ reads the value with GetSwitchValueASCII(), which gives an empty
        // string for a value that is not ASCII.
        let value = command_line.switch_value(SYNC_SERVICE_URL);
        if value.is_ascii() && !value.is_empty() {
            let custom_sync_url = url_parse_s1::gurl(value);
            if custom_sync_url.is_valid() {
                return custom_sync_url;
            }
        }
    }

    // 2. The sync URL of the --gaia-config, if the config exists and has one.
    if let Some(config) = gaia_config {
        if let Some(url) = config.get_url_if_exists("sync_url") {
            return url;
        }
    }

    // 3. Stable and beta users go to the standard sync servers. Dev, canary and
    // unbranded builds go to the development servers.
    if channel == Channel::Stable || channel == Channel::Beta {
        return url_parse_s1::gurl(internal::SYNC_SERVER_URL);
    }
    url_parse_s1::gurl(internal::SYNC_DEV_SERVER_URL)
}

/// `MakeUserAgentForSync(channel)`, with the system given. Linux builds pass
/// [`SyncSystem::Linux`].
pub fn make_user_agent_for_sync(
    version: &dyn VersionInfo,
    channel: Channel,
    system: SyncSystem,
) -> String {
    internal::format_user_agent_for_sync(version, system.system_string(), channel)
}

/// `IsIgsaSyncUserAgent()`: true if the user agent starts with `iGSA`, the
/// Google App on iOS.
pub fn is_igsa_sync_user_agent(sync_user_agent: &str) -> bool {
    sync_user_agent.starts_with("iGSA")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeVersion {
        official: bool,
    }

    impl BaseVersionInfo for FakeVersion {
        fn version_number(&self) -> String {
            "120.0.6099.1".to_owned()
        }
        fn major_version_number(&self) -> String {
            "120".to_owned()
        }
    }

    impl VersionInfo for FakeVersion {
        fn last_change(&self) -> String {
            "0000000000000000".to_owned()
        }
        fn is_official_build(&self) -> bool {
            self.official
        }
        fn channel_string(&self, channel: Channel) -> String {
            match channel {
                Channel::Stable => "stable".to_owned(),
                Channel::Beta => "beta".to_owned(),
                Channel::Dev => "dev".to_owned(),
                Channel::Canary => "canary".to_owned(),
                Channel::Unknown => "unknown".to_owned(),
            }
        }
    }

    fn spec(url: &GURL) -> String {
        String::from_utf8_lossy(url.spec()).into_owned()
    }

    #[test]
    fn get_sync_service_url_without_command_line_switch() {
        // Without the switch, the URL is one of two constants chosen by the
        // channel.
        let command_line = CommandLine::from_argv([]);
        let url = spec(&get_sync_service_url(&command_line, Channel::Beta, None));
        assert!(url == internal::SYNC_SERVER_URL || url == internal::SYNC_DEV_SERVER_URL);
    }

    #[test]
    fn get_sync_service_url_with_command_line_switch() {
        // The URL can be set on the command line.
        let mut command_line = CommandLine::from_argv([]);
        command_line.append_switch(SYNC_SERVICE_URL, "https://foo/bar");
        assert_eq!(
            "https://foo/bar",
            spec(&get_sync_service_url(&command_line, Channel::Unknown, None))
        );
    }

    #[test]
    fn get_sync_service_url_with_bad_command_line_switch() {
        // A command line value that is not a valid URL is ignored.
        let mut command_line = CommandLine::from_argv([]);
        command_line.append_switch(SYNC_SERVICE_URL, "invalid_url");
        let url = spec(&get_sync_service_url(&command_line, Channel::Unknown, None));
        assert!(url == internal::SYNC_SERVER_URL || url == internal::SYNC_DEV_SERVER_URL);
    }

    #[test]
    fn get_sync_service_url_uses_gaia_config() {
        struct Config;
        impl GaiaConfig for Config {
            fn get_url_if_exists(&self, key: &str) -> Option<GURL> {
                (key == "sync_url").then(|| url_parse_s1::gurl("https://gaia.example/sync"))
            }
        }
        let command_line = CommandLine::from_argv([]);
        let config = Config;
        assert_eq!(
            "https://gaia.example/sync",
            spec(&get_sync_service_url(
                &command_line,
                Channel::Stable,
                Some(&config)
            ))
        );
    }

    #[test]
    fn get_sync_service_url_ignores_a_non_ascii_command_line_value() {
        // C++ gives an empty string for a non-ASCII value, so the default for
        // the channel is used.
        let mut command_line = CommandLine::from_argv([]);
        command_line.append_switch(SYNC_SERVICE_URL, "https://exämple.com/sync");
        assert_eq!(
            internal::SYNC_DEV_SERVER_URL,
            spec(&get_sync_service_url(&command_line, Channel::Unknown, None))
        );
    }

    #[test]
    fn format_user_agent_for_sync_test() {
        // The C++ test passes "TEST" and checks the prefix.
        let user_agent = internal::format_user_agent_for_sync(
            &FakeVersion { official: false },
            "TEST",
            Channel::Unknown,
        );
        assert!(user_agent.starts_with("Chrome TEST"), "{user_agent}");
        // With the space that SyncSystem strings end with, the whole value is
        // known.
        assert_eq!(
            internal::format_user_agent_for_sync(
                &FakeVersion { official: false },
                "TEST ",
                Channel::Unknown,
            ),
            "Chrome TEST 120.0.6099.1 (0000000000000000)-devel"
        );
    }

    #[test]
    fn make_user_agent_for_sync_official_build() {
        let version = FakeVersion { official: true };
        assert_eq!(
            make_user_agent_for_sync(&version, Channel::Stable, SyncSystem::Linux),
            "Chrome LINUX 120.0.6099.1 (0000000000000000) channel(stable)"
        );
        assert_eq!(
            make_user_agent_for_sync(&version, Channel::Beta, SyncSystem::ChromeOs),
            "Chrome CROS 120.0.6099.1 (0000000000000000) channel(beta)"
        );
    }

    #[test]
    fn igsa_user_agent_prefix() {
        assert!(is_igsa_sync_user_agent(
            "iGSA IOS-PHONE 158.0.8127.86 (0000000000000000-stable)"
        ));
        assert!(is_igsa_sync_user_agent(
            "iGSA IOS-TABLET 158.0.8127.86 (0000000000000000-stable)"
        ));
        assert!(is_igsa_sync_user_agent("iGSA/1.0"));
        assert!(!is_igsa_sync_user_agent(
            "Chrome IOS-PHONE 158.0.8127.86 (0000000000000000-stable)"
        ));
        let version = FakeVersion { official: true };
        assert!(!is_igsa_sync_user_agent(&make_user_agent_for_sync(
            &version,
            Channel::Stable,
            SyncSystem::Linux
        )));
        assert!(!is_igsa_sync_user_agent("igsa IOS-PHONE 158.0.8127.86"));
        assert!(!is_igsa_sync_user_agent("Mozilla/5.0 iGSA"));
        assert!(!is_igsa_sync_user_agent(""));
    }
}
