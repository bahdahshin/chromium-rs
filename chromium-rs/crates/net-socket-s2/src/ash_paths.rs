// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/constants/ash_paths.{h,cc}`, for Linux and ChromeOS.
//!
//! The C++ build flags become Cargo features: `google-chrome-branding` for
//! `GOOGLE_CHROME_BRANDING`, and `chromeos-device` for `IS_CHROMEOS_DEVICE`.
//! Both are off by default, which is the Chromium build for Linux.
//!
//! `base::PathService` is in no crate. The part that this file uses is in
//! [`path_service`]: providers, overrides and `Get`. The providers and the
//! overrides are kept per thread, as the C++ keeps them per process. A caller
//! that needs `base::DIR_ASSETS` must register a provider for it, as the C++
//! base does.

use std::path::{Path, PathBuf};

/// The keys of `ash/constants/ash_paths.h`. The C++ enum counts from
/// `PATH_START`, and each name is one more than the one before it.
pub const PATH_START: i32 = 7000;
pub const FILE_DEFAULT_APP_ORDER: i32 = 7001;
pub const FILE_MACHINE_INFO: i32 = 7002;
pub const FILE_UPTIME: i32 = 7003;
pub const FILE_UPDATE_REBOOT_NEEDED_UPTIME: i32 = 7004;
pub const FILE_STARTUP_CUSTOMIZATION_MANIFEST: i32 = 7005;
pub const FILE_TPM_FIRMWARE_UPDATE_LOCATION: i32 = 7006;
pub const FILE_TPM_FIRMWARE_UPDATE_SRK_VULNERABLE_ROCA: i32 = 7007;
pub const FILE_DEVICE_REFRESH_TOKEN: i32 = 7008;
pub const DIR_USER_DATA: i32 = 7009;
pub const DIR_RESOURCES: i32 = 7010;
pub const DIR_HOMEDIR_MOUNT: i32 = 7011;
pub const DIR_DEVICE_LOCAL_ACCOUNT_EXTENSIONS: i32 = 7012;
pub const DIR_DEVICE_LOCAL_ACCOUNT_EXTERNAL_DATA: i32 = 7013;
pub const DIR_DEVICE_LOCAL_ACCOUNT_COMPONENT_POLICY: i32 = 7014;
pub const DIR_DEVICE_DISPLAY_PROFILES: i32 = 7015;
pub const DIR_DEVICE_DISPLAY_PROFILES_VPD: i32 = 7016;
pub const DIR_DEVICE_EXTENSION_LOCAL_CACHE: i32 = 7017;
pub const DIR_SIGNIN_PROFILE_COMPONENT_POLICY: i32 = 7018;
pub const DIR_SIGNIN_PROFILE_EXTENSIONS: i32 = 7019;
pub const DIR_DEVICE_POLICY_EXTERNAL_DATA: i32 = 7020;
pub const DIR_DEVICE_POLICY_SCREENSAVER_DATA: i32 = 7021;
pub const DIR_DEVICE_LOCAL_ACCOUNT_IWA_CACHE: i32 = 7022;
pub const DIR_WALLPAPERS: i32 = 7023;
pub const DIR_CUSTOM_WALLPAPERS: i32 = 7024;
pub const DIR_ARC_DEFAULT_APPS: i32 = 7025;
pub const PATH_END: i32 = 7026;

/// `base::DIR_ASSETS` of `base/base_paths.h`. Its provider is the caller's.
pub const BASE_DIR_ASSETS: i32 = 5;

/// `kDefaultAppOrderFileName`.
#[cfg(feature = "google-chrome-branding")]
const DEFAULT_APP_ORDER_FILE_NAME: &str = "/usr/share/google-chrome/default_app_order.json";
#[cfg(not(feature = "google-chrome-branding"))]
const DEFAULT_APP_ORDER_FILE_NAME: &str = "/usr/share/chromium/default_app_order.json";

/// `kArcDefaultAppsDir`. It must match the "arc" subdirectory of
/// `chrome::DIR_STANDALONE_EXTERNAL_EXTENSIONS`.
#[cfg(feature = "google-chrome-branding")]
const ARC_DEFAULT_APPS_DIR: &str = "/usr/share/google-chrome/extensions/arc";
#[cfg(not(feature = "google-chrome-branding"))]
const ARC_DEFAULT_APPS_DIR: &str = "/usr/share/chromium/extensions/arc";

