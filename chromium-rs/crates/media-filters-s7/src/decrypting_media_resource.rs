// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decrypting_media_resource.h` and
//! `media/filters/decrypting_media_resource.cc`.
//!
//! `DecryptingMediaResource` wraps a media resource and puts a
//! `DecryptingDemuxerStream` in front of each of its streams. Before
//! initialization it hands out the streams of the wrapped resource; after
//! initialization it hands out the decrypting streams.
//!
//! The C++ class takes a `MediaResource*` that gives raw `DemuxerStream*`
//! pointers, and a `CdmContext*` whose `GetDecryptor()` returns a raw pointer.
//! A `DecryptingDemuxerStream` needs shared handles to both, because it keeps
//! reading from its input and decrypting through them. The two traits below
//! are the shared forms of those accessors. The wrapped resource implements
//! [`SharedStreams`], and the caller implements [`DecryptorSource`] for the
//! CDM.
//!
//! The C++ `MediaResource` interface returns raw pointers, so this type is not
//! a [`media_base_s5::media_resource::MediaResource`]. Its `get_all_streams`
//! is an inherent method that returns shared handles.
//!
//! ## Differences from the C++
//!
//! - The constructor does not check that the decryptor can always decrypt
//!   (`DCHECK(cdm_context_->GetDecryptor()->CanAlwaysDecrypt())`). The decryptor
//!   is asked for each stream when it is initialized, as the C++ does.
//! - `DVLOG` logging is left out.
//! - Callbacks of the decrypting streams are posted to the task queue that is
//!   given to the constructor, as in the C++ code. `initialize`'s callback runs
//!   there too.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use media_base_s2::waiting::WaitingCb;
use media_base_s5::pipeline_status::PipelineStatus;
use media_base_s6::media_log::MediaLog;
use media_filters_s1::decrypting_demuxer_stream::{
    DecryptingDemuxerStream, SharedCdmContext, SharedDecryptor, SharedDemuxerStream,
};

/// The `InitCB` of the C++ class: called with whether all streams initialized.
pub type InitCb = Box<dyn FnOnce(bool)>;

/// The streams of the wrapped media resource, as shared handles. This is the
/// `GetAllStreams()` of the C++ `MediaResource`.
pub trait SharedStreams {
    /// The streams of the resource. The handles stay valid while the resource
    /// is alive.
    fn get_all_shared_streams(&self) -> Vec<SharedDemuxerStream>;
}

/// The decryptor of the CDM, as a shared handle. The C++ code calls
/// `cdm_context->GetDecryptor()` for each stream, and so does this.
pub trait DecryptorSource {
    /// The decryptor, or `None` when the CDM has none.
    fn shared_decryptor(&self) -> Option<SharedDecryptor>;
}

/// The state that the initialization callbacks of the decrypting streams share.
#[derive(Default)]
struct InitState {
    /// Number of `DecryptingDemuxerStream`s that have yet to be initialized.
    num_dds_pending_init: usize,
    /// Called once, when the last stream initializes or the first one fails.
    init_cb: Option<InitCb>,
}

/// `DecryptingMediaResource::OnDecryptingDemuxerInitialized`.
fn on_decrypting_demuxer_initialized(state: &RefCell<InitState>, status: PipelineStatus) {
    // The callback is taken out before it runs, so the borrow ends first.
    let outcome = {
        let mut state = state.borrow_mut();
        state.num_dds_pending_init = state.num_dds_pending_init.saturating_sub(1);
        if state.init_cb.is_none() {
            return;
        }
        if !status.is_ok() {
            state.init_cb.take().map(|cb| (cb, false))
        } else if state.num_dds_pending_init == 0 {
            state.init_cb.take().map(|cb| (cb, true))
        } else {
            None
        }
    };
    if let Some((init_cb, success)) = outcome {
        init_cb(success);
    }
}

/// `DecryptingMediaResource`.
pub struct DecryptingMediaResource<'a> {
    media_resource: &'a dyn SharedStreams,
    decryptor_source: &'a dyn DecryptorSource,
    cdm_context: SharedCdmContext,
    /// `media_log_`: a clone of the log that the constructor gets.
    media_log: MediaLog,
    task_queue: Rc<TaskQueue>,
    init_state: Rc<RefCell<InitState>>,
    /// `owned_streams_`: the decrypting streams that this class created.
    owned_streams: Vec<Rc<RefCell<DecryptingDemuxerStream>>>,
    /// `streams_`: the decrypting streams, once created.
    streams: Vec<SharedDemuxerStream>,
}

