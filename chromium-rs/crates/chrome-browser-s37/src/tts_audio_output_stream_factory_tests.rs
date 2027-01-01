// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `tts_audio_output_stream_factory.rs`. They port
//! `chrome/browser/speech/extension_api/tts_audio_output_stream_factory_unittest.cc`.
//!
//! The audio service is a fake `AudioStreamFactory` that records the calls it
//! gets. The C++ `FakeStreamFactory` and `BadMessageListener` become the
//! [`FakeStreamFactory`] and [`RecordingReporter`] of this file.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::media::mojo::mojom::audio_data_pipe::ReadWriteAudioDataPipe;
use chromium_mojom::media::mojo::mojom::audio_input_stream::{
    AudioInputStream, AudioInputStreamClient, AudioInputStreamObserver,
};
use chromium_mojom::media::mojo::mojom::audio_logging::AudioLog;
use chromium_mojom::media::mojo::mojom::audio_output_stream::{
    AudioOutputStream, AudioOutputStreamObserver, DeviceSwitchInterface,
};
use chromium_mojom::media::mojo::mojom::audio_parameters::{
    AudioLatencyType, AudioParameters, AudioParametersFormat,
};
use chromium_mojom::media::mojo::mojom::audio_processing::AudioProcessingConfig;
use chromium_mojom::media::mojo::mojom::audio_stream_factory::{AudioStreamFactory, LocalMuter};
use chromium_mojom::media::mojo::mojom::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;

use crate::tts_audio_output_stream_factory::{BadMessageReporter, TtsAudioOutputStreamFactory};

/// `media::AudioParameters(AUDIO_PCM_LOW_LATENCY, layout, sample_rate, frames)`.
fn audio_params(layout: ChannelLayout, sample_rate: i32, frames: i32) -> AudioParameters {
    AudioParameters {
        format: AudioParametersFormat::kPcmLowLatency,
        channel_layout_config: ChannelLayoutConfig::PredefinedLayout(layout),
        sample_rate,
        frames_per_buffer: frames,
        effects: 0,
        mic_positions: Vec::new(),
        latency_tag: AudioLatencyType::kExactMs,
        hardware_capabilities: None,
    }
}

fn token(high: u64, low: u64) -> UnguessableToken {
    UnguessableToken { high, low }
}

/// `BadMessageListener`: records the reports of `ReportBadMessage()`.
#[derive(Default)]
struct RecordingReporter {
    bad_messages: RefCell<Vec<String>>,
}

impl BadMessageReporter for RecordingReporter {
    fn report_bad_message(&self, message: &str) {
        self.bad_messages.borrow_mut().push(message.to_string());
    }
}

/// `MockAudioServiceStreamFactory`: an audio service that records
/// `CreateOutputStream` calls, and otherwise does nothing.
struct FakeStreamFactory {
    receiver: RefCell<Option<Receiver<dyn AudioStreamFactory>>>,
    output_calls: RefCell<Vec<(String, UnguessableToken)>>,
    remote_closed: Rc<Cell<bool>>,
}

impl FakeStreamFactory {
    /// `MakeRemote()`: a remote that calls this fake.
    fn new(queue: &TaskQueue) -> (Rc<Self>, PendingRemote<dyn AudioStreamFactory>) {
        let (remote, receiver_end) = bindings::pipe::<dyn AudioStreamFactory>(queue);
        let fake = Rc::new(Self {
            receiver: RefCell::new(None),
            output_calls: RefCell::new(Vec::new()),
            remote_closed: Rc::new(Cell::new(false)),
        });
        let receiver = receiver_end.bind(Rc::clone(&fake) as Rc<dyn AudioStreamFactory>);
        let closed = Rc::clone(&fake.remote_closed);
        receiver.set_disconnect_handler(move || closed.set(true));
        *fake.receiver.borrow_mut() = Some(receiver);
        (fake, remote)
    }

    /// `ResetReceiver()`: the audio service closes its end.
    fn reset_receiver(&self) {
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
    }
}