/// `kCryptohomeMountRoot`, for a ChromeOS device. Other builds use
/// `kFakeCryptohomeMountRootDirname` under `DIR_USER_DATA`.
#[cfg(feature = "chromeos-device")]
const CRYPTOHOME_MOUNT_ROOT: &str = "/home/user";
#[cfg(not(feature = "chromeos-device"))]
const FAKE_CRYPTOHOME_MOUNT_ROOT_DIRNAME: &str = ".home_user";

/// The path provider of `ash`. It answers for the keys in `[PATH_START,
/// PATH_END)`, and returns `None` for a key it does not know.
fn path_provider(key: i32) -> Option<PathBuf> {
    use path_service::get;
    let path = match key {
        FILE_DEFAULT_APP_ORDER => PathBuf::from(DEFAULT_APP_ORDER_FILE_NAME),
        FILE_MACHINE_INFO => PathBuf::from("/tmp/machine-info"),
        FILE_UPTIME => PathBuf::from("/proc/uptime"),
        FILE_UPDATE_REBOOT_NEEDED_UPTIME => {
            PathBuf::from("/run/chrome/update_reboot_needed_uptime")
        }
        FILE_STARTUP_CUSTOMIZATION_MANIFEST => PathBuf::from("/opt/oem/etc/startup_manifest.json"),
        FILE_TPM_FIRMWARE_UPDATE_LOCATION => PathBuf::from("/run/tpm_firmware_update_location"),
        FILE_TPM_FIRMWARE_UPDATE_SRK_VULNERABLE_ROCA => {
            PathBuf::from("/run/tpm_firmware_update_srk_vulnerable_roca")
        }
        FILE_DEVICE_REFRESH_TOKEN => get(DIR_USER_DATA)?.join("device_refresh_token"),
        DIR_RESOURCES => get(BASE_DIR_ASSETS)?.join("resources"),
        DIR_HOMEDIR_MOUNT => {
            #[cfg(feature = "chromeos-device")]
            {
                PathBuf::from(CRYPTOHOME_MOUNT_ROOT)
            }
            #[cfg(not(feature = "chromeos-device"))]
            {
                get(DIR_USER_DATA)?.join(FAKE_CRYPTOHOME_MOUNT_ROOT_DIRNAME)
            }
        }
        DIR_DEVICE_LOCAL_ACCOUNT_EXTENSIONS => {
            PathBuf::from("/var/cache/device_local_account_extensions")
        }
        DIR_DEVICE_LOCAL_ACCOUNT_EXTERNAL_DATA => {
            PathBuf::from("/var/cache/device_local_account_external_policy_data")
        }
        DIR_DEVICE_LOCAL_ACCOUNT_COMPONENT_POLICY => {
            PathBuf::from("/var/cache/device_local_account_component_policy")
        }
        DIR_DEVICE_DISPLAY_PROFILES => PathBuf::from("/var/cache/display_profiles"),
        DIR_DEVICE_DISPLAY_PROFILES_VPD => PathBuf::from("/var/cache/display_profiles/vpd"),
        DIR_DEVICE_EXTENSION_LOCAL_CACHE => PathBuf::from("/var/cache/external_cache"),
        DIR_SIGNIN_PROFILE_COMPONENT_POLICY => {
            PathBuf::from("/var/cache/signin_profile_component_policy")
        }
        DIR_SIGNIN_PROFILE_EXTENSIONS => PathBuf::from("/var/cache/signin_profile_extensions"),
        DIR_DEVICE_POLICY_EXTERNAL_DATA => PathBuf::from("/var/cache/device_policy_external_data"),
        DIR_DEVICE_POLICY_SCREENSAVER_DATA => PathBuf::from("/var/cache/managed_screensaver"),
        DIR_DEVICE_LOCAL_ACCOUNT_IWA_CACHE => PathBuf::from("/var/cache/device_local_account_iwa"),
        DIR_WALLPAPERS => get(DIR_USER_DATA)?.join("wallpapers"),
        DIR_CUSTOM_WALLPAPERS => get(DIR_USER_DATA)?.join("custom_wallpapers"),
        DIR_ARC_DEFAULT_APPS => PathBuf::from(ARC_DEFAULT_APPS_DIR),
        _ => return None,
    };
    Some(path)
}

/// `RegisterPathProvider`: registers the provider of the keys `[PATH_START,
/// PATH_END)` with the path service of this thread.
pub fn register_path_provider() {
    path_service::register_provider(path_provider, PATH_START, PATH_END);
}

