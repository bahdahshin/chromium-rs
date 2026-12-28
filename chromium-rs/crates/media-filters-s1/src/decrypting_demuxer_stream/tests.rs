// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decrypting_demuxer_stream_unittest.cc`.
//!
//! The C++ fixture uses gmock mocks for the input stream, the decryptor and
//! the CDM. Here each is a fake with a script of replies:
//!
//! - The input stream answers a read with its next scripted reply, posted to
//!   the task queue. A read with no scripted reply is held, and the test
//!   answers it with `satisfy_pending_demuxer_read`.
//! - The decryptor answers a decrypt with its next scripted reply, or with a
//!   fixed reply once the script is empty. A decrypt with neither is held, and
//!   the test answers it with `run_pending_decrypt`.
//! - The media log records each message and property. The C++ `EXPECT_MEDIA_LOG`
//!   is checked as the number of messages that contain the expected text.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use media_base_s1::channel_layout::ChannelLayoutConfig;
use media_base_s1::sample_format::SampleFormat;
use media_base_s10::callback_registry::CallbackRegistration;
use media_base_s10::cdm_context::{CdmContext, CdmEvent, EventCb};
use media_base_s10::decryptor::{
    AudioDecodeCb, DecoderInitCb, DecryptCb, Decryptor, DecryptorStatus, StreamType, VideoDecodeCb,
};
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::{VideoRotation, VideoTransformation};
use media_base_s2::waiting::{WaitingCb, WaitingReason};
use media_base_s3::demuxer_stream::{
    DemuxerStream, DemuxerStreamStatus, DemuxerStreamType, ReadCb, StreamLiveness,
};
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::media_log_record::{MediaLogRecord, MediaLogRecordType};
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decoder_buffer_side_data::DiscardPadding;
use media_base_s5::decrypt_config::DecryptConfig;
use media_base_s5::pipeline_status::{PipelineStatus, PipelineStatusCodes};
use media_base_s5::video_decoder_config::AlphaMode;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log::{MediaLog, MediaLogBackend};
use media_base_s6::media_util::empty_extra_data;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use super::{DecryptingDemuxerStream, SharedCdmContext, SharedDecryptor, SharedDemuxerStream};

const FAKE_BUFFER_SIZE: usize = 16;
/// `kFakeKeyId`: the bytes of "Key ID".
const FAKE_KEY_ID: [u8; 6] = [0x4b, 0x65, 0x79, 0x20, 0x49, 0x44];
/// `kFakeIv`: `DecryptConfig::kDecryptionKeySize` zero bytes.
const FAKE_IV: [u8; 16] = [0; 16];

/// A reply of the input stream: its status, and its buffers. A null buffer in
/// C++ is an empty list here.
type InputReply = (DemuxerStreamStatus, Vec<Rc<DecoderBuffer>>);

/// A reply of the decryptor: its status, and the decrypted buffer.
type DecryptReply = (DecryptorStatus, Option<Rc<DecoderBuffer>>);

/// The results of the reads of a decrypting stream, in the order they came.
type ReadResults = Rc<RefCell<Vec<(DemuxerStreamStatus, Vec<Rc<DecoderBuffer>>)>>>;

/// The encryption of an input stream in the combo test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EncryptionType {
    Encrypted,
    EncryptedWithClearLead,
    Clear,
}

/// `CreateFakeEncryptedStreamBuffer(is_clear)`. A clear buffer has no decrypt
/// config.
fn create_fake_encrypted_stream_buffer(is_clear: bool) -> Rc<DecoderBuffer> {
    let mut buffer = DecoderBuffer::new(FAKE_BUFFER_SIZE);
    if !is_clear {
        let config = DecryptConfig::create_cenc_config(&FAKE_KEY_ID, &FAKE_IV, &[]);
        buffer.set_decrypt_config(Some(Box::new(config)));
    }
    Rc::new(buffer)
}

/// `clear_buffer_`: a buffer with no decrypt config.
fn clear_buffer() -> Rc<DecoderBuffer> {
    Rc::new(DecoderBuffer::new(FAKE_BUFFER_SIZE))
}

/// `kChannelLayoutConfig` and the other fields of the audio tests.
fn audio_config(samples_per_second: i32) -> AudioDecoderConfig {
    AudioDecoderConfig::new(
        AudioCodec::Vorbis,
        SampleFormat::PlanarF32,
        ChannelLayoutConfig::stereo(),
        samples_per_second,
        &empty_extra_data(),
        EncryptionScheme::Cenc,
    )
}

/// `TestVideoConfig::NormalEncrypted()`: a 320 by 240 AV1 config that is
/// encrypted.
fn normal_encrypted_video_config() -> VideoDecoderConfig {
    let size = Size::new(320, 240);
    VideoDecoderConfig::new(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        AlphaMode::IsOpaque,
        VideoColorSpace::jpeg(),
        VideoTransformation::new(VideoRotation::Rotate0, false),
        size,
        Rect::new(320, 240),
        size,
        &[],
        EncryptionScheme::Cenc,
    )
}

/// The scripted state of an input demuxer stream.
struct InputState {
    stream_type: DemuxerStreamType,
    audio_config: AudioDecoderConfig,
    video_config: VideoDecoderConfig,
    /// The replies, one per read. A read after the last reply is held.
    script: VecDeque<InputReply>,
    /// The read callback of a read that has no scripted reply.
    held_read: Option<ReadCb<Rc<DecoderBuffer>>>,
}

