// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/gpu_data_manager.h` and
//! `gpu_data_manager_observer.h`.
//!
//! The manager is a singleton of the browser process, whose implementation is
//! in `content/browser`, which is in no slice. The interface is the trait
//! `GpuDataManager`. `GetInstance` and `Initialized` are the embedder's.

use chromium_base::command_line::CommandLine;
use chromium_mojom::gpu::ipc::common::gpu_info::GpuInfo;
use gpu_config_s1::gpu_feature_info::GpuFeatureStatus;
use gpu_config_s1::gpu_feature_type::GpuFeatureType;
use gpu_ipc_s2::memory_stats::VideoMemoryUsageStats;

/// `content::GpuProcessKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuProcessKind {
    /// Unsandboxed, with no GL bindings initialized.
    InfoCollection = 0,
    Sandboxed = 1,
    /// `GPU_PROCESS_KIND_COUNT`.
    Count = 2,
}

/// `content::GpuDataManagerObserver`. The three methods have the C++ default
/// body, which does nothing.
pub trait GpuDataManagerObserver {
    fn on_gpu_info_update(&mut self) {}

    fn on_gpu_extra_info_update(&mut self) {}

    fn on_gpu_process_crashed(&mut self) {}
}

/// `content::GpuDataManager`.
pub trait GpuDataManager {
    fn get_gpu_info(&self) -> GpuInfo;

    fn get_feature_status(&self, feature: GpuFeatureType) -> GpuFeatureStatus;

    /// Returns whether GPU access is allowed. When it is not, `reason` gets the
    /// text that says why.
    fn gpu_access_allowed(&self, reason: Option<&mut String>) -> bool;

    fn is_essential_gpu_info_available(&self) -> bool;

    /// The callback gets the usage once the update is done.
    fn request_video_memory_usage_stats_update(
        &mut self,
        callback: Box<dyn FnOnce(&VideoMemoryUsageStats)>,
    );

    fn add_observer(&mut self, observer: Box<dyn GpuDataManagerObserver>);

    fn remove_observer(&mut self, observer: &dyn GpuDataManagerObserver);

    fn disable_hardware_acceleration(&mut self);

    fn hardware_acceleration_enabled(&self) -> bool;

    fn is_gpu_rasterization_for_ui_enabled(&self) -> bool;

    fn append_gpu_command_line(&self, command_line: &mut CommandLine, kind: GpuProcessKind);

    fn get_log_messages_as_strings(&self) -> Vec<String>;

    fn blocklist_webgl_for_testing(&mut self);

    fn set_skia_graphite_enabled_for_testing(&mut self, enabled: bool);

    fn set_initialized_for_testing(&mut self, initialized: bool);
}
