// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/update_query_params.h` and `.cc`.
//!
//! The delegate is per thread, as the C++ global is used on one sequence.

use std::cell::RefCell;
use std::rc::Rc;

use crate::update_query_params_delegate::UpdateQueryParamsDelegate;

/// `UpdateQueryParams::ProdId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProdId {
    Chrome = 0,
    Crx,
    WebView,
    IosWebView,
}

/// `kOs`. Windows, Apple, Android, Fuchsia and OpenBSD branches are included.
/// The `chromeos` feature gives `cros` for ChromeOS, as in C++. Without it,
/// ChromeOS builds report `linux`. Other systems give `unknown`, where C++
/// stops the build.
const OS: &str = if cfg!(target_os = "macos") {
    "mac"
} else if cfg!(windows) {
    "win"
} else if cfg!(target_os = "android") {
    "android"
} else if cfg!(target_os = "fuchsia") {
    "fuchsia"
} else if cfg!(target_os = "openbsd") {
    "openbsd"
} else if cfg!(feature = "chromeos") {
    "cros"
} else if cfg!(target_os = "linux") {
    "linux"
} else {
    "unknown"
};

/// `kArch`. The little-endian MIPS names are used only for little-endian
/// targets, as the C++ `ARCH_CPU_MIPSEL` and `ARCH_CPU_MIPS64EL` macros are.
/// Architectures other than these, including LoongArch32, give `unknown`,
/// where C++ stops the build.
const ARCH: &str = if cfg!(target_arch = "x86_64") {
    "x64"
} else if cfg!(target_arch = "x86") {
    "x86"
} else if cfg!(target_arch = "arm") {
    "arm"
} else if cfg!(target_arch = "aarch64") {
    "arm64"
} else if cfg!(all(target_arch = "mips64", target_endian = "little")) {
    "mips64el"
} else if cfg!(all(target_arch = "mips", target_endian = "little")) {
    "mipsel"
} else if cfg!(target_arch = "powerpc64") {
    "ppc64"
} else if cfg!(target_arch = "riscv64") {
    "riscv64"
} else if cfg!(target_arch = "loongarch64") {
    "loongarch64"
} else {
    "unknown"
};

// Names for Google Chrome branding (`google-chrome-branding` feature) or for a
// Chromium build.
#[cfg(feature = "google-chrome-branding")]
const CHROME: &str = "chrome";
#[cfg(feature = "google-chrome-branding")]
const CRX: &str = "chromecrx";
#[cfg(feature = "google-chrome-branding")]
const WEBVIEW: &str = "googleandroidwebview";
#[cfg(feature = "google-chrome-branding")]
const IOS_WEBVIEW: &str = "googleioswebview";
#[cfg(not(feature = "google-chrome-branding"))]
const CHROME: &str = "chromium";
#[cfg(not(feature = "google-chrome-branding"))]
const CRX: &str = "chromiumcrx";
#[cfg(not(feature = "google-chrome-branding"))]
const WEBVIEW: &str = "androidwebview";
#[cfg(not(feature = "google-chrome-branding"))]
const IOS_WEBVIEW: &str = "ioswebview";

thread_local! {
    static DELEGATE: RefCell<Option<Rc<dyn UpdateQueryParamsDelegate>>> =
        const { RefCell::new(None) };
}

/// The part of `version_info` that `GetProdVersion` needs. `version_info` has
/// no crate, so the caller supplies it.
pub trait VersionInfo {
    /// `version_info::GetVersionNumber()`.
    fn get_version_number(&self) -> String;
}

/// `UpdateQueryParams`. The C++ class has only static members.
pub struct UpdateQueryParams;

impl UpdateQueryParams {
    /// Returns the URL query string for Omaha: `os`, `arch`, `prod`, and
    /// `acceptformat`, followed by the delegate's extra parameters.
    pub fn get(prod: ProdId) -> String {
        format!(
            "os={OS}&arch={ARCH}&prod={}{}&acceptformat=crx3,puff",
            Self::get_prod_id_string(prod),
            current_extra_params()
        )
    }