impl<'a> DecryptingMediaResource<'a> {
    /// `DecryptingMediaResource(media_resource, cdm_context, media_log,
    /// task_runner)`. The media log is cloned, as `MediaLog::CloneSafely` does
    /// in C++.
    pub fn new(
        media_resource: &'a dyn SharedStreams,
        decryptor_source: &'a dyn DecryptorSource,
        cdm_context: SharedCdmContext,
        media_log: Option<&MediaLog>,
        task_queue: Rc<TaskQueue>,
    ) -> Self {
        // DCHECK(media_log_) of the C++ constructor.
        debug_assert!(media_log.is_some(), "the media log must be set");
        let media_log = MediaLog::clone_safely(media_log).unwrap_or_default();
        Self {
            media_resource,
            decryptor_source,
            cdm_context,
            media_log,
            task_queue,
            init_state: Rc::new(RefCell::new(InitState::default())),
            owned_streams: Vec::new(),
            streams: Vec::new(),
        }
    }

    /// `GetAllStreams()`: the decrypting streams once they exist, otherwise the
    /// streams of the wrapped resource.
    pub fn get_all_streams(&self) -> Vec<SharedDemuxerStream> {
        if !self.streams.is_empty() {
            return self.streams.clone();
        }
        self.media_resource.get_all_shared_streams()
    }

    /// `Initialize(init_cb, waiting_cb)`. Creates a `DecryptingDemuxerStream`
    /// for each stream of the wrapped resource, and calls `init_cb` once, with
    /// `true` when all of them initialize and with `false` when the first one
    /// fails.
    pub fn initialize(&mut self, init_cb: InitCb, waiting_cb: WaitingCb) {
        let streams = self.media_resource.get_all_shared_streams();

        // Save the callback, so that it runs when the decrypting streams have
        // finished initialization.
        {
            let mut state = self.init_state.borrow_mut();
            state.init_cb = Some(init_cb);
            state.num_dds_pending_init = streams.len();
        }

        for stream in streams {
            let dds = Rc::new(RefCell::new(DecryptingDemuxerStream::new(
                Rc::clone(&self.task_queue),
                Some(&self.media_log),
                Rc::clone(&waiting_cb),
            )));

            // The decrypting stream always calls back asynchronously, so there
            // is no reentrancy here.
            let weak: Weak<RefCell<InitState>> = Rc::downgrade(&self.init_state);
            let on_initialized: Box<dyn FnOnce(PipelineStatus)> =
                Box::new(move |status: PipelineStatus| {
                    if let Some(state) = weak.upgrade() {
                        on_decrypting_demuxer_initialized(&state, status);
                    }
                });
            let decryptor: Option<SharedDecryptor> = self.decryptor_source.shared_decryptor();
            dds.borrow_mut()
                .initialize(stream, &self.cdm_context, decryptor, on_initialized);

            let shared: SharedDemuxerStream = dds.clone();
            self.streams.push(shared);
            self.owned_streams.push(dds);
        }
    }

    /// `DecryptingDemuxerStreamCountForTesting()`: the number of decrypting
    /// streams that were created.
    pub fn decrypting_demuxer_stream_count_for_testing(&self) -> usize {
        self.owned_streams.len()
    }
}