/// `RegisterStubPathOverrides`: on a desktop build, overrides the paths that
/// enrollment and cloud policy use, so that they can be tested. `stubs_dir`
/// must be an existing directory, as the C++ `MakeAbsoluteFilePath` needs.
///
/// `running_on_chromeos` is the result of `base::SysInfo::IsRunningOnChromeOS()`,
/// which the caller reads. The C++ `CHECK`s that it is false.
///
/// # Panics
///
/// Panics if `running_on_chromeos` is true, as the C++ `CHECK` does.
pub fn register_stub_path_overrides(stubs_dir: &Path, running_on_chromeos: bool) {
    assert!(
        !running_on_chromeos,
        "RegisterStubPathOverrides must not run on ChromeOS"
    );
    // An empty path is kept as the C++ does: its children are relative.
    let parent = std::fs::canonicalize(stubs_dir).unwrap_or_default();
    let is_absolute = true;
    let create = false;
    path_service::override_and_create_if_needed(
        FILE_MACHINE_INFO,
        &parent.join("stub_machine-info"),
        is_absolute,
        create,
    );
    path_service::override_path(
        DIR_DEVICE_LOCAL_ACCOUNT_EXTENSIONS,
        &parent.join("stub_device_local_account_extensions"),
    );
    path_service::override_path(
        DIR_DEVICE_LOCAL_ACCOUNT_EXTERNAL_DATA,
        &parent.join("stub_device_local_account_external_data"),
    );
    path_service::override_path(
        DIR_DEVICE_LOCAL_ACCOUNT_COMPONENT_POLICY,
        &parent.join("stub_device_local_account_component_policy"),
    );
    path_service::override_path(
        DIR_DEVICE_EXTENSION_LOCAL_CACHE,
        &parent.join("stub_device_local_extension_cache"),
    );
    path_service::override_path(
        DIR_SIGNIN_PROFILE_COMPONENT_POLICY,
        &parent.join("stub_signin_profile_component_policy"),
    );
    path_service::override_path(
        DIR_SIGNIN_PROFILE_EXTENSIONS,
        &parent.join("stub_signin_profile_extensions"),
    );
    path_service::override_path(
        DIR_DEVICE_POLICY_EXTERNAL_DATA,
        &parent.join("stub_device_policy_external_data"),
    );
    path_service::override_path(
        DIR_DEVICE_POLICY_SCREENSAVER_DATA,
        &parent.join("stub_device_policy_screensaver_data"),
    );
}

/// The part of `base::PathService` that this file uses. It is per thread.
pub mod path_service {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    /// A provider: it gives the path of `key`, or `None` if it has none.
    pub type Provider = fn(key: i32) -> Option<PathBuf>;

    thread_local! {
        /// The registered providers, with their key ranges. The newest is
        /// first, as in the C++ list.
        static PROVIDERS: RefCell<Vec<(i32, i32, Provider)>> = const { RefCell::new(Vec::new()) };
        /// The overridden paths, by key.
        static OVERRIDES: RefCell<BTreeMap<i32, PathBuf>> = const { RefCell::new(BTreeMap::new()) };
    }

    /// `PathService::RegisterProvider`: `provider` answers for the keys in
    /// `[start, end)`. It is asked before the providers registered earlier.
    pub fn register_provider(provider: Provider, start: i32, end: i32) {
        PROVIDERS.with(|providers| {
            providers.borrow_mut().insert(0, (start, end, provider));
        });
    }

    /// `PathService::Get`: the overridden path, or else the path that the
    /// newest provider for `key` gives. Returns `None` if there is none.
    pub fn get(key: i32) -> Option<PathBuf> {
        if let Some(path) = OVERRIDES.with(|overrides| overrides.borrow().get(&key).cloned()) {
            return Some(path);
        }
        // Copy the providers, so that a provider can call `get` itself.
        let providers: Vec<(i32, i32, Provider)> =
            PROVIDERS.with(|providers| providers.borrow().clone());
        providers
            .into_iter()
            .filter(|(start, end, _)| *start <= key && key < *end)
            .find_map(|(_, _, provider)| provider(key))
    }

    /// `PathService::OverrideAndCreateIfNeeded`: `key` gives `path` from now
    /// on. With `create`, the directory is made first. Without `is_absolute`,
    /// the path is made absolute. Returns false if either step fails, and
    /// then nothing is overridden.
    pub fn override_and_create_if_needed(
        key: i32,
        path: &Path,
        is_absolute: bool,
        create: bool,
    ) -> bool {
        // Create the directory before the path is made absolute, since
        // `canonicalize` needs the path to exist.
        if create && std::fs::create_dir_all(path).is_err() {
            return false;
        }
        let file_path = if is_absolute {
            path.to_path_buf()
        } else {
            match std::fs::canonicalize(path) {
                Ok(absolute) => absolute,
                Err(_) => return false,
            }
        };
        OVERRIDES.with(|overrides| {
            overrides.borrow_mut().insert(key, file_path);
        });
        true
    }

