// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `decrypting_renderer_unittest.cc`.
//!
//! The C++ test uses gmock mocks. Here the wrapped renderer, the media
//! resource, the CDM and the decrypting resource are fakes that count their
//! calls, and each test checks the calls that its C++ expectations name.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s10::cdm_context::CdmContext;
use media_base_s10::decryptor::{
    AudioDecodeCb, DecoderInitCb, DecryptCb, Decryptor, StreamType, VideoDecodeCb,
};
use media_base_s2::waiting::WaitingCb;
use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamType, ReadCb};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::media_resource::MediaResource;
use media_base_s5::pipeline_status::{PipelineStatus, PipelineStatusCallback, PipelineStatusCodes};
use media_base_s5::renderer::{Renderer, RendererType};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log::MediaLog;

use super::{
    initialize_renderer, DecryptingRenderer, DecryptingResource, DecryptingResourceFactory,
    SharedCdmContext,
};

/// A demuxer stream of the fake media resource.
struct FakeStream {
    ty: DemuxerStreamType,
    encrypted: bool,
}

impl DemuxerStream for FakeStream {
    type DecoderBuffer = ();
    type AudioDecoderConfig = AudioDecoderConfig;
    type VideoDecoderConfig = VideoDecoderConfig;

    fn read(&mut self, _count: u32, _read_cb: ReadCb<()>) {
        panic!("the renderer does not read from the streams");
    }

    fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
        let mut config = AudioDecoderConfig::default();
        if self.encrypted {
            config.set_is_encrypted(true);
        }
        config
    }

    fn video_decoder_config(&mut self) -> VideoDecoderConfig {
        let mut config = VideoDecoderConfig::default();
        if self.encrypted {
            config.set_is_encrypted(true);
        }
        config
    }

    fn stream_type(&self) -> DemuxerStreamType {
        self.ty
    }

    fn supports_config_changes(&mut self) -> bool {
        false
    }
}

/// The media resource of the fake pipeline.
struct FakeMediaResource {
    streams: Vec<FakeStream>,
}

impl MediaResource for FakeMediaResource {
    type Stream = FakeStream;

    fn get_all_streams(&mut self) -> Vec<&mut FakeStream> {
        self.streams.iter_mut().collect()
    }
}

/// The wrapped renderer. It initializes and sets the CDM at once, and it
/// counts the calls, as the C++ mock does with `RunOnceCallback`.
#[derive(Default)]
struct FakeRenderer {
    init_calls: u32,
    set_cdm_calls: u32,
}

impl Renderer for FakeRenderer {
    type MediaResource = FakeMediaResource;
    type RendererClient = ();
    type CdmContext = dyn CdmContext;
    type DemuxerStream = FakeStream;

    fn initialize(
        &mut self,
        _media_resource: &mut FakeMediaResource,
        _client: Rc<()>,
        init_cb: PipelineStatusCallback,
    ) {
        self.init_calls += 1;
        init_cb(PipelineStatus::from_code(PipelineStatusCodes::PipelineOk));
    }

    fn set_cdm(
        &mut self,
        _cdm_context: Option<&mut Self::CdmContext>,
        cdm_attached_cb: Box<dyn FnOnce(bool)>,
    ) {
        self.set_cdm_calls += 1;
        cdm_attached_cb(true);
    }

    fn set_latency_hint(&mut self, _latency_hint: Option<TimeDelta>) {}

    fn flush(&mut self, flush_cb: Box<dyn FnOnce()>) {
        flush_cb();
    }

    fn start_playing_from(&mut self, _time: TimeDelta) {}

    fn set_playback_rate(&mut self, _playback_rate: f64) {}

    fn set_volume(&mut self, _volume: f32) {}

    fn get_media_time(&mut self) -> TimeDelta {
        TimeDelta::default()
    }

    fn get_renderer_type(&self) -> RendererType {
        RendererType::Test
    }
}

/// The decryptor of a fake CDM. The renderer only asks whether it can always
/// decrypt, so the other methods are never called.
struct FakeDecryptor {
    can_always_decrypt: bool,
}

impl Decryptor for FakeDecryptor {
    fn decrypt(
        &mut self,
        _stream_type: StreamType,
        _encrypted: Rc<DecoderBuffer>,
        _decrypt_cb: DecryptCb,
    ) {
        panic!("the renderer does not decrypt");
    }

    fn cancel_decrypt(&mut self, _stream_type: StreamType) {
        panic!("the renderer does not decrypt");
    }

