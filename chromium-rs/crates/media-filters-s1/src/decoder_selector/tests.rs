// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decoder_selector_unittest.cc`.
//!
//! The C++ fixture is a template over the audio and the video stream. Here the
//! fixture is generic over the stream traits, through [`TestParam`]. Each
//! `TYPED_TEST` runs for both types, as a module with a `video` and an `audio`
//! test.
//!
//! The mock decoders report their initialization status when they are
//! initialized, as the C++ mocks do, or hold the callback when they are
//! deferred. The stream is a fake whose configs the test sets. The CDM is a
//! fake whose registration reports its destruction.
//!
//! Tests that add a `DecryptingVideoDecoder` or a `DecryptingAudioDecoder` are
//! not ported, since no crate has those classes. See the crate documentation.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use gpu_command_buffer_s8::decoder_stream_traits::{
    AudioDecoderStreamTraits, VideoDecoderStreamTraits,
};
use media_base_s1::channel_layout::ChannelLayoutConfig;
use media_base_s1::sample_format::SampleFormat;
use media_base_s10::callback_registry::CallbackRegistration;
use media_base_s10::cdm_context::{CdmContext, EventCb};
use media_base_s10::decryptor::{DecryptCb, Decryptor, StreamType};
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::{VideoRotation, VideoTransformation};
use media_base_s2::waiting::WaitingCb;
use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamType, ReadCb, StreamLiveness};
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decoder::{AudioDecoderType, Decoder, VideoDecoderType};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::{AlphaMode, VideoDecoderConfig};
use media_base_s6::audio_decoder::AudioDecoder;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_base_s8::video_decoder::VideoDecoder;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use super::{
    CdmHandle, CreateDecodersCb, DecoderOrError, DecoderSelector, SelectDecoderCb,
    SelectorStreamTraits,
};
use crate::decrypting_demuxer_stream::{SharedCdmContext, SharedDecryptor, SharedDemuxerStream};

const DECODER1: i32 = 0xabc;
const DECODER2: i32 = 0xdef;
const DECODER3: i32 = 0x123;
const DECODER4: i32 = 0x456;

/// `DecryptorCapability`.
/// The pending initialization callback of a mock decoder, held until the test completes it.
type DeferredInit = Rc<RefCell<Option<Box<dyn FnOnce(DecoderStatus)>>>>;

/// The decoders a fixture has created, in creation order, held weakly.
type CreatedList<D> = Rc<RefCell<Vec<(i32, Weak<RefCell<D>>)>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecryptorCapability {
    NoDecryptor,
    DecryptOnly,
}

/// `DecoderCapability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecoderCapability {
    AlwaysFail,
    ClearOnly,
    EncryptedOnly,
    AlwaysSucceed,
    TooManyDecoders,
}

/// `DecoderCapabilitySupportsDecryption`.
fn capability_supports_decryption(capability: DecoderCapability) -> bool {
    match capability {
        DecoderCapability::AlwaysFail | DecoderCapability::ClearOnly => false,
        DecoderCapability::EncryptedOnly
        | DecoderCapability::AlwaysSucceed
        | DecoderCapability::TooManyDecoders => true,
    }
}

/// `IsConfigSupported`: the status of the initialization of a mock decoder.
fn is_config_supported(capability: DecoderCapability, is_encrypted: bool) -> DecoderStatus {
    let code = match capability {
        DecoderCapability::AlwaysFail => DecoderStatusCodes::Failed,
        DecoderCapability::ClearOnly => {
            if is_encrypted {
                DecoderStatusCodes::UnsupportedEncryptionMode
            } else {
                DecoderStatusCodes::Ok
            }
        }
        DecoderCapability::EncryptedOnly => {
            if is_encrypted {
                DecoderStatusCodes::Ok
            } else {
                DecoderStatusCodes::UnsupportedEncryptionMode
            }
        }
        DecoderCapability::AlwaysSucceed => DecoderStatusCodes::Ok,
        DecoderCapability::TooManyDecoders => DecoderStatusCodes::TooManyDecoders,
    };
    DecoderStatus::from_code(code)
}

/// The description of a mock decoder that a test adds.
#[derive(Clone)]
struct MockSpec {
    id: i32,
    capability: DecoderCapability,
    is_platform_decoder: bool,
    /// The decoder must not be initialized.
    expect_not_initialized: bool,
    /// The decoder keeps its init callback, and the test runs it.
    deferred: Option<DeferredInit>,
}

impl MockSpec {
    fn new(id: i32, capability: DecoderCapability) -> Self {
        MockSpec {
            id,
            capability,
            is_platform_decoder: false,
            expect_not_initialized: false,
            deferred: None,
        }
    }
}

