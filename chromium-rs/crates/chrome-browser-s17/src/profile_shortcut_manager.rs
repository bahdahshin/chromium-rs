// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Creates and removes the desktop shortcuts of the profiles
//! (`ProfileShortcutManager`). This is the interface, the default of
//! `CanCreateProfileShortcut`, and the Linux statics of the header
//! (`DisableForUnitTests`, `IsFeatureEnabled` and `Create`).

use std::cell::Cell;
use std::path::{Path, PathBuf};

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};

/// `features::kLinuxPerProfileAppId`, disabled by default.
pub const LINUX_PER_PROFILE_APP_ID: Feature = Feature {
    name: "LinuxPerProfileAppId",
    enabled_by_default: false,
};

/// The environment variable that marks a sandboxed package
/// (`IsRunningInSandboxedPackage`).
pub const WEB_APP_DESKTOP_ID_PREFIX_VAR: &str = "CHROME_WEB_APP_DESKTOP_ID_PREFIX";

thread_local! {
    /// `g_disabled_for_unit_tests` of the Linux implementation. It is kept per
    /// thread, since the tests run on several threads.
    static DISABLED_FOR_UNIT_TESTS: Cell<bool> = const { Cell::new(false) };
}

/// `ProfileShortcutManager::DisableForUnitTests`: the shortcuts are disabled
/// for the rest of this thread.
pub fn disable_for_unit_tests() {
    DISABLED_FOR_UNIT_TESTS.with(|disabled| disabled.set(true));
}

/// The environment variables that `IsFeatureEnabled` reads.
pub trait EnvironmentVariables {
    /// `base::Environment::HasVar`.
    fn has_var(&self, name: &str) -> bool;
}

/// `ProfileShortcutManager::IsFeatureEnabled` on Linux. The sandbox state
/// (`base::nix::GetAppSandbox() != kNone`) and `IsUsingDefaultDataDirectory()`
/// are given by the caller. `None` from the data directory check is `false`,
/// as `value_or(false)` gives.
pub fn is_feature_enabled(
    features: &FeatureList,
    env: &dyn EnvironmentVariables,
    app_sandboxed: bool,
    using_default_data_directory: Option<bool>,
) -> bool {
    if DISABLED_FOR_UNIT_TESTS.with(Cell::get) || !features.is_enabled(&LINUX_PER_PROFILE_APP_ID) {
        return false;
    }
    // IsRunningInSandboxedPackage: the sandbox, or the variable of a web app.
    if app_sandboxed || env.has_var(WEB_APP_DESKTOP_ID_PREFIX_VAR) {
        return false;
    }
    // Per-profile desktop entry IDs only exist in the default data directory.
    using_default_data_directory.unwrap_or(false)
}

/// `ProfileShortcutManager::Create` on Linux: the manager comes from
/// `create_linux`, the platform constructor, which is in
/// `profile_shortcut_manager_linux.cc` and is not in this crate. `manager` is
/// passed on as the C++ passes its `ProfileManager*`.
pub fn create<M>(
    manager: M,
    create_linux: impl FnOnce(M) -> Box<dyn ProfileShortcutManager>,
) -> Box<dyn ProfileShortcutManager> {
    create_linux(manager)
}

/// The interface of the shortcut manager. Each method takes the path of the
/// profile.
pub trait ProfileShortcutManager {
    /// Creates a profile icon for the profile at `profile_path`.
    fn create_or_update_profile_icon(&mut self, profile_path: &Path);

    /// Creates a profile shortcut for the profile at `profile_path`, and
    /// updates the original profile shortcut when it is the second profile
    /// created.
    fn create_profile_shortcut(&mut self, profile_path: &Path);

    /// Removes the desktop profile shortcuts of the profile at `profile_path`.
    fn remove_profile_shortcuts(&mut self, profile_path: &Path);

    /// Checks whether the profile at `profile_path` has shortcuts, and invokes
    /// `callback` with the result some time later. Non-profile specific
    /// shortcuts are not considered.
    fn has_profile_shortcuts(&mut self, profile_path: &Path, callback: Box<dyn FnOnce(bool)>);

