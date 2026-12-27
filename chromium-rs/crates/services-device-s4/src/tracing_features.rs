// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/tracing_features.{h,cc}`: the
//! `base::FeatureList` features of the tracing service, and the shared memory
//! sizes.
//!
//! The defaults are those of Linux. The C++ enables `kEnablePerfettoSystemTracing`
//! by default on ChromeOS and Fuchsia; that default is not used here.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `tracing::kDefaultSharedMemorySizeBytes`. The C++ comment asks for a good
/// buffer size (crbug.com/40574594).
pub const DEFAULT_SHARED_MEMORY_SIZE_BYTES: usize = 4 * 1024 * 1024; // 4 MB

/// `tracing::kDefaultBrowserSharedMemorySizeBytes`, for Linux. The Android and
/// CastOS value is `DEFAULT_SHARED_MEMORY_SIZE_BYTES`, and is not used here.
pub const DEFAULT_BROWSER_SHARED_MEMORY_SIZE_BYTES: usize = 32 * 1024 * 1024; // 32 MB

/// `tracing::kDefaultSMBPageSizeBytes`.
pub const DEFAULT_SMB_PAGE_SIZE_BYTES: usize = 4 * 1024;

/// `kPerfettoBackendParams`, the parent of the three parameters below.
pub const PERFETTO_BACKEND_PARAMS: Feature = Feature {
    name: "kPerfettoBackendParams",
    enabled_by_default: false,
};

/// `kTracingServiceInProcess`: runs the tracing service as an in-process
/// browser service. Disabled by default on Linux.
pub const TRACING_SERVICE_IN_PROCESS: Feature = Feature {
    name: "TracingServiceInProcess",
    enabled_by_default: false,
};

/// `kEnablePerfettoSystemTracing`. Disabled by default on Linux.
pub const ENABLE_PERFETTO_SYSTEM_TRACING: Feature = Feature {
    name: "EnablePerfettoSystemTracing",
    enabled_by_default: false,
};

/// `kEnablePerfettoSystemBackgroundTracing`. Disabled by default.
pub const ENABLE_PERFETTO_SYSTEM_BACKGROUND_TRACING: Feature = Feature {
    name: "EnablePerfettoSystemBackgroundTracing",
    enabled_by_default: false,
};

/// `kPerfettoSMBPageSizeBytes`: the preferred size of each page in the shmem
/// buffer. Parameter `page_size_bytes`.
pub const PERFETTO_SMB_PAGE_SIZE_BYTES: FeatureParam<i32> = FeatureParam {
    feature: &PERFETTO_BACKEND_PARAMS,
    name: "page_size_bytes",
    default: DEFAULT_SMB_PAGE_SIZE_BYTES as i32,
};

/// `kPerfettoSharedMemorySizeBytes`: the size of the shared memory buffer
/// between the current process and the service backend(s). Parameter
/// `shared_memory_size_bytes`.
pub const PERFETTO_SHARED_MEMORY_SIZE_BYTES: FeatureParam<i32> = FeatureParam {
    feature: &PERFETTO_BACKEND_PARAMS,
    name: "shared_memory_size_bytes",
    default: DEFAULT_SHARED_MEMORY_SIZE_BYTES as i32,
};

/// `kPerfettoBrowserSharedMemorySizeBytes`. Parameter
/// `browser_shared_memory_size_bytes`.
pub const PERFETTO_BROWSER_SHARED_MEMORY_SIZE_BYTES: FeatureParam<i32> = FeatureParam {
    feature: &PERFETTO_BACKEND_PARAMS,
    name: "browser_shared_memory_size_bytes",
    default: DEFAULT_BROWSER_SHARED_MEMORY_SIZE_BYTES as i32,
};

/// `base::FeatureList::IsEnabled`, for a list that may not be set up. Without
/// a list, the default state is used, as the C++ does when `GetInstance()` is
/// null.
fn is_enabled(features: Option<&FeatureList>, feature: &Feature) -> bool {
    match features {
        Some(list) => list.is_enabled(feature),
        None => feature.enabled_by_default,
    }
}

/// `tracing::ShouldSetupSystemTracing()`. `features` is the feature list if it
/// has been set up (`base::FeatureList::GetInstance()`), or `None` before that.
/// The Android debug build check is not ported.
pub fn should_setup_system_tracing(features: Option<&FeatureList>) -> bool {
    is_enabled(features, &ENABLE_PERFETTO_SYSTEM_TRACING)
}

/// `tracing::SystemBackgroundTracingEnabled()`.
pub fn system_background_tracing_enabled(features: Option<&FeatureList>) -> bool {
    should_setup_system_tracing(features)
        && is_enabled(features, &ENABLE_PERFETTO_SYSTEM_BACKGROUND_TRACING)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sizes_match_the_cpp_constants() {
        assert_eq!(DEFAULT_SHARED_MEMORY_SIZE_BYTES, 4_194_304);
        assert_eq!(DEFAULT_BROWSER_SHARED_MEMORY_SIZE_BYTES, 33_554_432);
        assert_eq!(DEFAULT_SMB_PAGE_SIZE_BYTES, 4_096);
    }

    #[test]
    fn feature_params_use_the_defaults_without_overrides() {
        let features = FeatureList::default();
        assert_eq!(PERFETTO_SMB_PAGE_SIZE_BYTES.get(&features), 4_096);
        assert_eq!(PERFETTO_SHARED_MEMORY_SIZE_BYTES.get(&features), 4_194_304);
        assert_eq!(
            PERFETTO_BROWSER_SHARED_MEMORY_SIZE_BYTES.get(&features),
            33_554_432
        );
    }

    #[test]
    fn feature_params_are_read_when_the_parent_feature_is_on() {
        let mut features = FeatureList::default();
        features.set_enabled(&PERFETTO_BACKEND_PARAMS, true);
        features.set_param(&PERFETTO_BACKEND_PARAMS, "page_size_bytes", "8192");
        features.set_param(&PERFETTO_BACKEND_PARAMS, "shared_memory_size_bytes", "x");
        assert_eq!(PERFETTO_SMB_PAGE_SIZE_BYTES.get(&features), 8_192);
        // A value that does not parse gives the default.
        assert_eq!(PERFETTO_SHARED_MEMORY_SIZE_BYTES.get(&features), 4_194_304);
    }

    #[test]
    fn feature_params_are_ignored_when_the_parent_feature_is_off() {
        let mut features = FeatureList::default();
        features.set_param(&PERFETTO_BACKEND_PARAMS, "page_size_bytes", "8192");
        assert_eq!(PERFETTO_SMB_PAGE_SIZE_BYTES.get(&features), 4_096);
    }

    #[test]
    fn system_tracing_uses_the_default_without_a_feature_list() {
        assert!(!should_setup_system_tracing(None));
        assert!(!system_background_tracing_enabled(None));
    }

    #[test]
    fn system_tracing_follows_the_feature_list_when_it_exists() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_PERFETTO_SYSTEM_TRACING, true);
        assert!(should_setup_system_tracing(Some(&features)));
        // Background tracing also needs the system tracing feature.
        assert!(!system_background_tracing_enabled(Some(&features)));
        features.set_enabled(&ENABLE_PERFETTO_SYSTEM_BACKGROUND_TRACING, true);
        assert!(system_background_tracing_enabled(Some(&features)));
        features.set_enabled(&ENABLE_PERFETTO_SYSTEM_TRACING, false);
        assert!(!system_background_tracing_enabled(Some(&features)));
    }
}
