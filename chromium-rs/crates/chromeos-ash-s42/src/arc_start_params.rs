// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/session/arc_start_params.h`.

/// Parameters that start the ARC container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartParams {
    pub native_bridge_experiment: bool,
    pub lcd_density: i32,
    /// Optional mode for Play Store auto-update.
    pub play_store_auto_update: PlayStoreAutoUpdate,
    pub dalvik_memory_profile: DalvikMemoryProfile,
    pub host_ureadahead_mode: HostUreadaheadMode,
    /// Flag to disable scheduling of media store periodic maintenance tasks.
    pub disable_media_store_maintenance: bool,
    /// Flag to disable the Download provider in cache based tests.
    pub disable_download_provider: bool,
    /// Flag to indicate whether to use dev caches.
    pub use_dev_caches: bool,
    /// The number of logical CPU cores that are currently disabled on the host.
    pub num_cores_disabled: u32,
    /// Enables developer options used to generate Play Auto Install rosters.
    pub arc_generate_play_auto_install: bool,
    /// Flag to enable TTS caching.
    pub enable_tts_caching: bool,
    /// Flag that indicates whether ARCVM uses virtio-blk for /data.
    pub use_virtio_blk_data: bool,
    /// Flag to enable Privacy Hub for chrome.
    pub enable_privacy_hub_for_chrome: bool,
    /// Flag to switch to KeyMint for T+.
    pub arc_switch_to_keymint: bool,
    /// Flag that indicates whether ARC is already signed in.
    pub arc_signed_in: bool,
}

/// Play Store auto-update mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayStoreAutoUpdate {
    /// Play Store auto-update is left unchanged.
    #[default]
    AutoUpdateDefault = 0,
    /// Play Store auto-update is forced to on.
    AutoUpdateOn,
    /// Play Store auto-update is forced to off.
    AutoUpdateOff,
}

/// Dalvik memory profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DalvikMemoryProfile {
    /// Default dalvik memory profile suitable for all devices.
    #[default]
    Default = 0,
    /// Dalvik memory profile suitable for 4G devices.
    M4G,
    /// Dalvik memory profile suitable for 8G devices.
    M8G,
    /// Dalvik memory profile suitable for 16G devices.
    M16G,
}

/// Mode of ureadahead on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HostUreadaheadMode {
    /// By default, ureadahead is in readahead mode.
    #[default]
    ModeReadahead = 0,
    /// Ureadahead is in generate mode.
    ModeGenerate = 1,
    /// Ureadahead is in disabled mode.
    ModeDisabled = 2,
}

impl Default for StartParams {
    fn default() -> Self {
        Self {
            native_bridge_experiment: false,
            lcd_density: -1,
            play_store_auto_update: PlayStoreAutoUpdate::AutoUpdateDefault,
            dalvik_memory_profile: DalvikMemoryProfile::Default,
            host_ureadahead_mode: HostUreadaheadMode::ModeReadahead,
            disable_media_store_maintenance: false,
            disable_download_provider: false,
            use_dev_caches: false,
            num_cores_disabled: 0,
            arc_generate_play_auto_install: false,
            enable_tts_caching: false,
            use_virtio_blk_data: false,
            enable_privacy_hub_for_chrome: false,
            arc_switch_to_keymint: false,
            arc_signed_in: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_header() {
        let params = StartParams::default();
        assert_eq!(params.lcd_density, -1);
        assert_eq!(
            params.play_store_auto_update,
            PlayStoreAutoUpdate::AutoUpdateDefault
        );
        assert_eq!(params.dalvik_memory_profile, DalvikMemoryProfile::Default);
        assert_eq!(
            params.host_ureadahead_mode,
            HostUreadaheadMode::ModeReadahead
        );
        assert_eq!(params.num_cores_disabled, 0);
        assert!(!params.arc_signed_in);
    }

    #[test]
    fn enum_values_match_the_header() {
        assert_eq!(PlayStoreAutoUpdate::AutoUpdateOn as i32, 1);
        assert_eq!(PlayStoreAutoUpdate::AutoUpdateOff as i32, 2);
        assert_eq!(DalvikMemoryProfile::M16G as i32, 3);
        assert_eq!(HostUreadaheadMode::ModeDisabled as i32, 2);
    }
}