    fn initialize_audio_decoder(&mut self, _config: &AudioDecoderConfig, _init_cb: DecoderInitCb) {
        panic!("the renderer does not decode");
    }

    fn initialize_video_decoder(&mut self, _config: &VideoDecoderConfig, _init_cb: DecoderInitCb) {
        panic!("the renderer does not decode");
    }

    fn decrypt_and_decode_audio(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _audio_decode_cb: AudioDecodeCb,
    ) {
        panic!("the renderer does not decode");
    }

    fn decrypt_and_decode_video(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _video_decode_cb: VideoDecodeCb,
    ) {
        panic!("the renderer does not decode");
    }

    fn reset_decoder(&mut self, _stream_type: StreamType) {
        panic!("the renderer does not reset decoders");
    }

    fn deinitialize_decoder(&mut self, _stream_type: StreamType) {
        panic!("the renderer does not deinitialize decoders");
    }

    fn can_always_decrypt(&mut self) -> bool {
        self.can_always_decrypt
    }
}

/// A CDM whose decryptor is an AesDecryptor or another decryptor.
struct FakeCdm {
    decryptor: FakeDecryptor,
}

impl CdmContext for FakeCdm {
    fn get_decryptor(&mut self) -> Option<&mut dyn Decryptor> {
        Some(&mut self.decryptor)
    }
}

/// The decrypting resource: it initializes at once.
struct FakeResource {
    media_resource: Rc<RefCell<FakeMediaResource>>,
}

impl DecryptingResource<FakeMediaResource> for FakeResource {
    fn initialize(&mut self, init_cb: Box<dyn FnOnce(bool)>, _waiting_cb: WaitingCb) {
        init_cb(true);
    }

    fn media_resource(&self) -> Rc<RefCell<FakeMediaResource>> {
        Rc::clone(&self.media_resource)
    }
}

#[derive(Default)]
struct FakeFactory;

impl DecryptingResourceFactory<FakeMediaResource> for FakeFactory {
    type Resource = FakeResource;

    fn create(
        &mut self,
        media_resource: Rc<RefCell<FakeMediaResource>>,
        _cdm_context: SharedCdmContext,
        _media_log: &MediaLog,
    ) -> FakeResource {
        FakeResource { media_resource }
    }
}

/// The objects of one test, and the results that its callbacks record.
struct Fixture {
    renderer: DecryptingRenderer<FakeRenderer, FakeFactory>,
    media_resource: Rc<RefCell<FakeMediaResource>>,
    init_status: Rc<RefCell<Option<PipelineStatus>>>,
    set_cdm_result: Rc<Cell<Option<bool>>>,
}

impl Fixture {
    fn new(streams: &[(DemuxerStreamType, bool)]) -> Self {
        let streams = streams
            .iter()
            .map(|&(ty, encrypted)| FakeStream { ty, encrypted })
            .collect();
        Self {
            renderer: DecryptingRenderer::new(FakeRenderer::default(), None, FakeFactory),
            media_resource: Rc::new(RefCell::new(FakeMediaResource { streams })),
            init_status: Rc::new(RefCell::new(None)),
            set_cdm_result: Rc::new(Cell::new(None)),
        }
    }

    /// `Initialize(&media_resource_, &renderer_client_, renderer_init_cb_)`.
    fn initialize(&mut self) {
        let init_status = Rc::clone(&self.init_status);
        let init_cb: PipelineStatusCallback = Box::new(move |status| {
            *init_status.borrow_mut() = Some(status);
        });
        let waiting_cb: WaitingCb = Rc::new(|_reason| {});
        self.renderer.initialize(
            Rc::clone(&self.media_resource),
            Rc::new(()),
            waiting_cb,
            init_cb,
        );
    }

    /// `SetCdm(&cdm_context_, set_cdm_cb_)` with a CDM that can or cannot
    /// always decrypt.
    fn set_cdm(&mut self, can_always_decrypt: bool) {
        let cdm: SharedCdmContext = Rc::new(RefCell::new(FakeCdm {
            decryptor: FakeDecryptor { can_always_decrypt },
        }));
        let set_cdm_result = Rc::clone(&self.set_cdm_result);
        self.renderer.set_cdm(
            cdm,
            Box::new(move |success| set_cdm_result.set(Some(success))),
        );
    }

    /// The number of times the wrapped renderer was initialized.
    fn init_calls(&self) -> u32 {
        self.renderer.state.borrow().renderer.init_calls
    }

