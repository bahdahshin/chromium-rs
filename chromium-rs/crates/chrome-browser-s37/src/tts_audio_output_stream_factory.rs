// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/speech/extension_api/tts_audio_output_stream_factory.{h,cc}`.
//!
//! `TtsAudioOutputStreamFactory` is a browser-hosted `AudioStreamFactory` that
//! forwards `CreateOutputStream` to the audio service, and rejects every other
//! call. The C++ `mojo::ReportBadMessage()` is a process-wide handler. Here it
//! is the [`BadMessageReporter`] that the caller passes to [`create`].
//!
//! The C++ self-owned receiver is kept here by the factory itself. It is
//! dropped when the client or the audio service disconnects. The factory holds
//! the receiver, and the receiver's pipe holds the factory as its target, so
//! the two keep each other alive until one side closes. Each disconnect handler
//! holds only a `Weak` reference, so that no reference cycle is left behind.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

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
use chromium_mojom::media::mojo::mojom::audio_parameters::AudioParameters;
use chromium_mojom::media::mojo::mojom::audio_processing::AudioProcessingConfig;
use chromium_mojom::media::mojo::mojom::audio_stream_factory::{AudioStreamFactory, LocalMuter};
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;

/// `mojo::ReportBadMessage()`: reports a protocol violation by the client.
pub trait BadMessageReporter {
    fn report_bad_message(&self, message: &str);
}

/// `chromeos::tts::TtsAudioOutputStreamFactory`.
pub struct TtsAudioOutputStreamFactory {
    audio_service_factory: Remote<dyn AudioStreamFactory>,
    bad_messages: Rc<dyn BadMessageReporter>,
    /// The self-owned receiver. Taken and dropped when either side closes.
    self_receiver: RefCell<Option<Receiver<dyn AudioStreamFactory>>>,
}

impl TtsAudioOutputStreamFactory {
    /// `TtsAudioOutputStreamFactory::Create()`: creates a self-owned receiver
    /// and returns the remote to pass to untrusted callers such as the TTS
    /// service. Calls are delivered on `queue`.
    pub fn create(
        audio_service_factory: PendingRemote<dyn AudioStreamFactory>,
        queue: &TaskQueue,
        bad_messages: Rc<dyn BadMessageReporter>,
    ) -> PendingRemote<dyn AudioStreamFactory> {
        let factory = Rc::new(Self {
            audio_service_factory: audio_service_factory.bind(),
            bad_messages,
            self_receiver: RefCell::new(None),
        });
        let (remote, receiver) = bindings::pipe::<dyn AudioStreamFactory>(queue);
        let target: Rc<dyn AudioStreamFactory> = Rc::clone(&factory) as Rc<dyn AudioStreamFactory>;
        let self_receiver = receiver.bind(target);
        factory.initialize(self_receiver);
        remote
    }

    /// `Initialize()`: closes the self-owned receiver when the audio service
    /// disconnects.
    fn initialize(self: &Rc<Self>, receiver: Receiver<dyn AudioStreamFactory>) {
        let weak = Rc::downgrade(self);
        self.audio_service_factory
            .set_disconnect_handler(closer(weak.clone()));
        receiver.set_disconnect_handler(closer(weak));
        *self.self_receiver.borrow_mut() = Some(receiver);
    }
}

/// The disconnect handler that closes the self-owned receiver of `weak`.
fn closer(weak: Weak<TtsAudioOutputStreamFactory>) -> impl FnOnce() + 'static {
    move || {
        let Some(factory) = weak.upgrade() else {
            return;
        };
        // End the borrow before the receiver is dropped: dropping it may run the
        // other handler, and that handler must be able to use the cell.
        let receiver = factory.self_receiver.borrow_mut().take();
        drop(receiver);
    }
}

impl AudioStreamFactory for TtsAudioOutputStreamFactory {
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
        self.bad_messages.report_bad_message(
            "TtsAudioOutputStreamFactory: CreateInputStream is rejected (TTS is output-only)",
        );
        callback(None, false, None);
    }

    fn associate_input_and_output_for_aec(
        &self,
        _input_stream_id: UnguessableToken,
        _output_device_id: String,
    ) {
        self.bad_messages.report_bad_message(
            "TtsAudioOutputStreamFactory: AssociateInputAndOutputForAec is rejected",
        );
    }

    fn create_output_stream(
        &self,
        stream: PendingReceiver<dyn AudioOutputStream>,
        observer: Option<PendingRemote<dyn AudioOutputStreamObserver>>,
        log: Option<PendingRemote<dyn AudioLog>>,
        device_id: String,
        params: AudioParameters,
        group_id: UnguessableToken,
        callback: Box<dyn FnOnce(Option<ReadWriteAudioDataPipe>)>,
    ) {
        self.audio_service_factory.call(move |service| {
            service
                .create_output_stream(stream, observer, log, device_id, params, group_id, callback);
        });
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
        self.bad_messages.report_bad_message(
            "TtsAudioOutputStreamFactory: CreateSwitchableOutputStream is not supported",
        );
        callback(None);
    }

    fn bind_muter(&self, _receiver: PendingReceiver<dyn LocalMuter>, _group_id: UnguessableToken) {
        self.bad_messages
            .report_bad_message("TtsAudioOutputStreamFactory: BindMuter is rejected");
    }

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
        self.bad_messages.report_bad_message(
            "TtsAudioOutputStreamFactory: CreateLoopbackStream is rejected (TTS is output-only)",
        );
        callback(None);
    }
}
