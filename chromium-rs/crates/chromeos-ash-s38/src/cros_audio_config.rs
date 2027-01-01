// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/audio/cros_audio_config.h` and `.cc`.
//!
//! The C++ `CrosAudioConfig` implements only `ObserveAudioSystemProperties` of the
//! `mojom::CrosAudioConfig` interface. The subclass implements the rest, and supplies
//! the current state through the protected virtual methods, which here are
//! [`AudioStateSource`]. In Rust the subclass implements `mojom::CrosAudioConfig`
//! itself, and forwards `observe_audio_system_properties` to this struct.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, Remote};
use chromium_mojom::chromeos::ash::components::audio::public::mojom::cros_audio_config as mojom;
use mojom::{
    AudioDevice, AudioSystemProperties, AudioSystemPropertiesObserver, MuteState,
    VoiceIsolationUIAppearance,
};

/// The protected virtual methods of `CrosAudioConfig`: the current audio state.
pub trait AudioStateSource {
    fn get_output_volume_percent(&self) -> u8;
    fn get_input_gain_percent(&self) -> u8;
    fn get_output_mute_state(&self) -> MuteState;
    /// Returns `(output_devices, input_devices)`.
    fn get_audio_devices(&self) -> (Vec<AudioDevice>, Vec<AudioDevice>);
    fn get_input_mute_state(&self) -> MuteState;
    fn get_voice_isolation_ui_appearance(&self) -> VoiceIsolationUIAppearance;
}

/// Implements the CrosAudioConfig API, which supports the audio system UI on
/// Chrome OS, providing and allowing configuration of system audio settings.
pub struct CrosAudioConfig<S: AudioStateSource> {
    source: S,
    receivers: ReceiverSet<dyn mojom::CrosAudioConfig>,
    observers: RefCell<Vec<Remote<dyn AudioSystemPropertiesObserver>>>,
}

impl<S: AudioStateSource> CrosAudioConfig<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            receivers: ReceiverSet::default(),
            observers: RefCell::new(Vec::new()),
        }
    }

    /// `ObserveAudioSystemProperties`: keeps `observer`, and sends it the
    /// current properties at once.
    pub fn observe_audio_system_properties(
        &self,
        observer: PendingRemote<dyn AudioSystemPropertiesObserver>,
    ) {
        let remote = observer.bind();
        let properties = self.get_audio_system_properties();
        remote.call(move |observer| observer.on_properties_updated(properties));
        self.observers.borrow_mut().push(remote);
    }

    /// `GetAudioSystemProperties`: the current state of the audio system.
    pub fn get_audio_system_properties(&self) -> AudioSystemProperties {
        let output_volume_percent = self.source.get_output_volume_percent();
        let input_gain_percent = self.source.get_input_gain_percent();
        let output_mute_state = self.source.get_output_mute_state();
        let input_mute_state = self.source.get_input_mute_state();
        let voice_isolation_ui_appearance = self.source.get_voice_isolation_ui_appearance();
        let (output_devices, input_devices) = self.source.get_audio_devices();
        AudioSystemProperties {
            output_devices,
            output_volume_percent,
            input_gain_percent,
            output_mute_state,
            input_devices,
            input_mute_state,
            voice_isolation_ui_appearance,
        }
    }

    /// `BindPendingReceiver`. `target` is the implementation of
    /// `mojom::CrosAudioConfig` that the receiver calls. It must not own this
    /// object, so that the receiver set does not keep it alive.
    pub fn bind_pending_receiver(
        &self,
        target: Rc<dyn mojom::CrosAudioConfig>,
        pending_receiver: PendingReceiver<dyn mojom::CrosAudioConfig>,
    ) {
        self.receivers.add(target, pending_receiver);
    }

    /// `NotifyObserversAudioSystemPropertiesChanged`. Observers whose pipe has
    /// closed are dropped first.
    pub fn notify_observers_audio_system_properties_changed(&self) {
        let mut observers = self.observers.borrow_mut();
        observers.retain(Remote::is_connected);
        for observer in observers.iter() {
            let properties = self.get_audio_system_properties();
            observer.call(move |observer| observer.on_properties_updated(properties));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojom::{AudioDeviceType, AudioEffectState, AudioEffectType};

    struct FakeSource;

    impl AudioStateSource for FakeSource {
        fn get_output_volume_percent(&self) -> u8 {
            42
        }
        fn get_input_gain_percent(&self) -> u8 {
            17
        }
        fn get_output_mute_state(&self) -> MuteState {
            MuteState::default()
        }
        fn get_audio_devices(&self) -> (Vec<AudioDevice>, Vec<AudioDevice>) {
            let output = AudioDevice {
                id: 1,
                display_name: "Speaker".to_owned(),
                is_active: true,
                device_type: AudioDeviceType::default(),
                noise_cancellation_state: AudioEffectState::default(),
                ..AudioDevice::default()
            };
            (vec![output], Vec::new())
        }
        fn get_input_mute_state(&self) -> MuteState {
            MuteState::default()
        }
        fn get_voice_isolation_ui_appearance(&self) -> VoiceIsolationUIAppearance {
            VoiceIsolationUIAppearance {
                toggle_type: AudioEffectType::default(),
                effect_mode_options: 0,
                show_effect_fallback_message: false,
            }
        }
    }

    #[test]
    fn properties_come_from_the_source() {
        let config = CrosAudioConfig::new(FakeSource);
        let properties = config.get_audio_system_properties();
        assert_eq!(properties.output_volume_percent, 42);
        assert_eq!(properties.input_gain_percent, 17);
        assert_eq!(properties.output_devices.len(), 1);
        assert_eq!(properties.output_devices[0].id, 1);
        assert!(properties.input_devices.is_empty());
    }
}
