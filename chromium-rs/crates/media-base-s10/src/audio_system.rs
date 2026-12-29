// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_system.h` and `.cc`: the interface that gives
//! the audio devices and their parameters.
//!
//! The C++ `base::OnceCallback` values become boxed `FnOnce` values.

use std::rc::Rc;

use media_base_s1::audio_parameters::AudioParameters;
use net_url_request_s2::audio_device_description::{
    AudioDeviceDescription, AudioDeviceDescriptions, LocalizedAudioStrings,
};

/// `AudioSystem::OnAudioParamsCallback`.
pub type OnAudioParamsCallback = Box<dyn FnOnce(Option<AudioParameters>)>;

/// `AudioSystem::OnDeviceIdCallback`.
pub type OnDeviceIdCallback = Box<dyn FnOnce(Option<String>)>;

/// `AudioSystem::OnInputDeviceInfoCallback`.
pub type OnInputDeviceInfoCallback = Box<dyn FnOnce(Option<AudioParameters>, Option<String>)>;

/// `AudioSystem::OnBoolCallback`.
pub type OnBoolCallback = Box<dyn FnOnce(bool)>;

/// `AudioSystem::OnDeviceDescriptionsCallback`.
pub type OnDeviceDescriptionsCallback = Box<dyn FnOnce(AudioDeviceDescriptions)>;

/// `AudioSystem`.
pub trait AudioSystem {
    /// `AudioSystem::GetInputStreamParameters`.
    fn get_input_stream_parameters(&mut self, device_id: &str, on_params_cb: OnAudioParamsCallback);

    /// `AudioSystem::GetOutputStreamParameters`.
    fn get_output_stream_parameters(
        &mut self,
        device_id: &str,
        on_params_cb: OnAudioParamsCallback,
    );

    /// `AudioSystem::HasInputDevices`.
    fn has_input_devices(&mut self, on_has_devices_cb: OnBoolCallback);

    /// `AudioSystem::HasOutputDevices`.
    fn has_output_devices(&mut self, on_has_devices_cb: OnBoolCallback);

    /// `AudioSystem::GetDeviceDescriptions`.
    fn get_device_descriptions(
        &mut self,
        for_input: bool,
        on_descriptions_cb: OnDeviceDescriptionsCallback,
    );

    /// `AudioSystem::GetAssociatedOutputDeviceID`.
    fn get_associated_output_device_id(
        &mut self,
        input_device_id: &str,
        on_device_id_cb: OnDeviceIdCallback,
    );

    /// `AudioSystem::GetInputDeviceInfo`.
    fn get_input_device_info(
        &mut self,
        input_device_id: &str,
        on_input_device_info_cb: OnInputDeviceInfoCallback,
    );
}

/// `AudioSystem::WrapCallbackWithDeviceNameLocalization`: the callback gets the
/// descriptions after the localized default and communications names are
/// added. The C++ uses the built in strings, which `strings` provides here.
pub fn wrap_callback_with_device_name_localization(
    strings: Rc<dyn LocalizedAudioStrings>,
    callback: OnDeviceDescriptionsCallback,
) -> OnDeviceDescriptionsCallback {
    Box::new(move |mut descriptions: AudioDeviceDescriptions| {
        AudioDeviceDescription::localize_device_descriptions(&*strings, &mut descriptions);
        callback(descriptions);
    })
}
