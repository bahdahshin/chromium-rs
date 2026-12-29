// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/chrome_ml_holder.h` and
//! `chrome_ml_holder.cc`.
//!
//! The C++ loads the ChromeML shared library with `base::LoadNativeLibrary()`
//! and resolves `GetChromeMLAPIV2`. Loading a library is an operating system
//! call, and this crate uses only `std`, so the call is the trait
//! [`NativeLibraryLoader`] (and [`NativeLibrary`] for the symbol lookup), which
//! the caller supplies.

use std::path::{Path, PathBuf};

use chromium_base::feature::FeatureList;
use services_device_s1::chrome_ml_api::{ChromeMLAPI, ChromeMLAPIGetterV2, ChromeMLBackendMode};
use services_webnn_s1::on_device_model_features::is_conversation_backend_enabled;

/// The library that `ChromeMLHolder` loads by default: `kChromeMLLibraryName`.
pub const CHROME_ML_LIBRARY_NAME: &str = "optimization_guide_internal";

/// `base::ScopedNativeLibrary`, with the symbol lookup of the C++ class.
pub trait NativeLibrary {
    /// `GetFunctionPointer()`, for the symbol `GetChromeMLAPIV2`. Returns
    /// `None` if the symbol is missing.
    fn get_chrome_ml_api_v2(&self) -> Option<ChromeMLAPIGetterV2>;
}

/// `base::LoadNativeLibrary()`.
pub trait NativeLibraryLoader {
    /// Loads the library at `path`. Returns `None` if it cannot be loaded (the
    /// C++ error text is logged and left out here).
    fn load(&self, path: &Path) -> Option<Box<dyn NativeLibrary>>;
}

/// `base::GetNativeLibraryName()` on Linux and ChromeOS: `lib<name>.so`.
pub fn get_native_library_name(name: &str) -> String {
    format!("lib{name}.so")
}

/// `GetChromeMLPath()`: the path of the library, in `module_dir`.
///
/// The C++ gets `module_dir` from `base::PathService` (`DIR_MODULE`), which the
/// caller supplies here. The C++ `CHECK_IS_TEST()` on a library name override
/// is an `assert!` on `is_test_build`, which the caller sets.
///
/// # Panics
///
/// Panics if `library_name` is given and `is_test_build` is false. The C++
/// `CHECK_IS_TEST()` also crashes outside tests.
pub fn get_chrome_ml_path(
    library_name: Option<&str>,
    module_dir: &Path,
    is_test_build: bool,
) -> PathBuf {
    if library_name.is_some() {
        // Library name override should only be used in test code.
        assert!(is_test_build, "a library name override is for tests only");
    }
    let name = library_name.unwrap_or(CHROME_ML_LIBRARY_NAME);
    module_dir.join(get_native_library_name(name))
}

/// `ChromeMLHolder`: a loaded ChromeML library and its API table.
pub struct ChromeMLHolder {
    /// Keeps the library loaded while the API table is used.
    _library: Box<dyn NativeLibrary>,
    api: &'static ChromeMLAPI,
}

impl ChromeMLHolder {
    /// The constructor. The API is never null, as it is a reference.
    pub fn new(library: Box<dyn NativeLibrary>, api: &'static ChromeMLAPI) -> Self {
        Self {
            _library: library,
            api,
        }
    }

    /// `Create()`. Loads the library and gets its API table for the backend
    /// mode that the features select. Returns `None` if the library cannot be
    /// loaded, has no `GetChromeMLAPIV2` symbol, or returns no API.
    pub fn create(
        loader: &dyn NativeLibraryLoader,
        module_dir: &Path,
        library_name: Option<&str>,
        is_test_build: bool,
        features: &FeatureList,
    ) -> Option<Self> {
        let path = get_chrome_ml_path(library_name, module_dir, is_test_build);
        let library = loader.load(&path)?;
        let get_api_v2 = library.get_chrome_ml_api_v2()?;
        let mode = if is_conversation_backend_enabled(features) {
            ChromeMLBackendMode::LiteRtLmConversation
        } else {
            ChromeMLBackendMode::LiteRtLmSession
        };
        let api = get_api_v2(mode)?;
        Some(Self::new(library, api))
    }

    /// `api()`: the raw ChromeMLAPI functions of the library.
    pub fn api(&self) -> &ChromeMLAPI {
        self.api
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_of_the_default_library() {
        let path = get_chrome_ml_path(None, Path::new("/opt/chrome"), false);
        assert_eq!(
            path,
            Path::new("/opt/chrome/liboptimization_guide_internal.so")
        );
    }

    #[test]
    fn path_of_an_override_in_a_test_build() {
        let path = get_chrome_ml_path(Some("fake"), Path::new("/tmp/dir"), true);
        assert_eq!(path, Path::new("/tmp/dir/libfake.so"));
    }

    #[test]
    #[should_panic(expected = "tests only")]
    fn override_outside_tests_is_a_check_failure() {
        let _ = get_chrome_ml_path(Some("fake"), Path::new("/tmp/dir"), false);
    }

    #[test]
    fn native_library_name() {
        assert_eq!(get_native_library_name("x"), "libx.so");
    }
}
