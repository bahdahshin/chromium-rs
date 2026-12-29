// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/gl_features.{h,cc}`: the GPU feature flags, and the choice of
//! ANGLE and SwiftShader.
//!
//! The C++ feature state is global. Here the feature state is passed in as a
//! [`FeatureList`], and the command line as a [`CommandLine`].
//!
//! The features are all defined on every platform, with the C++ platform
//! condition in their documentation. The functions are for the Linux and
//! ChromeOS side. The build flags `ENABLE_VALIDATING_COMMAND_DECODER` and
//! `ENABLE_SWIFTSHADER` are Cargo features, on by default.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::trim_ascii_whitespace;
use ui_gl_s1::gl_switches as switches;

/// `BUILDFLAG(ENABLE_VALIDATING_COMMAND_DECODER)`.
pub const ENABLE_VALIDATING_COMMAND_DECODER: bool =
    cfg!(feature = "enable_validating_command_decoder");

/// `BUILDFLAG(ENABLE_SWIFTSHADER)`.
pub const ENABLE_SWIFTSHADER: bool = cfg!(feature = "enable_swiftshader");

// The features. The C++ name of each is its identifier without the leading
// `k`, which is the name used by field trials and the command line.

/// `kGpuVsync`: enabled, except on Apple platforms.
pub static GPU_VSYNC: Feature = Feature {
    name: "GpuVsync",
    enabled_by_default: !cfg!(any(target_os = "macos", target_os = "ios")),
};

/// `kDefaultPassthroughCommandDecoder`: enabled by default. In C++ it is only
/// defined when `ENABLE_VALIDATING_COMMAND_DECODER` is set.
pub static DEFAULT_PASSTHROUGH_COMMAND_DECODER: Feature = Feature {
    name: "DefaultPassthroughCommandDecoder",
    enabled_by_default: true,
};

/// `kUseCompositorClockVSyncInterval`: Windows only, disabled by default.
pub static USE_COMPOSITOR_CLOCK_VSYNC_INTERVAL: Feature = Feature {
    name: "UseCompositorClockVSyncInterval",
    enabled_by_default: false,
};

/// `kDCompBrushes`: Windows only, disabled by default.
pub static DCOMP_BRUSHES: Feature = Feature {
    name: "DCompBrushes",
    enabled_by_default: false,
};

/// `kDCompOnD3D12`: Windows only, disabled by default.
pub static DCOMP_ON_D3D12: Feature = Feature {
    name: "DCompOnD3D12",
    enabled_by_default: false,
};

/// `kAllowD3D11WarpFallback`: Windows only, enabled by default.
pub static ALLOW_D3D11_WARP_FALLBACK: Feature = Feature {
    name: "AllowD3D11WarpFallback",
    enabled_by_default: true,
};

/// `kAndroidYuvOverlayEvenAlignment`: Android only, disabled by default.
pub static ANDROID_YUV_OVERLAY_EVEN_ALIGNMENT: Feature = Feature {
    name: "AndroidYuvOverlayEvenAlignment",
    enabled_by_default: false,
};

/// `kANGLEPurgeableBufferPool`: Apple only, disabled by default.
pub static ANGLE_PURGEABLE_BUFFER_POOL: Feature = Feature {
    name: "ANGLEPurgeableBufferPool",
    enabled_by_default: false,
};

/// `kAndroidLimitRgb565DisplayToApi32`: Android only, enabled by default.
pub static ANDROID_LIMIT_RGB565_DISPLAY_TO_API32: Feature = Feature {
    name: "AndroidLimitRgb565DisplayToApi32",
    enabled_by_default: true,
};

/// `kAndroidSurfaceControlPartialDamage`: Android only, enabled by default.
pub static ANDROID_SURFACE_CONTROL_PARTIAL_DAMAGE: Feature = Feature {
    name: "AndroidSurfaceControlPartialDamage",
    enabled_by_default: true,
};

/// `kAndroidSurfaceControlSetSecure`: Android only, enabled by default.
pub static ANDROID_SURFACE_CONTROL_SET_SECURE: Feature = Feature {
    name: "AndroidSurfaceControlSetSecure",
    enabled_by_default: true,
};

/// `kForceANGLEFeatures`: disabled by default. Its parameters add ANGLE
/// features.
pub static FORCE_ANGLE_FEATURES: Feature = Feature {
    name: "ForceANGLEFeatures",
    enabled_by_default: false,
};

