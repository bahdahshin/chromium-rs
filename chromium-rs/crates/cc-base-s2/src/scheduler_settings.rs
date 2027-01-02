// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/scheduler/scheduler_settings.h` and `.cc`.

use chromium_base::value::{Dict, Value};

/// `cc::SchedulerSettings`. The fields are public, as the C++ members are.
#[derive(Clone, Debug, PartialEq)]
pub struct SchedulerSettings {
    /// Whether a BeginMainFrame should be issued while there is a pending tree
    /// still waiting to be activated.
    pub main_frame_before_activation_enabled: bool,
    /// Whether a BeginMainFrame should be issued while there is a previous
    /// commit still waiting to be processed.
    pub main_frame_before_commit_enabled: bool,
    /// Whether commits should happen directly to the active tree.
    pub commit_to_active_tree: bool,
    /// Enabled for android-webview.
    pub using_synchronous_renderer_compositor: bool,
    /// Waits for each frame production stage to complete before producing
    /// the frame.
    pub wait_for_all_pipeline_stages_before_draw: bool,
    pub maximum_number_of_failed_draws_before_draw_is_forced: i32,
    /// Whether to disable the limit by which frames are drawn.
    pub disable_frame_rate_limit: bool,
    /// When true BeginImplFrameDeadlineMode::SCROLL will be enabled.
    pub scroll_deadline_mode_enabled: bool,
    pub scroll_deadline_ratio: f64,
    /// The number of frames to allow slow main commits to delay impl
    /// invalidation frames by.
    pub delay_impl_invalidation_frames: i32,
    /// When true SingleThreadedProxy is in use.
    pub single_threaded_proxy: bool,
}

impl Default for SchedulerSettings {
    /// `SchedulerSettings()`: the in-class initializers of the C++ members.
    fn default() -> Self {
        Self {
            main_frame_before_activation_enabled: false,
            main_frame_before_commit_enabled: false,
            commit_to_active_tree: false,
            using_synchronous_renderer_compositor: false,
            wait_for_all_pipeline_stages_before_draw: false,
            maximum_number_of_failed_draws_before_draw_is_forced: 3,
            disable_frame_rate_limit: false,
            scroll_deadline_mode_enabled: false,
            scroll_deadline_ratio: 0.333,
            delay_impl_invalidation_frames: 0,
            single_threaded_proxy: false,
        }
    }
}

impl SchedulerSettings {
    /// `AsValue()`: the settings that the trace shows. The C++ returns a
    /// `ConvertableToTraceFormat`; here the same values are a dictionary.
    pub fn as_value(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "main_frame_before_activation_enabled".to_string(),
            Value::Bool(self.main_frame_before_activation_enabled),
        );
        dict.insert(
            "commit_to_active_tree".to_string(),
            Value::Bool(self.commit_to_active_tree),
        );
        dict.insert(
            "maximum_number_of_failed_draws_before_draw_is_forced".to_string(),
            Value::Int(self.maximum_number_of_failed_draws_before_draw_is_forced),
        );
        dict.insert(
            "using_synchronous_renderer_compositor".to_string(),
            Value::Bool(self.using_synchronous_renderer_compositor),
        );
        dict.insert(
            "wait_for_all_pipeline_stages_before_draw".to_string(),
            Value::Bool(self.wait_for_all_pipeline_stages_before_draw),
        );
        dict.insert(
            "disable_frame_rate_limit".to_string(),
            Value::Bool(self.disable_frame_rate_limit),
        );
        dict
    }
}

#[cfg(test)]
mod tests {
    use super::SchedulerSettings;
    use chromium_base::value::Value;

    #[test]
    fn defaults_match_the_cpp_initializers() {
        let settings = SchedulerSettings::default();
        assert!(!settings.main_frame_before_activation_enabled);
        assert!(!settings.main_frame_before_commit_enabled);
        assert!(!settings.commit_to_active_tree);
        assert!(!settings.using_synchronous_renderer_compositor);
        assert!(!settings.wait_for_all_pipeline_stages_before_draw);
        assert_eq!(
            3,
            settings.maximum_number_of_failed_draws_before_draw_is_forced
        );
        assert!(!settings.disable_frame_rate_limit);
        assert!(!settings.scroll_deadline_mode_enabled);
        assert_eq!(0.333, settings.scroll_deadline_ratio);
        assert_eq!(0, settings.delay_impl_invalidation_frames);
        assert!(!settings.single_threaded_proxy);
    }

    #[test]
    fn as_value_lists_the_traced_fields() {
        let settings = SchedulerSettings {
            commit_to_active_tree: true,
            maximum_number_of_failed_draws_before_draw_is_forced: 7,
            ..SchedulerSettings::default()
        };
        let dict = settings.as_value();
        assert_eq!(6, dict.len());
        assert_eq!(Some(&Value::Bool(true)), dict.get("commit_to_active_tree"));
        assert_eq!(
            Some(&Value::Int(7)),
            dict.get("maximum_number_of_failed_draws_before_draw_is_forced")
        );
        assert!(!dict.contains_key("scroll_deadline_ratio"));
    }
}