#[cfg(test)]
mod tests {
    //! Port of `media/filters/decrypting_media_resource_unittest.cc`.
    //!
    //! The C++ fixture uses gmock mocks. Here the demuxer, the streams, the
    //! decryptor and the CDM are small fakes, and the fixture's streams answer
    //! reads with a fixed reply, posted to the task queue.

    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use media_base_s1::channel_layout::ChannelLayoutConfig;
    use media_base_s1::sample_format::SampleFormat;
    use media_base_s10::callback_registry::CallbackRegistration;
    use media_base_s10::cdm_context::{CdmContext, EventCb};
    use media_base_s10::decryptor::{
        AudioDecodeCb, DecoderInitCb, DecryptCb, Decryptor, DecryptorStatus, StreamType,
        VideoDecodeCb,
    };
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s2::video_transformation::{VideoRotation, VideoTransformation};
    use media_base_s2::waiting::{WaitingCb, WaitingReason};
    use media_base_s3::demuxer_stream::{
        DemuxerStream, DemuxerStreamStatus, DemuxerStreamType, ReadCb, StreamLiveness,
    };
    use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
    use media_base_s4::audio_decoder_config::AudioDecoderConfig;
    use media_base_s4::video_color_space::VideoColorSpace;
    use media_base_s5::decoder_buffer::DecoderBuffer;
    use media_base_s5::decrypt_config::DecryptConfig;
    use media_base_s5::video_decoder_config::{AlphaMode, VideoDecoderConfig};
    use media_base_s6::media_log::MediaLog;
    use media_base_s6::media_util::empty_extra_data;
    use media_filters_s1::decrypting_demuxer_stream::{
        SharedCdmContext, SharedDecryptor, SharedDemuxerStream,
    };
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s2::geometry::rect::Rect;

    use super::{DecryptingMediaResource, DecryptorSource, SharedStreams};

    /// `kFakeBufferSize`.
    const FAKE_BUFFER_SIZE: usize = 16;
    /// `kFakeKeyId`: the bytes of "Key ID".
    const FAKE_KEY_ID: [u8; 6] = [0x4b, 0x65, 0x79, 0x20, 0x49, 0x44];
    /// `kFakeIv`: the bytes of "0123456789abcdef".
    const FAKE_IV: &[u8; 16] = b"0123456789abcdef";

    /// A reply of an input stream: its status, and its buffers.
    type InputReply = (DemuxerStreamStatus, Vec<Rc<DecoderBuffer>>);

    /// A reply of the decryptor: its status, and the decrypted buffer.
    type DecryptReply = (DecryptorStatus, Option<Rc<DecoderBuffer>>);

    /// `ReturnBuffer(buffer)` of the C++ test, and the `ReturnBuffer` of the
    /// other tests: the reply of a read.
    fn buffer_reply(buffer: &Rc<DecoderBuffer>) -> InputReply {
        (DemuxerStreamStatus::Ok, vec![Rc::clone(buffer)])
    }

    /// `encrypted_buffer_`: a buffer of `kFakeBufferSize` bytes with a CENC
    /// decrypt config.
    fn encrypted_buffer() -> Rc<DecoderBuffer> {
        let mut buffer = DecoderBuffer::new(FAKE_BUFFER_SIZE);
        let config = DecryptConfig::create_cenc_config(&FAKE_KEY_ID, FAKE_IV, &[]);
        buffer.set_decrypt_config(Some(Box::new(config)));
        Rc::new(buffer)
    }

    /// `TestAudioConfig::Normal()` or `NormalEncrypted()`.
    fn audio_config(encrypted: bool) -> AudioDecoderConfig {
        AudioDecoderConfig::new(
            AudioCodec::Vorbis,
            SampleFormat::PlanarF32,
            ChannelLayoutConfig::stereo(),
            44100,
            &empty_extra_data(),
            if encrypted {
                EncryptionScheme::Cenc
            } else {
                EncryptionScheme::Unencrypted
            },
        )
    }

