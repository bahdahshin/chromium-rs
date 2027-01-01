// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/log_adapter.{h,cc}`, with the tests of the adapter.
//!
//! `LogAdapter` is a `media::AudioLog` that forwards every call over a Mojo
//! pipe to `media::mojom::AudioLog`. The C++ `mojo::Remote` is
//! `chromium_mojom::bindings::Remote`, and the conversion of `media::AudioParameters`
//! to the mojom struct is `audio_parameters_to_mojom`.

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::media::mojo::mojom::audio_logging::AudioLog as MojomAudioLog;
use media_base_s1::audio_parameters::AudioParameters;
use media_mojo_s2::audio_logging::AudioLog;
use services_network_s18::audio_parameters_mojom_traits::audio_parameters_to_mojom;

/// `audio::LogAdapter`: forwards the events of `media::AudioLog` to the mojom
/// `AudioLog` of the remote end.
pub struct LogAdapter {
    audio_log: Remote<dyn MojomAudioLog>,
}

impl LogAdapter {
    /// The constructor. The remote is bound to this adapter.
    pub fn new(audio_log: PendingRemote<dyn MojomAudioLog>) -> Self {
        Self {
            audio_log: audio_log.bind(),
        }
    }
}

impl AudioLog for LogAdapter {
    fn on_created(&mut self, params: &AudioParameters, device_id: &str) {
        let params = audio_parameters_to_mojom(params);
        let device_id = device_id.to_string();
        self.audio_log
            .call(move |audio_log| audio_log.on_created(params, device_id));
    }

    fn on_started(&mut self) {
        self.audio_log.call(|audio_log| audio_log.on_started());
    }

    fn on_stopped(&mut self) {
        self.audio_log.call(|audio_log| audio_log.on_stopped());
    }

    fn on_closed(&mut self) {
        self.audio_log.call(|audio_log| audio_log.on_closed());
    }

    fn on_error(&mut self) {
        self.audio_log.call(|audio_log| audio_log.on_error());
    }

    fn on_set_volume(&mut self, volume: f64) {
        self.audio_log
            .call(move |audio_log| audio_log.on_set_volume(volume));
    }

    fn on_processing_state_changed(&mut self, message: &str) {
        let message = message.to_string();
        self.audio_log
            .call(move |audio_log| audio_log.on_processing_state_changed(message));
    }

    fn on_log_message(&mut self, message: &str) {
        let message = message.to_string();
        self.audio_log
            .call(move |audio_log| audio_log.on_log_message(message));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use chromium_mojom::media::mojo::mojom::audio_parameters::AudioParameters as MojomAudioParameters;
    use media_base_s1::audio_parameters::{AudioParameters, Format};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The calls that the remote end receives, as text.
    #[derive(Default)]
    struct RecordingAudioLog {
        calls: RefCell<Vec<String>>,
        params: RefCell<Vec<MojomAudioParameters>>,
    }

    impl MojomAudioLog for RecordingAudioLog {
        fn on_created(&self, params: MojomAudioParameters, device_id: String) {
            self.calls
                .borrow_mut()
                .push(format!("on_created {device_id}"));
            self.params.borrow_mut().push(params);
        }

        fn on_started(&self) {
            self.calls.borrow_mut().push("on_started".to_string());
        }

        fn on_stopped(&self) {
            self.calls.borrow_mut().push("on_stopped".to_string());
        }

        fn on_closed(&self) {
            self.calls.borrow_mut().push("on_closed".to_string());
        }

        fn on_error(&self) {
            self.calls.borrow_mut().push("on_error".to_string());
        }

        fn on_set_volume(&self, volume: f64) {
            self.calls
                .borrow_mut()
                .push(format!("on_set_volume {volume}"));
        }

        fn on_processing_state_changed(&self, message: String) {
            self.calls
                .borrow_mut()
                .push(format!("on_processing_state_changed {message}"));
        }

        fn on_log_message(&self, message: String) {
            self.calls
                .borrow_mut()
                .push(format!("on_log_message {message}"));
        }
    }

    /// Makes an adapter whose remote end is `remote_end`, bound to this test's
    /// queue. The receiver is kept by the test so that the pipe stays open.
    fn adapter_and_receiver(
        queue: &TaskQueue,
        remote_end: Rc<RecordingAudioLog>,
    ) -> (LogAdapter, Receiver<dyn MojomAudioLog>) {
        let (pending_remote, pending_receiver) = pipe::<dyn MojomAudioLog>(queue);
        let receiver = pending_receiver.bind(remote_end);
        (LogAdapter::new(pending_remote), receiver)
    }

    #[test]
    fn every_call_is_forwarded_in_order() {
        let queue = TaskQueue::default();
        let recording = Rc::new(RecordingAudioLog::default());
        let (mut adapter, _receiver) = adapter_and_receiver(&queue, recording.clone());

        adapter.on_started();
        adapter.on_stopped();
        adapter.on_closed();
        adapter.on_error();
        adapter.on_set_volume(0.5);
        adapter.on_processing_state_changed("processing");
        adapter.on_log_message("message");
        queue.run_until_idle();

        assert_eq!(
            *recording.calls.borrow(),
            vec![
                "on_started".to_string(),
                "on_stopped".to_string(),
                "on_closed".to_string(),
                "on_error".to_string(),
                "on_set_volume 0.5".to_string(),
                "on_processing_state_changed processing".to_string(),
                "on_log_message message".to_string(),
            ]
        );
    }

    #[test]
    fn on_created_forwards_the_device_id_and_the_parameters() {
        let queue = TaskQueue::default();
        let recording = Rc::new(RecordingAudioLog::default());
        let (mut adapter, _receiver) = adapter_and_receiver(&queue, recording.clone());

        let params = AudioParameters::new(
            Format::PcmLinear,
            media_base_s1::channel_layout::ChannelLayoutConfig::stereo(),
            48_000,
            480,
        );
        adapter.on_created(&params, "device-1");
        queue.run_until_idle();

        assert_eq!(
            *recording.calls.borrow(),
            vec!["on_created device-1".to_string()]
        );
        let sent = recording.params.borrow();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].sample_rate, 48_000);
        assert_eq!(sent[0].frames_per_buffer, 480);
        assert_eq!(sent[0], audio_parameters_to_mojom(&params));
    }

    #[test]
    fn calls_after_the_receiver_is_dropped_are_dropped() {
        let queue = TaskQueue::default();
        let recording = Rc::new(RecordingAudioLog::default());
        let (mut adapter, receiver) = adapter_and_receiver(&queue, recording.clone());
        drop(receiver);
        adapter.on_started();
        queue.run_until_idle();
        assert!(recording.calls.borrow().is_empty());
    }
}
