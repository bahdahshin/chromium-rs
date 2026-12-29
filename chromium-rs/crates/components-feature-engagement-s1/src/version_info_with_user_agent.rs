// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! User-Agent product strings, from
//! `components/version_info/version_info_with_user_agent.cc`.
//!
//! The C++ reads the version from `base/version_info`, which is not ported. The
//! caller supplies it through [`BaseVersionInfo`].

/// The version calls of `base/version_info/version_info.h` that these functions
/// need.
pub trait BaseVersionInfo {
    /// `version_info::GetVersionNumber()`, for example `"120.0.6099.1"`.
    fn version_number(&self) -> String;
    /// `version_info::GetMajorVersionNumber()`, for example `"120"`.
    fn major_version_number(&self) -> String;
}

/// `GetProductNameAndVersionForReducedUserAgent()`: `Chrome/<major>.0.0.0`.
pub fn get_product_name_and_version_for_reduced_user_agent<V: BaseVersionInfo + ?Sized>(
    version: &V,
) -> String {
    format!("Chrome/{}.0.0.0", version.major_version_number())
}

/// `GetProductNameAndVersionForUserAgent()`: `Chrome/<version>`.
pub fn get_product_name_and_version_for_user_agent<V: BaseVersionInfo + ?Sized>(
    version: &V,
) -> String {
    format!("Chrome/{}", version.version_number())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedVersion;

    impl BaseVersionInfo for FixedVersion {
        fn version_number(&self) -> String {
            "120.0.6099.1".to_owned()
        }
        fn major_version_number(&self) -> String {
            "120".to_owned()
        }
    }

    #[test]
    fn reduced_user_agent_uses_major_version() {
        assert_eq!(
            "Chrome/120.0.0.0",
            get_product_name_and_version_for_reduced_user_agent(&FixedVersion)
        );
    }

    #[test]
    fn user_agent_uses_full_version() {
        assert_eq!(
            "Chrome/120.0.6099.1",
            get_product_name_and_version_for_user_agent(&FixedVersion)
        );
    }
}
