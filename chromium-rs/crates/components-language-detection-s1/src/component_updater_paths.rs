// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/component_updater/component_updater_paths.{h,cc}`.
//!
//! The C++ keeps the two root keys in globals, and registers a path provider
//! with the global `base::PathService`. Here [`register_path_provider`] returns
//! a [`PathProvider`] that holds the keys, and the caller asks it for a path
//! with the [`PathService`] that it has. Nothing is global, so each caller has
//! its own keys.

use std::path::PathBuf;

use components_metrics_s3::drive_metrics_provider::{PathKey, PathService};

/// `component_updater::PATH_START`: the first key of this provider.
pub const PATH_START: PathKey = 10000;
/// `DIR_COMPONENT_PREINSTALLED`: directory that contains component
/// implementations installed by the Chrome installer or package manager.
pub const DIR_COMPONENT_PREINSTALLED: PathKey = PATH_START;
/// `DIR_COMPONENT_USER`: directory that contains user-wide
/// (component-updater-installer) component implementations.
pub const DIR_COMPONENT_USER: PathKey = 10001;
/// `DIR_COMPONENT_CLD2`: the Compact Language Detector. It lives in the user
/// directory only, and points to the base installation directory of the
/// component.
pub const DIR_COMPONENT_CLD2: PathKey = 10002;
/// `DIR_RECOVERY_BASE`: the Recovery. It lives in the user directory only.
pub const DIR_RECOVERY_BASE: PathKey = 10003;
/// `DIR_SWIFT_SHADER`: the SwiftShader. It lives in the user directory only.
pub const DIR_SWIFT_SHADER: PathKey = 10004;
/// `PATH_END`: the last key of this provider. It is in range, as in the C++,
/// but it has no path.
pub const PATH_END: PathKey = 10005;

/// `component_updater::PathProvider` after [`register_path_provider`]: answers
/// the keys `PATH_START` to `PATH_END` with the roots that were registered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathProvider {
    preinstalled_root_key: PathKey,
    user_root_key: PathKey,
}

impl PathProvider {
    /// `PathProvider(key, result)`: the path for `key`, or `None` when the
    /// key is not one of this provider's, or has no path.
    ///
    /// The roots are looked up with `path_service`. A root that is not set
    /// gives `None`.
    pub fn path(&self, key: PathKey, path_service: &dyn PathService) -> Option<PathBuf> {
        // Early exit here to prevent a potential infinite loop when we retrieve
        // the path for the root keys.
        if !(PATH_START..=PATH_END).contains(&key) {
            return None;
        }

        match key {
            DIR_COMPONENT_PREINSTALLED => return path_service.get(self.preinstalled_root_key),
            DIR_COMPONENT_USER => return path_service.get(self.user_root_key),
            _ => {}
        }

        let mut cur = path_service.get(self.user_root_key)?;
        let name = match key {
            DIR_COMPONENT_CLD2 => "CLD",
            DIR_RECOVERY_BASE => "recovery",
            DIR_SWIFT_SHADER => "SwiftShader",
            _ => return None,
        };
        cur.push(name);
        Some(cur)
    }
}