/// `kDefaultEnableANGLEValidation`: disabled by default. In C++ it is only
/// defined when `DCHECK_IS_ON()` is off.
pub static DEFAULT_ENABLE_ANGLE_VALIDATION: Feature = Feature {
    name: "DefaultEnableANGLEValidation",
    enabled_by_default: false,
};

/// `kAllowANGLEPassthroughShaders`: a killswitch, enabled by default.
pub static ALLOW_ANGLE_PASSTHROUGH_SHADERS: Feature = Feature {
    name: "AllowANGLEPassthroughShaders",
    enabled_by_default: true,
};

/// `kAllowSoftwareGLFallbackDueToCrashes`: disabled by default.
pub static ALLOW_SOFTWARE_GL_FALLBACK_DUE_TO_CRASHES: Feature = Feature {
    name: "AllowSoftwareGLFallbackDueToCrashes",
    enabled_by_default: false,
};

/// The `EnabledFeatures` parameter of `kForceANGLEFeatures`.
static FORCED_ANGLE_ENABLED_FEATURES_FP: FeatureParam<&'static str> = FeatureParam {
    feature: &FORCE_ANGLE_FEATURES,
    name: "EnabledFeatures",
    default: "",
};

/// The `DisabledFeatures` parameter of `kForceANGLEFeatures`.
static FORCED_ANGLE_DISABLED_FEATURES_FP: FeatureParam<&'static str> = FeatureParam {
    feature: &FORCE_ANGLE_FEATURES,
    name: "DisabledFeatures",
    default: "",
};

/// The value of the switch `name`, or "" if it is not ASCII (as
/// `GetSwitchValueASCII` gives).
fn switch_value_ascii<'a>(command_line: &'a CommandLine, name: &str) -> &'a str {
    let value = command_line.switch_value(name);
    if value.is_ascii() {
        value
    } else {
        ""
    }
}

/// `SplitAndAppendANGLEFeatureList`: splits on commas, spaces and semicolons,
/// trims the whitespace of each name, and drops the empty names.
fn split_and_append_angle_feature_list(list: &str, out_features: &mut Vec<String>) {
    for feature_name in list
        .split([',', ' ', ';'])
        .map(trim_ascii_whitespace)
        .filter(|name| !name.is_empty())
    {
        out_features.push(feature_name.to_owned());
    }
}

/// `UseGpuVsync`: whether the GPU synchronizes presentation with vsync.
pub fn use_gpu_vsync(features: &FeatureList, command_line: &CommandLine) -> bool {
    !command_line.has_switch(switches::DISABLE_GPU_VSYNC) && features.is_enabled(&GPU_VSYNC)
}

/// `IsAndroidFrameDeadlineEnabled`. On the Linux and ChromeOS side it is false.
/// The Android check is not ported.
pub fn is_android_frame_deadline_enabled() -> bool {
    false
}

/// `UsePassthroughCommandDecoder`: whether the passthrough command decoder is
/// used. The Android block lists of the C++ code are not ported.
pub fn use_passthrough_command_decoder(features: &FeatureList) -> bool {
    if !ENABLE_VALIDATING_COMMAND_DECODER {
        return true;
    }
    if !features.is_enabled(&DEFAULT_PASSTHROUGH_COMMAND_DECODER) {
        return false;
    }
    true
}

/// The release rule of `IsANGLEValidationEnabled`: the feature, and the
/// passthrough decoder.
#[cfg(any(not(debug_assertions), test))]
fn is_angle_validation_enabled_without_dchecks(features: &FeatureList) -> bool {
    features.is_enabled(&DEFAULT_ENABLE_ANGLE_VALIDATION)
        && use_passthrough_command_decoder(features)
}

/// `IsANGLEValidationEnabled` in a build with `DCHECK_IS_ON()`: always true.
/// `DCHECK_IS_ON()` is taken to be debug assertions.
#[cfg(debug_assertions)]
pub fn is_angle_validation_enabled(_features: &FeatureList) -> bool {
    true
}

/// `IsANGLEValidationEnabled` in a build without `DCHECK_IS_ON()`.
#[cfg(not(debug_assertions))]
pub fn is_angle_validation_enabled(features: &FeatureList) -> bool {
    is_angle_validation_enabled_without_dchecks(features)
}

/// `IsANGLEPassthroughShadersAllowed`: a killswitch for ANGLE passing
/// untranslated shaders to the driver.
pub fn is_angle_passthrough_shaders_allowed(features: &FeatureList) -> bool {
    features.is_enabled(&ALLOW_ANGLE_PASSTHROUGH_SHADERS)
}