/// The state of a mock decoder, which the decoder keeps. It counts the live
/// decoders, as the `LiveTrackingMockDecoder` of the C++ test does.
struct MockState {
    id: i32,
    capability: DecoderCapability,
    is_platform_decoder: bool,
    init_calls: Cell<u32>,
    deferred: Option<DeferredInit>,
    live: Rc<Cell<i32>>,
}

impl MockState {
    fn new(spec: &MockSpec, live: &Rc<Cell<i32>>) -> Self {
        live.set(live.get() + 1);
        MockState {
            id: spec.id,
            capability: spec.capability,
            is_platform_decoder: spec.is_platform_decoder,
            init_calls: Cell::new(0),
            deferred: spec.deferred.clone(),
            live: Rc::clone(live),
        }
    }

    /// The `Initialize` of the mock: it reports the status, or keeps the
    /// callback when deferred.
    fn initialize(&self, is_encrypted: bool, init_cb: Box<dyn FnOnce(DecoderStatus)>) {
        self.init_calls.set(self.init_calls.get() + 1);
        match &self.deferred {
            Some(slot) => *slot.borrow_mut() = Some(init_cb),
            None => init_cb(is_config_supported(self.capability, is_encrypted)),
        }
    }
}

impl Drop for MockState {
    fn drop(&mut self) {
        self.live.set(self.live.get() - 1);
    }
}

/// A mock video decoder.
struct MockVideoDecoder {
    state: Rc<MockState>,
}

impl Decoder for MockVideoDecoder {
    fn is_platform_decoder(&self) -> bool {
        self.state.is_platform_decoder
    }

    fn supports_decryption(&self) -> bool {
        capability_supports_decryption(self.state.capability)
    }
}

impl VideoDecoder for MockVideoDecoder {
    fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        _low_delay: bool,
        _cdm_context: Option<&dyn media_base_s6::audio_decoder::CdmContext>,
        init_cb: media_base_s8::video_decoder::InitCb,
        _output_cb: media_base_s8::video_decoder::OutputCb,
        _waiting_cb: WaitingCb,
    ) {
        self.state.initialize(config.is_encrypted(), init_cb);
    }

    fn decode(
        &mut self,
        _buffer: Arc<DecoderBuffer>,
        _decode_cb: media_base_s8::video_decoder::DecodeCb,
    ) {
        panic!("the decoder selector does not decode");
    }

    fn reset(&mut self, _closure: Box<dyn FnOnce()>) {
        panic!("the decoder selector does not reset a decoder");
    }

    fn get_decoder_type(&self) -> VideoDecoderType {
        VideoDecoderType::Unknown
    }
}

/// A mock audio decoder.
struct MockAudioDecoder {
    state: Rc<MockState>,
}

impl Decoder for MockAudioDecoder {
    fn is_platform_decoder(&self) -> bool {
        self.state.is_platform_decoder
    }

    fn supports_decryption(&self) -> bool {
        capability_supports_decryption(self.state.capability)
    }
}

impl AudioDecoder for MockAudioDecoder {
    fn initialize(
        &mut self,
        config: &AudioDecoderConfig,
        _cdm_context: Option<&dyn media_base_s6::audio_decoder::CdmContext>,
        init_cb: media_base_s6::audio_decoder::InitCb,
        _output_cb: media_base_s6::audio_decoder::OutputCb,
        _waiting_cb: WaitingCb,
    ) {
        self.state.initialize(config.is_encrypted(), init_cb);
    }

    fn decode(
        &mut self,
        _buffer: Arc<DecoderBuffer>,
        _decode_cb: media_base_s6::audio_decoder::DecodeCb,
    ) {
        panic!("the decoder selector does not decode");
    }

    fn reset(&mut self, _closure: Box<dyn FnOnce()>) {
        panic!("the decoder selector does not reset a decoder");
    }

    fn get_decoder_type(&self) -> AudioDecoderType {
        AudioDecoderType::Unknown
    }
}

/// The state of the input stream: its type, its configs, and whether it
/// supports config changes.
struct StreamState {
    stream_type: DemuxerStreamType,
    audio: AudioDecoderConfig,
    video: VideoDecoderConfig,
    supports_config_changes: bool,
}

/// The input stream. The selector only reads its configs.
struct FakeStream {
    state: Rc<RefCell<StreamState>>,
}

impl DemuxerStream for FakeStream {
    type DecoderBuffer = Rc<DecoderBuffer>;
    type AudioDecoderConfig = AudioDecoderConfig;
    type VideoDecoderConfig = VideoDecoderConfig;

    fn read(&mut self, _count: u32, _read_cb: ReadCb<Rc<DecoderBuffer>>) {
        panic!("the decoder selector does not read the stream");
    }

    fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
        self.state.borrow().audio.clone()
    }

    fn video_decoder_config(&mut self) -> VideoDecoderConfig {
        self.state.borrow().video.clone()
    }

    fn stream_type(&self) -> DemuxerStreamType {
        self.state.borrow().stream_type
    }

    fn liveness(&self) -> StreamLiveness {
        StreamLiveness::Unknown
    }

    fn supports_config_changes(&mut self) -> bool {
        self.state.borrow().supports_config_changes
    }
}

/// The decryptor. The decrypting stream only cancels a decrypt, and it is not
/// read, so the other methods are not used.
struct FakeDecryptor;

impl Decryptor for FakeDecryptor {
    fn decrypt(
        &mut self,
        _stream_type: StreamType,
        _encrypted: Rc<DecoderBuffer>,
        _decrypt_cb: DecryptCb,
    ) {
        panic!("the decoder selector does not decrypt");
    }

    fn cancel_decrypt(&mut self, _stream_type: StreamType) {}

    fn initialize_audio_decoder(
        &mut self,
        _config: &AudioDecoderConfig,
        _init_cb: media_base_s10::decryptor::DecoderInitCb,
    ) {
        panic!("the decoder selector does not use the decryptor's decoders");
    }

    fn initialize_video_decoder(
        &mut self,
        _config: &VideoDecoderConfig,
        _init_cb: media_base_s10::decryptor::DecoderInitCb,
    ) {
        panic!("the decoder selector does not use the decryptor's decoders");
    }

    fn decrypt_and_decode_audio(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _decode_cb: media_base_s10::decryptor::AudioDecodeCb,
    ) {
        panic!("the decoder selector does not decode");
    }

    fn decrypt_and_decode_video(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _decode_cb: media_base_s10::decryptor::VideoDecodeCb,
    ) {
        panic!("the decoder selector does not decode");
    }

    fn reset_decoder(&mut self, _stream_type: StreamType) {
        panic!("the decoder selector does not reset a decoder");
    }

    fn deinitialize_decoder(&mut self, _stream_type: StreamType) {
        panic!("the decoder selector does not deinitialize a decoder");
    }
}

/// A registration that reports when it is destroyed.
struct TrackingRegistration {
    destroyed: Arc<AtomicBool>,
}

impl CallbackRegistration for TrackingRegistration {}

impl Drop for TrackingRegistration {
    fn drop(&mut self) {
        self.destroyed.store(true, Ordering::SeqCst);
    }
}

/// The CDM. It hands out a registration that reports its destruction.
struct FakeCdm {
    destroyed: Arc<AtomicBool>,
}

impl CdmContext for FakeCdm {
    fn register_event_cb(&mut self, _event_cb: EventCb) -> Option<Box<dyn CallbackRegistration>> {
        Some(Box::new(TrackingRegistration {
            destroyed: Arc::clone(&self.destroyed),
        }))
    }
}

/// What the select callback received.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    /// A decoder with this ID.
    Selected(i32),
    /// An error with this code.
    Failed(Option<DecoderStatusCodes>),
}

/// The Rust version of the C++ `DecoderSelectorTest`, for one stream traits
/// type.
struct Fixture<T: TestParam> {
    queue: TaskQueue,
    media_log: MediaLog,
    stream: Rc<RefCell<StreamState>>,
    shared_stream: SharedDemuxerStream,
    cdm: Option<CdmHandle>,
    cdm_destroyed: Arc<AtomicBool>,
    specs: Rc<RefCell<Vec<MockSpec>>>,
    /// The decoders that were created, by ID.
    created: CreatedList<T::Decoder>,
    /// The states of the decoders that were created.
    states: Rc<RefCell<Vec<Weak<MockState>>>>,
    live: Rc<Cell<i32>>,
    selector: Option<DecoderSelector<T>>,
    outcomes: Rc<RefCell<Vec<Outcome>>>,
    dds_selected: Rc<Cell<u32>>,
    is_selecting: bool,
}

impl<T: TestParam> Fixture<T> {
    fn new() -> Self {
        let stream = Rc::new(RefCell::new(StreamState {
            stream_type: T::STREAM_TYPE,
            audio: AudioDecoderConfig::default(),
            video: VideoDecoderConfig::default(),
            supports_config_changes: false,
        }));
        let shared_stream: SharedDemuxerStream = Rc::new(RefCell::new(FakeStream {
            state: Rc::clone(&stream),
        }));
        let cdm_destroyed = Arc::new(AtomicBool::new(false));
        Fixture {
            queue: TaskQueue::default(),
            media_log: MediaLog::new(),
            stream,
            shared_stream,
            cdm: None,
            cdm_destroyed,
            specs: Rc::default(),
            created: Rc::default(),
            states: Rc::default(),
            live: Rc::new(Cell::new(0)),
            selector: None,
            outcomes: Rc::default(),
            dds_selected: Rc::new(Cell::new(0)),
            is_selecting: false,
        }
    }

