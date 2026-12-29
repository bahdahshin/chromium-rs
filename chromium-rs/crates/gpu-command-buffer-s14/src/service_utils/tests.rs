// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the service utilities. The Linux branch of the C++ tests is ported.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use gpu_command_buffer_s3::gpu_switches as gles2_switches;
use gpu_config_s1::gpu_driver_bug_workarounds::GpuDriverBugWorkarounds;
use gpu_config_s1::gpu_finch_features as features;
use gpu_config_s1::gpu_preferences::GrContextType;
use gpu_config_s1::gpu_switches as config_switches;

use super::*;

const MAX_CACHE_SIZE: usize = 1024;

fn features_with_aggressive(enabled: bool) -> FeatureList {
    let mut features_list = FeatureList::default();
    features_list.set_enabled(&features::AGGRESSIVE_SHADER_CACHE_LIMITS, enabled);
    features_list
}

fn linux_env() -> GpuEnv {
    GpuEnv::new(
        FeatureList::default(),
        VulkanFeatures::default(),
        Platform::Linux,
        false,
    )
}

#[test]
fn update_shader_cache_size_on_memory_limit_non_aggressive() {
    let features_list = features_with_aggressive(false);
    // None (100%).
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::no_pressure_threshold(),
            &features_list
        ),
        MAX_CACHE_SIZE
    );
    // Moderate (50%) -> 25% of max size.
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::moderate_pressure_threshold(),
            &features_list
        ),
        MAX_CACHE_SIZE / 4
    );
    // Critical (0%) -> 0.
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::critical_pressure_threshold(),
            &features_list
        ),
        0
    );
    // Intermediate (75%) -> 56.25% of max size (quadratically): 1024 * 0.5625 = 576.
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::from_percent(75),
            &features_list
        ),
        576
    );
}

#[test]
fn update_shader_cache_size_on_memory_limit_aggressive() {
    let features_list = features_with_aggressive(true);
    // Non-Android desktop (the Android branch ignores all pressure and is not
    // ported).
    // Ignore limits above Moderate (50%).
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::no_pressure_threshold(),
            &features_list
        ),
        MAX_CACHE_SIZE
    );
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::from_percent(75),
            &features_list
        ),
        MAX_CACHE_SIZE
    );
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::moderate_pressure_threshold(),
            &features_list
        ),
        MAX_CACHE_SIZE
    );
    // Interpolate between Moderate (50%) and Critical (0%).
    // 25% -> t = (50 - 25) / 50 = 0.5. lerp(1.0, 0.25, 0.5) = 0.625; 1024 * 0.625 = 640.
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::from_percent(25),
            &features_list
        ),
        640
    );
    // Critical (0%) -> 25% of max size.
    assert_eq!(
        update_shader_cache_size_on_memory_limit(
            MAX_CACHE_SIZE,
            MemoryLimit::critical_pressure_threshold(),
            &features_list
        ),
        MAX_CACHE_SIZE / 4
    );
}

#[test]
fn test_update_shader_cache_size_on_memory_pressure() {
    let features_list = features_with_aggressive(false);
    assert_eq!(
        update_shader_cache_size_on_memory_pressure(
            MAX_CACHE_SIZE,
            MemoryPressureLevel::None,
            &features_list
        ),
        MAX_CACHE_SIZE
    );
    assert_eq!(
        update_shader_cache_size_on_memory_pressure(
            MAX_CACHE_SIZE,
            MemoryPressureLevel::Moderate,
            &features_list
        ),
        MAX_CACHE_SIZE / 4
    );
    assert_eq!(
        update_shader_cache_size_on_memory_pressure(
            MAX_CACHE_SIZE,
            MemoryPressureLevel::Critical,
            &features_list
        ),
        0
    );
}

#[test]
fn parse_gpu_preferences_ignore_gpu_blocklist() {
    let mut env = linux_env();
    {
        // No switch.
        let command_line = CommandLine::from_argv(["chrome"]);
        let prefs = parse_gpu_preferences(&command_line, &mut env);
        assert!(!prefs.ignore_gpu_blocklist);
        assert!(prefs.ignored_gpu_blocklist_entries.is_empty());
    }
    {
        // Switch without parameters.
        let command_line = CommandLine::from_argv(["chrome", "--ignore-gpu-blocklist"]);
        let prefs = parse_gpu_preferences(&command_line, &mut env);
        assert!(prefs.ignore_gpu_blocklist);
        assert!(prefs.ignored_gpu_blocklist_entries.is_empty());
    }
    {
        // Switch with valid parameters.
        let command_line = CommandLine::from_argv(["chrome", "--ignore-gpu-blocklist=1,2,3"]);
        let prefs = parse_gpu_preferences(&command_line, &mut env);
        assert!(!prefs.ignore_gpu_blocklist);
        assert_eq!(prefs.ignored_gpu_blocklist_entries, vec![1, 2, 3]);
    }
    {
        // Switch with invalid parameters.
        let command_line = CommandLine::from_argv(["chrome", "--ignore-gpu-blocklist=1,a,3"]);
        let prefs = parse_gpu_preferences(&command_line, &mut env);
        assert!(!prefs.ignore_gpu_blocklist);
        assert!(prefs.ignored_gpu_blocklist_entries.is_empty());
    }
    {
        // Switch with empty string (same as no parameters).
        let command_line = CommandLine::from_argv(["chrome", "--ignore-gpu-blocklist="]);
        let prefs = parse_gpu_preferences(&command_line, &mut env);
        assert!(prefs.ignore_gpu_blocklist);
        assert!(prefs.ignored_gpu_blocklist_entries.is_empty());
    }
}

