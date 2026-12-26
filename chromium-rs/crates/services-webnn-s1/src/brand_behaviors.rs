// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/installer/setup/brand_behaviors.h`. The three functions are
//! implemented in brand-specific files outside this slice, so they are a trait
//! that the brand supplies. The file path is a `std::path::Path`, and the
//! version type is an associated type.

use std::path::Path;

/// The brand-specific installer functions of `chrome/installer/setup`.
pub trait BrandBehaviors {
    /// `base::Version`, the version type of the caller.
    type Version;

    /// `installer::UpdateInstallStatus()`.
    fn update_install_status(&mut self);

    /// `installer::GetDistributionData()`. The C++ `std::wstring` is returned
    /// as a `String`.
    fn get_distribution_data(&self) -> String;

    /// `installer::DoPostUninstallOperations(version, local_data_path,
    /// distribution_data)`.
    fn do_post_uninstall_operations(
        &mut self,
        version: &Self::Version,
        local_data_path: &Path,
        distribution_data: &str,
    );
}
