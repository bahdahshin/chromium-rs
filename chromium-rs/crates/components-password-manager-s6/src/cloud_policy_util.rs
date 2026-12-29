// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/cloud_policy_util.{h,cc}`, for
//! Linux and ChromeOS.
//!
//! The C++ reads the host name, the OS release and the user name from the
//! operating system (`gethostname`, `uname`, `getpwuid`). Rust without libc
//! reads the same values from `/proc` and `/etc/passwd`. The ChromeOS services
//! (the statistics provider and the session manager) are passed in through
//! [`ChromeOsSystemState`]. The feature flags and the Wi-Fi name are passed in as
//! well, since the C++ reads them from process-wide state.

use chromium_base::feature::{Feature, FeatureList};
use chromium_proto::components::policy::proto::device_management_backend::{
    BrowserDeviceIdentifier, Channel as ProtoChannel,
};
use components_policy_s1::cloud_policy_constants::dm_protocol::{
    get_chrome_user_policy_type, BuildPlatform,
    CHROME_EXTENSION_INSTALL_MACHINE_LEVEL_CLOUD_POLICY_TYPE,
    CHROME_EXTENSION_INSTALL_USER_CLOUD_POLICY_TYPE, CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE,
};
use components_policy_s1::network_name_cache::NetworkNameCache;
use components_variations_s2::channel::Channel;
use net_base_s5::network_interfaces::get_host_name;

/// `kUseCachedNetworkName`. Enabled by default.
pub static USE_CACHED_NETWORK_NAME: Feature = Feature {
    name: "kUseCachedNetworkName",
    enabled_by_default: true,
};

/// `HOST_NAME_MAX` on Linux.
const HOST_NAME_MAX: usize = 64;

/// `kMinimumVersionForExtensionInstallPolicy`.
const MINIMUM_VERSION_FOR_EXTENSION_INSTALL_POLICY: i32 = 146;

/// The ChromeOS services that the functions of this file read. The statistics
/// provider and the session manager are ChromeOS classes, and only their
/// accessors are named here.
pub trait ChromeOsSystemState {
    /// `StatisticsProvider::GetLoadingState() == kNotStarted`.
    fn statistics_loading_not_started(&self) -> bool;

    /// `StatisticsProvider::GetMachineID()`. `None` when the machine ID is not
    /// known.
    fn machine_id(&self) -> Option<String>;

    /// The account email of the primary session. `None` when there is no session
    /// manager or no primary session.
    fn primary_session_user_email(&self) -> Option<String>;
}

/// Reads the host name as Linux `gethostname` does: it writes the name followed
/// by a NUL into `buf`, and returns 0. It returns -1 when the name does not fit
/// or cannot be read.
pub fn linux_gethostname(buf: &mut [u8]) -> i32 {
    let Ok(name) = std::fs::read_to_string("/proc/sys/kernel/hostname") else {
        return -1;
    };
    let name = name.strip_suffix('\n').unwrap_or(&name).as_bytes();
    if name.len() >= buf.len() {
        return -1;
    }
    let Some(dst) = buf.get_mut(..=name.len()) else {
        return -1;
    };
    let (text, terminator) = dst.split_at_mut(name.len());
    text.copy_from_slice(name);
    terminator[0] = 0;
    0
}

/// `GetMachineName` on Linux. The name is read up to its NUL, from a buffer of
/// `HOST_NAME_MAX` bytes. The empty string is returned on failure.
pub fn get_machine_name() -> String {
    let mut hostname = [0u8; HOST_NAME_MAX];
    if linux_gethostname(&mut hostname) == 0 {
        let end = hostname
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(hostname.len());
        return String::from_utf8_lossy(&hostname[..end]).into_owned();
    }
    String::new()
}

/// `GetOSVersion` on Linux: the release of the kernel, as `uname` returns it.
pub fn get_os_version() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|release| release.trim_end_matches('\n').to_owned())
        .unwrap_or_default()
}

/// `GetOSPlatform`: `version_info::GetOSType()`, which is "Linux" on Linux.
pub fn get_os_platform() -> String {
    "Linux".to_owned()
}