impl InputState {
    fn new(stream_type: DemuxerStreamType) -> Self {
        InputState {
            stream_type,
            audio_config: AudioDecoderConfig::default(),
            video_config: VideoDecoderConfig::default(),
            script: VecDeque::new(),
            held_read: None,
        }
    }
}

/// The input demuxer stream. Its reads are answered later, as a posted task,
/// as the contract of the decrypting stream requires.
struct InputStream {
    queue: TaskQueue,
    state: Rc<RefCell<InputState>>,
}

impl DemuxerStream for InputStream {
    type DecoderBuffer = Rc<DecoderBuffer>;
    type AudioDecoderConfig = AudioDecoderConfig;
    type VideoDecoderConfig = VideoDecoderConfig;

    fn read(&mut self, _count: u32, read_cb: ReadCb<Rc<DecoderBuffer>>) {
        let scripted = self.state.borrow_mut().script.pop_front();
        match scripted {
            Some((status, buffers)) => {
                self.queue.post(move || read_cb(status, buffers));
            }
            None => {
                let previous = self.state.borrow_mut().held_read.replace(read_cb);
                assert!(
                    previous.is_none(),
                    "a second read was started while one is held"
                );
            }
        }
    }

    fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
        self.state.borrow().audio_config.clone()
    }

    fn video_decoder_config(&mut self) -> VideoDecoderConfig {
        self.state.borrow().video_config.clone()
    }

    fn stream_type(&self) -> DemuxerStreamType {
        self.state.borrow().stream_type
    }

    fn liveness(&self) -> StreamLiveness {
        StreamLiveness::Unknown
    }

    fn supports_config_changes(&mut self) -> bool {
        false
    }
}

/// The scripted state of the decryptor.
#[derive(Default)]
struct DecryptorState {
    /// The replies, one per decrypt, in order.
    script: VecDeque<DecryptReply>,
    /// The reply of every decrypt once the script is empty.
    fixed: Option<DecryptReply>,
    /// The callback of a decrypt that has no reply yet.
    held_decrypt: Option<DecryptCb>,
    /// The stream type of every decrypt, in order.
    decrypt_types: Vec<StreamType>,
}

/// The decryptor. The decrypting stream only calls `decrypt` and
/// `cancel_decrypt`, so the other methods are not used here.
struct FakeDecryptor {
    state: Rc<RefCell<DecryptorState>>,
}

impl Decryptor for FakeDecryptor {
    fn decrypt(
        &mut self,
        stream_type: StreamType,
        _encrypted: Rc<DecoderBuffer>,
        decrypt_cb: DecryptCb,
    ) {
        let reply = {
            let mut state = self.state.borrow_mut();
            state.decrypt_types.push(stream_type);
            state.script.pop_front().or_else(|| state.fixed.clone())
        };
        match reply {
            Some((status, buffer)) => decrypt_cb(status, buffer),
            None => {
                let previous = self.state.borrow_mut().held_decrypt.replace(decrypt_cb);
                assert!(
                    previous.is_none(),
                    "a second decrypt was started while one is held"
                );
            }
        }
    }

    /// `CancelDecrypt`: the pending decrypt succeeds with no buffer.
    fn cancel_decrypt(&mut self, _stream_type: StreamType) {
        let held = self.state.borrow_mut().held_decrypt.take();
        if let Some(decrypt_cb) = held {
            decrypt_cb(DecryptorStatus::Success, None);
        }
    }

    fn initialize_audio_decoder(&mut self, _config: &AudioDecoderConfig, _init_cb: DecoderInitCb) {
        panic!("the decrypting demuxer stream does not initialize a decoder");
    }

    fn initialize_video_decoder(&mut self, _config: &VideoDecoderConfig, _init_cb: DecoderInitCb) {
        panic!("the decrypting demuxer stream does not initialize a decoder");
    }

    fn decrypt_and_decode_audio(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _decode_cb: AudioDecodeCb,
    ) {
        panic!("the decrypting demuxer stream does not decode audio");
    }

    fn decrypt_and_decode_video(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _decode_cb: VideoDecodeCb,
    ) {
        panic!("the decrypting demuxer stream does not decode video");
    }

    fn reset_decoder(&mut self, _stream_type: StreamType) {
        panic!("the decrypting demuxer stream does not reset a decoder");
    }

    fn deinitialize_decoder(&mut self, _stream_type: StreamType) {
        panic!("the decrypting demuxer stream does not deinitialize a decoder");
    }
}

/// The CDM. It keeps the event callback that the decrypting stream registers.
struct FakeCdm {
    event_cb: Rc<RefCell<Option<EventCb>>>,
}

struct FakeRegistration;

impl CallbackRegistration for FakeRegistration {}

impl CdmContext for FakeCdm {
    fn register_event_cb(&mut self, event_cb: EventCb) -> Option<Box<dyn CallbackRegistration>> {
        *self.event_cb.borrow_mut() = Some(event_cb);
        Some(Box::new(FakeRegistration))
    }
}

/// The messages and property records of the media log.
#[derive(Clone, Default)]
struct Logs {
    /// Each message as `{"level":"text"}`, which is what the C++ mock matches.
    messages: Arc<Mutex<Vec<String>>>,
    /// The key of each property record.
    properties: Arc<Mutex<Vec<String>>>,
}

