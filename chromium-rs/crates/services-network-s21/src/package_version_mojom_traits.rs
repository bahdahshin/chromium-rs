// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/package_version_mojom_traits.h`:
//! `StructTraits<webnn::mojom::PackageVersionDataView, webnn::PackageVersion>`.
//!
//! The generated `PackageVersionDataView` (of `ep_package_info.mojom`) is not
//! in `chromium-mojom`, so the data view is the trait [`PackageVersionDataView`]
//! here, and the caller implements it for the wire type.

use services_webnn_s1::package_version::PackageVersion;

/// The accessors of `webnn::mojom::PackageVersionDataView`.
pub trait PackageVersionDataView {
    fn major(&self) -> u16;
    fn minor(&self) -> u16;
    fn build(&self) -> u16;
    fn revision(&self) -> u16;
}

/// `StructTraits::major`.
pub fn major(version: &PackageVersion) -> u16 {
    version.major
}

/// `StructTraits::minor`.
pub fn minor(version: &PackageVersion) -> u16 {
    version.minor
}

/// `StructTraits::build`.
pub fn build(version: &PackageVersion) -> u16 {
    version.build
}

/// `StructTraits::revision`.
pub fn revision(version: &PackageVersion) -> u16 {
    version.revision
}

/// `StructTraits::Read`. Every field is read, and the read always succeeds.
pub fn read(data: &dyn PackageVersionDataView) -> PackageVersion {
    PackageVersion {
        major: data.major(),
        minor: data.minor(),
        build: data.build(),
        revision: data.revision(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Wire {
        major: u16,
        minor: u16,
        build: u16,
        revision: u16,
    }

    impl PackageVersionDataView for Wire {
        fn major(&self) -> u16 {
            self.major
        }
        fn minor(&self) -> u16 {
            self.minor
        }
        fn build(&self) -> u16 {
            self.build
        }
        fn revision(&self) -> u16 {
            self.revision
        }
    }

    #[test]
    fn reads_every_field() {
        let wire = Wire {
            major: 1,
            minor: 2,
            build: 65535,
            revision: 4,
        };
        let version = read(&wire);
        assert_eq!(major(&version), 1);
        assert_eq!(minor(&version), 2);
        assert_eq!(build(&version), 65535);
        assert_eq!(revision(&version), 4);
    }
}