    /// `TestVideoConfig::Normal()` or `NormalEncrypted()`: a 320 by 240 AV1
    /// config.
    fn video_config(encrypted: bool) -> VideoDecoderConfig {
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
            if encrypted {
                EncryptionScheme::Cenc
            } else {
                EncryptionScheme::Unencrypted
            },
        )
    }

    /// `FakeDemuxerStream` of `CreateMockDemuxerStream`. Each read gets the
    /// next scripted reply, or `fixed` once the script is empty. A read with
    /// neither is held.
    struct InputStream {
        queue: Rc<TaskQueue>,
        stream_type: DemuxerStreamType,
        audio: AudioDecoderConfig,
        video: VideoDecoderConfig,
        script: VecDeque<InputReply>,
        fixed: Option<InputReply>,
        held: Vec<ReadCb<Rc<DecoderBuffer>>>,
    }

    impl DemuxerStream for InputStream {
        type DecoderBuffer = Rc<DecoderBuffer>;
        type AudioDecoderConfig = AudioDecoderConfig;
        type VideoDecoderConfig = VideoDecoderConfig;

        fn read(&mut self, _count: u32, read_cb: ReadCb<Rc<DecoderBuffer>>) {
            match self.script.pop_front().or_else(|| self.fixed.clone()) {
                Some((status, buffers)) => {
                    self.queue.post(move || read_cb(status, buffers));
                }
                None => self.held.push(read_cb),
            }
        }

        fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
            self.audio.clone()
        }

        fn video_decoder_config(&mut self) -> VideoDecoderConfig {
            self.video.clone()
        }

        fn stream_type(&self) -> DemuxerStreamType {
            self.stream_type
        }

        fn liveness(&self) -> StreamLiveness {
            StreamLiveness::Unknown
        }

        fn supports_config_changes(&mut self) -> bool {
            false
        }
    }

    /// The state of the decryptor: the reply of each decrypt, and a decrypt
    /// with no reply is held.
    #[derive(Default)]
    struct DecryptorState {
        fixed: Option<DecryptReply>,
        held: Option<DecryptCb>,
    }

    /// The decryptor. The decrypting streams call only `decrypt` and
    /// `cancel_decrypt`.
    struct FakeDecryptor {
        state: Rc<RefCell<DecryptorState>>,
    }

    impl Decryptor for FakeDecryptor {
        fn decrypt(
            &mut self,
            _stream_type: StreamType,
            _encrypted: Rc<DecoderBuffer>,
            decrypt_cb: DecryptCb,
        ) {
            let reply = self.state.borrow().fixed.clone();
            match reply {
                Some((status, buffer)) => decrypt_cb(status, buffer),
                None => {
                    let previous = self.state.borrow_mut().held.replace(decrypt_cb);
                    assert!(previous.is_none(), "a second decrypt was started");
                }
            }
        }

        fn cancel_decrypt(&mut self, _stream_type: StreamType) {
            let held = self.state.borrow_mut().held.take();
            if let Some(decrypt_cb) = held {
                decrypt_cb(DecryptorStatus::Success, None);
            }
        }

        fn initialize_audio_decoder(
            &mut self,
            _config: &AudioDecoderConfig,
            _init_cb: DecoderInitCb,
        ) {
            panic!("the decrypting media resource does not initialize a decoder");
        }

        fn initialize_video_decoder(
            &mut self,
            _config: &VideoDecoderConfig,
            _init_cb: DecoderInitCb,
        ) {
            panic!("the decrypting media resource does not initialize a decoder");
        }

        fn decrypt_and_decode_audio(
            &mut self,
            _encrypted: Rc<DecoderBuffer>,
            _decode_cb: AudioDecodeCb,
        ) {
            panic!("the decrypting media resource does not decode audio");
        }

        fn decrypt_and_decode_video(
            &mut self,
            _encrypted: Rc<DecoderBuffer>,
            _decode_cb: VideoDecodeCb,
        ) {
            panic!("the decrypting media resource does not decode video");
        }

        fn reset_decoder(&mut self, _stream_type: StreamType) {
            panic!("the decrypting media resource does not reset a decoder");
        }

        fn deinitialize_decoder(&mut self, _stream_type: StreamType) {
            panic!("the decrypting media resource does not deinitialize a decoder");
        }
    }

    /// The CDM. The decrypting streams only register an event callback.
    struct FakeCdm;

    struct FakeRegistration;

    impl CallbackRegistration for FakeRegistration {}

    impl CdmContext for FakeCdm {
        fn register_event_cb(
            &mut self,
            _event_cb: EventCb,
        ) -> Option<Box<dyn CallbackRegistration>> {
            Some(Box::new(FakeRegistration))
        }
    }

    /// The demuxer that the decrypting media resource wraps.
    #[derive(Default)]
    struct FakeDemuxer {
        streams: RefCell<Vec<SharedDemuxerStream>>,
    }

    impl SharedStreams for FakeDemuxer {
        fn get_all_shared_streams(&self) -> Vec<SharedDemuxerStream> {
            self.streams.borrow().clone()
        }
    }

    /// The decryptor source of the CDM. Each call takes the next entry of
    /// `script`, and `fixed` once the script is empty.
    struct FakeDecryptorSource {
        script: RefCell<VecDeque<Option<SharedDecryptor>>>,
        fixed: Option<SharedDecryptor>,
    }

    impl DecryptorSource for FakeDecryptorSource {
        fn shared_decryptor(&self) -> Option<SharedDecryptor> {
            let next = self.script.borrow_mut().pop_front();
            match next {
                Some(decryptor) => decryptor,
                None => self.fixed.clone(),
            }
        }
    }

    /// The objects that the tests share.
    struct Env {
        queue: Rc<TaskQueue>,
        decryptor_state: Rc<RefCell<DecryptorState>>,
        decryptor: SharedDecryptor,
        cdm: SharedCdmContext,
        waiting: Rc<RefCell<Vec<WaitingReason>>>,
        demuxer: FakeDemuxer,
        encrypted: Rc<DecoderBuffer>,
    }

    impl Env {
        fn new() -> Self {
            let decryptor_state = Rc::new(RefCell::new(DecryptorState::default()));
            let decryptor: SharedDecryptor = Rc::new(RefCell::new(FakeDecryptor {
                state: Rc::clone(&decryptor_state),
            }));
            let cdm: SharedCdmContext = Rc::new(RefCell::new(FakeCdm));
            Env {
                queue: Rc::new(TaskQueue::default()),
                decryptor_state,
                decryptor,
                cdm,
                waiting: Rc::default(),
                demuxer: FakeDemuxer::default(),
                encrypted: encrypted_buffer(),
            }
        }

        /// `AddStream(type, encrypted)`: an input stream with a config of that
        /// type, and no reply until one is scripted.
        fn add_stream(
            &self,
            stream_type: DemuxerStreamType,
            encrypted: bool,
        ) -> Rc<RefCell<InputStream>> {
            let input = Rc::new(RefCell::new(InputStream {
                queue: Rc::clone(&self.queue),
                stream_type,
                audio: audio_config(encrypted),
                video: video_config(encrypted),
                script: VecDeque::new(),
                fixed: None,
                held: Vec::new(),
            }));
            let shared: SharedDemuxerStream = input.clone();
            self.demuxer.streams.borrow_mut().push(shared);
            input
        }

        /// The `WaitingCB` that records its reasons.
        fn waiting_cb(&self) -> WaitingCb {
            let reasons = Rc::clone(&self.waiting);
            Rc::new(move |reason| reasons.borrow_mut().push(reason))
        }

        /// `DecryptingMediaResource` over the demuxer, with `source` as the
        /// decryptor source. The tests keep the resource alive while they use
        /// it.
        fn resource<'a>(
            &'a self,
            source: &'a FakeDecryptorSource,
            media_log: &MediaLog,
        ) -> DecryptingMediaResource<'a> {
            DecryptingMediaResource::new(
                &self.demuxer,
                source,
                Rc::clone(&self.cdm),
                Some(media_log),
                Rc::clone(&self.queue),
            )
        }
    }

    /// A decryptor source with `fixed` as its decryptor.
    fn source_with(fixed: Option<SharedDecryptor>) -> FakeDecryptorSource {
        FakeDecryptorSource {
            script: RefCell::new(VecDeque::new()),
            fixed,
        }
    }

    /// `HasEncryptedStream()`: whether a stream of the resource is encrypted.
    fn has_encrypted_stream(resource: &DecryptingMediaResource<'_>) -> bool {
        resource.get_all_streams().iter().any(|stream| {
            let mut stream = stream.borrow_mut();
            match stream.stream_type() {
                DemuxerStreamType::Audio => stream.audio_decoder_config().is_encrypted(),
                DemuxerStreamType::Video => stream.video_decoder_config().is_encrypted(),
                _ => false,
            }
        })
    }

    /// Runs `Initialize` with a callback that records its result. Returns the
    /// results that the callback got, after the posted tasks have run.
    fn initialize(env: &Env, resource: &mut DecryptingMediaResource<'_>) -> Rc<RefCell<Vec<bool>>> {
        let results: Rc<RefCell<Vec<bool>>> = Rc::default();
        let recorded = Rc::clone(&results);
        resource.initialize(
            Box::new(move |success| recorded.borrow_mut().push(success)),
            env.waiting_cb(),
        );
        env.queue.run_until_idle();
        results
    }

    #[test]
    fn clear_streams() {
        let env = Env::new();
        env.add_stream(DemuxerStreamType::Audio, false);
        env.add_stream(DemuxerStreamType::Video, false);
        let source = source_with(Some(Rc::clone(&env.decryptor)));
        let log = MediaLog::default();
        let mut resource = env.resource(&source, &log);

        let results = initialize(&env, &mut resource);

        assert_eq!(*results.borrow(), vec![true]);
        assert_eq!(resource.decrypting_demuxer_stream_count_for_testing(), 2);
        assert!(!has_encrypted_stream(&resource));
    }

    #[test]
    fn encrypted_streams() {
        let env = Env::new();
        env.add_stream(DemuxerStreamType::Audio, true);
        env.add_stream(DemuxerStreamType::Video, true);
        let source = source_with(Some(Rc::clone(&env.decryptor)));
        let log = MediaLog::default();
        let mut resource = env.resource(&source, &log);

        let results = initialize(&env, &mut resource);

        assert_eq!(*results.borrow(), vec![true]);
        // The decrypting streams are made for every stream, encrypted or not.
        assert_eq!(resource.decrypting_demuxer_stream_count_for_testing(), 2);
        // The streams that the resource hands out are clear.
        assert!(!has_encrypted_stream(&resource));
    }

    #[test]
    fn mixed_streams() {
        let env = Env::new();
        env.add_stream(DemuxerStreamType::Audio, false);
        env.add_stream(DemuxerStreamType::Video, true);
        let source = source_with(Some(Rc::clone(&env.decryptor)));
        let log = MediaLog::default();
        let mut resource = env.resource(&source, &log);

        let results = initialize(&env, &mut resource);

        assert_eq!(*results.borrow(), vec![true]);
        assert_eq!(resource.decrypting_demuxer_stream_count_for_testing(), 2);
        assert!(!has_encrypted_stream(&resource));
    }

    #[test]
    fn one_decrypting_demuxer_stream_fails_initialization() {
        let env = Env::new();
        env.add_stream(DemuxerStreamType::Audio, false);
        env.add_stream(DemuxerStreamType::Video, true);
        // The first decrypting stream gets no decryptor and fails. The second
        // one succeeds, and never calls back.
        let source = FakeDecryptorSource {
            script: RefCell::new(VecDeque::from([None])),
            fixed: Some(Rc::clone(&env.decryptor)),
        };
        let log = MediaLog::default();
        let mut resource = env.resource(&source, &log);

        let results = initialize(&env, &mut resource);

        assert_eq!(*results.borrow(), vec![false]);
    }

    #[test]
    fn both_decrypting_demuxer_streams_fail_initialization() {
        let env = Env::new();
        env.add_stream(DemuxerStreamType::Audio, false);
        env.add_stream(DemuxerStreamType::Video, true);
        // Both decrypting streams fail, but the callback runs only once.
        let source = source_with(None);
        let log = MediaLog::default();
        let mut resource = env.resource(&source, &log);

        let results = initialize(&env, &mut resource);

        assert_eq!(*results.borrow(), vec![false]);
    }

    #[test]
    fn waiting_callback() {
        let env = Env::new();
        let input = env.add_stream(DemuxerStreamType::Video, true);
        // Every read gets an encrypted buffer, and every decrypt needs a key.
        input.borrow_mut().fixed = Some(buffer_reply(&env.encrypted));
        env.decryptor_state.borrow_mut().fixed = Some((DecryptorStatus::NoKey, None));
        let source = source_with(Some(Rc::clone(&env.decryptor)));
        let log = MediaLog::default();
        let mut resource = env.resource(&source, &log);

        let results = initialize(&env, &mut resource);
        assert_eq!(*results.borrow(), vec![true]);

        let read_results: Rc<RefCell<Vec<DemuxerStreamStatus>>> = Rc::default();
        let recorded = Rc::clone(&read_results);
        let streams = resource.get_all_streams();
        streams[0].borrow_mut().read(
            1,
            Box::new(move |status, _buffers| recorded.borrow_mut().push(status)),
        );
        env.queue.run_until_idle();

        // EXPECT_CALL(waiting_cb_, Run(kNoDecryptionKey)) of the C++ test: once.
        let no_key_count = env
            .waiting
            .borrow()
            .iter()
            .filter(|reason| matches!(reason, WaitingReason::NoDecryptionKey))
            .count();
        assert_eq!(no_key_count, 1);
    }
}
