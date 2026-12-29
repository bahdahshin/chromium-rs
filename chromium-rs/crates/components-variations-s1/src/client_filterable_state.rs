// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/client_filterable_state.{h,cc}`: the client
//! state that studies are filtered on.
//!
//! The C++ `base::OnceCallback`s are boxed `FnOnce`s that are run on first use.
//! `base::Version` is [`components_update_client_s1::version::Version`], and the
//! `base::SysInfo` calls are the [`SysInfo`] trait, which the caller supplies.

use std::cell::{Cell, OnceCell};
use std::collections::BTreeSet;

use chromium_base::command_line::CommandLine;
use chromium_base::time::Time;
use chromium_proto::components::variations::proto::study::{
    Study_Channel, Study_CpuArchitecture, Study_FormFactor, Study_Platform,
};
use components_update_client_s1::version::Version;

use crate::variations_switches::FAKE_VARIATIONS_PLATFORM;

/// The values of the ChromeVariations policy. Keep them in sync with the values
/// in policy_templates.json.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RestrictionPolicy {
    /// No restrictions applied by policy. The default when the policy is not set.
    #[default]
    NoRestrictions = 0,
    /// Only critical security variations should be applied.
    CriticalOnly = 1,
    /// All variations disabled. Disables the variations framework altogether.
    All = 2,
}

impl RestrictionPolicy {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::All;
}

/// Returns whether this is an enterprise client.
pub type IsEnterpriseFunction = Box<dyn FnOnce() -> bool>;
/// Returns the gaia IDs of the Google groups.
pub type GoogleGroupsFunction = Box<dyn FnOnce() -> BTreeSet<u64>>;
/// Returns the enterprise groups.
pub type EnterpriseGroupsFunction = Box<dyn FnOnce() -> BTreeSet<String>>;

/// The system information that the filters need. `base::SysInfo` is not in the
/// crates, so the caller supplies it.
pub trait SysInfo {
    /// `base::SysInfo::OperatingSystemVersionNumbers`: major, minor and build.
    fn operating_system_version_numbers(&self) -> (i32, i32, i32);

    /// `base::SysInfo::HardwareModelName`, which the ChromeOS build reads.
    fn hardware_model_name(&self) -> String;
}

/// The operating system that the build targets. The C++ chooses its branches
/// with preprocessor conditions. Here the caller says which branch to take, so
/// that both the Linux and the ChromeOS branches can be run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildPlatform {
    /// The Linux build, with BSD and Solaris, which the C++ treats as Linux.
    Linux,
    /// The ChromeOS build.
    ChromeOs,
}

/// A container for all of the client state that is used for filtering studies.
pub struct ClientFilterableState {
    /// The system locale.
    pub locale: String,
    /// The date on which the variations seed was fetched.
    pub reference_date: Time,
    /// The Chrome version to filter on.
    pub version: Version,
    /// The OS version to filter on. See `min_os_version` in study.proto.
    pub os_version: Version,
    /// The channel of this Chrome installation.
    pub channel: Study_Channel,
    /// The hardware form factor that Chrome runs on.
    pub form_factor: Study_FormFactor,
    /// The CPU architecture on which Chrome runs.
    pub cpu_architecture: Study_CpuArchitecture,
    /// The OS on which Chrome runs.
    pub platform: Study_Platform,
    /// The named hardware configuration, which identifies models of devices.
    pub hardware_class: String,
    /// The hardware manufacturer of the device.
    pub hardware_manufacturer: String,
    /// Whether this is a low-end device. Only supported on Android.
    pub is_low_end_device: bool,
    /// The country code for studies configured with session consistency.
    pub session_consistency_country: String,
    /// The administrative area code (geo_level1) for studies configured with
    /// session consistency.
    pub session_consistency_geolevel1: String,
    /// The country code for studies configured with permanent consistency.
    pub permanent_consistency_country: String,
    /// The restriction applied through the "ChromeVariations" policy.
    pub policy_restriction: RestrictionPolicy,