struct RecordingBackend(Logs);

impl MediaLogBackend for RecordingBackend {
    fn add_log_record_locked(&mut self, record: MediaLogRecord) {
        for (key, value) in record.params.iter() {
            match record.record_type {
                MediaLogRecordType::Message => {
                    if let Value::String(text) = value {
                        let entry = format!("{{\"{key}\":\"{text}\"}}");
                        if let Ok(mut messages) = self.0.messages.lock() {
                            messages.push(entry);
                        }
                    }
                }
                MediaLogRecordType::MediaPropertyChange => {
                    if let Ok(mut properties) = self.0.properties.lock() {
                        properties.push(key.clone());
                    }
                }
                _ => {}
            }
        }
    }
}

/// Whether `status` is `code`, or ok when `code` is `None`, as the C++
/// `EXPECT_EQ(expected, status)` compares a `PipelineStatus`.
fn is_status(status: &PipelineStatus, code: Option<PipelineStatusCodes>) -> bool {
    match code {
        None => status.is_ok(),
        Some(code) => status.code() == Some(code),
    }
}

/// Reads one buffer from `dds` and runs the posted tasks.
fn read_on(queue: &TaskQueue, dds: &mut DecryptingDemuxerStream) -> ReadResults {
    let results: ReadResults = Rc::default();
    let sink = Rc::clone(&results);
    dds.read(
        1,
        Box::new(move |status, buffers| sink.borrow_mut().push((status, buffers))),
    );
    queue.run_until_idle();
    results
}

/// `EXPECT_EQ(status, ...)` and the buffer of one read. A missing buffer is
/// `None`, and must be an empty list.
fn expect_read(
    results: &ReadResults,
    status: DemuxerStreamStatus,
    buffer: Option<&Rc<DecoderBuffer>>,
) {
    let results = results.borrow();
    assert_eq!(results.len(), 1, "exactly one read result");
    assert_eq!(results[0].0, status);
    match buffer {
        None => assert!(results[0].1.is_empty(), "expected no buffer"),
        Some(expected) => {
            assert_eq!(results[0].1.len(), 1, "expected one buffer");
            assert!(Rc::ptr_eq(&results[0].1[0], expected), "unexpected buffer");
        }
    }
}

/// `BufferReady(kAborted, IsEmpty())`: the read was reported once, aborted.
fn expect_aborted_once(results: &ReadResults) {
    expect_read(results, DemuxerStreamStatus::Aborted, None);
}