    /// `AddMockDecoder(id, capability)`.
    fn add(&mut self, id: i32, capability: DecoderCapability) {
        self.specs.borrow_mut().push(MockSpec::new(id, capability));
    }

    /// `AddMockPlatformDecoder(id, capability)`.
    fn add_platform(&mut self, id: i32, capability: DecoderCapability) {
        let mut spec = MockSpec::new(id, capability);
        spec.is_platform_decoder = true;
        self.specs.borrow_mut().push(spec);
    }

    /// `AddMockDecoder(args)` with the other options of the C++ args.
    fn add_spec(&mut self, spec: MockSpec) {
        self.specs.borrow_mut().push(spec);
    }

    /// `UseNormalClearDecoderConfig()`, or `Custom(size)` when `size` is set.
    fn use_clear(&mut self, size: Option<(i32, i32)>) {
        T::configure(&mut self.stream.borrow_mut(), false, size);
    }

    /// `UseNormalEncryptedDecoderConfig()`, or `CustomEncrypted(size)`.
    fn use_encrypted(&mut self, size: Option<(i32, i32)>) {
        T::configure(&mut self.stream.borrow_mut(), true, size);
    }

    /// `CreateCdmContext(capability)`.
    fn create_cdm(&mut self, capability: DecryptorCapability) {
        assert!(self.selector.is_none());
        let context: SharedCdmContext = Rc::new(RefCell::new(FakeCdm {
            destroyed: Arc::clone(&self.cdm_destroyed),
        }));
        let decryptor: Option<SharedDecryptor> = match capability {
            DecryptorCapability::NoDecryptor => None,
            DecryptorCapability::DecryptOnly => Some(Rc::new(RefCell::new(FakeDecryptor))),
        };
        self.cdm = Some(CdmHandle { context, decryptor });
    }

    /// `CreateDecoderSelector(supports_config_changes, enable_priority)`.
    fn create_selector(&mut self, supports_config_changes: bool, enable_priority: bool) {
        self.stream.borrow_mut().supports_config_changes = supports_config_changes;
        let create: CreateDecodersCb<T::Decoder> = create_decoders_cb::<T>(
            Rc::clone(&self.specs),
            Rc::clone(&self.created),
            Rc::clone(&self.states),
            Rc::clone(&self.live),
        );
        let mut selector = DecoderSelector::<T>::new(
            Rc::new(self.queue.clone()),
            create,
            Some(&self.media_log),
            enable_priority,
        );
        let traits = Rc::new(RefCell::new(T::make_traits()));
        selector.initialize(
            traits,
            Rc::clone(&self.shared_stream),
            self.cdm.clone(),
            Rc::new(|_| {}),
        );
        self.selector = Some(selector);
    }

    /// `SelectNextDecoder()`: begins the selection, or resumes it after a
    /// failure. Then checks that the callback reported `expected`, and that a
    /// decrypting stream was selected only when `expect_dds` is true.
    fn select_next(&mut self, expected: Outcome, expect_dds: bool) {
        let outcomes = Rc::clone(&self.outcomes);
        let created = Rc::clone(&self.created);
        let dds_selected = Rc::clone(&self.dds_selected);
        let select_cb: SelectDecoderCb<T::Decoder> =
            Box::new(move |result: DecoderOrError<T::Decoder>, dds| {
                let outcome = match result {
                    Ok(decoder) => Outcome::Selected(lookup_id(&created.borrow(), &decoder)),
                    Err(status) => Outcome::Failed(status.code()),
                };
                outcomes.borrow_mut().push(outcome);
                if dds.is_some() {
                    dds_selected.set(dds_selected.get() + 1);
                }
            });
        let before = self.outcomes.borrow().len();
        let dds_before = self.dds_selected.get();
        let selector = self
            .selector
            .as_mut()
            .expect("the selector must be created");
        if self.is_selecting {
            let reason = DecoderStatus::from_code(DecoderStatusCodes::Failed);
            selector.resume_decoder_selection(select_cb, T::output_cb(), reason);
        } else {
            selector.begin_decoder_selection(select_cb, T::output_cb());
        }
        self.is_selecting = true;
        self.queue.run_until_idle();
        let outcomes = self.outcomes.borrow();
        assert_eq!(outcomes.len(), before + 1, "the selection must end once");
        assert_eq!(outcomes[before], expected);
        let dds_now = self.dds_selected.get() - dds_before;
        assert_eq!(
            dds_now == 1,
            expect_dds,
            "the decrypting stream was selected: {dds_now}"
        );
    }

    /// `FinalizeDecoderSelection()`.
    fn finalize(&mut self) {
        self.selector
            .as_mut()
            .expect("the selector must be created")
            .finalize_decoder_selection();
        self.is_selecting = false;
    }

    /// The number of times the decoder with `id` was initialized.
    fn init_calls_of(&self, id: i32) -> u32 {
        self.states
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|state| state.id == id)
            .map(|state| state.init_calls.get())
            .sum()
    }
}

