// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/audio_devices_pref_handler.h`.
//!
//! This file is an interface only. The implementation that reads and writes
//! the preferences is not in this slice, and the caller supplies it.
//!
//! The C++ class is reference counted and its methods are not `const`. Here
//! all methods take `&self`, and the implementation uses interior mutability.
//! The C++ out-parameters of `GetDeviceActive` become an `Option`, and
//! `GetMostRecentActivatedDeviceIdList` returns a copy of the list.

use std::rc::Rc;

use chromium_base::value::List;

use crate::audio_device::{AudioDevice, AudioDeviceList};
use crate::audio_pref_observer::AudioPrefObserver;

/// `AudioDevicesPrefHandler::kDefaultInputGainPercent`.
pub const DEFAULT_INPUT_GAIN_PERCENT: f64 = 50.0;
/// `AudioDevicesPrefHandler::kDefaultOutputVolumePercent`.
pub const DEFAULT_OUTPUT_VOLUME_PERCENT: f64 = 75.0;
/// `AudioDevicesPrefHandler::kDefaultHdmiOutputVolumePercent`.
pub const DEFAULT_HDMI_OUTPUT_VOLUME_PERCENT: f64 = 100.0;
/// `AudioDevicesPrefHandler::kDefaultBluetoothOutputVolumePercent`.
pub const DEFAULT_BLUETOOTH_OUTPUT_VOLUME_PERCENT: f64 = 25.0;
/// `AudioDevicesPrefHandler::kDefaultUsbOutputVolumePercent`.
pub const DEFAULT_USB_OUTPUT_VOLUME_PERCENT: f64 = 25.0;

/// `ash::AudioDevicesPrefHandler`.
pub trait AudioDevicesPrefHandler {
    /// Gets the audio output volume value from prefs for a device. Since we can
    /// only have either a gain or a volume for a device (depending on whether it
    /// is input or output), we don't really care which value it is.
    fn get_output_volume_value(&self, device: Option<&AudioDevice>) -> f64;

    fn get_input_gain_value(&self, device: Option<&AudioDevice>) -> f64;

    /// Sets the audio volume or gain value to prefs for a device.
    fn set_volume_gain_value(&self, device: &AudioDevice, value: f64);

    /// Reads the audio mute value from prefs for a device.
    fn get_mute_value(&self, device: &AudioDevice) -> bool;

    /// Sets the audio mute value to prefs for a device.
    fn set_mute_value(&self, device: &AudioDevice, mute_on: bool);

    /// Reads whether input voice isolation is on from profile prefs.
    fn get_voice_isolation_state(&self) -> bool;

    /// Sets the input voice isolation in profile prefs.
    fn set_voice_isolation_state(&self, voice_isolation_state: bool);

    fn get_voice_isolation_preferred_effect(&self) -> u32;

    fn set_voice_isolation_preferred_effect(&self, effect: u32);

    /// Reads whether input krisp noise cancellation is on from profile prefs.
    fn get_krisp_noise_cancellation_state(&self) -> bool;

    /// Sets the input krisp noise cancellation in profile prefs.
    fn set_krisp_noise_cancellation_state(&self, krisp_noise_cancellation_state: bool);

    /// Reads whether input noise cancellation is on from profile prefs.
    fn get_noise_cancellation_state(&self) -> bool;

    /// Sets the input noise cancellation in profile prefs.
    fn set_noise_cancellation_state(&self, noise_cancellation_state: bool);

    /// Reads whether input style transfer is on from profile prefs.
    fn get_style_transfer_state(&self) -> bool;

    /// Sets the input style transfer in profile prefs.
    fn set_style_transfer_state(&self, style_transfer_state: bool);

    /// Sets the device active state in prefs.
    /// Note: `activate_by_user` indicates whether `device` is set to active
    /// by user or by priority, and it only matters when `active` is true.
    fn set_device_active(&self, device: &AudioDevice, active: bool, activate_by_user: bool);

    /// Returns `None` if it fails to get device active state from prefs.
    /// Otherwise returns `Some((active, activate_by_user))`.
    /// Note: `activate_by_user` only matters when `active` is true.
    fn get_device_active(&self, device: &AudioDevice) -> Option<(bool, bool)>;

    /// Sets the user priority of `target` to be one level higher than `base`.
    /// Given the user priorities ranking as: [.., target, ..., base, A, B]
    /// After applying this function, the new ranking of user priorities will be
    /// [.., base, target, A, B].
    /// If both target and base have `USER_PRIORITY_NONE`, set the target's user
    /// priority to `USER_PRIORITY_MIN`.
    /// If base is `None`, assign a minimal priority to `target`.
    /// Do nothing if target already has a higher user priority.
    fn set_user_priority_higher_than(&self, target: &AudioDevice, base: Option<&AudioDevice>);

    /// Reads the user priority from prefs.
    fn get_user_priority(&self, device: &AudioDevice) -> i32;

    /// Gets the preferred device stable id given a set of devices from prefs.
    fn get_preferred_device_from_preference_set(
        &self,
        is_input: bool,
        devices: &AudioDeviceList,
    ) -> Option<u64>;

    /// Set `preferred_device` as the preferred device among a set of `devices`.
    fn update_device_preference_set(
        &self,
        devices: &AudioDeviceList,
        preferred_device: &AudioDevice,
    );

    /// Gets the most recent activated device id list from prefs.
    fn get_most_recent_activated_device_id_list(&self, is_input: bool) -> List;

    fn update_most_recent_activated_device_id_list(&self, device: &AudioDevice);

    /// Reads the audio output allowed value from prefs.
    fn get_audio_output_allowed_value(&self) -> bool;

    /// Adds an audio preference observer.
    fn add_audio_pref_observer(&self, observer: &Rc<dyn AudioPrefObserver>);

    /// Removes an audio preference observer.
    fn remove_audio_pref_observer(&self, observer: &Rc<dyn AudioPrefObserver>);

    /// Mark `connected_devices` as seen and drop the least recently seen devices
    /// if there are more than `keep_devices` stored in preferences.
    fn drop_least_recently_seen_devices(
        &self,
        connected_devices: &[AudioDevice],
        keep_devices: usize,
    );

    /// Reads whether input force respect ui gains is on from profile prefs.
    fn get_force_respect_ui_gains_state(&self) -> bool;

    /// Sets the input force respect ui gains in profile prefs.
    fn set_force_respect_ui_gains_state(&self, force_respect_ui_gains: bool);

    /// Reads whether hfp_mic_sr is on from profile prefs.
    fn get_hfp_mic_sr_state(&self) -> bool;

    /// Sets the hfp_mic_sr in profile prefs.
    fn set_hfp_mic_sr_state(&self, hfp_mic_sr_state: bool);

    /// Reads whether spatial audio is on from profile prefs.
    fn get_spatial_audio_state(&self) -> bool;

    /// Sets the spatial audio in profile prefs.
    fn set_spatial_audio_state(&self, spatial_audio: bool);
}
