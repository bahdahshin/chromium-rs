// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/audio_devices_pref_handler_stub.h` and
//! `.cc`.
//!
//! [`AudioDevicesPrefHandlerStub`] keeps the preferences in memory. It is used for
//! tests. Its methods take `&self`, as the trait does, so the state is in
//! `RefCell`s.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s1::audio_device::{AudioDevice, AudioDeviceList, USER_PRIORITY_NONE};
use chromeos_ash_s1::audio_device_id::{
    get_device_id_string, get_device_set_id_string, parse_device_id,
};
use chromeos_ash_s1::audio_devices_pref_handler::{
    AudioDevicesPrefHandler, DEFAULT_OUTPUT_VOLUME_PERCENT,
};
use chromeos_ash_s1::audio_pref_observer::AudioPrefObserver;
use chromium_base::observers::ObserverList;
use chromium_base::value::{List, Value};

/// `AudioDevicesPrefHandlerStub::DeviceState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceState {
    pub active: bool,
    pub activate_by_user: bool,
}

/// `AudioDevicesPrefHandlerStub::AudioDevicePreferenceSetMap`: the ids of a
/// device set, to the id of the preferred device.
pub type AudioDevicePreferenceSetMap = BTreeMap<String, String>;

/// `AudioDevicesPrefHandlerStub`.
#[derive(Default)]
pub struct AudioDevicesPrefHandlerStub {
    audio_device_mute_map: RefCell<BTreeMap<u64, bool>>,
    audio_device_volume_gain_map: RefCell<BTreeMap<u64, f64>>,
    audio_device_state_map: RefCell<BTreeMap<u64, DeviceState>>,
    user_priority_map: RefCell<BTreeMap<u64, i32>>,
    device_preference_set_map: RefCell<AudioDevicePreferenceSetMap>,
    most_recent_activated_device_id_list: RefCell<List>,
    observers: ObserverList<dyn AudioPrefObserver>,
    is_audio_output_allowed: RefCell<bool>,
    voice_isolation_state: RefCell<bool>,
    voice_isolation_preferred_effect: RefCell<u32>,
    krisp_noise_cancellation_state: RefCell<bool>,
    force_respect_ui_gains: RefCell<bool>,
    hfp_mic_sr: RefCell<bool>,
    spatial_audio: RefCell<bool>,
}

impl AudioDevicesPrefHandlerStub {
    /// The constructor. Audio output is allowed, and every other state is off.
    pub fn new() -> Self {
        Self {
            is_audio_output_allowed: RefCell::new(true),
            ..Default::default()
        }
    }

    /// `SetAudioOutputAllowedValue`: sets the value, then calls every observer's
    /// `OnAudioPolicyPrefChanged`.
    pub fn set_audio_output_allowed_value(&self, is_audio_output_allowed: bool) {
        *self.is_audio_output_allowed.borrow_mut() = is_audio_output_allowed;
        self.observers
            .notify(|observer| observer.on_audio_policy_pref_changed());
    }

    /// `GetDevicePreferenceSetMap()`. It returns a copy of the map.
    pub fn get_device_preference_set_map(&self) -> AudioDevicePreferenceSetMap {
        self.device_preference_set_map.borrow().clone()
    }

    /// `GetUserPriority`: the user priority of the device, or `USER_PRIORITY_NONE`.
    fn user_priority(&self, device: &AudioDevice) -> i32 {
        self.user_priority_map
            .borrow()
            .get(&device.stable_device_id)
            .copied()
            .unwrap_or(USER_PRIORITY_NONE as i32)
    }
}

impl AudioDevicesPrefHandler for AudioDevicesPrefHandlerStub {
    fn get_output_volume_value(&self, device: Option<&AudioDevice>) -> f64 {
        let Some(device) = device else {
            return DEFAULT_OUTPUT_VOLUME_PERCENT;
        };
        self.audio_device_volume_gain_map
            .borrow()
            .get(&device.stable_device_id)
            .copied()
            .unwrap_or(DEFAULT_OUTPUT_VOLUME_PERCENT)
    }

    /// `GetInputGainValue`. Without a device, the result is the output default.
    fn get_input_gain_value(&self, device: Option<&AudioDevice>) -> f64 {
        let stored = device.and_then(|device| {
            self.audio_device_volume_gain_map
                .borrow()
                .get(&device.stable_device_id)
                .copied()
        });
        match (stored, device) {
            (Some(value), _) => value,
            (None, Some(device)) if device.is_input => 50.0,
            _ => DEFAULT_OUTPUT_VOLUME_PERCENT,
        }
    }

    fn set_volume_gain_value(&self, device: &AudioDevice, value: f64) {
        self.audio_device_volume_gain_map
            .borrow_mut()
            .insert(device.stable_device_id, value);
    }

    fn get_mute_value(&self, device: &AudioDevice) -> bool {
        self.audio_device_mute_map
            .borrow()
            .get(&device.stable_device_id)
            .copied()
            .unwrap_or(false)
    }