/// The `CreateDecoders` of the fixture: one decoder for each spec.
fn create_decoders_cb<T: TestParam>(
    specs: Rc<RefCell<Vec<MockSpec>>>,
    created: CreatedList<T::Decoder>,
    states: Rc<RefCell<Vec<Weak<MockState>>>>,
    live: Rc<Cell<i32>>,
) -> CreateDecodersCb<T::Decoder> {
    Rc::new(move || {
        let specs = specs.borrow().clone();
        specs
            .iter()
            .map(|spec| {
                let (state, decoder) = T::make_mock(spec, &live);
                created
                    .borrow_mut()
                    .push((spec.id, Rc::downgrade(&decoder)));
                states.borrow_mut().push(Rc::downgrade(&state));
                decoder
            })
            .collect()
    })
}

/// The ID of the decoder, from the decoders that were created, or -1 for a
/// decoder that the fixture did not create.
fn lookup_id<D: ?Sized>(created: &[(i32, Weak<RefCell<D>>)], decoder: &Rc<RefCell<D>>) -> i32 {
    created
        .iter()
        .find(|(_, weak)| weak.upgrade().is_some_and(|d| Rc::ptr_eq(&d, decoder)))
        .map_or(-1, |(id, _)| *id)
}

/// The `VideoDecoderSelectorTestParam` and the `AudioDecoderSelectorTestParam`:
/// what the C++ test does differently for each stream type.
trait TestParam: SelectorStreamTraits + 'static {
    fn make_traits() -> Self;

    fn make_mock(
        spec: &MockSpec,
        live: &Rc<Cell<i32>>,
    ) -> (Rc<MockState>, Rc<RefCell<Self::Decoder>>);

    /// Sets the config of the stream: the normal config, or a custom size.
    fn configure(stream: &mut StreamState, encrypted: bool, size: Option<(i32, i32)>);

    fn output_cb() -> Self::OutputCb;
}

impl TestParam for VideoDecoderStreamTraits {
    fn make_traits() -> Self {
        VideoDecoderStreamTraits::new(&MediaLog::new())
    }

    fn make_mock(
        spec: &MockSpec,
        live: &Rc<Cell<i32>>,
    ) -> (Rc<MockState>, Rc<RefCell<dyn VideoDecoder>>) {
        let state = Rc::new(MockState::new(spec, live));
        let decoder: Rc<RefCell<dyn VideoDecoder>> = Rc::new(RefCell::new(MockVideoDecoder {
            state: Rc::clone(&state),
        }));
        (state, decoder)
    }

    fn configure(stream: &mut StreamState, encrypted: bool, size: Option<(i32, i32)>) {
        let (width, height) = size.unwrap_or((320, 240));
        let coded = Size::new(width, height);
        stream.video = VideoDecoderConfig::new(
            VideoCodec::AV1,
            VideoCodecProfile::Av1ProfileMain,
            AlphaMode::IsOpaque,
            VideoColorSpace::jpeg(),
            VideoTransformation::new(VideoRotation::Rotate0, false),
            coded,
            Rect::new(width, height),
            coded,
            &[],
            if encrypted {
                EncryptionScheme::Cenc
            } else {
                EncryptionScheme::Unencrypted
            },
        );
    }

    fn output_cb() -> media_base_s8::video_decoder::OutputCb {
        Rc::new(|_frame| {})
    }
}

impl TestParam for AudioDecoderStreamTraits {
    fn make_traits() -> Self {
        AudioDecoderStreamTraits::new(
            Some(&MediaLog::new()),
            ChannelLayoutConfig::stereo(),
            SampleFormat::PlanarF32,
        )
    }

    fn make_mock(
        spec: &MockSpec,
        live: &Rc<Cell<i32>>,
    ) -> (Rc<MockState>, Rc<RefCell<dyn AudioDecoder>>) {
        let state = Rc::new(MockState::new(spec, live));
        let decoder: Rc<RefCell<dyn AudioDecoder>> = Rc::new(RefCell::new(MockAudioDecoder {
            state: Rc::clone(&state),
        }));
        (state, decoder)
    }

    fn configure(stream: &mut StreamState, encrypted: bool, _size: Option<(i32, i32)>) {
        stream.audio = AudioDecoderConfig::new(
            AudioCodec::Vorbis,
            SampleFormat::PlanarF32,
            ChannelLayoutConfig::stereo(),
            44100,
            &media_base_s6::media_util::empty_extra_data(),
            if encrypted {
                EncryptionScheme::Cenc
            } else {
                EncryptionScheme::Unencrypted
            },
        );
    }

    fn output_cb() -> media_base_s6::audio_decoder::OutputCb {
        Rc::new(|_buffer| {})
    }
}