/// `GetOSArchitecture`: `base::SysInfo::OperatingSystemArchitecture()`. The C++
/// reads the `uname` machine name. This port reads the architecture the crate was
/// built for, `std::env::consts::ARCH`, which gives the same names as the C++ for
/// x86 and x86_64, and differs on some other architectures (for example, ARM
/// reports `armv7l` in `uname` and `arm` here).
pub fn get_os_architecture() -> String {
    std::env::consts::ARCH.to_owned()
}

/// `GetOSUsername` on Linux: the name of the real user of the process, from
/// `/etc/passwd`. The empty string is returned when it is not found.
pub fn get_os_username() -> String {
    let Some(uid) = real_uid() else {
        return String::new();
    };
    let Ok(passwd) = std::fs::read_to_string("/etc/passwd") else {
        return String::new();
    };
    passwd
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            let _password = fields.next()?;
            let entry_uid = fields.next()?;
            (entry_uid.parse::<u32>().ok()? == uid).then(|| name.to_owned())
        })
        .next()
        .unwrap_or_default()
}

/// `GetOSUsername` on ChromeOS: the email of the account of the primary session.
/// The empty string is returned when there is none.
pub fn get_os_username_chromeos(system: &dyn ChromeOsSystemState) -> String {
    system.primary_session_user_email().unwrap_or_default()
}

/// The real user ID of the process, from `/proc/self/status`.
fn real_uid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let uid_line = status.lines().find(|line| line.starts_with("Uid:"))?;
    uid_line.split_whitespace().nth(1)?.parse().ok()
}

/// `ConvertToProtoChannel`.
pub fn convert_to_proto_channel(channel: Channel) -> ProtoChannel {
    match channel {
        Channel::Unknown => ProtoChannel::CHANNEL_UNKNOWN,
        Channel::Canary => ProtoChannel::CHANNEL_CANARY,
        Channel::Dev => ProtoChannel::CHANNEL_DEV,
        Channel::Beta => ProtoChannel::CHANNEL_BETA,
        Channel::Stable => ProtoChannel::CHANNEL_STABLE,
    }
}

/// `GetDeviceName` on Linux, where the device name is the machine name.
pub fn get_device_name() -> String {
    get_machine_name()
}

/// `GetDeviceName` on ChromeOS: the machine ID of the statistics provider. The
/// empty string is returned until the statistics are loaded.
pub fn get_device_name_chromeos(system: &dyn ChromeOsSystemState) -> String {
    if system.statistics_loading_not_started() {
        return String::new();
    }
    system.machine_id().unwrap_or_default()
}

/// `GetBrowserDeviceIdentifier`. The identifier has the computer name. The
/// serial number is only read on Windows, so it is empty here.
pub fn get_browser_device_identifier() -> Box<BrowserDeviceIdentifier> {
    let mut device_identifier = Box::new(BrowserDeviceIdentifier::default());
    device_identifier.computer_name = Some(get_machine_name());
    device_identifier.serial_number = Some(String::new());
    device_identifier
}

/// `GetDeviceFqdn` on Linux. The FQDN is not looked up in DNS, so this is the
/// host name as the net subsystem returns it.
pub fn get_device_fqdn() -> String {
    get_host_name(linux_gethostname)
}

/// `GetNetworkName`. When `kUseCachedNetworkName` is enabled, the name comes from
/// `network_name_cache`, or is empty without a cache. When it is disabled, the
/// name is `wifi_ssid()`, the `net::GetWifiSSID()` of the platform.
pub fn get_network_name(
    feature_list: &FeatureList,
    network_name_cache: Option<&NetworkNameCache>,
    wifi_ssid: &dyn Fn() -> String,
) -> String {
    if !feature_list.is_enabled(&USE_CACHED_NETWORK_NAME) {
        return wifi_ssid();
    }
    network_name_cache
        .map(|cache| cache.get_network_name())
        .unwrap_or_default()
}

/// `IsMachineLevelUserCloudPolicyType`.
pub fn is_machine_level_user_cloud_policy_type(policy_type: &str) -> bool {
    policy_type == CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE
}

/// `IsExtensionInstallPolicySupportedOnThisVersion`. `major_version` is the
/// major version number of the browser, `version_info::GetMajorVersionNumberAsInt()`.
pub fn is_extension_install_policy_supported_on_this_version(major_version: i32) -> bool {
    major_version >= MINIMUM_VERSION_FOR_EXTENSION_INSTALL_POLICY
}

