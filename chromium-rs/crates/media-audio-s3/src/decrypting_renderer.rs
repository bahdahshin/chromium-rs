// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/renderers/decrypting_renderer.h` and `.cc`.
//!
//! `DecryptingRenderer` wraps a renderer. When a decryptor can always decrypt
//! (an AES decryptor), it plays the decrypted streams of a
//! [`DecryptingResource`] through the wrapped renderer. Otherwise the wrapped
//! renderer gets the CDM itself.
//!
//! Differences from the C++:
//! - The wrapped renderer's `initialize` takes `&mut` to its media resource
//!   and does not keep it. The resource is therefore an
//!   `Rc<RefCell<MediaResource>>`, which the renderer keeps until the
//!   renderer is initialized, as the C++ keeps `media_resource_`.
//! - The CDM is an `Rc<RefCell<dyn CdmContext>>` ([`SharedCdmContext`]), so
//!   the decrypting resource can keep it after `set_cdm` returns.
//! - `DecryptingMediaResource` of `media-filters-s7` is not a
//!   `MediaResource`. The renderer creates it through
//!   [`DecryptingResourceFactory`] and uses it through [`DecryptingResource`].
//! - The C++ `OnWaiting` forwards to the client's `OnWaiting`. The client is
//!   shared by `Rc` and its `on_waiting` takes `&mut self`, so the waiting
//!   callback is passed to [`DecryptingRenderer::initialize`] and run from
//!   there.
//! - The C++ `media_task_runner_` is not stored. The resource factory runs on
//!   the thread that calls the renderer.
//! - `DecryptingRenderer` is not a `Renderer` trait object, because the trait
//!   cannot carry the `Rc` media resource. Its methods that the C++ class
//!   passes through have the same names as the trait methods.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use media_base_s10::cdm_context::CdmContext;
use media_base_s2::waiting::{WaitingCb, WaitingReason};
use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamType};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::media_resource::MediaResource;
use media_base_s5::pipeline_status::{PipelineStatus, PipelineStatusCallback, PipelineStatusCodes};
use media_base_s5::renderer::{Renderer, RendererType};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log::MediaLog;

/// `std::shared_ptr`-like handle to a CDM context. The decrypting resource
/// keeps it after `set_cdm` returns.
pub type SharedCdmContext = Rc<RefCell<dyn CdmContext>>;

/// `DecryptingMediaResource`, as the renderer uses it.
pub trait DecryptingResource<MR: ?Sized> {
    /// `DecryptingMediaResource::Initialize`: runs `init_cb` with `true` when
    /// the decrypting streams are all initialized and with `false` when one of
    /// them fails. `waiting_cb` runs when the resource is waiting for data.
    fn initialize(&mut self, init_cb: Box<dyn FnOnce(bool)>, waiting_cb: WaitingCb);

    /// The media resource that the wrapped renderer plays, with the decrypting
    /// streams in place of the encrypted ones.
    fn media_resource(&self) -> Rc<RefCell<MR>>;
}

/// Creates the [`DecryptingResource`] of a media resource: the C++ call
/// `std::make_unique<DecryptingMediaResource>(media_resource, cdm_context,
/// media_log, media_task_runner)`.
pub trait DecryptingResourceFactory<MR: ?Sized> {
    /// The resource that this factory creates.
    type Resource: DecryptingResource<MR>;

    /// Creates a resource over `media_resource`, decrypting with `cdm_context`.
    fn create(
        &mut self,
        media_resource: Rc<RefCell<MR>>,
        cdm_context: SharedCdmContext,
        media_log: &MediaLog,
    ) -> Self::Resource;
}

/// The decrypting resource and the media resource that it provides.
struct DecryptingParts<Res, MR: ?Sized> {
    /// `decrypting_media_resource_`. It is kept alive here.
    _resource: Rc<RefCell<Res>>,
    /// The resource that the wrapped renderer is initialized with.
    media_resource: Rc<RefCell<MR>>,
}

/// The state of a [`DecryptingRenderer`]. It is shared with the callbacks of
/// the decrypting resource, which hold a `Weak` to it, as the C++ callbacks
/// use a `WeakPtr`.
struct State<R, F>
where
    R: Renderer,
    F: DecryptingResourceFactory<R::MediaResource>,
{
    /// `renderer_`.
    renderer: R,
    factory: F,
    /// `media_log_`: a clone of the log that the constructor gets.
    media_log: MediaLog,
    /// `waiting_for_cdm_`.
    waiting_for_cdm: bool,
    /// `cdm_context_`.
    cdm_context: Option<SharedCdmContext>,
    /// `media_resource_`.
    media_resource: Option<Rc<RefCell<R::MediaResource>>>,
    /// `client_`.
    client: Option<Rc<R::RendererClient>>,
    /// Runs the waiting notifications of the decrypting resource.
    waiting_cb: Option<WaitingCb>,
    /// `init_cb_`.
    init_cb: Option<PipelineStatusCallback>,
    /// `decrypting_media_resource_`.
    decrypting: Option<DecryptingParts<F::Resource, R::MediaResource>>,
}