/// Runs a typed test for the video and the audio stream.
macro_rules! typed_test {
    ($name:ident, $body:ident) => {
        mod $name {
            #[test]
            fn video() {
                super::$body::<
                    gpu_command_buffer_s8::decoder_stream_traits::VideoDecoderStreamTraits,
                >();
            }

            #[test]
            fn audio() {
                super::$body::<
                    gpu_command_buffer_s8::decoder_stream_traits::AudioDecoderStreamTraits,
                >();
            }
        }
    };
}

/// `ClearStream_NoDecoders`.
fn clear_stream_no_decoders<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next(
        Outcome::Failed(Some(DecoderStatusCodes::UnsupportedConfig)),
        false,
    );
}
typed_test!(clear_stream_no_decoders, clear_stream_no_decoders);

/// `ClearStream_TooManyDecoders`.
fn clear_stream_too_many_decoders<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::TooManyDecoders);
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next(
        Outcome::Failed(Some(DecoderStatusCodes::TooManyDecoders)),
        false,
    );
}
typed_test!(
    clear_stream_too_many_decoders,
    clear_stream_too_many_decoders
);

/// `ClearStream_OneClearDecoder`.
fn clear_stream_one_clear_decoder<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), false);
}
typed_test!(
    clear_stream_one_clear_decoder,
    clear_stream_one_clear_decoder
);

/// `ClearStream_InternalFallback`.
fn clear_stream_internal_fallback<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::AlwaysFail);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER2), false);
}
typed_test!(
    clear_stream_internal_fallback,
    clear_stream_internal_fallback
);

/// `ClearStream_ExternalFallback`.
fn clear_stream_external_fallback<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), false);
    f.select_next(Outcome::Selected(DECODER2), false);
    f.select_next(Outcome::Failed(Some(DecoderStatusCodes::Failed)), false);
}
typed_test!(
    clear_stream_external_fallback,
    clear_stream_external_fallback
);

/// `ClearStream_FinalizeDecoderSelection`.
fn clear_stream_finalize_decoder_selection<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), false);
    f.finalize();
    f.select_next(Outcome::Selected(DECODER1), false);
}
typed_test!(
    clear_stream_finalize_decoder_selection,
    clear_stream_finalize_decoder_selection
);

/// `EncryptedStream_NoDecryptor_DecodersNotInitialized`.
fn encrypted_no_decryptor_decoders_not_initialized<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    for id in [DECODER1, DECODER2] {
        let mut spec = MockSpec::new(id, DecoderCapability::ClearOnly);
        spec.expect_not_initialized = true;
        f.add_spec(spec);
    }
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(
        Outcome::Failed(Some(DecoderStatusCodes::UnsupportedConfig)),
        false,
    );
    assert_eq!(f.init_calls_of(DECODER1), 0);
    assert_eq!(f.init_calls_of(DECODER2), 0);
}
typed_test!(
    encrypted_no_decryptor_decoders_not_initialized,
    encrypted_no_decryptor_decoders_not_initialized
);

/// `EncryptedStream_NoDecryptor_OneClearDecoder`.
fn encrypted_no_decryptor_one_clear_decoder<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.create_cdm(DecryptorCapability::NoDecryptor);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(
        Outcome::Failed(Some(DecoderStatusCodes::UnsupportedEncryptionMode)),
        false,
    );
}
typed_test!(
    encrypted_no_decryptor_one_clear_decoder,
    encrypted_no_decryptor_one_clear_decoder
);

/// `EncryptedStream_NoDecryptor_InternalFallback`.
fn encrypted_no_decryptor_internal_fallback<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::EncryptedOnly);
    f.create_cdm(DecryptorCapability::NoDecryptor);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER2), false);
}
typed_test!(
    encrypted_no_decryptor_internal_fallback,
    encrypted_no_decryptor_internal_fallback
);

/// `EncryptedStream_NoDecryptor_ExternalFallback`.
fn encrypted_no_decryptor_external_fallback<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::EncryptedOnly);
    f.add(DECODER2, DecoderCapability::EncryptedOnly);
    f.create_cdm(DecryptorCapability::NoDecryptor);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), false);
    f.select_next(Outcome::Selected(DECODER2), false);
}
typed_test!(
    encrypted_no_decryptor_external_fallback,
    encrypted_no_decryptor_external_fallback
);

/// `EncryptedStream_NoDecryptor_FinalizeDecoderSelection`.
fn encrypted_no_decryptor_finalize<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::EncryptedOnly);
    f.add(DECODER2, DecoderCapability::EncryptedOnly);
    f.create_cdm(DecryptorCapability::NoDecryptor);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), false);
    f.finalize();
    f.select_next(Outcome::Selected(DECODER1), false);
}
typed_test!(
    encrypted_no_decryptor_finalize,
    encrypted_no_decryptor_finalize
);