/// The C++ `DecryptingDemuxerStreamTest` fixture and its base class.
struct Fixture {
    queue: TaskQueue,
    logs: Logs,
    audio_input: Rc<RefCell<InputState>>,
    video_input: Rc<RefCell<InputState>>,
    decryptor: Rc<RefCell<DecryptorState>>,
    decryptor_shared: SharedDecryptor,
    cdm_event_cb: Rc<RefCell<Option<EventCb>>>,
    cdm: SharedCdmContext,
    waiting_reasons: Rc<RefCell<Vec<WaitingReason>>>,
    init_statuses: Rc<RefCell<Vec<PipelineStatus>>>,
    media_log: MediaLog,
    /// The stream under test, once made.
    dds: Option<DecryptingDemuxerStream>,
    clear_encrypted_stream_buffer: Rc<DecoderBuffer>,
    encrypted_buffer: Rc<DecoderBuffer>,
    decrypted_buffer: Rc<DecoderBuffer>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let logs = Logs::default();
        let decryptor = Rc::new(RefCell::new(DecryptorState::default()));
        let decryptor_shared: SharedDecryptor = Rc::new(RefCell::new(FakeDecryptor {
            state: Rc::clone(&decryptor),
        }));
        let cdm_event_cb = Rc::new(RefCell::new(None));
        let cdm: SharedCdmContext = Rc::new(RefCell::new(FakeCdm {
            event_cb: Rc::clone(&cdm_event_cb),
        }));
        let media_log = MediaLog::with_backend(Box::new(RecordingBackend(logs.clone())));
        Fixture {
            queue,
            logs,
            audio_input: Rc::new(RefCell::new(InputState::new(DemuxerStreamType::Audio))),
            video_input: Rc::new(RefCell::new(InputState::new(DemuxerStreamType::Video))),
            decryptor,
            decryptor_shared,
            cdm_event_cb,
            cdm,
            waiting_reasons: Rc::default(),
            init_statuses: Rc::default(),
            media_log,
            dds: None,
            clear_encrypted_stream_buffer: create_fake_encrypted_stream_buffer(true),
            encrypted_buffer: create_fake_encrypted_stream_buffer(false),
            decrypted_buffer: Rc::new(DecoderBuffer::new(FAKE_BUFFER_SIZE)),
        }
    }

    /// `DecryptingDemuxerStream(task_runner, media_log, waiting_cb)`.
    fn make_stream(&self) -> DecryptingDemuxerStream {
        make_stream(&self.queue, &self.media_log, &self.waiting_reasons)
    }

    fn input_stream(&self, state: &Rc<RefCell<InputState>>) -> SharedDemuxerStream {
        Rc::new(RefCell::new(InputStream {
            queue: self.queue.clone(),
            state: Rc::clone(state),
        }))
    }

    /// `Initialize(input, cdm, ...)` with the status checked, as the C++ test
    /// does for each stream.
    fn initialize_stream(
        &mut self,
        dds: &mut DecryptingDemuxerStream,
        input: SharedDemuxerStream,
        decryptor: Option<SharedDecryptor>,
        expected: Option<PipelineStatusCodes>,
    ) {
        self.init_statuses.borrow_mut().clear();
        let statuses = Rc::clone(&self.init_statuses);
        dds.initialize(
            input,
            &self.cdm,
            decryptor,
            Box::new(move |status| statuses.borrow_mut().push(status)),
        );
        self.queue.run_until_idle();
        let statuses = self.init_statuses.borrow();
        assert_eq!(statuses.len(), 1, "the initialization must report once");
        assert!(
            is_status(&statuses[0], expected),
            "unexpected initialization status, expected {expected:?}"
        );
    }

    /// `InitializeAudioAndExpectStatus`, with the CDM that has a decryptor.
    /// `InitializeVideoAndExpectStatus` is the same with the video input.
    fn initialize_audio(
        &mut self,
        config: AudioDecoderConfig,
        expected: Option<PipelineStatusCodes>,
    ) {
        self.audio_input.borrow_mut().audio_config = config;
        let mut dds = self.make_stream();
        let input = self.input_stream(&self.audio_input);
        let decryptor = Some(Rc::clone(&self.decryptor_shared));
        self.initialize_stream(&mut dds, input, decryptor, expected);
        self.dds = Some(dds);
    }

    fn initialize_video(
        &mut self,
        config: VideoDecoderConfig,
        expected: Option<PipelineStatusCodes>,
    ) {
        self.video_input.borrow_mut().video_config = config;
        let mut dds = self.make_stream();
        let input = self.input_stream(&self.video_input);
        let decryptor = Some(Rc::clone(&self.decryptor_shared));
        self.initialize_stream(&mut dds, input, decryptor, expected);
        self.dds = Some(dds);
    }

    /// `Read(1, ...)` on the stream under test, and its results.
    fn read(&mut self) -> ReadResults {
        let dds = self.dds.as_mut().expect("the stream must be made");
        read_on(&self.queue, dds)
    }

    /// `ReadAndExpectBufferReadyWith(status, buffer)`.
    fn read_and_expect(
        &mut self,
        status: DemuxerStreamStatus,
        buffer: Option<&Rc<DecoderBuffer>>,
    ) -> ReadResults {
        let results = self.read();
        expect_read(&results, status, buffer);
        results
    }

    /// `EnterClearReadingState(is_stream_encrypted)`.
    fn enter_clear_reading_state(&mut self, is_stream_encrypted: bool) {
        // Unencrypted streams never have a DecryptConfig.
        assert!(self
            .clear_encrypted_stream_buffer
            .decrypt_config()
            .is_none());
        let buffer = if is_stream_encrypted {
            Rc::clone(&self.clear_encrypted_stream_buffer)
        } else {
            clear_buffer()
        };
        self.audio_input
            .borrow_mut()
            .script
            .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&buffer)]));
        // The decryptor is not called for a clear buffer.
        let results = self.read_and_expect(DemuxerStreamStatus::Ok, Some(&buffer));
        assert!(results.borrow()[0].1[0].decrypt_config().is_none());
        assert!(self.decryptor.borrow().decrypt_types.is_empty());
    }

    /// `EnterNormalReadingState()`.
    fn enter_normal_reading_state(&mut self) {
        let encrypted = Rc::clone(&self.encrypted_buffer);
        self.audio_input
            .borrow_mut()
            .script
            .push_back((DemuxerStreamStatus::Ok, vec![encrypted]));
        self.decryptor.borrow_mut().script.push_back((
            DecryptorStatus::Success,
            Some(Rc::clone(&self.decrypted_buffer)),
        ));
        let decrypted = Rc::clone(&self.decrypted_buffer);
        self.read_and_expect(DemuxerStreamStatus::Ok, Some(&decrypted));
    }

    /// `EnterPendingReadState()`: a read that the input stream has not
    /// answered. Returns the results of that read.
    fn enter_pending_read_state(&mut self) -> ReadResults {
        assert!(self.audio_input.borrow().held_read.is_none());
        let results = self.read();
        // The read reached the input stream, which holds it.
        assert!(self.audio_input.borrow().held_read.is_some());
        results
    }

    /// `EnterPendingDecryptState()`: a decrypt that the decryptor has not
    /// answered. Returns the results of the read.
    fn enter_pending_decrypt_state(&mut self) -> ReadResults {
        assert!(self.decryptor.borrow().held_decrypt.is_none());
        let encrypted = Rc::clone(&self.encrypted_buffer);
        self.audio_input
            .borrow_mut()
            .script
            .push_back((DemuxerStreamStatus::Ok, vec![encrypted]));
        let results = self.read();
        assert!(self.decryptor.borrow().held_decrypt.is_some());
        results
    }

    /// `EnterWaitingForKeyState()`: the decryptor reports no key. Returns the
    /// results of the read, which waits for the key.
    fn enter_waiting_for_key_state(&mut self) -> ReadResults {
        self.decryptor.borrow_mut().fixed = Some((DecryptorStatus::NoKey, None));
        let encrypted = Rc::clone(&self.encrypted_buffer);
        self.audio_input
            .borrow_mut()
            .script
            .push_back((DemuxerStreamStatus::Ok, vec![encrypted]));
        let results = self.read();
        assert!(results.borrow().is_empty(), "the read waits for the key");
        assert!(self
            .waiting_reasons
            .borrow()
            .contains(&WaitingReason::NoDecryptionKey));
        assert_eq!(self.message_count("no key for key ID"), 1);
        results
    }

    /// `SatisfyPendingDemuxerReadCB(status)`.
    fn satisfy_pending_demuxer_read(&mut self, status: DemuxerStreamStatus) {
        let held = self.audio_input.borrow_mut().held_read.take();
        let buffers = if status == DemuxerStreamStatus::Ok {
            vec![Rc::clone(&self.encrypted_buffer)]
        } else {
            Vec::new()
        };
        let read_cb = held.expect("a read must be pending");
        read_cb(status, buffers);
    }

    /// `Reset(NewExpectedClosure())`: starts a reset and runs the posted tasks.
    /// Returns the flag that the reset closure sets when it runs.
    fn start_reset(&mut self) -> Rc<RefCell<bool>> {
        let called = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&called);
        self.dds
            .as_mut()
            .expect("the stream must be made")
            .reset(Box::new(move || *flag.borrow_mut() = true));
        self.queue.run_until_idle();
        called
    }

    /// `Reset(NewExpectedClosure())` when the reset closure must run at once.
    fn reset(&mut self) {
        let called = self.start_reset();
        assert!(*called.borrow(), "the reset closure must run");
    }

    /// Answers the held decrypt with `status` and no buffer.
    fn run_pending_decrypt(&mut self, status: DecryptorStatus) {
        let held = self.decryptor.borrow_mut().held_decrypt.take();
        let decrypt_cb = held.expect("a decrypt must be pending");
        decrypt_cb(status, None);
    }

    /// Fires the CDM event `event`, as the CDM does.
    fn fire_cdm_event(&self, event: CdmEvent) {
        let event_cb = self
            .cdm_event_cb
            .borrow()
            .clone()
            .expect("the event callback must be registered");
        event_cb(event);
    }

    /// The C++ destructor of the stream under test: the stream is dropped, and
    /// the posted callbacks run.
    fn destroy_stream(&mut self) {
        self.dds.take();
        self.queue.run_until_idle();
    }

    /// The number of messages that contain `needle`.
    fn message_count(&self, needle: &str) -> usize {
        match self.logs.messages.lock() {
            Ok(messages) => messages.iter().filter(|m| m.contains(needle)).count(),
            Err(_) => 0,
        }
    }

    /// The number of property records whose key contains `needle`.
    fn property_count(&self, needle: &str) -> usize {
        match self.logs.properties.lock() {
            Ok(properties) => properties.iter().filter(|p| p.contains(needle)).count(),
            Err(_) => 0,
        }
    }
}