    /// `PathService::Override`: the same as `override_and_create_if_needed`
    /// with a path that may be relative, and with the directory created.
    pub fn override_path(key: i32, path: &Path) -> bool {
        override_and_create_if_needed(key, path, false, true)
    }

    /// Forgets the providers and the overrides of this thread. A test calls it
    /// first, since the tests may run on one thread, one after the other.
    #[cfg(test)]
    pub fn reset_for_tests() {
        PROVIDERS.with(|providers| providers.borrow_mut().clear());
        OVERRIDES.with(|overrides| overrides.borrow_mut().clear());
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::path_service::{self, reset_for_tests};
    use super::*;

    /// An empty directory for one test, under the system temp directory.
    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "net-socket-s2-ash-paths-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the scratch directory");
        dir
    }

    fn canonical(path: &Path) -> PathBuf {
        std::fs::canonicalize(path).expect("the path exists")
    }

    fn base_provider(key: i32) -> Option<PathBuf> {
        (key == BASE_DIR_ASSETS).then(|| PathBuf::from("/opt/assets"))
    }

    fn other_provider(key: i32) -> Option<PathBuf> {
        (key == FILE_UPTIME).then(|| PathBuf::from("/other/uptime"))
    }

    #[test]
    fn keys_count_from_path_start() {
        assert_eq!(PATH_START, 7000);
        assert_eq!(FILE_DEFAULT_APP_ORDER, PATH_START + 1);
        assert_eq!(FILE_DEVICE_REFRESH_TOKEN, 7008);
        assert_eq!(DIR_USER_DATA, 7009);
        assert_eq!(DIR_ARC_DEFAULT_APPS, 7025);
        assert_eq!(PATH_END, 7026);
        assert_eq!(BASE_DIR_ASSETS, 5);
    }

    #[test]
    fn file_keys_give_the_linux_paths() {
        reset_for_tests();
        register_path_provider();
        assert_eq!(
            path_service::get(FILE_DEFAULT_APP_ORDER),
            Some(PathBuf::from("/usr/share/chromium/default_app_order.json"))
        );
        assert_eq!(
            path_service::get(FILE_MACHINE_INFO),
            Some(PathBuf::from("/tmp/machine-info"))
        );
        assert_eq!(
            path_service::get(FILE_UPTIME),
            Some(PathBuf::from("/proc/uptime"))
        );
        assert_eq!(
            path_service::get(FILE_UPDATE_REBOOT_NEEDED_UPTIME),
            Some(PathBuf::from("/run/chrome/update_reboot_needed_uptime"))
        );
        assert_eq!(
            path_service::get(FILE_STARTUP_CUSTOMIZATION_MANIFEST),
            Some(PathBuf::from("/opt/oem/etc/startup_manifest.json"))
        );
        assert_eq!(
            path_service::get(FILE_TPM_FIRMWARE_UPDATE_LOCATION),
            Some(PathBuf::from("/run/tpm_firmware_update_location"))
        );
        assert_eq!(
            path_service::get(FILE_TPM_FIRMWARE_UPDATE_SRK_VULNERABLE_ROCA),
            Some(PathBuf::from(
                "/run/tpm_firmware_update_srk_vulnerable_roca"
            ))
        );
        assert_eq!(
            path_service::get(DIR_DEVICE_LOCAL_ACCOUNT_EXTENSIONS),
            Some(PathBuf::from("/var/cache/device_local_account_extensions"))
        );
        assert_eq!(
            path_service::get(DIR_DEVICE_LOCAL_ACCOUNT_EXTERNAL_DATA),
            Some(PathBuf::from(
                "/var/cache/device_local_account_external_policy_data"
            ))
        );
        assert_eq!(
            path_service::get(DIR_DEVICE_DISPLAY_PROFILES_VPD),
            Some(PathBuf::from("/var/cache/display_profiles/vpd"))
        );
        assert_eq!(
            path_service::get(DIR_DEVICE_POLICY_SCREENSAVER_DATA),
            Some(PathBuf::from("/var/cache/managed_screensaver"))
        );
        assert_eq!(
            path_service::get(DIR_DEVICE_LOCAL_ACCOUNT_IWA_CACHE),
            Some(PathBuf::from("/var/cache/device_local_account_iwa"))
        );
        assert_eq!(
            path_service::get(DIR_ARC_DEFAULT_APPS),
            Some(PathBuf::from("/usr/share/chromium/extensions/arc"))
        );
    }

    #[test]
    fn keys_outside_the_range_have_no_path() {
        reset_for_tests();
        register_path_provider();
        assert_eq!(path_service::get(PATH_START), None);
        assert_eq!(path_service::get(PATH_END), None);
        assert_eq!(path_service::get(0), None);
    }

    #[test]
    fn keys_under_user_data_need_user_data() {
        reset_for_tests();
        register_path_provider();
        assert_eq!(path_service::get(FILE_DEVICE_REFRESH_TOKEN), None);
        assert_eq!(path_service::get(DIR_WALLPAPERS), None);
        assert_eq!(path_service::get(DIR_HOMEDIR_MOUNT), None);

        let user_data = scratch_dir("user-data");
        assert!(path_service::override_path(DIR_USER_DATA, &user_data));
        let root = canonical(&user_data);
        assert_eq!(
            path_service::get(FILE_DEVICE_REFRESH_TOKEN),
            Some(root.join("device_refresh_token"))
        );
        assert_eq!(
            path_service::get(DIR_WALLPAPERS),
            Some(root.join("wallpapers"))
        );
        assert_eq!(
            path_service::get(DIR_CUSTOM_WALLPAPERS),
            Some(root.join("custom_wallpapers"))
        );
        assert_eq!(
            path_service::get(DIR_HOMEDIR_MOUNT),
            Some(root.join(".home_user"))
        );
        let _ = std::fs::remove_dir_all(&user_data);
    }

    #[test]
    fn resources_come_from_the_base_assets_directory() {
        reset_for_tests();
        register_path_provider();
        assert_eq!(path_service::get(DIR_RESOURCES), None);
        path_service::register_provider(base_provider, 0, 100);
        assert_eq!(
            path_service::get(DIR_RESOURCES),
            Some(PathBuf::from("/opt/assets/resources"))
        );
    }

    #[test]
    fn the_newest_provider_is_asked_first() {
        reset_for_tests();
        register_path_provider();
        assert_eq!(
            path_service::get(FILE_UPTIME),
            Some(PathBuf::from("/proc/uptime"))
        );
        path_service::register_provider(other_provider, FILE_UPTIME, FILE_UPTIME + 1);
        assert_eq!(
            path_service::get(FILE_UPTIME),
            Some(PathBuf::from("/other/uptime"))
        );
    }

    #[test]
    fn an_override_wins_over_the_provider() {
        reset_for_tests();
        register_path_provider();
        let dir = scratch_dir("override");
        assert!(path_service::override_path(FILE_UPTIME, &dir));
        assert_eq!(path_service::get(FILE_UPTIME), Some(canonical(&dir)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_override_keeps_the_provider_path() {
        reset_for_tests();
        register_path_provider();
        let dir = scratch_dir("failed-override");
        let file = dir.join("a-file");
        std::fs::write(&file, b"x").expect("write the file");
        // A directory cannot be created below a file.
        assert!(!path_service::override_path(
            DIR_DEVICE_EXTENSION_LOCAL_CACHE,
            &file.join("cache")
        ));
        assert_eq!(
            path_service::get(DIR_DEVICE_EXTENSION_LOCAL_CACHE),
            Some(PathBuf::from("/var/cache/external_cache"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stub_overrides_point_into_the_stubs_directory() {
        reset_for_tests();
        register_path_provider();
        let stubs = scratch_dir("stubs");
        register_stub_path_overrides(&stubs, false);
        let parent = canonical(&stubs);

        assert_eq!(
            path_service::get(FILE_MACHINE_INFO),
            Some(parent.join("stub_machine-info"))
        );
        // The machine info file is not created, but the directories are.
        assert!(!parent.join("stub_machine-info").exists());
        assert_eq!(
            path_service::get(DIR_DEVICE_LOCAL_ACCOUNT_EXTENSIONS),
            Some(parent.join("stub_device_local_account_extensions"))
        );
        assert!(parent.join("stub_device_local_account_extensions").is_dir());
        assert_eq!(
            path_service::get(DIR_DEVICE_POLICY_SCREENSAVER_DATA),
            Some(parent.join("stub_device_policy_screensaver_data"))
        );
        assert!(parent.join("stub_device_policy_screensaver_data").is_dir());
        assert_eq!(
            path_service::get(DIR_DEVICE_EXTENSION_LOCAL_CACHE),
            Some(parent.join("stub_device_local_extension_cache"))
        );
        let _ = std::fs::remove_dir_all(&stubs);
    }

    #[test]
    #[should_panic(expected = "must not run on ChromeOS")]
    fn stub_overrides_are_refused_on_chromeos() {
        reset_for_tests();
        register_stub_path_overrides(Path::new("/tmp"), true);
    }
}
