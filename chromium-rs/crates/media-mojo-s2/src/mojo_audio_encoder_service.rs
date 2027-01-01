// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/services/mojo_audio_encoder_service.h` and `.cc`.
//!
//! `MojoAudioEncoderService` implements the mojom `AudioEncoder` interface on
//! top of a `media::AudioEncoder`. Each call of the interface is passed on to
//! the encoder, and the encoder's output goes to the client.
//!
//! The C++ converts the mojom values to and from the `media` values with
//! `mojo::TypeConverter` and `StructTraits`, which are in no crate. The
//! conversions are the trait [`EncoderConversions`], which the caller
//! supplies. The trait's methods return `None` for a config that does not
//! convert, as the C++ does not accept it.
//!
//! Differences from the C++:
//!
//! - `mojo::ReportBadMessage` is the [`BadMessageReporter`] that the caller
//!   supplies. The call replies with the status, then reports the bad buffer,
//!   as the C++ does.
//! - The callbacks hold a `Weak` to the service, as the C++ callbacks hold a
//!   `WeakPtr`. When the service is gone, they are dropped without running.
//! - The client is a `Remote`, in place of an `AssociatedRemote`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::media::mojo::mojom::audio_encoder::{
    AudioEncoder as MojomAudioEncoder, AudioEncoderClient as MojomAudioEncoderClient,
    AudioEncoderConfig as MojomAudioEncoderConfig, EncodedAudioBuffer as MojomEncodedAudioBuffer,
};
use chromium_mojom::media::mojo::mojom::media_types::{
    AudioBuffer as MojomAudioBuffer, EncoderStatus as MojomEncoderStatus,
};
use media_base_s12::audio_encoder::{
    AudioEncoder, AudioEncoderConfig, CodecDescription, EncodedAudioBuffer, OutputCb,
};
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s5::encoder_status::{EncoderStatus, EncoderStatusCodes};
use media_mojo_s1::media_type_converters::audio_buffer_from_mojom;

/// `mojo::ReportBadMessage(message)`: the reaction to a message that a peer must
/// not send. In Chromium it ends the connection with that peer. The bindings of
/// `chromium-mojom` have no such call, so the caller supplies the reaction.
pub trait BadMessageReporter {
    /// `mojo::ReportBadMessage(message)`.
    fn report_bad_message(&self, message: &str);
}

/// The conversions between the mojom values and the `media` values.
pub trait EncoderConversions {
    /// `TypeConverter` of `EncoderStatus` to the mojom struct.
    fn encoder_status_to_mojom(&self, status: &EncoderStatus) -> MojomEncoderStatus;

    /// The config of the mojom struct. `None` when it does not convert, and
    /// the C++ rejects the message.
    fn audio_encoder_config_from_mojom(
        &self,
        config: &MojomAudioEncoderConfig,
    ) -> Option<AudioEncoderConfig>;

    /// `TypeConverter` of `EncodedAudioBuffer` to the mojom struct.
    fn encoded_audio_buffer_to_mojom(&self, buffer: &EncodedAudioBuffer)
        -> MojomEncodedAudioBuffer;
}

/// `MojoAudioEncoderService`. Build it with [`MojoAudioEncoderService::new`].
pub struct MojoAudioEncoderService<C: EncoderConversions + 'static> {
    encoder: RefCell<Box<dyn AudioEncoder>>,
    client: RefCell<Option<Rc<Remote<dyn MojomAudioEncoderClient>>>>,
    conversions: C,
    bad_message: Box<dyn BadMessageReporter>,
    weak_this: Weak<Self>,
}