/// `DecryptingDemuxerStream(task_runner, media_log, waiting_cb)` with the
/// waiting callback recording its reasons.
fn make_stream(
    queue: &TaskQueue,
    media_log: &MediaLog,
    waiting_reasons: &Rc<RefCell<Vec<WaitingReason>>>,
) -> DecryptingDemuxerStream {
    let reasons = Rc::clone(waiting_reasons);
    let waiting_cb: WaitingCb = Rc::new(move |reason| reasons.borrow_mut().push(reason));
    DecryptingDemuxerStream::new(Rc::new(queue.clone()), Some(media_log), waiting_cb)
}

impl Drop for Fixture {
    /// The fixture destructor: the stream is destroyed, and the posted tasks
    /// run.
    fn drop(&mut self) {
        self.dds.take();
        self.queue.run_until_idle();
    }
}

#[test]
fn initialize_normal_audio() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    assert!(
        f.cdm_event_cb.borrow().is_some(),
        "the CDM event callback is registered"
    );
    assert!(f.property_count("AudioTracks") >= 1);

    let input = audio_config(44100);
    let dds = f.dds.as_mut().expect("initialized");
    let output = dds.audio_decoder_config();
    assert_eq!(dds.stream_type(), DemuxerStreamType::Audio);
    assert!(!output.is_encrypted());
    assert_eq!(input.bytes_per_channel(), output.bytes_per_channel());
    assert_eq!(input.channel_layout(), output.channel_layout());
    assert_eq!(input.sample_format(), output.sample_format());
    assert_eq!(input.samples_per_second(), output.samples_per_second());
}

#[test]
fn initialize_normal_video() {
    let mut f = Fixture::new();
    let input = normal_encrypted_video_config();
    f.initialize_video(input.clone(), None);
    assert!(f.cdm_event_cb.borrow().is_some());

    let dds = f.dds.as_mut().expect("initialized");
    let output = dds.video_decoder_config();
    assert_eq!(dds.stream_type(), DemuxerStreamType::Video);
    assert!(!output.is_encrypted());
    assert_eq!(input.codec(), output.codec());
    assert_eq!(input.alpha_mode(), output.alpha_mode());
    assert_eq!(input.profile(), output.profile());
    assert_eq!(input.coded_size(), output.coded_size());
    assert_eq!(input.visible_rect(), output.visible_rect());
    assert_eq!(input.natural_size(), output.natural_size());
    assert_eq!(input.extra_data(), output.extra_data());
}

