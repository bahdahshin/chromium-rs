// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/setup/modify_params.h`.
//!
//! `InstallerState`, `InstallationState` and `base::Version` are not in any
//! crate yet, so they are type parameters here. `base::FilePath` is
//! `std::path::Path`.

use std::path::Path;

/// `installer::ModifyParams`: the references that a modify step needs. The
/// C++ `raw_ref` members become borrows that live as long as `'a`.
pub struct ModifyParams<'a, InstallerState, InstallationState, Version> {
    /// `installer_state`.
    pub installer_state: &'a mut InstallerState,
    /// `installation_state`.
    pub installation_state: &'a mut InstallationState,
    /// `setup_path`: the path to the executable (setup.exe).
    pub setup_path: &'a Path,
    /// `current_version`: the installed version, if valid. Otherwise no
    /// version is installed.
    pub current_version: &'a Version,
}

impl<'a, InstallerState, InstallationState, Version>
    ModifyParams<'a, InstallerState, InstallationState, Version>
{
    /// `ModifyParams::ModifyParams(installer_state, installation_state,
    /// setup_path, current_version)`.
    pub fn new(
        installer_state: &'a mut InstallerState,
        installation_state: &'a mut InstallationState,
        setup_path: &'a Path,
        current_version: &'a Version,
    ) -> Self {
        Self {
            installer_state,
            installation_state,
            setup_path,
            current_version,
        }
    }
}
