// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/output_tapper.h` and `.cc`.
//!
//! The C++ keeps a raw pointer to the listener, which the caller owns. Here the
//! listener is an `Rc<RefCell<L>>`, which the tapper shares with the caller.
//! The listener is borrowed only while the provider is called.

use std::cell::RefCell;
use std::rc::Rc;

use net_url_request_s2::audio_device_description::AudioDeviceDescription;
use services_webnn_s1::audio_reference::{
    ReferenceOpenOutcome, ReferenceOutputListener, ReferenceSignalProvider,
};

/// `audio::OutputTapper`.
pub struct OutputTapper<L: ReferenceOutputListener> {
    active: bool,
    output_device_id: String,
    reference_signal_provider: Box<dyn ReferenceSignalProvider<Listener = L>>,
    listener: Rc<RefCell<L>>,
    log_callback: Rc<dyn Fn(&str)>,
}

impl<L: ReferenceOutputListener> OutputTapper<L> {
    /// `OutputTapper(std::unique_ptr<ReferenceSignalProvider>, Listener*,
    /// LogCallback)`.
    pub fn new(
        reference_signal_provider: Box<dyn ReferenceSignalProvider<Listener = L>>,
        listener: Rc<RefCell<L>>,
        log_callback: Rc<dyn Fn(&str)>,
    ) -> Self {
        Self {
            active: false,
            output_device_id: String::new(),
            reference_signal_provider,
            listener,
            log_callback,
        }
    }

    /// `SetOutputDeviceForAec()`. When the device changes and the tapper is
    /// active, it listens to the new device.
    pub fn set_output_device_for_aec(&mut self, output_device_id: &str) {
        if self.output_device_id == output_device_id
            || (AudioDeviceDescription::is_default_device(&self.output_device_id)
                && AudioDeviceDescription::is_default_device(output_device_id))
        {
            return;
        }
        self.output_device_id = output_device_id.to_owned();
        if self.active {
            self.start_listening();
        }
    }

    /// `Start()`: starts listening. The tapper must not be active (DCHECK).
    pub fn start(&mut self) -> ReferenceOpenOutcome {
        debug_assert!(!self.active);
        self.active = true;
        self.start_listening()
    }

    /// `Stop()`: stops listening. The tapper must be active (DCHECK).
    pub fn stop(&mut self) {
        debug_assert!(self.active);
        {
            let mut listener = self.listener.borrow_mut();
            self.reference_signal_provider
                .stop_listening(&mut *listener);
        }
        (self.log_callback)("OutputTapper: stop listening");
        self.active = false;
    }

    /// `StartListening()`. The tapper must be active (DCHECK).
    fn start_listening(&mut self) -> ReferenceOpenOutcome {
        debug_assert!(self.active);
        (self.log_callback)(&format!(
            "OutputTapper: listening to output device: {}",
            self.output_device_id
        ));
        let mut listener = self.listener.borrow_mut();
        self.reference_signal_provider
            .start_listening(&mut *listener, &self.output_device_id)
    }
}

impl<L: ReferenceOutputListener> Drop for OutputTapper<L> {
    /// `~OutputTapper()`: stops listening if the tapper is active.
    fn drop(&mut self) {
        if self.active {
            self.stop();
        }
    }
}