#[test]
fn initialize_cdm_without_decryptor() {
    let mut f = Fixture::new();
    f.audio_input.borrow_mut().audio_config = audio_config(44100);
    let mut dds = f.make_stream();
    let input = f.input_stream(&f.audio_input);
    f.initialize_stream(
        &mut dds,
        input,
        None,
        Some(PipelineStatusCodes::DecoderErrorNotSupported),
    );
    f.dds = Some(dds);
}

/// Test normal read case where the buffer is encrypted.
#[test]
fn read_normal() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_normal_reading_state();
}

/// Test that metadata from the decrypted buffer is preserved by the decrypting
/// stream.
#[test]
fn metadata_preserved() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);

    let expected_timestamp = TimeDelta::from_micros(123);
    let expected_duration = TimeDelta::from_micros(456);
    let expected_padding: DiscardPadding = (TimeDelta::from_micros(10), TimeDelta::from_micros(20));

    let mut encrypted = DecoderBuffer::new(FAKE_BUFFER_SIZE);
    let config = DecryptConfig::create_cenc_config(&FAKE_KEY_ID, &FAKE_IV, &[]);
    encrypted.set_decrypt_config(Some(Box::new(config)));
    encrypted.set_timestamp(expected_timestamp);
    encrypted.set_duration(expected_duration);
    encrypted.set_is_key_frame(true);
    encrypted.writable_side_data().discard_padding = expected_padding;
    let encrypted = Rc::new(encrypted);

    f.audio_input
        .borrow_mut()
        .script
        .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&encrypted)]));
    // The decryptor copies the metadata of the encrypted buffer into the clear
    // one, as the C++ test does.
    let mut decrypted = DecoderBuffer::new(FAKE_BUFFER_SIZE);
    decrypted.copy_metadata_clear_buffer_from(&encrypted);
    f.decryptor
        .borrow_mut()
        .script
        .push_back((DecryptorStatus::Success, Some(Rc::new(decrypted))));

    let results = f.read();
    let results = results.borrow();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, DemuxerStreamStatus::Ok);
    let buffer = &results[0].1[0];
    assert_eq!(buffer.timestamp(), expected_timestamp);
    assert_eq!(buffer.duration(), expected_duration);
    assert!(buffer.is_key_frame());
    assert_eq!(
        buffer.side_data().map(|side| side.discard_padding),
        Some(expected_padding)
    );
}

/// Test normal read case where the buffer is clear.
#[test]
fn read_clear_buffer_in_encrypted_stream() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_clear_reading_state(true);
}

#[test]
fn read_clear_buffer_in_clear_stream() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_clear_reading_state(false);
}

/// Test the case where the decryptor returns error during read.
#[test]
fn read_decrypt_error() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let encrypted = Rc::clone(&f.encrypted_buffer);
    f.audio_input
        .borrow_mut()
        .script
        .push_back((DemuxerStreamStatus::Ok, vec![encrypted]));
    f.decryptor.borrow_mut().fixed = Some((DecryptorStatus::Error, None));
    f.read_and_expect(DemuxerStreamStatus::Error, None);
    assert_eq!(f.message_count("DecryptingDemuxerStream: decrypt error"), 1);
}

/// Test the case where the decryptor errors for mismatched subsamples.
#[test]
fn read_mismatched_subsample_error() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);

    // The subsamples of this buffer do not add up to its size.
    let mut mismatched = DecoderBuffer::copy_from(&[42, 22, 26, 13, 7, 16, 8, 2]);
    mismatched.set_timestamp(TimeDelta::from_micros(42_000_000));
    mismatched.set_duration(TimeDelta::from_micros(64_000_000));
    let config = DecryptConfig::create_cenc_config(
        b"fake_key_id",
        b"fake_iv_16_bytes",
        &[
            SubsampleEntry::new(1, 1),
            SubsampleEntry::new(2, 2),
            SubsampleEntry::new(3, 3),
        ],
    );
    mismatched.set_decrypt_config(Some(Box::new(config)));
    f.encrypted_buffer = Rc::new(mismatched);

    let encrypted = Rc::clone(&f.encrypted_buffer);
    f.audio_input
        .borrow_mut()
        .script
        .push_back((DemuxerStreamStatus::Ok, vec![encrypted]));
    f.decryptor.borrow_mut().fixed = Some((DecryptorStatus::Error, None));
    f.read_and_expect(DemuxerStreamStatus::Error, None);
    assert_eq!(
        f.message_count("DecryptingDemuxerStream: Subsamples for Buffer do not match"),
        1
    );
}

/// Test the case where the decryptor returns kNeedMoreData during read.
#[test]
fn read_decrypt_need_more_data() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let encrypted = Rc::clone(&f.encrypted_buffer);
    f.audio_input
        .borrow_mut()
        .script
        .push_back((DemuxerStreamStatus::Ok, vec![encrypted]));
    f.decryptor.borrow_mut().fixed = Some((DecryptorStatus::NeedMoreData, None));
    f.read_and_expect(DemuxerStreamStatus::Error, None);
    assert_eq!(f.message_count("DecryptingDemuxerStream: decrypt error"), 1);
}

/// Test the case where the input is an end-of-stream buffer.
#[test]
fn read_end_of_stream() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_normal_reading_state();

    // No decrypt is expected for the end-of-stream buffer.
    let eos = Rc::new(DecoderBuffer::create_eos_buffer(None));
    let decrypts_before = f.decryptor.borrow().decrypt_types.len();
    f.audio_input
        .borrow_mut()
        .script
        .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&eos)]));
    let results = f.read_and_expect(DemuxerStreamStatus::Ok, Some(&eos));
    assert!(results.borrow()[0].1[0].end_of_stream());
    assert_eq!(f.decryptor.borrow().decrypt_types.len(), decrypts_before);
}