/// `GetANGLEFeaturesFromCommandLineAndFinch`: appends the ANGLE features to
/// enable and to disable, from the command line and from the forced feature
/// parameters. The Apple branch, which adds `purgeableBufferPool`, is not
/// ported.
pub fn get_angle_features_from_command_line_and_finch(
    features: &FeatureList,
    command_line: &CommandLine,
    enabled_angle_features: &mut Vec<String>,
    disabled_angle_features: &mut Vec<String>,
) {
    split_and_append_angle_feature_list(
        switch_value_ascii(command_line, switches::ENABLE_ANGLE_FEATURES),
        enabled_angle_features,
    );
    split_and_append_angle_feature_list(
        switch_value_ascii(command_line, switches::DISABLE_ANGLE_FEATURES),
        disabled_angle_features,
    );
    if features.is_enabled(&FORCE_ANGLE_FEATURES) {
        split_and_append_angle_feature_list(
            &FORCED_ANGLE_ENABLED_FEATURES_FP.get_string(features),
            enabled_angle_features,
        );
        split_and_append_angle_feature_list(
            &FORCED_ANGLE_DISABLED_FEATURES_FP.get_string(features),
            disabled_angle_features,
        );
    }
}

/// `IsSwiftShaderAllowed`: SwiftShader is allowed by `--enable-unsafe-swiftshader`
/// or by `--use-angle=swiftshader` (or `swiftshader-webgl`). It is never
/// allowed when `ENABLE_SWIFTSHADER` is off.
pub fn is_swiftshader_allowed(command_line: &CommandLine) -> bool {
    if !ENABLE_SWIFTSHADER {
        return false;
    }
    // If the switch to opt into unsafe SwiftShader is present, allow it.
    if command_line.has_switch(switches::ENABLE_UNSAFE_SWIFT_SHADER) {
        return true;
    }
    // If SwiftShader is requested with `--use-angle`, allow it.
    let angle_name = switch_value_ascii(command_line, switches::USE_ANGLE);
    angle_name == switches::ANGLE_IMPLEMENTATION_SWIFT_SHADER_NAME
        || angle_name == switches::ANGLE_IMPLEMENTATION_SWIFT_SHADER_FOR_WEBGL_NAME
}

/// `IsSwiftShaderUsedForWebGLByCommandLine`: SwiftShader is requested for
/// WebGL with `--use-angle=swiftshader-webgl`. It is never used when
/// `ENABLE_SWIFTSHADER` is off.
pub fn is_swiftshader_used_for_webgl_by_command_line(command_line: &CommandLine) -> bool {
    if !ENABLE_SWIFTSHADER {
        return false;
    }
    let use_gl = switch_value_ascii(command_line, switches::USE_GL);
    if !use_gl.is_empty() && use_gl != switches::GL_IMPLEMENTATION_ANGLE_NAME {
        return false;
    }
    switch_value_ascii(command_line, switches::USE_ANGLE)
        == switches::ANGLE_IMPLEMENTATION_SWIFT_SHADER_FOR_WEBGL_NAME
}

/// `IsWARPAllowed`. WARP is a Windows software renderer, so on the Linux and
/// ChromeOS side it is never allowed. The Windows branch is not ported.
pub fn is_warp_allowed(_command_line: &CommandLine) -> bool {
    false
}

/// `IsAnySoftwareGLAllowed`: any form of software WebGL fallback.
pub fn is_any_software_gl_allowed(command_line: &CommandLine) -> bool {
    is_warp_allowed(command_line) || is_swiftshader_allowed(command_line)
}