impl AudioStreamFactory for FakeStreamFactory {
    fn create_input_stream(
        &self,
        _stream: PendingReceiver<dyn AudioInputStream>,
        _client: PendingRemote<dyn AudioInputStreamClient>,
        _observer: Option<PendingRemote<dyn AudioInputStreamObserver>>,
        _log: Option<PendingRemote<dyn AudioLog>>,
        _device_id: String,
        _params: AudioParameters,
        _group_id: UnguessableToken,
        _shared_memory_count: u32,
        _enable_agc: bool,
        _processing_config: Option<AudioProcessingConfig>,
        callback: Box<dyn FnOnce(Option<ReadWriteAudioDataPipe>, bool, Option<UnguessableToken>)>,
    ) {
        callback(None, false, None);
    }

    fn associate_input_and_output_for_aec(
        &self,
        _input_stream_id: UnguessableToken,
        _output_device_id: String,
    ) {
    }

    fn create_output_stream(
        &self,
        _stream: PendingReceiver<dyn AudioOutputStream>,
        _observer: Option<PendingRemote<dyn AudioOutputStreamObserver>>,
        _log: Option<PendingRemote<dyn AudioLog>>,
        device_id: String,
        _params: AudioParameters,
        group_id: UnguessableToken,
        callback: Box<dyn FnOnce(Option<ReadWriteAudioDataPipe>)>,
    ) {
        self.output_calls.borrow_mut().push((device_id, group_id));
        callback(None);
    }

    fn create_switchable_output_stream(
        &self,
        _stream: PendingReceiver<dyn AudioOutputStream>,
        _device_switch_receiver: PendingReceiver<dyn DeviceSwitchInterface>,
        _observer: Option<PendingRemote<dyn AudioOutputStreamObserver>>,
        _log: Option<PendingRemote<dyn AudioLog>>,
        _device_id: String,
        _params: AudioParameters,
        _group_id: UnguessableToken,
        callback: Box<dyn FnOnce(Option<ReadWriteAudioDataPipe>)>,
    ) {
        callback(None);
    }

    fn bind_muter(&self, _receiver: PendingReceiver<dyn LocalMuter>, _group_id: UnguessableToken) {}

    fn create_loopback_stream(
        &self,
        _receiver: PendingReceiver<dyn AudioInputStream>,
        _client: PendingRemote<dyn AudioInputStreamClient>,
        _observer: PendingRemote<dyn AudioInputStreamObserver>,
        _params: AudioParameters,
        _shared_memory_count: u32,
        _group_id: UnguessableToken,
        callback: Box<dyn FnOnce(Option<ReadWriteAudioDataPipe>)>,
    ) {
        callback(None);
    }
}

struct Fixture {
    queue: TaskQueue,
    reporter: Rc<RecordingReporter>,
    service: Rc<FakeStreamFactory>,
    factory: Remote<dyn AudioStreamFactory>,
}

fn fixture() -> Fixture {
    let queue = TaskQueue::default();
    let (service, service_remote) = FakeStreamFactory::new(&queue);
    let reporter = Rc::new(RecordingReporter::default());
    let reporter_dyn: Rc<dyn BadMessageReporter> =
        Rc::clone(&reporter) as Rc<dyn BadMessageReporter>;
    let factory = TtsAudioOutputStreamFactory::create(service_remote, &queue, reporter_dyn).bind();
    Fixture {
        queue,
        reporter,
        service,
        factory,
    }
}

#[test]
fn forwards_create_output_stream() {
    let fx = fixture();

    let (_stream_remote, stream_receiver) = bindings::pipe::<dyn AudioOutputStream>(&fx.queue);
    let device_id = "test_device_id".to_string();
    let params = audio_params(ChannelLayout::kStereo, 48000, 480);
    let group_id = token(7, 9);

    fx.factory.call({
        let device_id = device_id.clone();
        let group_id = token(7, 9);
        move |factory| {
            factory.create_output_stream(
                stream_receiver,
                None,
                None,
                device_id,
                params,
                group_id,
                Box::new(|_data_pipe| {}),
            );
        }
    });
    fx.queue.run_until_idle();

    assert_eq!(
        fx.service.output_calls.borrow().as_slice(),
        &[(device_id, group_id)]
    );
    assert!(fx.reporter.bad_messages.borrow().is_empty());
}

