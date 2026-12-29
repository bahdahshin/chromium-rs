// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/audio_injector.{h,cc}`, except the Linux
//! `IsSupported` and `Create`, which dispatch to `PipewireAudioInjector`. That
//! class is in no crate yet, so the factory belongs to the caller.

use std::cell::RefCell;
use std::rc::Weak;

use remoting_base_s2::protocol::audio_sample_info::AudioSampleInfo;

/// Receives the consumer changes of an audio injector (`AudioInjector::Delegate`).
pub trait AudioInjectorDelegate {
    /// Called whenever the number of active consumers changes from 0 to >=1, or
    /// from >=1 to 0. This may be used to, e.g., only enable the microphone on
    /// the client side if there is an app that is hooked up to the virtual input
    /// device.
    fn on_audio_injector_consumers_changed(&mut self, has_consumers: bool);
}

/// A class for injecting audio streams from a FIFO buffer into a virtual audio
/// input device.
pub trait AudioInjector {
    /// Starts pumping audio from the reader into the virtual audio input device.
    fn start(&mut self, delegate: Weak<RefCell<dyn AudioInjectorDelegate>>) -> bool;

    /// Sets the sample rate and channels for the injected audio stream. When
    /// this method is called, the writer stops writing to the buffer until
    /// `done` is called. If `done` is called with true, writing resumes with
    /// samples in the new format. If called with false, writing remains paused
    /// until a supported format is set.
    fn set_sample_info(&mut self, info: &AudioSampleInfo, done: Box<dyn FnOnce(bool)>);

    /// A weak pointer to this injector.
    fn get_weak_ptr(&self) -> Weak<RefCell<dyn AudioInjector>>;
}