/// `IsSoftwareGLFallbackDueToCrashesAllowed`: software GL is allowed after
/// crashes on hardware GL.
pub fn is_software_gl_fallback_due_to_crashes_allowed(
    features: &FeatureList,
    command_line: &CommandLine,
) -> bool {
    if !is_any_software_gl_allowed(command_line) {
        return false;
    }
    features.is_enabled(&ALLOW_SOFTWARE_GL_FALLBACK_DUE_TO_CRASHES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(args: &[&str]) -> CommandLine {
        CommandLine::from_argv(args.iter().copied())
    }

    #[test]
    fn feature_names_and_defaults_match_cpp() {
        // The names are the identifiers without `k`. The defaults are those of
        // a Linux build.
        let expected: [(&Feature, &str, bool); 15] = [
            (&GPU_VSYNC, "GpuVsync", true),
            (
                &DEFAULT_PASSTHROUGH_COMMAND_DECODER,
                "DefaultPassthroughCommandDecoder",
                true,
            ),
            (
                &USE_COMPOSITOR_CLOCK_VSYNC_INTERVAL,
                "UseCompositorClockVSyncInterval",
                false,
            ),
            (&DCOMP_BRUSHES, "DCompBrushes", false),
            (&DCOMP_ON_D3D12, "DCompOnD3D12", false),
            (&ALLOW_D3D11_WARP_FALLBACK, "AllowD3D11WarpFallback", true),
            (
                &ANDROID_YUV_OVERLAY_EVEN_ALIGNMENT,
                "AndroidYuvOverlayEvenAlignment",
                false,
            ),
            (
                &ANGLE_PURGEABLE_BUFFER_POOL,
                "ANGLEPurgeableBufferPool",
                false,
            ),
            (
                &ANDROID_LIMIT_RGB565_DISPLAY_TO_API32,
                "AndroidLimitRgb565DisplayToApi32",
                true,
            ),
            (
                &ANDROID_SURFACE_CONTROL_PARTIAL_DAMAGE,
                "AndroidSurfaceControlPartialDamage",
                true,
            ),
            (
                &ANDROID_SURFACE_CONTROL_SET_SECURE,
                "AndroidSurfaceControlSetSecure",
                true,
            ),
            (&FORCE_ANGLE_FEATURES, "ForceANGLEFeatures", false),
            (
                &DEFAULT_ENABLE_ANGLE_VALIDATION,
                "DefaultEnableANGLEValidation",
                false,
            ),
            (
                &ALLOW_ANGLE_PASSTHROUGH_SHADERS,
                "AllowANGLEPassthroughShaders",
                true,
            ),
            (
                &ALLOW_SOFTWARE_GL_FALLBACK_DUE_TO_CRASHES,
                "AllowSoftwareGLFallbackDueToCrashes",
                false,
            ),
        ];
        for (feature, name, enabled) in expected {
            assert_eq!(name, feature.name);
            assert_eq!(enabled, feature.enabled_by_default, "{name}");
        }
    }

    #[test]
    fn gpu_vsync_respects_switch_and_feature() {
        let features = FeatureList::default();
        assert!(use_gpu_vsync(&features, &cmd(&["chrome"])));
        assert!(!use_gpu_vsync(
            &features,
            &cmd(&["chrome", "--disable-gpu-vsync"])
        ));
        let mut off = FeatureList::default();
        off.set_enabled(&GPU_VSYNC, false);
        assert!(!use_gpu_vsync(&off, &cmd(&["chrome"])));
    }

    #[test]
    fn passthrough_decoder_follows_its_feature() {
        let mut features = FeatureList::default();
        assert!(use_passthrough_command_decoder(&features));
        features.set_enabled(&DEFAULT_PASSTHROUGH_COMMAND_DECODER, false);
        assert!(!use_passthrough_command_decoder(&features));
    }

    #[test]
    fn angle_validation_release_rule() {
        let mut features = FeatureList::default();
        // Off by default.
        assert!(!is_angle_validation_enabled_without_dchecks(&features));
        features.set_enabled(&DEFAULT_ENABLE_ANGLE_VALIDATION, true);
        assert!(is_angle_validation_enabled_without_dchecks(&features));
        features.set_enabled(&DEFAULT_PASSTHROUGH_COMMAND_DECODER, false);
        assert!(!is_angle_validation_enabled_without_dchecks(&features));
    }

    #[test]
    fn passthrough_shaders_allowed_by_default() {
        let mut features = FeatureList::default();
        assert!(is_angle_passthrough_shaders_allowed(&features));
        features.set_enabled(&ALLOW_ANGLE_PASSTHROUGH_SHADERS, false);
        assert!(!is_angle_passthrough_shaders_allowed(&features));
    }

    #[test]
    fn split_drops_empty_names_and_trims() {
        let mut out = Vec::new();
        split_and_append_angle_feature_list(" a,, b ;\tc\t ,;", &mut out);
        assert_eq!(vec!["a", "b", "c"], out);
        // Only the separators and whitespace: nothing.
        let mut none = Vec::new();
        split_and_append_angle_feature_list(" ,;\t", &mut none);
        assert!(none.is_empty());
    }

    #[test]
    fn angle_features_from_command_line_and_forced_params() {
        let mut features = FeatureList::default();
        let command_line = cmd(&[
            "chrome",
            "--enable-angle-features=A,B",
            "--disable-angle-features=C",
        ]);
        let mut enabled = Vec::new();
        let mut disabled = Vec::new();
        get_angle_features_from_command_line_and_finch(
            &features,
            &command_line,
            &mut enabled,
            &mut disabled,
        );
        assert_eq!(vec!["A", "B"], enabled);
        assert_eq!(vec!["C"], disabled);

        // The forced parameters are used only with ForceANGLEFeatures on.
        features.set_param(&FORCE_ANGLE_FEATURES, "EnabledFeatures", "X;Y");
        features.set_param(&FORCE_ANGLE_FEATURES, "DisabledFeatures", "Z");
        let mut enabled = Vec::new();
        let mut disabled = Vec::new();
        get_angle_features_from_command_line_and_finch(
            &features,
            &command_line,
            &mut enabled,
            &mut disabled,
        );
        assert_eq!(vec!["A", "B"], enabled);
        assert_eq!(vec!["C"], disabled);

        features.set_enabled(&FORCE_ANGLE_FEATURES, true);
        let mut enabled = Vec::new();
        let mut disabled = Vec::new();
        get_angle_features_from_command_line_and_finch(
            &features,
            &command_line,
            &mut enabled,
            &mut disabled,
        );
        assert_eq!(vec!["A", "B", "X", "Y"], enabled);
        assert_eq!(vec!["C", "Z"], disabled);
    }

    #[test]
    fn non_ascii_switch_values_are_empty() {
        let command_line = cmd(&["chrome", "--use-angle=swiftshader-\u{e9}"]);
        assert_eq!("", switch_value_ascii(&command_line, "use-angle"));
        assert!(!is_swiftshader_allowed(&command_line));
    }

    #[test]
    fn swiftshader_allowed_by_switches() {
        let features = FeatureList::default();
        assert!(!is_swiftshader_allowed(&cmd(&["chrome"])));
        assert!(is_swiftshader_allowed(&cmd(&[
            "chrome",
            "--enable-unsafe-swiftshader"
        ])));
        assert!(is_swiftshader_allowed(&cmd(&[
            "chrome",
            "--use-angle=swiftshader"
        ])));
        assert!(is_swiftshader_allowed(&cmd(&[
            "chrome",
            "--use-angle=swiftshader-webgl"
        ])));
        assert!(!is_swiftshader_allowed(&cmd(&["chrome", "--use-angle=gl"])));
        assert!(!is_software_gl_fallback_due_to_crashes_allowed(
            &features,
            &cmd(&["chrome"])
        ));
    }

    #[test]
    fn swiftshader_webgl_needs_angle_and_no_other_gl() {
        assert!(is_swiftshader_used_for_webgl_by_command_line(&cmd(&[
            "chrome",
            "--use-angle=swiftshader-webgl"
        ])));
        // `--use-gl` other than ANGLE rules it out.
        assert!(!is_swiftshader_used_for_webgl_by_command_line(&cmd(&[
            "chrome",
            "--use-angle=swiftshader-webgl",
            "--use-gl=egl"
        ])));
        assert!(is_swiftshader_used_for_webgl_by_command_line(&cmd(&[
            "chrome",
            "--use-angle=swiftshader-webgl",
            "--use-gl=angle"
        ])));
        assert!(!is_swiftshader_used_for_webgl_by_command_line(&cmd(&[
            "chrome",
            "--use-angle=swiftshader"
        ])));
    }

    #[test]
    fn warp_is_never_allowed_on_linux() {
        assert!(!is_warp_allowed(&cmd(&["chrome"])));
        assert!(!is_any_software_gl_allowed(&cmd(&["chrome"])));
        assert!(is_any_software_gl_allowed(&cmd(&[
            "chrome",
            "--enable-unsafe-swiftshader"
        ])));
    }

    #[test]
    fn software_gl_fallback_due_to_crashes_needs_feature() {
        let command_line = cmd(&["chrome", "--enable-unsafe-swiftshader"]);
        let mut features = FeatureList::default();
        assert!(!is_software_gl_fallback_due_to_crashes_allowed(
            &features,
            &command_line
        ));
        features.set_enabled(&ALLOW_SOFTWARE_GL_FALLBACK_DUE_TO_CRASHES, true);
        assert!(is_software_gl_fallback_due_to_crashes_allowed(
            &features,
            &command_line
        ));
    }

    #[test]
    fn android_frame_deadline_is_off_on_linux() {
        assert!(!is_android_frame_deadline_enabled());
    }
}