    /// Returns the value for the `prod=` parameter.
    pub fn get_prod_id_string(prod: ProdId) -> &'static str {
        match prod {
            ProdId::Chrome => CHROME,
            ProdId::Crx => CRX,
            ProdId::WebView => WEBVIEW,
            ProdId::IosWebView => IOS_WEBVIEW,
        }
    }

    /// Returns the value for the `os=` parameter.
    pub fn get_os() -> &'static str {
        OS
    }

    /// Returns the value for the `arch=` parameter.
    pub fn get_arch() -> &'static str {
        ARCH
    }

    /// `UpdateQueryParams::GetProdVersion`, with the version number taken from
    /// `version_info` (`version_info::GetVersionNumber` in C++). The C++ function
    /// reads a global, so the caller supplies it here.
    pub fn get_prod_version(version_info: &dyn VersionInfo) -> String {
        version_info.get_version_number()
    }

    /// Sets the delegate. `None` removes it.
    ///
    /// # Panics
    ///
    /// Panics if a different delegate is already set and both are non-null, as
    /// the `CHECK` in C++ does.
    pub fn set_delegate(delegate: Option<Rc<dyn UpdateQueryParamsDelegate>>) {
        let old = DELEGATE.with(|cell| {
            let mut slot = cell.borrow_mut();
            if let (Some(current), Some(new)) = (slot.as_ref(), delegate.as_ref()) {
                assert!(Rc::ptr_eq(current, new), "a different delegate is set");
            }
            std::mem::replace(&mut *slot, delegate)
        });
        // Dropped outside the borrow, since a drop may call back in.
        drop(old);
    }
}

/// The current delegate's extra parameters, or an empty string.
fn current_extra_params() -> String {
    let delegate = DELEGATE.with(|cell| cell.borrow().clone());
    delegate.map_or_else(String::new, |delegate| delegate.get_extra_params())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDelegate;

    impl UpdateQueryParamsDelegate for TestDelegate {
        fn get_extra_params(&self) -> String {
            "&cat=dog".to_owned()
        }
    }

    fn test_params(prod_id: ProdId, extra_params: bool) {
        let params = UpdateQueryParams::get(prod_id);
        assert!(params.contains(&format!("os={}", UpdateQueryParams::get_os())));
        assert!(params.contains(&format!("arch={}", UpdateQueryParams::get_arch())));
        assert!(params.contains(&format!(
            "prod={}",
            UpdateQueryParams::get_prod_id_string(prod_id)
        )));
        if extra_params {
            assert!(params.contains("cat=dog"));
        }
        assert!(!params.contains("os_arch="));
    }

    struct FakeVersionInfo(&'static str);

    impl VersionInfo for FakeVersionInfo {
        fn get_version_number(&self) -> String {
            self.0.to_owned()
        }
    }

    #[test]
    fn get_params() {
        // The C++ test starts by comparing version_info::GetVersionNumber()
        // with GetProdVersion(). version_info has no crate, so that step is not
        // ported; see lib.rs.
        test_params(ProdId::Crx, false);
        test_params(ProdId::Chrome, false);
        UpdateQueryParams::set_delegate(Some(Rc::new(TestDelegate)));
        test_params(ProdId::Crx, true);
        test_params(ProdId::Chrome, true);
        UpdateQueryParams::set_delegate(None);
    }

    #[test]
    fn get_prod_version_forwards_version_info() {
        // This only checks that the caller's version is passed on. It is not
        // the C++ check against version_info::GetVersionNumber().
        let version = FakeVersionInfo("1.2.3.4");
        assert_eq!(UpdateQueryParams::get_prod_version(&version), "1.2.3.4");
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64", not(feature = "chromeos")))]
    #[test]
    fn os_and_arch_on_linux_x64() {
        assert_eq!(UpdateQueryParams::get_os(), "linux");
        assert_eq!(UpdateQueryParams::get_arch(), "x64");
    }

    #[test]
    fn prod_id_strings() {
        assert_eq!(
            UpdateQueryParams::get_prod_id_string(ProdId::WebView),
            "androidwebview"
        );
        assert_eq!(
            UpdateQueryParams::get_prod_id_string(ProdId::IosWebView),
            "ioswebview"
        );
    }
}