/// `DecryptingRenderer`: a renderer that decrypts with an AES decryptor
/// before the wrapped renderer plays.
pub struct DecryptingRenderer<R, F>
where
    R: Renderer<CdmContext = dyn CdmContext> + 'static,
    R::MediaResource: MediaResource + Sized + 'static,
    <R::MediaResource as MediaResource>::Stream: DemuxerStream<
        AudioDecoderConfig = AudioDecoderConfig,
        VideoDecoderConfig = VideoDecoderConfig,
    >,
    R::RendererClient: 'static,
    F: DecryptingResourceFactory<R::MediaResource> + 'static,
    F::Resource: 'static,
{
    state: Rc<RefCell<State<R, F>>>,
}

impl<R, F> DecryptingRenderer<R, F>
where
    R: Renderer<CdmContext = dyn CdmContext> + 'static,
    R::MediaResource: MediaResource + Sized + 'static,
    <R::MediaResource as MediaResource>::Stream: DemuxerStream<
        AudioDecoderConfig = AudioDecoderConfig,
        VideoDecoderConfig = VideoDecoderConfig,
    >,
    R::RendererClient: 'static,
    F: DecryptingResourceFactory<R::MediaResource> + 'static,
    F::Resource: 'static,
{
    /// `DecryptingRenderer(renderer, media_log, media_task_runner)`. The media
    /// log is cloned, as `MediaLog::CloneSafely` does in C++.
    pub fn new(renderer: R, media_log: Option<&MediaLog>, factory: F) -> Self {
        let media_log = MediaLog::clone_safely(media_log).unwrap_or_default();
        Self {
            state: Rc::new(RefCell::new(State {
                renderer,
                factory,
                media_log,
                waiting_for_cdm: false,
                cdm_context: None,
                media_resource: None,
                client: None,
                waiting_cb: None,
                init_cb: None,
                decrypting: None,
            })),
        }
    }

    /// `Initialize(media_resource, client, init_cb)`, with the waiting callback
    /// that the C++ class gets from its client.
    ///
    /// | Streams    | CdmContext    | Action                                       |
    /// |------------|---------------|----------------------------------------------|
    /// | Clear      | none          | `InitializeRenderer()`                       |
    /// | Clear      | AesDecryptor  | `CreateAndInitializeDecryptingMediaResource()` |
    /// | Clear      | Other         | `InitializeRenderer()`                       |
    /// | Encrypted  | none          | Wait for the CDM                             |
    /// | Encrypted  | AesDecryptor  | `CreateAndInitializeDecryptingMediaResource()` |
    /// | Encrypted  | Other         | `InitializeRenderer()`                       |
    pub fn initialize(
        &mut self,
        media_resource: Rc<RefCell<R::MediaResource>>,
        client: Rc<R::RendererClient>,
        waiting_cb: WaitingCb,
        init_cb: PipelineStatusCallback,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.media_resource = Some(Rc::clone(&media_resource));
            state.client = Some(client);
            state.waiting_cb = Some(waiting_cb);
            state.init_cb = Some(init_cb);
        }

        let encrypted = has_encrypted_stream(&media_resource);
        let cdm_context = self.state.borrow().cdm_context.clone();

        // If there is no CdmContext and there are encrypted streams, wait.
        if cdm_context.is_none() && encrypted {
            self.state.borrow_mut().waiting_for_cdm = true;
            return;
        }

        if let Some(cdm_context) = cdm_context {
            if can_always_decrypt(&cdm_context) {
                create_and_initialize(&self.state);
                return;
            }
        }

        initialize_renderer(&self.state, true);
    }

    /// `SetCdm(cdm_context, cdm_attached_cb)`. A second CDM is not supported.
    pub fn set_cdm(
        &mut self,
        cdm_context: SharedCdmContext,
        cdm_attached_cb: Box<dyn FnOnce(bool)>,
    ) {
        if self.state.borrow().cdm_context.is_some() {
            // Switching CDM not supported.
            cdm_attached_cb(false);
            return;
        }

        self.state.borrow_mut().cdm_context = Some(Rc::clone(&cdm_context));

        // With an AesDecryptor, all decryption is done by the decrypting
        // resource, not by the wrapped renderer.
        if can_always_decrypt(&cdm_context) {
            // If Initialize() ran first, the renderer is waiting for the CDM.
            if self.state.borrow().waiting_for_cdm {
                create_and_initialize(&self.state);
            }
            cdm_attached_cb(true);
            return;
        }

        {
            let mut state = self.state.borrow_mut();
            let mut cdm = cdm_context.borrow_mut();
            state.renderer.set_cdm(Some(&mut *cdm), cdm_attached_cb);
        }

        // The renderer is initialized here only if Initialize() was waiting
        // for the CDM. Otherwise it is already initialized.
        if self.state.borrow().waiting_for_cdm {
            initialize_renderer(&self.state, true);
        }
    }

    /// `SetLatencyHint`. Passed through to the wrapped renderer.
    pub fn set_latency_hint(&mut self, latency_hint: Option<TimeDelta>) {
        self.state
            .borrow_mut()
            .renderer
            .set_latency_hint(latency_hint);
    }

    /// `SetPreservesPitch`. Passed through to the wrapped renderer.
    pub fn set_preserves_pitch(&mut self, preserves_pitch: bool) {
        self.state
            .borrow_mut()
            .renderer
            .set_preserves_pitch(preserves_pitch);
    }

    /// `SetWasPlayedWithUserActivationAndHighMediaEngagement`. Passed through
    /// to the wrapped renderer.
    pub fn set_was_played_with_user_activation_and_high_media_engagement(
        &mut self,
        was_played_with_user_activation_and_high_media_engagement: bool,
    ) {
        self.state
            .borrow_mut()
            .renderer
            .set_was_played_with_user_activation_and_high_media_engagement(
                was_played_with_user_activation_and_high_media_engagement,
            );
    }

    /// `Flush(flush_cb)`. Passed through to the wrapped renderer.
    pub fn flush(&mut self, flush_cb: Box<dyn FnOnce()>) {
        self.state.borrow_mut().renderer.flush(flush_cb);
    }

    /// `StartPlayingFrom(time)`. Passed through to the wrapped renderer.
    pub fn start_playing_from(&mut self, time: TimeDelta) {
        self.state.borrow_mut().renderer.start_playing_from(time);
    }

    /// `SetPlaybackRate(playback_rate)`. Passed through to the wrapped renderer.
    pub fn set_playback_rate(&mut self, playback_rate: f64) {
        self.state
            .borrow_mut()
            .renderer
            .set_playback_rate(playback_rate);
    }

    /// `SetVolume(volume)`. Passed through to the wrapped renderer.
    pub fn set_volume(&mut self, volume: f32) {
        self.state.borrow_mut().renderer.set_volume(volume);
    }

    /// `GetMediaTime()`. Passed through to the wrapped renderer.
    pub fn get_media_time(&mut self) -> TimeDelta {
        self.state.borrow_mut().renderer.get_media_time()
    }

    /// `OnTracksChanged(track_type, enabled_track, change_completed_cb)`.
    /// Passed through to the wrapped renderer.
    pub fn on_tracks_changed(
        &mut self,
        track_type: DemuxerStreamType,
        enabled_track: Option<&mut <R as Renderer>::DemuxerStream>,
        change_completed_cb: Box<dyn FnOnce()>,
    ) {
        self.state.borrow_mut().renderer.on_tracks_changed(
            track_type,
            enabled_track,
            change_completed_cb,
        );
    }

    /// `GetRendererType()`: the type of the wrapped renderer, as the class is a
    /// thin wrapping layer.
    pub fn get_renderer_type(&self) -> RendererType {
        self.state.borrow().renderer.get_renderer_type()
    }

    /// `HasDecryptingMediaResourceForTesting()`.
    pub fn has_decrypting_media_resource_for_testing(&self) -> bool {
        self.state.borrow().decrypting.is_some()
    }
}

