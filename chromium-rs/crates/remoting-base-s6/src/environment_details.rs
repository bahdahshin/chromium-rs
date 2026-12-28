// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/environment_details.h` and `.cc`.
//!
//! The C++ `GetBuildVersion()` returns `STRINGIZE(VERSION)`, a macro defined
//! by the build. `remoting/base/version.h` is generated and is not in the
//! source tree, so the caller passes the version in. `GetOperatingSystemVersion()`
//! calls `base::GetLinuxDistro()` (`base/linux_util.cc`, which no crate
//! ports), so the caller passes its result in as `linux_distro`.

/// `GetBuildVersion()`: the build's version string. The C++ value is the
/// macro `VERSION`, so the caller supplies it.
pub fn get_build_version(version: &str) -> String {
    version.to_string()
}

/// `GetOperatingSystemName()`: "ChromeOS" on ChromeOS, "Linux" otherwise. The
/// C++ picks the branch with the build flags; the caller says which one applies.
pub fn get_operating_system_name(is_chromeos: bool) -> String {
    if is_chromeos {
        "ChromeOS".to_string()
    } else {
        "Linux".to_string()
    }
}

/// `GetOperatingSystemVersion()`: on Linux and ChromeOS the C++ returns
/// `base::GetLinuxDistro()`, which the caller passes in as `linux_distro`.
pub fn get_operating_system_version(linux_distro: &str) -> String {
    linux_distro.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operating_system_name_is_linux_or_chromeos() {
        assert_eq!(get_operating_system_name(false), "Linux");
        assert_eq!(get_operating_system_name(true), "ChromeOS");
    }

    #[test]
    fn build_version_is_the_given_version() {
        assert_eq!(get_build_version("1.2.3.4"), "1.2.3.4");
        assert_eq!(get_build_version(""), "");
    }

    #[test]
    fn operating_system_version_is_the_given_distro() {
        assert_eq!(
            get_operating_system_version("Ubuntu 22.04.3 LTS"),
            "Ubuntu 22.04.3 LTS"
        );
    }
}