#[test]
fn rejects_create_input_stream() {
    let fx = fixture();

    let (_stream_remote, stream_receiver) = bindings::pipe::<dyn AudioInputStream>(&fx.queue);
    let (client, _client_receiver) = bindings::pipe::<dyn AudioInputStreamClient>(&fx.queue);
    let params = audio_params(ChannelLayout::kMono, 16000, 160);

    fx.factory.call(move |factory| {
        factory.create_input_stream(
            stream_receiver,
            client,
            None,
            None,
            "default".to_string(),
            params,
            token(1, 2),
            10,
            false,
            None,
            Box::new(|_pipe, _muted, _stream_id| {}),
        );
    });
    fx.queue.run_until_idle();

    let messages = fx.reporter.bad_messages.borrow();
    assert!(!messages.is_empty());
    assert!(messages[0].contains("CreateInputStream is rejected"));
}

#[test]
fn rejects_create_loopback_stream() {
    let fx = fixture();

    let (_stream_remote, stream_receiver) = bindings::pipe::<dyn AudioInputStream>(&fx.queue);
    let (client, _client_receiver) = bindings::pipe::<dyn AudioInputStreamClient>(&fx.queue);
    let (observer, _observer_receiver) = bindings::pipe::<dyn AudioInputStreamObserver>(&fx.queue);
    let params = audio_params(ChannelLayout::kStereo, 48000, 480);

    fx.factory.call(move |factory| {
        factory.create_loopback_stream(
            stream_receiver,
            client,
            observer,
            params,
            10,
            token(3, 4),
            Box::new(|_data_pipe| {}),
        );
    });
    fx.queue.run_until_idle();

    let messages = fx.reporter.bad_messages.borrow();
    assert!(!messages.is_empty());
    assert!(messages[0].contains("CreateLoopbackStream is rejected"));
}

#[test]
fn rejects_create_switchable_output_stream() {
    let fx = fixture();

    let (_stream_remote, stream_receiver) = bindings::pipe::<dyn AudioOutputStream>(&fx.queue);
    let (_switch_remote, switch_receiver) = bindings::pipe::<dyn DeviceSwitchInterface>(&fx.queue);
    let params = audio_params(ChannelLayout::kStereo, 48000, 480);

    fx.factory.call(move |factory| {
        factory.create_switchable_output_stream(
            stream_receiver,
            switch_receiver,
            None,
            None,
            "default".to_string(),
            params,
            token(5, 6),
            Box::new(|_data_pipe| {}),
        );
    });
    fx.queue.run_until_idle();

    let messages = fx.reporter.bad_messages.borrow();
    assert!(!messages.is_empty());
    assert!(messages[0].contains("CreateSwitchableOutputStream is not supported"));
}

#[test]
fn rejects_associate_input_and_output_for_aec() {
    let fx = fixture();

    fx.factory.call(|factory| {
        factory.associate_input_and_output_for_aec(token(8, 8), "output_device_id".to_string());
    });
    fx.queue.run_until_idle();

    let messages = fx.reporter.bad_messages.borrow();
    assert!(!messages.is_empty());
    assert!(messages[0].contains("AssociateInputAndOutputForAec is rejected"));
}

#[test]
fn rejects_bind_muter() {
    let fx = fixture();

    let (_muter_remote, muter_receiver) = bindings::pipe::<dyn LocalMuter>(&fx.queue);

    fx.factory.call(move |factory| {
        factory.bind_muter(muter_receiver, token(10, 11));
    });
    fx.queue.run_until_idle();

    let messages = fx.reporter.bad_messages.borrow();
    assert!(!messages.is_empty());
    assert!(messages[0].contains("BindMuter is rejected"));
}

#[test]
fn disconnects_when_audio_service_disconnects() {
    let fx = fixture();

    let client_closed = Rc::new(Cell::new(false));
    let flag = Rc::clone(&client_closed);
    fx.factory.set_disconnect_handler(move || flag.set(true));

    // The audio service crashes, or closes the stream factory pipe.
    fx.service.reset_receiver();
    fx.queue.run_until_idle();

    assert!(client_closed.get());
    assert!(!fx.factory.is_connected());
}

#[test]
fn disconnects_audio_service_when_client_disconnects() {
    let fx = fixture();
    let Fixture {
        queue,
        reporter: _,
        service,
        factory,
    } = fx;

    // Dropping the client remote simulates the TTS utility service dropping its
    // pipe. The wrapper closes its remote to the audio service, which then sees
    // the disconnect.
    drop(factory);
    queue.run_until_idle();

    assert!(service.remote_closed.get());
}