/// `EncryptedStream_DecryptOnly_NoDecoder`.
fn encrypted_decrypt_only_no_decoder<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.create_cdm(DecryptorCapability::DecryptOnly);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(
        Outcome::Failed(Some(DecoderStatusCodes::UnsupportedConfig)),
        false,
    );
}
typed_test!(
    encrypted_decrypt_only_no_decoder,
    encrypted_decrypt_only_no_decoder
);

/// `EncryptedStream_DecryptOnly_OneClearDecoder`.
fn encrypted_decrypt_only_one_clear_decoder<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.create_cdm(DecryptorCapability::DecryptOnly);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), true);
}
typed_test!(
    encrypted_decrypt_only_one_clear_decoder,
    encrypted_decrypt_only_one_clear_decoder
);

/// `EncryptedStream_DecryptOnly_InternalFallback`.
fn encrypted_decrypt_only_internal_fallback<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::AlwaysFail);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.create_cdm(DecryptorCapability::DecryptOnly);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER2), true);
}
typed_test!(
    encrypted_decrypt_only_internal_fallback,
    encrypted_decrypt_only_internal_fallback
);

/// `EncryptedStream_DecryptOnly_FinalizeDecoderSelection`.
fn encrypted_decrypt_only_finalize<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.create_cdm(DecryptorCapability::DecryptOnly);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), true);
    f.finalize();
    f.select_next(Outcome::Selected(DECODER1), false);
}
typed_test!(
    encrypted_decrypt_only_finalize,
    encrypted_decrypt_only_finalize
);

/// `ClearToEncryptedStream_DecryptOnly`.
fn clear_to_encrypted_decrypt_only<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    f.add(DECODER1, DecoderCapability::ClearOnly);
    f.create_cdm(DecryptorCapability::DecryptOnly);
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), false);
    f.finalize();
    f.use_encrypted(None);
    f.select_next(Outcome::Selected(DECODER1), true);
}
typed_test!(
    clear_to_encrypted_decrypt_only,
    clear_to_encrypted_decrypt_only
);

/// The priority of the video decoders, by platform or software, and the
/// `supports_config_changes` and `enable_priority_based_selection` options.
fn video_priority_clear_order(
    supports_config_changes: bool,
    enable_priority: bool,
    expected: &[i32],
) {
    let mut f = Fixture::<VideoDecoderStreamTraits>::new();
    f.add_platform(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.add_platform(DECODER3, DecoderCapability::AlwaysSucceed);
    f.add(DECODER4, DecoderCapability::AlwaysSucceed);
    // A clear config that prioritizes software decoders on any platform.
    f.use_clear(Some((64, 64)));
    f.create_selector(supports_config_changes, enable_priority);
    for id in expected {
        f.select_next(Outcome::Selected(*id), false);
    }
    f.select_next(Outcome::Failed(Some(DecoderStatusCodes::Failed)), false);
}

/// `ClearStream_PrioritizeSoftwareDecoders`.
#[test]
fn clear_stream_prioritize_software_decoders() {
    video_priority_clear_order(false, true, &[DECODER2, DECODER4, DECODER1, DECODER3]);
}

/// `ClearStream_PrioritizeSoftwareDecodersDisabled`: decoders are not
/// prioritized when config changes are supported.
#[test]
fn clear_stream_prioritize_software_decoders_disabled() {
    video_priority_clear_order(true, true, &[DECODER1, DECODER2, DECODER3, DECODER4]);
}

/// `ClearStream_PrioritizeSoftwareDecodersFullyDisabled`.
#[test]
fn clear_stream_prioritize_software_decoders_fully_disabled() {
    video_priority_clear_order(false, false, &[DECODER1, DECODER2, DECODER3, DECODER4]);
}

/// `ClearStream_PrioritizePlatformDecoders`: a config of 360 lines or more
/// prioritizes platform decoders.
#[test]
fn clear_stream_prioritize_platform_decoders() {
    let mut f = Fixture::<VideoDecoderStreamTraits>::new();
    f.add_platform(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.add_platform(DECODER3, DecoderCapability::AlwaysSucceed);
    f.add(DECODER4, DecoderCapability::AlwaysSucceed);
    // A clear config that prioritizes hardware decoders on any platform.
    f.use_clear(Some((4096, 4096)));
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER1), false);
    f.select_next(Outcome::Selected(DECODER3), false);
    f.select_next(Outcome::Selected(DECODER2), false);
    f.select_next(Outcome::Selected(DECODER4), false);
    f.select_next(Outcome::Failed(Some(DecoderStatusCodes::Failed)), false);
}