    // The lazy callbacks. Each is taken on first use, as `std::move(...).Run()`.
    is_enterprise_function: Cell<Option<IsEnterpriseFunction>>,
    is_enterprise: OnceCell<bool>,
    google_groups_function: Cell<Option<GoogleGroupsFunction>>,
    google_groups: OnceCell<BTreeSet<u64>>,
    enterprise_groups_function: Cell<Option<EnterpriseGroupsFunction>>,
    enterprise_groups: OnceCell<BTreeSet<String>>,
}

impl ClientFilterableState {
    /// Creates the state with the given lazy callbacks. The `is_enterprise`
    /// callback is needed only by studies that filter on enterprise.
    pub fn new(
        is_enterprise_function: IsEnterpriseFunction,
        google_groups_function: GoogleGroupsFunction,
        enterprise_groups_function: EnterpriseGroupsFunction,
    ) -> Self {
        ClientFilterableState {
            locale: String::new(),
            reference_date: Time::default(),
            version: Version::default(),
            os_version: Version::default(),
            channel: Study_Channel::UNKNOWN,
            form_factor: Study_FormFactor::DESKTOP,
            cpu_architecture: Study_CpuArchitecture::X86_64,
            platform: Study_Platform::PLATFORM_WINDOWS,
            hardware_class: String::new(),
            hardware_manufacturer: String::new(),
            is_low_end_device: false,
            session_consistency_country: String::new(),
            session_consistency_geolevel1: String::new(),
            permanent_consistency_country: String::new(),
            policy_restriction: RestrictionPolicy::NoRestrictions,
            is_enterprise_function: Cell::new(Some(is_enterprise_function)),
            is_enterprise: OnceCell::new(),
            google_groups_function: Cell::new(Some(google_groups_function)),
            google_groups: OnceCell::new(),
            enterprise_groups_function: Cell::new(Some(enterprise_groups_function)),
            enterprise_groups: OnceCell::new(),
        }
    }

    /// The state with the default callbacks: not an enterprise, and no groups.
    pub fn with_defaults() -> Self {
        Self::new(
            Box::new(|| false),
            Box::new(BTreeSet::new),
            Box::new(BTreeSet::new),
        )
    }

    /// `CreateWithIsEnterprise`.
    pub fn create_with_is_enterprise(is_enterprise_function: IsEnterpriseFunction) -> Self {
        Self::new(
            is_enterprise_function,
            Box::new(BTreeSet::new),
            Box::new(BTreeSet::new),
        )
    }

    /// `CreateWithGoogleGroups`.
    pub fn create_with_google_groups(google_groups_function: GoogleGroupsFunction) -> Self {
        Self::new(
            Box::new(|| false),
            google_groups_function,
            Box::new(BTreeSet::new),
        )
    }

    /// `CreateWithEnterpriseGroups`.
    pub fn create_with_enterprise_groups(
        enterprise_groups_function: EnterpriseGroupsFunction,
    ) -> Self {
        Self::new(
            Box::new(|| false),
            Box::new(BTreeSet::new),
            enterprise_groups_function,
        )
    }

    /// Whether this is an enterprise client. The callback runs at most once.
    pub fn is_enterprise(&self) -> bool {
        *self
            .is_enterprise
            .get_or_init(|| match self.is_enterprise_function.take() {
                Some(function) => function(),
                None => false,
            })
    }

    /// The gaia IDs of the Google groups that one or more signed-in syncing users
    /// are members of. The callback runs at most once.
    pub fn google_groups(&self) -> BTreeSet<u64> {
        self.google_groups
            .get_or_init(|| match self.google_groups_function.take() {
                Some(function) => function(),
                None => BTreeSet::new(),
            })
            .clone()
    }