/// Test the case where a key is added while the decryptor is in the
/// waiting-for-key state.
#[test]
fn key_added_during_waiting_for_key() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_waiting_for_key_state();

    // The key arrives, and the decrypt that waited now succeeds.
    f.decryptor.borrow_mut().fixed = Some((
        DecryptorStatus::Success,
        Some(Rc::clone(&f.decrypted_buffer)),
    ));
    f.fire_cdm_event(CdmEvent::HasAdditionalUsableKey);
    f.queue.run_until_idle();
    assert_eq!(
        f.message_count("DecryptingDemuxerStream: key was added, resuming decrypt"),
        1
    );
    let decrypted = Rc::clone(&f.decrypted_buffer);
    expect_read(&results, DemuxerStreamStatus::Ok, Some(&decrypted));
}

/// Test the case where a key is added while the decryptor is in the
/// pending-decrypt state.
#[test]
fn key_added_during_pending_decrypt() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_pending_decrypt_state();

    f.decryptor.borrow_mut().fixed = Some((
        DecryptorStatus::Success,
        Some(Rc::clone(&f.decrypted_buffer)),
    ));
    // The decrypt callback is returned after the correct decryption key is
    // added.
    f.fire_cdm_event(CdmEvent::HasAdditionalUsableKey);
    f.run_pending_decrypt(DecryptorStatus::NoKey);
    f.queue.run_until_idle();
    assert_eq!(f.message_count("no key for key ID"), 1);
    assert_eq!(
        f.message_count("DecryptingDemuxerStream: key was added, resuming decrypt"),
        1
    );
    let decrypted = Rc::clone(&f.decrypted_buffer);
    expect_read(&results, DemuxerStreamStatus::Ok, Some(&decrypted));
}

/// Test resetting in kIdle state but has not returned any buffer.
#[test]
fn reset_during_idle_after_initialization() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.reset();
}

/// Test resetting in kIdle state after having returned one buffer.
#[test]
fn reset_during_idle_after_read_one_buffer() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_normal_reading_state();
    f.reset();
}

/// Test resetting in kPendingDemuxerRead state.
#[test]
fn reset_during_pending_demuxer_read() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_pending_read_state();

    // The reset waits for the read that the input still holds. When the input
    // answers, the read is completed as aborted, and the reset closure runs.
    let closure_ran = f.start_reset();
    assert!(!*closure_ran.borrow());
    f.satisfy_pending_demuxer_read(DemuxerStreamStatus::Ok);
    f.queue.run_until_idle();
    expect_aborted_once(&results);
    assert!(*closure_ran.borrow(), "the reset closure must run");
    assert_eq!(
        results.borrow().len(),
        1,
        "the late answer must not complete the read again"
    );
}

/// Test resetting in kPendingDecrypt state.
#[test]
fn reset_during_pending_decrypt() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_pending_decrypt_state();
    f.reset();
    expect_aborted_once(&results);
}

/// Test resetting in kWaitingForKey state.
#[test]
fn reset_during_waiting_for_key() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_waiting_for_key_state();
    f.reset();
    expect_aborted_once(&results);
}

/// Test resetting after reset.
#[test]
fn reset_after_reset() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_normal_reading_state();
    f.reset();
    f.reset();
}

/// Test aborted read on the demuxer stream.
#[test]
fn demuxer_read_aborted() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.audio_input
        .borrow_mut()
        .script
        .push_back((DemuxerStreamStatus::Aborted, Vec::new()));
    f.read_and_expect(DemuxerStreamStatus::Aborted, None);
}

/// Test resetting when waiting for an aborted read.
#[test]
fn reset_during_aborted_demuxer_read() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_pending_read_state();

    let closure_ran = f.start_reset();
    f.satisfy_pending_demuxer_read(DemuxerStreamStatus::Aborted);
    f.queue.run_until_idle();
    expect_aborted_once(&results);
    assert!(*closure_ran.borrow(), "the reset closure must run");
    assert_eq!(results.borrow().len(), 1);
}

/// Test config change on the input demuxer stream.
#[test]
fn demuxer_read_config_changed() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.audio_input.borrow_mut().audio_config = audio_config(88200);
    f.audio_input
        .borrow_mut()
        .script
        .push_back((DemuxerStreamStatus::ConfigChanged, Vec::new()));
    f.read_and_expect(DemuxerStreamStatus::ConfigChanged, None);
}

/// Test resetting when waiting for a config changed read. The read is
/// completed with `ConfigChanged`, not with `Aborted`.
#[test]
fn reset_during_config_changed_demuxer_read() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_pending_read_state();

    let closure_ran = f.start_reset();
    f.satisfy_pending_demuxer_read(DemuxerStreamStatus::ConfigChanged);
    f.queue.run_until_idle();
    assert!(*closure_ran.borrow(), "the reset closure must run");
    expect_read(&results, DemuxerStreamStatus::ConfigChanged, None);
}

// The following tests test destruction in various scenarios. The destruction
// happens when the stream is dropped, and the read that is pending gets an
// aborted result.

