// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/component_updater/ash/component_manager_ash.{h,cc}`.
//!
//! `ComponentManagerAsh` is the interface that registers and installs a
//! component. The C++ class has no data of its own, and its subclasses are
//! supplied by the caller, so here it is a trait. The C++ reference counting
//! is the `Arc` of the caller. The thread rules of the C++ are documented on
//! the trait.

use std::path::{Path, PathBuf};

use components_update_client_s1::version::Version;

/// `component_updater::CompatibleComponentInfo`: the path and version of a
/// compatible component.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CompatibleComponentInfo {
    pub path: PathBuf,
    pub version: Option<Version>,
}

impl CompatibleComponentInfo {
    /// `CompatibleComponentInfo(path_in, version_in)`.
    pub fn new(path: PathBuf, version: Option<Version>) -> Self {
        Self { path, version }
    }
}

/// `ComponentManagerAsh::Error`: the result of a component operation. The
/// values are tied to the UMA enum `ComponentUpdater.InstallResult`, so they
/// are not renumbered, and new ones are added at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Error {
    /// No error. Used as a "success code".
    NoError = 0,
    /// Component requested does not exist.
    UnknownComponent = 1,
    /// update_client fails to install component.
    InstallFailure = 2,
    /// Component can not be mounted.
    MountFailure = 3,
    /// Compatibility check failed.
    CompatibilityCheckFailed = 4,
    /// A component installation was not found - reported for load requests
    /// with the `Skip` update policy.
    NotFound = 5,
    /// Component update in progress.
    UpdateInProgress = 6,
}

impl Error {
    /// `Error::kMaxValue`: the last value.
    pub const MAX_VALUE: Error = Error::UpdateInProgress;
}

/// `ComponentManagerAsh::MountPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountPolicy {
    /// Mount the component if installed.
    Mount,
    /// Skip the mount operation.
    DontMount,
}

/// `ComponentManagerAsh::UpdatePolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePolicy {
    /// Force component update. The component will not be available until the
    /// Omaha update check is complete.
    Force,
    /// Do not update if a compatible component is installed. The compatible
    /// component will load now and any updates will download in the background.
    DontForce,
    /// Do not run updater, even if a compatible component is not installed at
    /// the moment.
    Skip,
}

/// `ComponentManagerAsh::LoadCallback`. It gets the load result in the error,
/// and the mounted path, or an empty path when nothing is mounted.
pub type LoadCallback = Box<dyn FnOnce(Error, &Path) + Send>;

/// The callback of `ComponentManagerAsh::GetVersion`. An invalid version is
/// passed when an error occurs.
pub type VersionCallback = Box<dyn FnOnce(&Version) + Send>;

/// `component_updater::ComponentManagerAsh`: installs a component and keeps it
/// up-to-date.
///
/// The C++ class says that only `IsRegisteredMayBlock` may be called from a
/// thread that allows disk IO, and that all other methods are for the main
/// thread. The implementations here must be usable from several threads, so
/// the trait requires `Send + Sync`.
pub trait ComponentManagerAsh: Send + Sync {
    /// Installs a component and keeps it up-to-date. `load_callback` is run on
    /// the calling thread.
    fn load(
        &self,
        name: &str,
        mount_policy: MountPolicy,
        update_policy: UpdatePolicy,
        load_callback: LoadCallback,
    );

    /// Stops updating and removes a component. Returns true if the component
    /// was successfully unloaded, or false if it could not be unloaded or was
    /// not loaded.
    fn unload(&self, name: &str) -> bool;

    /// Gets the version of a component. `version_callback` runs on the calling
    /// thread.
    fn get_version(&self, name: &str, version_callback: VersionCallback);

    /// Saves the information related to a compatible component.
    fn register_compatible_path(&self, name: &str, info: CompatibleComponentInfo);

    /// Removes the name and install path entry of a component.
    fn unregister_compatible_path(&self, name: &str);

    /// Returns the installed path of a compatible component. Returns an empty
    /// path if the component isn't compatible.
    fn get_compatible_path(&self, name: &str) -> PathBuf;

    /// Returns true if any previously registered version of a component
    /// exists, even if it is incompatible. Must only be called on a thread
    /// that allows disk IO.
    fn is_registered_may_block(&self, name: &str) -> bool;

    /// Registers all installed components.
    fn register_installed(&self);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn error_values_match_the_uma_enum() {
        assert_eq!(0, Error::NoError as i32);
        assert_eq!(1, Error::UnknownComponent as i32);
        assert_eq!(2, Error::InstallFailure as i32);
        assert_eq!(3, Error::MountFailure as i32);
        assert_eq!(4, Error::CompatibilityCheckFailed as i32);
        assert_eq!(5, Error::NotFound as i32);
        assert_eq!(6, Error::UpdateInProgress as i32);
        assert_eq!(Error::UpdateInProgress, Error::MAX_VALUE);
    }

    #[test]
    fn compatible_component_info_default_is_empty() {
        let info = CompatibleComponentInfo::default();
        assert_eq!(PathBuf::new(), info.path);
        assert_eq!(None, info.version);
    }

    #[test]
    fn compatible_component_info_keeps_path_and_version() {
        let version = Version::parse("1.2.3");
        let info = CompatibleComponentInfo::new(PathBuf::from("/opt/cld"), Some(version.clone()));
        assert_eq!(PathBuf::from("/opt/cld"), info.path);
        assert_eq!(Some(version), info.version);
    }

    /// A manager that records the registered paths, in place of the installer.
    #[derive(Default)]
    struct FakeManager {
        paths: Mutex<BTreeMap<String, PathBuf>>,
    }

    impl ComponentManagerAsh for FakeManager {
        fn load(
            &self,
            name: &str,
            mount: MountPolicy,
            _update: UpdatePolicy,
            load_callback: LoadCallback,
        ) {
            let path = match mount {
                MountPolicy::Mount => self.get_compatible_path(name),
                MountPolicy::DontMount => PathBuf::new(),
            };
            let error = if path.as_os_str().is_empty() {
                Error::NotFound
            } else {
                Error::NoError
            };
            load_callback(error, &path);
        }

        fn unload(&self, name: &str) -> bool {
            self.unregister_compatible_path(name);
            true
        }

        fn get_version(&self, _name: &str, version_callback: VersionCallback) {
            version_callback(&Version::default());
        }

        fn register_compatible_path(&self, name: &str, info: CompatibleComponentInfo) {
            self.paths
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(name.to_owned(), info.path);
        }

        fn unregister_compatible_path(&self, name: &str) {
            self.paths
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(name);
        }

        fn get_compatible_path(&self, name: &str) -> PathBuf {
            self.paths
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(name)
                .cloned()
                .unwrap_or_default()
        }

        fn is_registered_may_block(&self, name: &str) -> bool {
            !self.get_compatible_path(name).as_os_str().is_empty()
        }

        fn register_installed(&self) {}
    }

    #[test]
    fn trait_can_be_used_as_an_object() {
        let manager: Box<dyn ComponentManagerAsh> = Box::new(FakeManager::default());
        assert_eq!(PathBuf::new(), manager.get_compatible_path("cld"));
        manager.register_compatible_path(
            "cld",
            CompatibleComponentInfo::new(PathBuf::from("/x"), None),
        );
        assert_eq!(PathBuf::from("/x"), manager.get_compatible_path("cld"));
        assert!(manager.is_registered_may_block("cld"));
        assert!(manager.unload("cld"));
        assert!(!manager.is_registered_may_block("cld"));
    }
}