impl<C: EncoderConversions + 'static> MojoAudioEncoderService<C> {
    /// Wraps `encoder`. The service is shared, because its callbacks refer to
    /// it weakly.
    pub fn new(
        encoder: Box<dyn AudioEncoder>,
        conversions: C,
        bad_message: Box<dyn BadMessageReporter>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            encoder: RefCell::new(encoder),
            client: RefCell::new(None),
            conversions,
            bad_message,
            weak_this: weak.clone(),
        })
    }

    /// Whether `Initialize` has bound a client that is still connected, the
    /// C++ `client_.is_bound() && client_.is_connected()`.
    fn client_is_connected(&self) -> bool {
        self.client
            .borrow()
            .as_ref()
            .is_some_and(|client| client.is_connected())
    }

    /// `OnDone`: converts the status and runs the mojom callback.
    fn on_done(&self, callback: Box<dyn FnOnce(MojomEncoderStatus)>, error: EncoderStatus) {
        callback(self.conversions.encoder_status_to_mojom(&error));
    }

    /// `OnOutput`: sends the encoded buffer to the client.
    fn on_output(&self, output: EncodedAudioBuffer, desc: Option<CodecDescription>) {
        let buffer = self.conversions.encoded_audio_buffer_to_mojom(&output);
        let description = desc.unwrap_or_default();
        // The borrow ends before the call, which may run the client's code.
        let client = self.client.borrow().clone();
        if let Some(client) = client {
            client.call(move |client| client.on_encoded_buffer_ready(buffer, description));
        }
    }

    /// A done callback of the encoder that reports to `callback` through the
    /// service, which is dropped when the service is gone.
    fn done_callback(
        &self,
        callback: Box<dyn FnOnce(MojomEncoderStatus)>,
    ) -> Box<dyn FnOnce(EncoderStatus)> {
        let weak = self.weak_this.clone();
        Box::new(move |error| {
            if let Some(service) = weak.upgrade() {
                service.on_done(callback, error);
            }
        })
    }

    /// The output callback of the encoder, which sends to the client through
    /// the service.
    fn output_callback(&self) -> OutputCb {
        let weak = self.weak_this.clone();
        Rc::new(move |output, desc| {
            if let Some(service) = weak.upgrade() {
                service.on_output(output, desc);
            }
        })
    }
}