/// `EncryptedStream_PrioritizeSoftwareDecoders`.
#[test]
fn encrypted_stream_prioritize_software_decoders() {
    let mut f = Fixture::<VideoDecoderStreamTraits>::new();
    f.add_platform(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.add_platform(DECODER3, DecoderCapability::AlwaysSucceed);
    f.add(DECODER4, DecoderCapability::AlwaysSucceed);
    f.use_encrypted(Some((64, 64)));
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER4), false);
    f.select_next(Outcome::Selected(DECODER3), false);
    f.select_next(Outcome::Failed(Some(DecoderStatusCodes::Failed)), false);
}

/// `EncryptedStream_PrioritizePlatformDecoders`.
#[test]
fn encrypted_stream_prioritize_platform_decoders() {
    let mut f = Fixture::<VideoDecoderStreamTraits>::new();
    f.add_platform(DECODER1, DecoderCapability::ClearOnly);
    f.add(DECODER2, DecoderCapability::ClearOnly);
    f.add_platform(DECODER3, DecoderCapability::AlwaysSucceed);
    f.add(DECODER4, DecoderCapability::AlwaysSucceed);
    f.use_encrypted(Some((4096, 4096)));
    f.create_selector(false, true);
    f.select_next(Outcome::Selected(DECODER3), false);
    f.select_next(Outcome::Selected(DECODER4), false);
    f.select_next(Outcome::Failed(Some(DecoderStatusCodes::Failed)), false);
}

/// `DestroyWhileDeliveryPending_DecryptingDemuxerStream`: destroying the
/// selector while the decoder is delivered destroys the decrypting stream, its
/// CDM registration, and the decoders synchronously.
fn destroy_while_delivery_pending_decrypting_demuxer_stream<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    let captured: DeferredInit = Rc::new(RefCell::new(None));
    // Without decryption support, the decoder is only used once the decrypting
    // stream is in place, as in the C++ test.
    let mut spec = MockSpec::new(DECODER1, DecoderCapability::ClearOnly);
    spec.deferred = Some(Rc::clone(&captured));
    f.add_spec(spec);
    f.create_cdm(DecryptorCapability::DecryptOnly);
    f.use_encrypted(None);
    f.create_selector(false, true);
    f.select_next_begin_only();
    assert!(
        captured.borrow().is_some(),
        "the decoder must be initialized"
    );
    assert_eq!(f.live.get(), 1);
    assert!(!f.cdm_destroyed.load(Ordering::SeqCst));

    let init_cb = captured.borrow_mut().take().expect("init callback");
    init_cb(DecoderStatus::default());
    f.selector.take();
    assert_eq!(f.live.get(), 0);
    assert!(f.cdm_destroyed.load(Ordering::SeqCst));
    f.queue.run_until_idle();
}
typed_test!(
    destroy_while_delivery_pending_decrypting_demuxer_stream,
    destroy_while_delivery_pending_decrypting_demuxer_stream
);

/// `DestroyWhileDeliveryPending_AbortsSelection`: destroying the selector
/// while a selection is pending reports `kFailed`.
fn destroy_while_delivery_pending_aborts_selection<T: TestParam>() {
    let mut f = Fixture::<T>::new();
    let captured: DeferredInit = Rc::new(RefCell::new(None));
    let mut spec = MockSpec::new(DECODER1, DecoderCapability::AlwaysSucceed);
    spec.deferred = Some(Rc::clone(&captured));
    f.add_spec(spec);
    f.use_clear(None);
    f.create_selector(false, true);
    f.select_next_begin_only();
    assert!(captured.borrow().is_some());
    assert_eq!(f.live.get(), 1);

    let init_cb = captured.borrow_mut().take().expect("init callback");
    init_cb(DecoderStatus::default());
    f.selector.take();
    assert_eq!(f.live.get(), 0);
    f.queue.run_until_idle();
    assert_eq!(
        f.outcomes.borrow().as_slice(),
        &[Outcome::Failed(Some(DecoderStatusCodes::Failed))]
    );
}
typed_test!(
    destroy_while_delivery_pending_aborts_selection,
    destroy_while_delivery_pending_aborts_selection
);

impl<T: TestParam> Fixture<T> {
    /// `BeginDecoderSelection` without the check of the outcome, for the tests
    /// that defer the initialization.
    fn select_next_begin_only(&mut self) {
        let outcomes = Rc::clone(&self.outcomes);
        let created = Rc::clone(&self.created);
        let select_cb: SelectDecoderCb<T::Decoder> = Box::new(move |result, _dds| {
            let outcome = match result {
                Ok(decoder) => Outcome::Selected(lookup_id(&created.borrow(), &decoder)),
                Err(status) => Outcome::Failed(status.code()),
            };
            outcomes.borrow_mut().push(outcome);
        });
        let selector = self
            .selector
            .as_mut()
            .expect("the selector must be created");
        selector.begin_decoder_selection(select_cb, T::output_cb());
        self.is_selecting = true;
        self.queue.run_until_idle();
    }
}