    fn set_mute_value(&self, device: &AudioDevice, mute_on: bool) {
        self.audio_device_mute_map
            .borrow_mut()
            .insert(device.stable_device_id, mute_on);
    }

    fn set_device_active(&self, device: &AudioDevice, active: bool, activate_by_user: bool) {
        let state = DeviceState {
            active,
            activate_by_user,
        };
        self.audio_device_state_map
            .borrow_mut()
            .insert(device.stable_device_id, state);
    }

    fn get_device_active(&self, device: &AudioDevice) -> Option<(bool, bool)> {
        self.audio_device_state_map
            .borrow()
            .get(&device.stable_device_id)
            .map(|state| (state.active, state.activate_by_user))
    }

    fn set_user_priority_higher_than(&self, target: &AudioDevice, base: Option<&AudioDevice>) {
        let t = self.user_priority(target);
        let b = base.map_or(0, |base| self.user_priority(base));

        // Do nothing if `target` already has a higher priority than `base`.
        if t > b {
            return;
        }

        let mut map = self.user_priority_map.borrow_mut();
        if t != USER_PRIORITY_NONE as i32 {
            // before: [. . . t - - - b . . .]
            // after:  [. . . - - - b t . . .]
            for priority in map.values_mut() {
                if *priority > t && *priority <= b {
                    *priority = priority.saturating_sub(1);
                }
            }
            map.insert(target.stable_device_id, b);
        } else {
            // before: [. . . b + + +]
            // after : [. . . b t + + +]
            for priority in map.values_mut() {
                debug_assert!(*priority > 0);
                if *priority > b {
                    *priority = priority.saturating_add(1);
                }
            }
            map.insert(target.stable_device_id, b.saturating_add(1));
        }
    }

    fn get_user_priority(&self, device: &AudioDevice) -> i32 {
        self.user_priority(device)
    }

    fn drop_least_recently_seen_devices(
        &self,
        _connected_devices: &[AudioDevice],
        _keep_devices: usize,
    ) {
    }

    fn get_voice_isolation_state(&self) -> bool {
        *self.voice_isolation_state.borrow()
    }

    fn set_voice_isolation_state(&self, voice_isolation_state: bool) {
        *self.voice_isolation_state.borrow_mut() = voice_isolation_state;
    }

    fn get_voice_isolation_preferred_effect(&self) -> u32 {
        *self.voice_isolation_preferred_effect.borrow()
    }

    fn set_voice_isolation_preferred_effect(&self, effect: u32) {
        *self.voice_isolation_preferred_effect.borrow_mut() = effect;
    }

    fn get_krisp_noise_cancellation_state(&self) -> bool {
        *self.krisp_noise_cancellation_state.borrow()
    }

    fn set_krisp_noise_cancellation_state(&self, krisp_noise_cancellation_state: bool) {
        *self.krisp_noise_cancellation_state.borrow_mut() = krisp_noise_cancellation_state;
    }

    fn get_noise_cancellation_state(&self) -> bool {
        self.get_voice_isolation_state()
    }

    fn set_noise_cancellation_state(&self, noise_cancellation_state: bool) {
        self.set_voice_isolation_state(noise_cancellation_state);
    }

    fn get_style_transfer_state(&self) -> bool {
        self.get_voice_isolation_state()
    }

    fn set_style_transfer_state(&self, style_transfer_state: bool) {
        self.set_voice_isolation_state(style_transfer_state);
    }

    fn get_audio_output_allowed_value(&self) -> bool {
        *self.is_audio_output_allowed.borrow()
    }

    fn add_audio_pref_observer(&self, observer: &Rc<dyn AudioPrefObserver>) {
        self.observers.add(observer);
    }

    fn remove_audio_pref_observer(&self, observer: &Rc<dyn AudioPrefObserver>) {
        self.observers.remove(observer);
    }

    fn get_force_respect_ui_gains_state(&self) -> bool {
        *self.force_respect_ui_gains.borrow()
    }

    fn set_force_respect_ui_gains_state(&self, force_respect_ui_gains: bool) {
        *self.force_respect_ui_gains.borrow_mut() = force_respect_ui_gains;
    }

    fn get_hfp_mic_sr_state(&self) -> bool {
        *self.hfp_mic_sr.borrow()
    }

    fn set_hfp_mic_sr_state(&self, hfp_mic_sr_state: bool) {
        *self.hfp_mic_sr.borrow_mut() = hfp_mic_sr_state;
    }

    fn get_spatial_audio_state(&self) -> bool {
        *self.spatial_audio.borrow()
    }

    fn set_spatial_audio_state(&self, spatial_audio: bool) {
        *self.spatial_audio.borrow_mut() = spatial_audio;
    }