    /// The enterprise groups that the browser or one or more profiles are members
    /// of. The callback runs at most once.
    pub fn enterprise_groups(&self) -> BTreeSet<String> {
        self.enterprise_groups
            .get_or_init(|| match self.enterprise_groups_function.take() {
                Some(function) => function(),
                None => BTreeSet::new(),
            })
            .clone()
    }

    /// Evaluates all the lazy callbacks, so that this value can be read from a
    /// background sequence.
    pub fn evaluate_lazy_callbacks(&self) {
        self.is_enterprise();
        self.google_groups();
        self.enterprise_groups();
    }

    /// The platform, from `--fake-variations-platform` or else the build. The
    /// `build` argument takes the place of the C++ preprocessor branch.
    pub fn get_current_platform_for_build(
        command_line: &CommandLine,
        build: BuildPlatform,
    ) -> Study_Platform {
        let forced_platform = command_line.switch_value(FAKE_VARIATIONS_PLATFORM);
        match forced_platform {
            "android" => return Study_Platform::PLATFORM_ANDROID,
            "android_desktop" => return Study_Platform::PLATFORM_ANDROID_DESKTOP,
            "android_webview" => return Study_Platform::PLATFORM_ANDROID_WEBVIEW,
            "chromeos" => return Study_Platform::PLATFORM_CHROMEOS,
            "fuchsia" => return Study_Platform::PLATFORM_FUCHSIA,
            "ios" => return Study_Platform::PLATFORM_IOS,
            "linux" => return Study_Platform::PLATFORM_LINUX,
            "mac" => return Study_Platform::PLATFORM_MAC,
            "win" => return Study_Platform::PLATFORM_WINDOWS,
            // An empty value means no override. Any other value is invalid, and the
            // C++ logs it and falls through to the build platform.
            _ => {}
        }
        match build {
            BuildPlatform::Linux => Study_Platform::PLATFORM_LINUX,
            BuildPlatform::ChromeOs => Study_Platform::PLATFORM_CHROMEOS,
        }
    }

    /// `GetCurrentPlatform` for the Linux build.
    pub fn get_current_platform(command_line: &CommandLine) -> Study_Platform {
        Self::get_current_platform_for_build(command_line, BuildPlatform::Linux)
    }

    /// The OS version, used by the min and max OS version filters. The Linux
    /// build reads the three numbers of `OperatingSystemVersionNumbers`.
    pub fn get_os_version(sys_info: &dyn SysInfo) -> Version {
        let (major, minor, build) = sys_info.operating_system_version_numbers();
        Version::parse(&format!("{major}.{minor}.{build}"))
    }

    /// The hardware class, used by the `hardware_class` filter. The ChromeOS build
    /// reads the model name, and the Linux build gives the empty string, as in C++.
    pub fn get_hardware_class(build: BuildPlatform, sys_info: &dyn SysInfo) -> String {
        match build {
            BuildPlatform::ChromeOs => sys_info.hardware_model_name(),
            BuildPlatform::Linux => String::new(),
        }
    }

    /// The hardware manufacturer. It is empty on Linux, as in C++.
    pub fn get_hardware_manufacturer() -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    fn command_line_with_platform(value: &str) -> CommandLine {
        CommandLine::from_argv(["chrome", &format!("--{FAKE_VARIATIONS_PLATFORM}={value}")])
    }

    #[test]
    fn respects_fake_platform_switch() {
        let cases = [
            ("android", Study_Platform::PLATFORM_ANDROID),
            ("android_desktop", Study_Platform::PLATFORM_ANDROID_DESKTOP),
            ("android_webview", Study_Platform::PLATFORM_ANDROID_WEBVIEW),
            ("chromeos", Study_Platform::PLATFORM_CHROMEOS),
            ("fuchsia", Study_Platform::PLATFORM_FUCHSIA),
            ("linux", Study_Platform::PLATFORM_LINUX),
            ("ios", Study_Platform::PLATFORM_IOS),
            ("mac", Study_Platform::PLATFORM_MAC),
            ("win", Study_Platform::PLATFORM_WINDOWS),
        ];
        for (switch, expected) in cases {
            let command_line = command_line_with_platform(switch);
            assert_eq!(
                ClientFilterableState::get_current_platform(&command_line),
                expected,
                "{switch}"
            );
        }
    }