/// `component_updater::RegisterPathProvider`: sets the root keys for the path
/// keys above. `components_preinstalled_root_key` is the key of the directory
/// where bundled components are already installed system-wide, and
/// `components_user_root_key` is the key of the directory where the component
/// updater installs new versions.
///
/// # Panics
///
/// Panics if a root key is not positive, or if it is one of the keys of this
/// provider. The C++ checks these with `CHECK`.
pub fn register_path_provider(
    components_preinstalled_root_key: PathKey,
    components_user_root_key: PathKey,
) -> PathProvider {
    assert!(components_preinstalled_root_key > 0);
    assert!(components_user_root_key > 0);
    assert!(!(PATH_START..=PATH_END).contains(&components_preinstalled_root_key));
    assert!(!(PATH_START..=PATH_END).contains(&components_user_root_key));
    PathProvider {
        preinstalled_root_key: components_preinstalled_root_key,
        user_root_key: components_user_root_key,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// A path service with a fixed set of keys.
    struct FakePathService {
        paths: BTreeMap<PathKey, PathBuf>,
    }

    impl PathService for FakePathService {
        fn get(&self, key: PathKey) -> Option<PathBuf> {
            self.paths.get(&key).cloned()
        }
    }

    const PREINSTALLED_KEY: PathKey = 1000;
    const USER_KEY: PathKey = 1001;

    fn service() -> FakePathService {
        FakePathService {
            paths: BTreeMap::from([
                (
                    PREINSTALLED_KEY,
                    PathBuf::from("/usr/share/chrome-components"),
                ),
                (USER_KEY, PathBuf::from("/home/user/.config/components")),
            ]),
        }
    }

    fn provider() -> PathProvider {
        register_path_provider(PREINSTALLED_KEY, USER_KEY)
    }

    #[test]
    fn key_values_follow_the_enum() {
        assert_eq!(10000, DIR_COMPONENT_PREINSTALLED);
        assert_eq!(10001, DIR_COMPONENT_USER);
        assert_eq!(10002, DIR_COMPONENT_CLD2);
        assert_eq!(10003, DIR_RECOVERY_BASE);
        assert_eq!(10004, DIR_SWIFT_SHADER);
        assert_eq!(10005, PATH_END);
    }

    #[test]
    fn preinstalled_and_user_directories_are_the_roots() {
        let services = service();
        assert_eq!(
            Some(PathBuf::from("/usr/share/chrome-components")),
            provider().path(DIR_COMPONENT_PREINSTALLED, &services)
        );
        assert_eq!(
            Some(PathBuf::from("/home/user/.config/components")),
            provider().path(DIR_COMPONENT_USER, &services)
        );
    }

    #[test]
    fn component_directories_are_under_the_user_directory() {
        let services = service();
        assert_eq!(
            Some(PathBuf::from("/home/user/.config/components/CLD")),
            provider().path(DIR_COMPONENT_CLD2, &services)
        );
        assert_eq!(
            Some(PathBuf::from("/home/user/.config/components/recovery")),
            provider().path(DIR_RECOVERY_BASE, &services)
        );
        assert_eq!(
            Some(PathBuf::from("/home/user/.config/components/SwiftShader")),
            provider().path(DIR_SWIFT_SHADER, &services)
        );
    }

    #[test]
    fn keys_outside_the_range_and_path_end_have_no_path() {
        let services = service();
        assert_eq!(None, provider().path(PATH_START - 1, &services));
        assert_eq!(None, provider().path(PATH_END + 1, &services));
        assert_eq!(None, provider().path(PATH_END, &services));
        assert_eq!(None, provider().path(0, &services));
    }

    #[test]
    fn a_missing_root_gives_no_path() {
        let services = FakePathService {
            paths: BTreeMap::from([(PREINSTALLED_KEY, PathBuf::from("/usr/share"))]),
        };
        assert_eq!(None, provider().path(DIR_COMPONENT_USER, &services));
        assert_eq!(None, provider().path(DIR_COMPONENT_CLD2, &services));
        assert_eq!(
            Some(PathBuf::from("/usr/share")),
            provider().path(DIR_COMPONENT_PREINSTALLED, &services)
        );
    }

    #[test]
    #[should_panic]
    fn root_key_must_be_positive() {
        let _ = register_path_provider(0, USER_KEY);
    }

    #[test]
    #[should_panic]
    fn user_root_key_must_be_positive() {
        let _ = register_path_provider(PREINSTALLED_KEY, -1);
    }

    #[test]
    #[should_panic]
    fn root_key_must_be_outside_the_range() {
        let _ = register_path_provider(DIR_SWIFT_SHADER, USER_KEY);
    }
}