/// Test destruction in kIdle state but has not returned any buffer.
#[test]
fn destroy_during_idle_after_initialization() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.destroy_stream();
}

/// Test destruction in kIdle state after having returned one buffer.
#[test]
fn destroy_during_idle_after_read_one_buffer() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_normal_reading_state();
    f.destroy_stream();
}

/// Test destruction in kPendingDemuxerRead state.
#[test]
fn destroy_during_pending_demuxer_read() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_pending_read_state();
    f.destroy_stream();
    expect_aborted_once(&results);
}

/// Test destruction in kPendingDecrypt state.
#[test]
fn destroy_during_pending_decrypt() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_pending_decrypt_state();
    f.destroy_stream();
    expect_aborted_once(&results);
}

/// Test destruction in kWaitingForKey state.
#[test]
fn destroy_during_waiting_for_key() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    let results = f.enter_waiting_for_key_state();
    f.destroy_stream();
    expect_aborted_once(&results);
}

/// Test destruction after reset.
#[test]
fn destroy_after_reset() {
    let mut f = Fixture::new();
    f.initialize_audio(audio_config(44100), None);
    f.enter_normal_reading_state();
    f.reset();
    f.destroy_stream();
}

/// `ClearLeadReporting`, the `TEST_P` of the C++ with `AllCombos`: every
/// combination of the encryption of the audio and of the video stream. The
/// nine cases run in one test, each with its own fixture.
#[test]
fn clear_lead_reporting() {
    let states = [
        EncryptionType::Encrypted,
        EncryptionType::EncryptedWithClearLead,
        EncryptionType::Clear,
    ];
    for audio_state in states {
        for video_state in states {
            let mut f = Fixture::new();
            let mut audio = f.make_stream();
            f.audio_input.borrow_mut().audio_config = audio_config(44100);
            let audio_input = f.input_stream(&f.audio_input);
            f.initialize_stream(
                &mut audio,
                audio_input,
                Some(Rc::clone(&f.decryptor_shared)),
                None,
            );

            let mut video = f.make_stream();
            f.video_input.borrow_mut().video_config = normal_encrypted_video_config();
            let video_input = f.input_stream(&f.video_input);
            f.initialize_stream(
                &mut video,
                video_input,
                Some(Rc::clone(&f.decryptor_shared)),
                None,
            );

            drive_stream(&mut f, &mut audio, true, audio_state);
            drive_stream(&mut f, &mut video, false, video_state);

            assert_eq!(
                audio.has_clear_lead(),
                audio_state != EncryptionType::Encrypted
            );
            assert_eq!(
                video.has_clear_lead(),
                video_state != EncryptionType::Encrypted
            );
        }
    }
}

/// `DriveStream(stream, input, state, type)`.
fn drive_stream(
    f: &mut Fixture,
    stream: &mut DecryptingDemuxerStream,
    is_audio: bool,
    state: EncryptionType,
) {
    let input = if is_audio {
        Rc::clone(&f.audio_input)
    } else {
        Rc::clone(&f.video_input)
    };
    let (stream_type, type_name) = if is_audio {
        (StreamType::Audio, "audio")
    } else {
        (StreamType::Video, "video")
    };
    let clear = clear_buffer();
    let encrypted = Rc::clone(&f.encrypted_buffer);
    let decrypted = Rc::clone(&f.decrypted_buffer);
    match state {
        EncryptionType::Encrypted => {
            input
                .borrow_mut()
                .script
                .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&encrypted)]));
            f.decryptor
                .borrow_mut()
                .script
                .push_back((DecryptorStatus::Success, Some(Rc::clone(&decrypted))));
            let results = read_on(&f.queue, stream);
            expect_read(&results, DemuxerStreamStatus::Ok, Some(&decrypted));
        }
        EncryptionType::EncryptedWithClearLead => {
            input
                .borrow_mut()
                .script
                .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&clear)]));
            input
                .borrow_mut()
                .script
                .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&encrypted)]));
            let clear_results = read_on(&f.queue, stream);
            expect_read(&clear_results, DemuxerStreamStatus::Ok, Some(&clear));
            assert!(stream.has_clear_lead());

            f.decryptor
                .borrow_mut()
                .script
                .push_back((DecryptorStatus::Success, Some(Rc::clone(&decrypted))));
            let results = read_on(&f.queue, stream);
            expect_read(&results, DemuxerStreamStatus::Ok, Some(&decrypted));
            assert_eq!(
                f.message_count(&format!(
                    "{{\"info\":\"{type_name} stream: First switch from clear to encrypted buffers.\"}}"
                )),
                1
            );
        }
        EncryptionType::Clear => {
            input
                .borrow_mut()
                .script
                .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&clear)]));
            input
                .borrow_mut()
                .script
                .push_back((DemuxerStreamStatus::Ok, vec![Rc::clone(&clear)]));
            let first = read_on(&f.queue, stream);
            expect_read(&first, DemuxerStreamStatus::Ok, Some(&clear));
            let second = read_on(&f.queue, stream);
            expect_read(&second, DemuxerStreamStatus::Ok, Some(&clear));
        }
    }
    // The decryptor is used for the stream type of this stream only.
    let decrypt_types = f.decryptor.borrow().decrypt_types.clone();
    if state != EncryptionType::Clear {
        assert_eq!(decrypt_types.last(), Some(&stream_type));
    }
    f.decryptor.borrow_mut().decrypt_types.clear();
}