/// `IsExtensionInstallPolicyType`.
pub fn is_extension_install_policy_type(policy_type: &str) -> bool {
    policy_type == CHROME_EXTENSION_INSTALL_USER_CLOUD_POLICY_TYPE
        || policy_type == CHROME_EXTENSION_INSTALL_MACHINE_LEVEL_CLOUD_POLICY_TYPE
}

/// `IsChromePolicyType`. The Chrome user type of this build is the Linux one.
pub fn is_chrome_policy_type(policy_type: &str) -> bool {
    policy_type == get_chrome_user_policy_type(BuildPlatform::Linux)
        || policy_type == CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE
}

/// `IsMachineLevelPolicyType`.
pub fn is_machine_level_policy_type(policy_type: &str) -> bool {
    policy_type == CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE
        || policy_type == CHROME_EXTENSION_INSTALL_MACHINE_LEVEL_CLOUD_POLICY_TYPE
}

/// `IsUserLevelPolicyType`.
pub fn is_user_level_policy_type(policy_type: &str) -> bool {
    policy_type == get_chrome_user_policy_type(BuildPlatform::Linux)
        || policy_type == CHROME_EXTENSION_INSTALL_USER_CLOUD_POLICY_TYPE
}

/// `PolicyTypeLogPrefix`. The prefix of the log lines about a policy. The text
/// is the same as the C++, which has no separator before `settings_entity_id`.
pub fn policy_type_log_prefix(policy_type: &str, settings_entity_id: &str) -> String {
    if settings_entity_id.is_empty() {
        return format!("[policy_type={policy_type}] ");
    }
    format!("[policy_type={policy_type}settings_entity_id={settings_entity_id}] ")
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use components_policy_s1::network_name_cache::{
        BackgroundSequence, NetworkNameCache, Provider,
    };

    use super::*;

    /// A background sequence that runs each query at once, and posts its reply to
    /// the task queue of the test, so that the reply runs when the test runs the
    /// queue.
    struct QueueBackground {
        queue: TaskQueue,
    }

    impl BackgroundSequence for QueueBackground {
        fn post_query(&self, query: Box<dyn FnOnce() -> String>, reply: Box<dyn FnOnce(String)>) {
            let network_name = query();
            self.queue.post(move || reply(network_name));
        }
    }

    #[test]
    fn get_machine_name_and_device_identifier() {
        let machine_name = get_machine_name();
        assert!(!machine_name.is_empty());
        assert_eq!(machine_name, get_device_name());
        let device_identifier = get_browser_device_identifier();
        assert_eq!(
            Some(machine_name.as_str()),
            device_identifier.computer_name.as_deref()
        );
    }

    #[test]
    fn get_network_name_empty_without_network_name_cache() {
        let features = FeatureList::default();
        let no_wifi = || String::new();
        assert_eq!("", get_network_name(&features, None, &no_wifi));
    }

    #[test]
    fn get_network_name_returns_value_from_network_name_cache() {
        let features = FeatureList::default();
        let queue = TaskQueue::default();
        let background = Rc::new(QueueBackground {
            queue: queue.clone(),
        });
        let provider: Provider = Rc::new(|| "CorpWiFi".to_owned());
        let cache = NetworkNameCache::create_for_testing(
            Rc::clone(&provider),
            provider,
            background,
            queue.clone(),
            Histograms::default(),
        );
        let no_wifi = || String::new();
        // The first call starts the background query and returns immediately.
        assert_eq!("", get_network_name(&features, Some(&cache), &no_wifi));
        // Runs the queue until the reply has arrived.
        for _ in 0..100 {
            if get_network_name(&features, Some(&cache), &no_wifi) == "CorpWiFi" {
                break;
            }
            queue.run_until_idle();
        }
        assert_eq!(
            "CorpWiFi",
            get_network_name(&features, Some(&cache), &no_wifi)
        );
    }

    #[test]
    fn get_network_name_disabled_feature_uses_wifi_ssid() {
        let mut features = FeatureList::default();
        features.set_enabled(&USE_CACHED_NETWORK_NAME, false);
        let wifi = || "Home".to_owned();
        assert_eq!("Home", get_network_name(&features, None, &wifi));
    }
}