    /// Populates the command line, the name and the icon path that a shortcut
    /// for `profile_path` uses. The profile must be registered in the profile
    /// attributes storage.
    fn get_shortcut_properties(
        &self,
        profile_path: &Path,
        command_line: &mut CommandLine,
        name: &mut String,
        icon_path: &mut PathBuf,
    );

    /// Returns whether a profile shortcut can be created for the profile at
    /// `profile_path`. When false, the shortcut setting is not shown for it.
    fn can_create_profile_shortcut(&self, _profile_path: &Path) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DefaultOnly;

    impl ProfileShortcutManager for DefaultOnly {
        fn create_or_update_profile_icon(&mut self, _profile_path: &Path) {}
        fn create_profile_shortcut(&mut self, _profile_path: &Path) {}
        fn remove_profile_shortcuts(&mut self, _profile_path: &Path) {}
        fn has_profile_shortcuts(&mut self, _profile_path: &Path, callback: Box<dyn FnOnce(bool)>) {
            callback(false);
        }
        fn get_shortcut_properties(
            &self,
            _profile_path: &Path,
            _command_line: &mut CommandLine,
            _name: &mut String,
            _icon_path: &mut PathBuf,
        ) {
        }
    }

    #[test]
    fn every_profile_can_have_a_shortcut_by_default() {
        assert!(DefaultOnly.can_create_profile_shortcut(Path::new("/profile")));
    }

    struct FakeEnv {
        var: Option<&'static str>,
    }

    impl EnvironmentVariables for FakeEnv {
        fn has_var(&self, name: &str) -> bool {
            self.var == Some(name)
        }
    }

    fn no_vars() -> FakeEnv {
        FakeEnv { var: None }
    }

    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&LINUX_PER_PROFILE_APP_ID, true);
        features
    }

    #[test]
    fn feature_is_disabled_by_default() {
        assert!(!FeatureList::default().is_enabled(&LINUX_PER_PROFILE_APP_ID));
        assert!(!is_feature_enabled(
            &FeatureList::default(),
            &no_vars(),
            false,
            Some(true)
        ));
    }

    #[test]
    fn enabled_in_the_default_data_directory() {
        assert!(is_feature_enabled(
            &enabled_features(),
            &no_vars(),
            false,
            Some(true)
        ));
    }

    #[test]
    fn other_data_directories_and_unknown_ones_are_refused() {
        assert!(!is_feature_enabled(
            &enabled_features(),
            &no_vars(),
            false,
            Some(false)
        ));
        assert!(!is_feature_enabled(
            &enabled_features(),
            &no_vars(),
            false,
            None
        ));
    }

    #[test]
    fn sandboxed_packages_are_refused() {
        assert!(!is_feature_enabled(
            &enabled_features(),
            &no_vars(),
            true,
            Some(true)
        ));
        let web_app = FakeEnv {
            var: Some(WEB_APP_DESKTOP_ID_PREFIX_VAR),
        };
        assert!(!is_feature_enabled(
            &enabled_features(),
            &web_app,
            false,
            Some(true)
        ));
    }

    #[test]
    fn disable_for_unit_tests_turns_the_feature_off_on_this_thread() {
        // The flag is per thread: the test runs on its own thread, and the
        // thread before it is not affected.
        std::thread::spawn(|| {
            assert!(is_feature_enabled(
                &enabled_features(),
                &no_vars(),
                false,
                Some(true)
            ));
            disable_for_unit_tests();
            assert!(!is_feature_enabled(
                &enabled_features(),
                &no_vars(),
                false,
                Some(true)
            ));
        })
        .join()
        .expect("the thread finished");
        assert!(is_feature_enabled(
            &enabled_features(),
            &no_vars(),
            false,
            Some(true)
        ));
    }

    #[test]
    fn create_uses_the_platform_constructor_with_the_manager() {
        let seen = Cell::new(0_u32);
        let manager = create(7_u32, |m| {
            seen.set(m);
            Box::new(DefaultOnly)
        });
        assert_eq!(seen.get(), 7);
        assert!(manager.can_create_profile_shortcut(Path::new("/profile")));
    }
}