/// `DecryptingRenderer::CanAlwaysDecrypt`: whether the CDM's decryptor decrypts
/// without a renderer, which is the case for an AesDecryptor.
fn can_always_decrypt(cdm_context: &SharedCdmContext) -> bool {
    cdm_context
        .borrow_mut()
        .get_decryptor()
        .is_some_and(|decryptor| decryptor.can_always_decrypt())
}

/// `DecryptingRenderer::HasEncryptedStream()`: whether a stream of the media
/// resource is encrypted.
fn has_encrypted_stream<MR>(media_resource: &Rc<RefCell<MR>>) -> bool
where
    MR: MediaResource,
    MR::Stream: DemuxerStream<
        AudioDecoderConfig = AudioDecoderConfig,
        VideoDecoderConfig = VideoDecoderConfig,
    >,
{
    let mut media_resource = media_resource.borrow_mut();
    for stream in media_resource.get_all_streams() {
        match stream.stream_type() {
            DemuxerStreamType::Audio => {
                if stream.audio_decoder_config().is_encrypted() {
                    return true;
                }
            }
            DemuxerStreamType::Video => {
                if stream.video_decoder_config().is_encrypted() {
                    return true;
                }
            }
            DemuxerStreamType::Unknown => {}
        }
    }
    false
}

