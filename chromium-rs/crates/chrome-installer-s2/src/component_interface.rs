// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/setup/component_interface.h`.
//!
//! `ComponentInterface` is a pure interface with three virtual methods. It is a
//! trait here. The C++ `InstallerState` class is not in any crate, so the trait
//! takes it as an associated type. `base::FilePath` is `PathBuf`, and
//! `base::DictValue` is `chromium_base::value::Dict`.

use std::path::{Path, PathBuf};

use chromium_base::value::Dict;
use services_webnn_s1::util_constants::InstallStatus;

/// A component supported by the installer. Encapsulates the validation of its
/// manifest, the choice of its destination root, and the setup of that root.
pub trait ComponentInterface {
    /// `installer::InstallerState`, which the caller supplies.
    type InstallerState;

    /// `ReadManifest`: reads and validates the component-specific manifest
    /// contents (for example the expected name and other required fields),
    /// keeping the values that later operations need. Returns false if the
    /// manifest is invalid. It must be called before any other method.
    fn read_manifest(&mut self, manifest: &Dict) -> bool;

    /// `DetermineDestinationRoot`: the destination root directory of this
    /// component. If it cannot be determined, or its prerequisites are not met,
    /// returns the status with which installation is to fail.
    fn determine_destination_root(
        &mut self,
        installer_state: &Self::InstallerState,
        crx_id: &str,
    ) -> Result<PathBuf, InstallStatus>;

    /// `InitializeDestinationRoot`: the component-specific setup of the
    /// destination root directory. Returns true on success, or if no setup is
    /// needed.
    fn initialize_destination_root(
        &mut self,
        installer_state: &Self::InstallerState,
        destination_root: &Path,
    ) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A component that accepts a manifest with a `name` string.
    #[derive(Default)]
    struct TestComponent {
        name: Option<String>,
    }

    impl ComponentInterface for TestComponent {
        type InstallerState = ();

        fn read_manifest(&mut self, manifest: &Dict) -> bool {
            match manifest.get("name") {
                Some(chromium_base::value::Value::String(name)) => {
                    self.name = Some(name.clone());
                    true
                }
                _ => false,
            }
        }

        fn determine_destination_root(
            &mut self,
            _installer_state: &(),
            _crx_id: &str,
        ) -> Result<PathBuf, InstallStatus> {
            match &self.name {
                Some(name) => Ok(PathBuf::from(name)),
                None => Err(services_webnn_s1::util_constants::INSTALL_REPAIRED),
            }
        }

        fn initialize_destination_root(&mut self, _installer_state: &(), _root: &Path) -> bool {
            true
        }
    }

    #[test]
    fn read_manifest_and_root() {
        let mut component = TestComponent::default();
        let mut manifest = Dict::new();
        manifest.insert(
            "name".to_string(),
            chromium_base::value::Value::String("component".to_string()),
        );
        assert!(component.read_manifest(&manifest));
        assert_eq!(
            Ok(PathBuf::from("component")),
            component.determine_destination_root(&(), "crx")
        );
        assert!(component.initialize_destination_root(&(), Path::new("component")));
    }

    #[test]
    fn invalid_manifest_is_rejected() {
        let mut component = TestComponent::default();
        assert!(!component.read_manifest(&Dict::new()));
        assert_eq!(
            Err(services_webnn_s1::util_constants::INSTALL_REPAIRED),
            component.determine_destination_root(&(), "crx")
        );
    }
}