#[test]
fn string_to_uint_matches_base_string_to_uint() {
    assert_eq!(string_to_uint("42"), (42, true));
    assert_eq!(string_to_uint("+5"), (5, true));
    assert_eq!(string_to_uint(""), (0, false));
    assert_eq!(string_to_uint("-1"), (0, false));
    // The digits up to the bad character are kept.
    assert_eq!(string_to_uint("12x"), (12, false));
    // Leading whitespace is parsed but makes the result invalid.
    assert_eq!(string_to_uint(" 5"), (5, false));
    // The vertical tab is whitespace for base::IsAsciiWhitespace too.
    assert_eq!(string_to_uint("\x0b5"), (5, false));
    assert_eq!(string_to_uint("\x0c5"), (5, false));
    assert_eq!(string_to_uint("4294967295"), (u32::MAX, true));
    assert_eq!(string_to_uint("4294967296"), (u32::MAX, false));
}

#[test]
fn partial_switch_values_are_written_as_the_cpp_does() {
    let mut env = linux_env();
    // The C++ ignores the result of ForceMaxTextureSize, so the partial value is used.
    let command_line = CommandLine::from_argv(["chrome", "--force-max-texture-size=12x"]);
    let prefs = parse_gpu_preferences(&command_line, &mut env);
    assert_eq!(prefs.force_max_texture_size, 12);

    // A discardable limit that parses is multiplied by 1 MiB.
    let command_line = CommandLine::from_argv(["chrome", "--force-gpu-mem-discardable-limit-mb=2"]);
    let prefs = parse_gpu_preferences(&command_line, &mut env);
    assert_eq!(prefs.force_gpu_mem_discardable_limit_bytes, 2 * 1024 * 1024);

    // A value that does not parse is not multiplied.
    let command_line =
        CommandLine::from_argv(["chrome", "--force-gpu-mem-discardable-limit-mb=3x"]);
    let prefs = parse_gpu_preferences(&command_line, &mut env);
    assert_eq!(prefs.force_gpu_mem_discardable_limit_bytes, 3);
}

#[test]
fn dawn_feature_lists_keep_whitespace_and_empty_pieces() {
    let mut env = linux_env();
    let command_line = CommandLine::from_argv(["chrome", "--enable-dawn-features= a,,b"]);
    let prefs = parse_gpu_preferences(&command_line, &mut env);
    assert_eq!(prefs.enabled_dawn_features_list, vec![" a", "", "b"]);

    let command_line = CommandLine::from_argv(["chrome", "--disable-dawn-features="]);
    let prefs = parse_gpu_preferences(&command_line, &mut env);
    assert!(prefs.disabled_dawn_features_list.is_empty());
}

#[test]
fn default_gr_context_type_is_gl_without_vulkan() {
    let command_line = CommandLine::from_argv(["chrome"]);
    let mut env = linux_env();
    assert_eq!(
        parse_default_gr_context_type(&command_line, &mut env),
        GrContextType::Gl
    );
    env.vulkan.using_vulkan = true;
    assert_eq!(
        parse_default_gr_context_type(&command_line, &mut env),
        GrContextType::Vulkan
    );
}

#[test]
fn msaa_is_slow_depends_on_the_experiment_for_affected_hosts() {
    let features_list = FeatureList::default();
    // Affected by the experiment: the feature is off by default, so it is slow.
    let affected = GpuDriverBugWorkarounds {
        msaa_is_slow: true,
        ..GpuDriverBugWorkarounds::default()
    };
    assert!(msaa_is_slow(&affected, &features_list));
    // Not affected by the experiment: the workaround decides.
    let unaffected = GpuDriverBugWorkarounds {
        msaa_is_slow: true,
        msaa_is_slow_2: true,
        ..GpuDriverBugWorkarounds::default()
    };
    assert!(msaa_is_slow(&unaffected, &features_list));
    let fast = GpuDriverBugWorkarounds::default();
    assert!(!msaa_is_slow(&fast, &features_list));
    let _ = (
        config_switches::IGNORE_GPU_BLOCKLIST,
        gles2_switches::USE_VULKAN,
    );
}