    #[test]
    fn ignore_invalid_fake_platform_switch() {
        // The Linux build falls back to the Linux platform.
        let command_line = command_line_with_platform("not_a_platform");
        assert_eq!(
            ClientFilterableState::get_current_platform(&command_line),
            Study_Platform::PLATFORM_LINUX
        );
    }

    #[test]
    fn is_enterprise() {
        // For non enterprise clients, the callback runs once.
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let client = ClientFilterableState::with_defaults();
        assert!(!client.is_enterprise());
        assert!(!client.is_enterprise());
        assert_eq!(calls.get(), 0);

        let client = ClientFilterableState::create_with_is_enterprise(Box::new(move || {
            counter.set(counter.get() + 1);
            true
        }));
        assert!(client.is_enterprise());
        assert!(client.is_enterprise());
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn google_groups() {
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let client = ClientFilterableState::create_with_google_groups(Box::new(move || {
            counter.set(counter.get() + 1);
            BTreeSet::from([1234, 5678])
        }));
        let expected = BTreeSet::from([1234, 5678]);
        assert_eq!(client.google_groups(), expected);
        assert_eq!(client.google_groups(), expected);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn enterprise_groups() {
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let client = ClientFilterableState::create_with_enterprise_groups(Box::new(move || {
            counter.set(counter.get() + 1);
            BTreeSet::from(["abcd".to_owned(), "efgh".to_owned()])
        }));
        let expected = BTreeSet::from(["abcd".to_owned(), "efgh".to_owned()]);
        assert_eq!(client.enterprise_groups(), expected);
        assert_eq!(client.enterprise_groups(), expected);
        assert_eq!(calls.get(), 1);
    }

    /// A system with fixed values for the filters.
    struct FakeSysInfo;

    impl SysInfo for FakeSysInfo {
        fn operating_system_version_numbers(&self) -> (i32, i32, i32) {
            (10, 2, 3)
        }

        fn hardware_model_name(&self) -> String {
            "model-x".to_owned()
        }
    }

    #[test]
    fn chromeos_build_falls_back_to_chromeos() {
        let invalid = command_line_with_platform("not_a_platform");
        assert_eq!(
            ClientFilterableState::get_current_platform_for_build(
                &invalid,
                BuildPlatform::ChromeOs
            ),
            Study_Platform::PLATFORM_CHROMEOS
        );
        // A valid switch wins over the build.
        let linux = command_line_with_platform("linux");
        assert_eq!(
            ClientFilterableState::get_current_platform_for_build(&linux, BuildPlatform::ChromeOs),
            Study_Platform::PLATFORM_LINUX
        );
        // Without the switch, the build decides.
        let none = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            ClientFilterableState::get_current_platform_for_build(&none, BuildPlatform::Linux),
            Study_Platform::PLATFORM_LINUX
        );
    }

    #[test]
    fn get_hardware_class_depends_on_build() {
        // ChromeOS reads the model name. Linux leaves it empty, as in C++.
        assert_eq!(
            "model-x",
            ClientFilterableState::get_hardware_class(BuildPlatform::ChromeOs, &FakeSysInfo)
        );
        assert!(
            ClientFilterableState::get_hardware_class(BuildPlatform::Linux, &FakeSysInfo)
                .is_empty()
        );
    }

    #[test]
    fn get_os_version_uses_the_three_numbers() {
        assert_eq!(
            Version::parse("10.2.3"),
            ClientFilterableState::get_os_version(&FakeSysInfo)
        );
    }

    #[test]
    fn get_hardware_manufacturer() {
        // On Linux, the fallback is the empty string.
        assert!(ClientFilterableState::get_hardware_manufacturer().is_empty());
    }
}