    /// The number of times the wrapped renderer was given a CDM.
    fn set_cdm_calls(&self) -> u32 {
        self.renderer.state.borrow().renderer.set_cdm_calls
    }

    /// Whether the initialization callback ran with `PIPELINE_OK`.
    fn init_ok(&self) -> bool {
        self.init_status
            .borrow()
            .as_ref()
            .is_some_and(|status| status.is_ok())
    }

    /// The code of the status that the initialization callback got.
    fn init_code(&self) -> Option<PipelineStatusCodes> {
        self.init_status
            .borrow()
            .as_ref()
            .and_then(|status| status.code())
    }
}

#[test]
fn clear_streams_no_cdm() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, false),
        (DemuxerStreamType::Video, false),
    ]);

    fx.initialize();

    assert_eq!(fx.init_calls(), 1);
    assert!(fx.init_ok());
    assert!(!fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn clear_streams_aes_decryptor() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, false),
        (DemuxerStreamType::Video, false),
    ]);

    fx.set_cdm(true);
    fx.initialize();

    assert_eq!(fx.set_cdm_result.get(), Some(true));
    assert_eq!(fx.init_calls(), 1);
    assert!(fx.init_ok());
    assert!(fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn clear_streams_other_cdm() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, false),
        (DemuxerStreamType::Video, false),
    ]);

    fx.initialize();
    fx.set_cdm(false);

    assert_eq!(fx.init_calls(), 1);
    assert_eq!(fx.set_cdm_calls(), 1);
    assert_eq!(fx.set_cdm_result.get(), Some(true));
    assert!(fx.init_ok());
    assert!(!fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn encrypted_streams_no_cdm() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, true),
        (DemuxerStreamType::Video, true),
    ]);

    fx.initialize();

    assert_eq!(fx.init_calls(), 0);
    assert_eq!(fx.init_code(), None);
    assert!(!fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn encrypted_streams_aes_decryptor() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, true),
        (DemuxerStreamType::Video, true),
    ]);

    fx.initialize();
    fx.set_cdm(true);

    assert_eq!(fx.init_calls(), 1);
    assert!(fx.init_ok());
    assert_eq!(fx.set_cdm_result.get(), Some(true));
    assert!(fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn encrypted_streams_other_cdm() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, true),
        (DemuxerStreamType::Video, true),
    ]);

    fx.initialize();
    fx.set_cdm(false);

    assert_eq!(fx.init_calls(), 1);
    assert_eq!(fx.set_cdm_calls(), 1);
    assert!(fx.init_ok());
    assert_eq!(fx.set_cdm_result.get(), Some(true));
    assert!(!fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn encrypted_streams_aes_decryptor_cdm_set_before_init() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, true),
        (DemuxerStreamType::Video, true),
    ]);

    fx.set_cdm(true);
    fx.initialize();

    assert_eq!(fx.init_calls(), 1);
    assert!(fx.init_ok());
    assert_eq!(fx.set_cdm_result.get(), Some(true));
    assert!(fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn encrypted_streams_other_cdm_cdm_set_before_init() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, true),
        (DemuxerStreamType::Video, true),
    ]);

    fx.set_cdm(false);
    fx.initialize();

    assert_eq!(fx.set_cdm_calls(), 1);
    assert_eq!(fx.init_calls(), 1);
    assert!(fx.init_ok());
    assert_eq!(fx.set_cdm_result.get(), Some(true));
    assert!(!fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn encrypted_and_clear_stream_other_cdm() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, false),
        (DemuxerStreamType::Video, true),
    ]);

    fx.initialize();
    fx.set_cdm(false);

    assert_eq!(fx.init_calls(), 1);
    assert_eq!(fx.set_cdm_calls(), 1);
    assert!(fx.init_ok());
    assert_eq!(fx.set_cdm_result.get(), Some(true));
    assert!(!fx.renderer.has_decrypting_media_resource_for_testing());
}

#[test]
fn decrypting_media_resource_init_fails() {
    let mut fx = Fixture::new(&[
        (DemuxerStreamType::Audio, false),
        (DemuxerStreamType::Video, true),
    ]);

    fx.initialize();

    // Cause a PIPELINE_ERROR_INITIALIZATION_FAILED error to be passed as a
    // parameter to the initialization callback.
    initialize_renderer(&fx.renderer.state, false);

    assert_eq!(
        fx.init_code(),
        Some(PipelineStatusCodes::PipelineErrorInitializationFailed)
    );
    assert_eq!(fx.init_calls(), 0);
}