    fn get_preferred_device_from_preference_set(
        &self,
        _is_input: bool,
        devices: &AudioDeviceList,
    ) -> Option<u64> {
        let ids = get_device_set_id_string(devices);
        let map = self.device_preference_set_map.borrow();
        let preferred = map.get(&ids)?;
        parse_device_id(preferred)
    }

    fn update_device_preference_set(
        &self,
        devices: &AudioDeviceList,
        preferred_device: &AudioDevice,
    ) {
        let ids = get_device_set_id_string(devices);
        self.device_preference_set_map
            .borrow_mut()
            .insert(ids, get_device_id_string(preferred_device));
    }

    /// `GetMostRecentActivatedDeviceIdList`: the list is the same for inputs and
    /// outputs. It returns a copy of the list.
    fn get_most_recent_activated_device_id_list(&self, _is_input: bool) -> List {
        self.most_recent_activated_device_id_list.borrow().clone()
    }

    fn update_most_recent_activated_device_id_list(&self, device: &AudioDevice) {
        let target_device_id = get_device_id_string(device);
        let mut list = self.most_recent_activated_device_id_list.borrow_mut();
        // Remove the first entry for this device, if there is one.
        let position = list
            .iter()
            .position(|value| matches!(value, Value::String(id) if *id == target_device_id));
        if let Some(position) = position {
            list.remove(position);
        }
        // Add this device to the end of the list.
        list.push(Value::String(target_device_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: u64, is_input: bool) -> AudioDevice {
        AudioDevice {
            is_input,
            stable_device_id: id,
            stable_device_id_version: 1,
            ..Default::default()
        }
    }

    #[test]
    fn volume_defaults_to_output_default_for_unknown_devices() {
        let stub = AudioDevicesPrefHandlerStub::new();
        let output = device(1, false);
        assert_eq!(stub.get_output_volume_value(Some(&output)), 75.0);
        assert_eq!(stub.get_output_volume_value(None), 75.0);
        assert_eq!(stub.get_input_gain_value(Some(&device(2, true))), 50.0);
        assert_eq!(stub.get_input_gain_value(Some(&output)), 75.0);
        stub.set_volume_gain_value(&output, 33.0);
        assert_eq!(stub.get_output_volume_value(Some(&output)), 33.0);
        assert_eq!(stub.get_input_gain_value(Some(&output)), 33.0);
    }

    #[test]
    fn device_active_is_none_until_set() {
        let stub = AudioDevicesPrefHandlerStub::new();
        let d = device(5, false);
        assert_eq!(stub.get_device_active(&d), None);
        stub.set_device_active(&d, true, false);
        assert_eq!(stub.get_device_active(&d), Some((true, false)));
    }

    #[test]
    fn audio_output_allowed_notifies_observers() {
        struct Counter(RefCell<u32>);
        impl AudioPrefObserver for Counter {
            fn on_audio_policy_pref_changed(&self) {
                *self.0.borrow_mut() += 1;
            }
            fn on_voice_isolation_pref_changed(&self) {}
        }
        let stub = AudioDevicesPrefHandlerStub::new();
        assert!(stub.get_audio_output_allowed_value());
        let counter: Rc<dyn AudioPrefObserver> = Rc::new(Counter(RefCell::new(0)));
        stub.add_audio_pref_observer(&counter);
        stub.set_audio_output_allowed_value(false);
        assert!(!stub.get_audio_output_allowed_value());
        stub.remove_audio_pref_observer(&counter);
        stub.set_audio_output_allowed_value(true);
    }

    #[test]
    fn user_priority_moves_target_above_base() {
        let stub = AudioDevicesPrefHandlerStub::new();
        let a = device(1, false);
        let b = device(2, false);
        // Neither device has a priority yet: `a` gets the minimum, then `b` is
        // placed higher than `a`.
        stub.set_user_priority_higher_than(&a, None);
        assert_eq!(stub.get_user_priority(&a), 1);
        stub.set_user_priority_higher_than(&b, Some(&a));
        assert_eq!(stub.get_user_priority(&b), 2);
        assert_eq!(stub.get_user_priority(&a), 1);
        // `a` moves above `b`, so `b` drops to the priority below `a`'s old one.
        stub.set_user_priority_higher_than(&a, Some(&b));
        assert_eq!(stub.get_user_priority(&a), 2);
        assert_eq!(stub.get_user_priority(&b), 1);
    }

    #[test]
    fn most_recent_list_moves_device_to_end() {
        let stub = AudioDevicesPrefHandlerStub::new();
        let a = device(1, false);
        let b = device(2, false);
        stub.update_most_recent_activated_device_id_list(&a);
        stub.update_most_recent_activated_device_id_list(&b);
        stub.update_most_recent_activated_device_id_list(&a);
        let list = stub.get_most_recent_activated_device_id_list(false);
        let expected = vec![
            Value::String(get_device_id_string(&b)),
            Value::String(get_device_id_string(&a)),
        ];
        assert_eq!(list, expected);
    }
}