impl<C: EncoderConversions + 'static> MojomAudioEncoder for MojoAudioEncoderService<C> {
    /// `Initialize`: binds the client, and initializes the encoder with the
    /// config. A second call replies with `kEncoderInitializeTwice`.
    fn initialize(
        &self,
        client: PendingRemote<dyn MojomAudioEncoderClient>,
        config: MojomAudioEncoderConfig,
        callback: Box<dyn FnOnce(MojomEncoderStatus)>,
    ) {
        if self.client.borrow().is_some() {
            callback(
                self.conversions
                    .encoder_status_to_mojom(&EncoderStatus::from_code(
                        EncoderStatusCodes::EncoderInitializeTwice,
                    )),
            );
            return;
        }
        let Some(config) = self.conversions.audio_encoder_config_from_mojom(&config) else {
            // The C++ rejects the message and closes the pipe. Here the client
            // is dropped, which closes it, and no reply is sent.
            drop(client);
            return;
        };
        *self.client.borrow_mut() = Some(Rc::new(client.bind()));
        let output_cb = self.output_callback();
        let done_cb = self.done_callback(callback);
        // The encoder is not borrowed by anything else here, and it replies
        // through the task queue, so the borrow ends before any callback runs.
        self.encoder
            .borrow_mut()
            .initialize(&config, output_cb, done_cb);
    }

    /// `Encode`: encodes one buffer. Without an initialized client, it replies
    /// with `kEncoderInitializeNeverCompleted`. A buffer that is not PCM, or
    /// that ends the stream, replies with `kInvalidInputFrame` and is reported
    /// as a bad message.
    fn encode(&self, buffer: MojomAudioBuffer, callback: Box<dyn FnOnce(MojomEncoderStatus)>) {
        if !self.client_is_connected() {
            callback(
                self.conversions
                    .encoder_status_to_mojom(&EncoderStatus::from_code(
                        EncoderStatusCodes::EncoderInitializeNeverCompleted,
                    )),
            );
            return;
        }
        let audio_buffer: Option<Rc<AudioBuffer>> = audio_buffer_from_mojom(&buffer);
        let audio_buffer = match audio_buffer {
            Some(audio_buffer)
                if !audio_buffer.end_of_stream() && !audio_buffer.is_bitstream_format() =>
            {
                audio_buffer
            }
            _ => {
                callback(
                    self.conversions
                        .encoder_status_to_mojom(&EncoderStatus::from_code(
                            EncoderStatusCodes::InvalidInputFrame,
                        )),
                );
                self.bad_message
                    .report_bad_message("Invalid audio buffer passed to Encode().");
                return;
            }
        };
        let audio_bus = AudioBuffer::wrap_or_copy_to_audio_bus(&audio_buffer);
        let capture_time = TimeTicks::default() + audio_buffer.timestamp();
        let done_cb = self.done_callback(callback);
        self.encoder
            .borrow_mut()
            .encode(Box::new(audio_bus), capture_time, done_cb);
    }

    /// `Flush`: flushes the encoder. Without an initialized client, it replies
    /// with `kEncoderInitializeNeverCompleted`.
    fn flush(&self, callback: Box<dyn FnOnce(MojomEncoderStatus)>) {
        if !self.client_is_connected() {
            callback(
                self.conversions
                    .encoder_status_to_mojom(&EncoderStatus::from_code(
                        EncoderStatusCodes::EncoderInitializeNeverCompleted,
                    )),
            );
            return;
        }
        let done_cb = self.done_callback(callback);
        self.encoder.borrow_mut().flush(done_cb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::{pipe, PendingReceiver};
    use chromium_mojom::media::mojo::mojom::media_types::SampleFormat;
    use media_base_s1::audio_bus::AudioBus;
    use media_base_s12::audio_encoder::AudioEncoderBase;
    use media_base_s5::encoder_status::EncoderStatusCodes as Codes;
    use std::cell::Cell;

    /// An encoder that counts the calls, and never replies.
    struct CountingEncoder {
        base: AudioEncoderBase,
        calls: Rc<Cell<u32>>,
    }

    impl AudioEncoder for CountingEncoder {
        fn base(&self) -> &AudioEncoderBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut AudioEncoderBase {
            &mut self.base
        }

        fn initialize(
            &mut self,
            _options: &AudioEncoderConfig,
            _output_cb: OutputCb,
            _done_cb: media_base_s12::audio_encoder::EncoderStatusCb,
        ) {
            self.calls.set(self.calls.get() + 1);
        }

        fn encode(
            &mut self,
            _audio_bus: Box<AudioBus<'static>>,
            _capture_time: TimeTicks,
            _done_cb: media_base_s12::audio_encoder::EncoderStatusCb,
        ) {
            self.calls.set(self.calls.get() + 1);
        }

        fn flush(&mut self, _done_cb: media_base_s12::audio_encoder::EncoderStatusCb) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    /// Conversions that record the codes of the statuses, and accept or
    /// refuse every config.
    struct RecordingConversions {
        codes: Rc<RefCell<Vec<Option<Codes>>>>,
        config_converts: bool,
    }

    impl EncoderConversions for RecordingConversions {
        fn encoder_status_to_mojom(&self, status: &EncoderStatus) -> MojomEncoderStatus {
            self.codes.borrow_mut().push(status.code());
            MojomEncoderStatus { internal: None }
        }

        fn audio_encoder_config_from_mojom(
            &self,
            _config: &MojomAudioEncoderConfig,
        ) -> Option<AudioEncoderConfig> {
            self.config_converts.then(AudioEncoderConfig::default)
        }

        fn encoded_audio_buffer_to_mojom(
            &self,
            _buffer: &EncodedAudioBuffer,
        ) -> MojomEncodedAudioBuffer {
            unreachable!("the tests send no output")
        }
    }

    /// Records the messages of the bad-message reports.
    struct RecordingReporter {
        reports: Rc<RefCell<Vec<String>>>,
    }

    impl BadMessageReporter for RecordingReporter {
        fn report_bad_message(&self, message: &str) {
            self.reports.borrow_mut().push(message.to_string());
        }
    }

    struct Fixture {
        service: Rc<MojoAudioEncoderService<RecordingConversions>>,
        codes: Rc<RefCell<Vec<Option<Codes>>>>,
        reports: Rc<RefCell<Vec<String>>>,
        encoder_calls: Rc<Cell<u32>>,
        queue: TaskQueue,
    }

    fn fixture(config_converts: bool) -> Fixture {
        let queue = TaskQueue::default();
        let codes = Rc::new(RefCell::new(Vec::new()));
        let reports = Rc::new(RefCell::new(Vec::new()));
        let encoder_calls = Rc::new(Cell::new(0));
        let encoder = CountingEncoder {
            base: AudioEncoderBase::new(queue.clone()),
            calls: Rc::clone(&encoder_calls),
        };
        let service = MojoAudioEncoderService::new(
            Box::new(encoder),
            RecordingConversions {
                codes: Rc::clone(&codes),
                config_converts,
            },
            Box::new(RecordingReporter {
                reports: Rc::clone(&reports),
            }),
        );
        Fixture {
            service,
            codes,
            reports,
            encoder_calls,
            queue,
        }
    }

    /// A client remote that stays connected while `receiver` is kept.
    fn client(
        queue: &TaskQueue,
    ) -> (
        PendingRemote<dyn MojomAudioEncoderClient>,
        PendingReceiver<dyn MojomAudioEncoderClient>,
    ) {
        pipe::<dyn MojomAudioEncoderClient>(queue)
    }

    #[test]
    fn flush_before_initialize_never_completes() {
        let fixture = fixture(true);
        fixture.service.flush(Box::new(|_status| {}));
        assert_eq!(
            *fixture.codes.borrow(),
            vec![Some(Codes::EncoderInitializeNeverCompleted)]
        );
        assert_eq!(fixture.encoder_calls.get(), 0);
    }

    #[test]
    fn a_config_that_does_not_convert_is_rejected_without_a_reply() {
        let fixture = fixture(false);
        let (remote, _receiver) = client(&fixture.queue);
        let replies = Rc::new(Cell::new(0));
        let replies_in_callback = Rc::clone(&replies);
        fixture.service.initialize(
            remote,
            MojomAudioEncoderConfig::default(),
            Box::new(move |_status| replies_in_callback.set(replies_in_callback.get() + 1)),
        );
        assert_eq!(replies.get(), 0);
        assert!(fixture.codes.borrow().is_empty());
        assert_eq!(fixture.encoder_calls.get(), 0);
    }

    #[test]
    fn initialize_twice_replies_with_the_second_code() {
        let fixture = fixture(true);
        let (remote, _receiver) = client(&fixture.queue);
        fixture.service.initialize(
            remote,
            MojomAudioEncoderConfig::default(),
            Box::new(|_status| {}),
        );
        assert_eq!(fixture.encoder_calls.get(), 1);
        let (second, _second_receiver) = client(&fixture.queue);
        fixture.service.initialize(
            second,
            MojomAudioEncoderConfig::default(),
            Box::new(|_status| {}),
        );
        assert_eq!(
            *fixture.codes.borrow(),
            vec![Some(Codes::EncoderInitializeTwice)]
        );
        assert_eq!(fixture.encoder_calls.get(), 1);
    }

    #[test]
    fn an_end_of_stream_buffer_is_refused_and_reported() {
        let fixture = fixture(true);
        let (remote, _receiver) = client(&fixture.queue);
        fixture.service.initialize(
            remote,
            MojomAudioEncoderConfig::default(),
            Box::new(|_status| {}),
        );
        fixture.service.encode(
            MojomAudioBuffer {
                sample_format: SampleFormat(0),
                channel_layout_config:
                    chromium_mojom::media::mojo::mojom::channel_layout::ChannelLayoutConfig::DiscreteChannels(2),
                sample_rate: 48_000,
                frame_count: 0,
                end_of_stream: true,
                timestamp: TimeDelta::default(),
                data: Vec::new(),
            },
            Box::new(|_status| {}),
        );
        assert_eq!(
            *fixture.codes.borrow(),
            vec![Some(Codes::InvalidInputFrame)]
        );
        assert_eq!(
            *fixture.reports.borrow(),
            vec!["Invalid audio buffer passed to Encode().".to_string()]
        );
        // The encoder is not called for the refused buffer.
        assert_eq!(fixture.encoder_calls.get(), 1);
    }

    #[test]
    fn flush_after_initialize_reaches_the_encoder() {
        let fixture = fixture(true);
        let (remote, _receiver) = client(&fixture.queue);
        fixture.service.initialize(
            remote,
            MojomAudioEncoderConfig::default(),
            Box::new(|_status| {}),
        );
        fixture.service.flush(Box::new(|_status| {}));
        assert_eq!(fixture.encoder_calls.get(), 2);
        assert!(fixture.codes.borrow().is_empty());
    }
}