/// `DecryptingRenderer::CreateAndInitializeDecryptingMediaResource()`.
fn create_and_initialize<R, F>(shared: &Rc<RefCell<State<R, F>>>)
where
    R: Renderer<CdmContext = dyn CdmContext> + 'static,
    R::MediaResource: MediaResource + Sized + 'static,
    <R::MediaResource as MediaResource>::Stream: DemuxerStream<
        AudioDecoderConfig = AudioDecoderConfig,
        VideoDecoderConfig = VideoDecoderConfig,
    >,
    R::RendererClient: 'static,
    F: DecryptingResourceFactory<R::MediaResource> + 'static,
    F::Resource: 'static,
{
    let resource = {
        let mut state = shared.borrow_mut();
        let State {
            factory,
            media_log,
            cdm_context,
            media_resource,
            decrypting,
            ..
        } = &mut *state;
        let (Some(cdm_context), Some(media_resource)) =
            (cdm_context.clone(), media_resource.clone())
        else {
            debug_assert!(false, "the CDM and the media resource are set");
            return;
        };
        let resource = Rc::new(RefCell::new(factory.create(
            Rc::clone(&media_resource),
            cdm_context,
            media_log,
        )));
        let decrypting_media_resource = resource.borrow().media_resource();
        *decrypting = Some(DecryptingParts {
            _resource: Rc::clone(&resource),
            media_resource: decrypting_media_resource,
        });
        resource
    };

    // The callbacks use a `Weak`, so that the resource does not keep the
    // renderer alive.
    let weak_init: Weak<RefCell<State<R, F>>> = Rc::downgrade(shared);
    let init_cb: Box<dyn FnOnce(bool)> = Box::new(move |success: bool| {
        if let Some(shared) = weak_init.upgrade() {
            initialize_renderer(&shared, success);
        }
    });
    let weak_waiting: Weak<RefCell<State<R, F>>> = Rc::downgrade(shared);
    let waiting_cb: WaitingCb = Rc::new(move |reason: WaitingReason| {
        if let Some(shared) = weak_waiting.upgrade() {
            on_waiting(&shared, reason);
        }
    });

    // The resource is initialized without the state borrowed, because it may
    // run `init_cb` at once.
    resource.borrow_mut().initialize(init_cb, waiting_cb);
}

/// `DecryptingRenderer::InitializeRenderer(success)`.
fn initialize_renderer<R, F>(shared: &Rc<RefCell<State<R, F>>>, success: bool)
where
    R: Renderer<CdmContext = dyn CdmContext> + 'static,
    R::MediaResource: MediaResource + Sized + 'static,
    <R::MediaResource as MediaResource>::Stream: DemuxerStream<
        AudioDecoderConfig = AudioDecoderConfig,
        VideoDecoderConfig = VideoDecoderConfig,
    >,
    R::RendererClient: 'static,
    F: DecryptingResourceFactory<R::MediaResource> + 'static,
    F::Resource: 'static,
{
    let mut state = shared.borrow_mut();
    let State {
        renderer,
        media_resource,
        client,
        init_cb,
        decrypting,
        ..
    } = &mut *state;

    if !success {
        if let Some(init_cb) = init_cb.take() {
            init_cb(PipelineStatus::from_code(
                PipelineStatusCodes::PipelineErrorInitializationFailed,
            ));
        }
        return;
    }

    // The decrypting resource when there is one, otherwise the media resource.
    let maybe_decrypting_media_resource = match decrypting {
        Some(parts) => Some(Rc::clone(&parts.media_resource)),
        None => media_resource.clone(),
    };
    let (Some(media_resource), Some(client), Some(init_cb)) = (
        maybe_decrypting_media_resource,
        client.clone(),
        init_cb.take(),
    ) else {
        debug_assert!(false, "the media resource, the client and init_cb are set");
        return;
    };
    let mut media_resource = media_resource.borrow_mut();
    renderer.initialize(&mut media_resource, client, init_cb);
}

/// `DecryptingRenderer::OnWaiting(reason)`: forwards the notification to the
/// waiting callback that the client gave to `initialize`.
fn on_waiting<R, F>(shared: &Rc<RefCell<State<R, F>>>, reason: WaitingReason)
where
    R: Renderer<CdmContext = dyn CdmContext> + 'static,
    R::MediaResource: MediaResource + Sized + 'static,
    <R::MediaResource as MediaResource>::Stream: DemuxerStream<
        AudioDecoderConfig = AudioDecoderConfig,
        VideoDecoderConfig = VideoDecoderConfig,
    >,
    R::RendererClient: 'static,
    F: DecryptingResourceFactory<R::MediaResource> + 'static,
    F::Resource: 'static,
{
    let waiting_cb = shared.borrow().waiting_cb.clone();
    if let Some(waiting_cb) = waiting_cb {
        waiting_cb(reason);
    }
}

#[cfg(test)]
mod tests;
