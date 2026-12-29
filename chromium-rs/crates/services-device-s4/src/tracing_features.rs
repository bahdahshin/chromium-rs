// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/tracing_features.{h,cc}`: the
//! `base::FeatureList` features of the tracing service, and the shared memory
//! sizes.
//!
//! The C++ chooses the default of `kEnablePerfettoSystemTracing` at build time:
//! it is enabled on ChromeOS and Fuchsia, and disabled elsewhere. Here the
//! caller says which build it is, with [`enable_perfetto_system_tracing`].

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

/// `kEnablePerfettoSystemTracing`, as a build of `chromeos_or_fuchsia` defines
/// it. The C++ enables it by default on ChromeOS and Fuchsia (the build
/// condition of `IS_CHROMEOS || IS_FUCHSIA`), and disables it elsewhere.
pub const fn enable_perfetto_system_tracing(chromeos_or_fuchsia: bool) -> Feature {
    Feature {
        name: "EnablePerfettoSystemTracing",
        enabled_by_default: chromeos_or_fuchsia,
    }
}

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
/// `system_tracing` is `kEnablePerfettoSystemTracing` for the build, see
/// [`enable_perfetto_system_tracing`]. The Android debug build check is not
/// ported.
pub fn should_setup_system_tracing(
    features: Option<&FeatureList>,
    system_tracing: &Feature,
) -> bool {
    is_enabled(features, system_tracing)
}

/// `tracing::SystemBackgroundTracingEnabled()`. `system_tracing` is as in
/// [`should_setup_system_tracing`].
pub fn system_background_tracing_enabled(
    features: Option<&FeatureList>,
    system_tracing: &Feature,
) -> bool {
    should_setup_system_tracing(features, system_tracing)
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
        // Linux: disabled by default.
        let linux = enable_perfetto_system_tracing(false);
        assert!(!should_setup_system_tracing(None, &linux));
        assert!(!system_background_tracing_enabled(None, &linux));
        // ChromeOS and Fuchsia: enabled by default, and background tracing is
        // still disabled by default.
        let chromeos = enable_perfetto_system_tracing(true);
        assert!(should_setup_system_tracing(None, &chromeos));
        assert!(!system_background_tracing_enabled(None, &chromeos));
    }

    #[test]
    fn system_tracing_follows_the_feature_list_when_it_exists() {
        let system_tracing = enable_perfetto_system_tracing(false);
        let mut features = FeatureList::default();
        features.set_enabled(&system_tracing, true);
        assert!(should_setup_system_tracing(
            Some(&features),
            &system_tracing
        ));
        // Background tracing also needs the system tracing feature.
        assert!(!system_background_tracing_enabled(
            Some(&features),
            &system_tracing
        ));
        features.set_enabled(&ENABLE_PERFETTO_SYSTEM_BACKGROUND_TRACING, true);
        assert!(system_background_tracing_enabled(
            Some(&features),
            &system_tracing
        ));
        features.set_enabled(&system_tracing, false);
        assert!(!system_background_tracing_enabled(
            Some(&features),
            &system_tracing
        ));
    }

    #[test]
    fn system_tracing_override_wins_over_the_build_default() {
        // A ChromeOS build that has the feature switched off in the list.
        let chromeos = enable_perfetto_system_tracing(true);
        let mut features = FeatureList::default();
        features.set_enabled(&chromeos, false);
        assert!(!should_setup_system_tracing(Some(&features), &chromeos));
    }
}
