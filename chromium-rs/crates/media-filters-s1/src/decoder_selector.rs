// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decoder_selector.h` and `decoder_selector.cc`.
//!
//! [`DecoderSelector`] creates and initializes the decoders for a demuxer
//! stream, and keeps the state that a fallback to another decoder needs. The
//! C++ template has two instances, [`VideoDecoderSelector`] and
//! [`AudioDecoderSelector`]. Each is a [`DecoderSelector`] over the stream
//! traits of its type, which are the `DecoderStreamTraits` of
//! `gpu-command-buffer-s8`.
//!
//! ## How the callbacks run
//!
//! The C++ binds callbacks to a `WeakPtr` of the selector, and invalidates
//! them with `InvalidateWeakPtrs()`. Here the selector is a handle to a
//! shared state, and the callbacks hold a `Weak` and the generation of the
//! state when they were bound. Invalidating the callbacks bumps the
//! generation, so a callback from an older selection does nothing.
//!
//! `PostTask` of the C++ is a [`TaskQueue::post`] here.
//!
//! ## Differences from the C++
//!
//! - The C++ `StreamTraits*` is passed as an `Rc<RefCell<T>>`, since the
//!   traits are shared with the caller.
//! - The C++ `CdmContext*` is a [`CdmHandle`]: the CDM context, and its
//!   decryptor as a shared handle, see
//!   [`crate::decrypting_demuxer_stream`].
//! - The selector gives the decrypting demuxer stream to the caller as an
//!   `Rc<RefCell<_>>`, since the selector also keeps it as its demuxer stream.
//! - Tracing is left out.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use gpu_command_buffer_s8::decoder_stream_traits::{
    AudioDecoderStreamTraits, VideoDecoderStreamTraits,
};
use media_base_s2::waiting::WaitingCb;
use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamType, ReadCb, StreamLiveness};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder::Decoder;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::pipeline_status::{PipelineStatus, PipelineStatusCallback};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::audio_decoder::{self, AudioDecoder, CdmContext as DecoderCdmContext};
use media_base_s6::decoder_status::{decoder_status_to_string, DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_base_s8::video_decoder::{self, VideoDecoder};

use crate::decrypting_demuxer_stream::{
    DecryptingDemuxerStream, DynDemuxerStream, SharedCdmContext, SharedDecryptor,
    SharedDemuxerStream,
};

/// The CDM of a selection: the context, and the decryptor of the context, if it
/// has one.
#[derive(Clone)]
pub struct CdmHandle {
    /// The CDM context, which is used for the decoders and for the decrypting
    /// stream.
    pub context: SharedCdmContext,
    /// The decryptor of the CDM. `None` when the CDM has no decryptor.
    pub decryptor: Option<SharedDecryptor>,
}

/// `DecoderPriority`: how a decoder is ranked for a config.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecoderPriority {
    /// The decoder keeps its place in the order.
    Normal,
    /// The decoder is only used when the others have failed.
    Deprioritized,
    /// The decoder is not used.
    Skipped,
}

/// `DecoderSelector::DecoderOrError`: the selected decoder, or the reason for
/// the failure.
pub type DecoderOrError<D> = Result<Rc<RefCell<D>>, DecoderStatus>;

/// `DecoderSelector::CreateDecodersCB`: creates the decoders to select from.
pub type CreateDecodersCb<D> = Rc<dyn Fn() -> Vec<Rc<RefCell<D>>>>;

/// `DecoderSelector::SelectDecoderCB`: receives the result of a selection.
pub type SelectDecoderCb<D> =
    Box<dyn FnOnce(DecoderOrError<D>, Option<Rc<RefCell<DecryptingDemuxerStream>>>)>;

/// The traits of one stream type, which the C++ template takes as
/// `StreamTraits`.
pub trait SelectorStreamTraits: 'static {
    /// The decoder type. `dyn VideoDecoder` or `dyn AudioDecoder`.
    type Decoder: ?Sized + Decoder;
    /// The config type: `VideoDecoderConfig` or `AudioDecoderConfig`.
    type Config: Clone;
    /// The output callback of the decoder.
    type OutputCb: Clone;

    /// The stream type of this selector.
    const STREAM_TYPE: DemuxerStreamType;

    /// `GetDecoderConfig(stream)`.
    fn get_decoder_config(&self, stream: &mut DynDemuxerStream) -> Self::Config;

    /// `InitializeDecoder(decoder, config, is_live, cdm_context, init_cb,
    /// output_cb, waiting_cb)`.
    #[allow(clippy::too_many_arguments)]
    fn initialize_decoder(
        &mut self,
        decoder: &Rc<RefCell<Self::Decoder>>,
        config: &Self::Config,
        is_live: bool,
        cdm_context: Option<&dyn DecoderCdmContext>,
        init_cb: Box<dyn FnOnce(DecoderStatus)>,
        output_cb: Self::OutputCb,
        waiting_cb: WaitingCb,
    );

    /// `SelectDecoderPriority(config, decoder)`.
    fn select_decoder_priority(config: &Self::Config, decoder: &Self::Decoder) -> DecoderPriority;

    /// `Config::IsValidConfig()`.
    fn is_valid_config(config: &Self::Config) -> bool;

    /// `config.is_encrypted()`.
    fn is_encrypted(config: &Self::Config) -> bool;

    /// `GetDecoderName(decoder->GetDecoderType())`.
    fn decoder_name(decoder: &Self::Decoder) -> String;
}

/// The CDM that the decoder API gets. The API takes the marker
/// `media_base_s6::audio_decoder::CdmContext`, which has no methods, so this
/// type carries nothing. It only says that a CDM is present.
struct DecoderCdm;

impl DecoderCdmContext for DecoderCdm {}

/// `DemuxerStream` over a shared trait object. It lets the generic
/// `get_decoder_config` of the traits read a stream that is a trait object.
struct DynStream<'a>(&'a mut DynDemuxerStream);

impl DemuxerStream for DynStream<'_> {
    type DecoderBuffer = Rc<DecoderBuffer>;
    type AudioDecoderConfig = AudioDecoderConfig;
    type VideoDecoderConfig = VideoDecoderConfig;

    fn read(&mut self, count: u32, read_cb: ReadCb<Rc<DecoderBuffer>>) {
        self.0.read(count, read_cb);
    }
    fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
        self.0.audio_decoder_config()
    }
    fn video_decoder_config(&mut self) -> VideoDecoderConfig {
        self.0.video_decoder_config()
    }
    fn stream_type(&self) -> DemuxerStreamType {
        self.0.stream_type()
    }
    fn liveness(&self) -> StreamLiveness {
        self.0.liveness()
    }
    fn enable_bitstream_converter(&mut self) {
        self.0.enable_bitstream_converter();
    }
    fn supports_config_changes(&mut self) -> bool {
        self.0.supports_config_changes()
    }
    fn manages_track_switches_internally(&self) -> bool {
        self.0.manages_track_switches_internally()
    }
}

impl SelectorStreamTraits for VideoDecoderStreamTraits {
    type Decoder = dyn VideoDecoder;
    type Config = VideoDecoderConfig;
    type OutputCb = video_decoder::OutputCb;

    const STREAM_TYPE: DemuxerStreamType = DemuxerStreamType::Video;

    fn get_decoder_config(&self, stream: &mut DynDemuxerStream) -> VideoDecoderConfig {
        VideoDecoderStreamTraits::get_decoder_config(self, &mut DynStream(stream))
    }

    fn initialize_decoder(
        &mut self,
        decoder: &Rc<RefCell<dyn VideoDecoder>>,
        config: &VideoDecoderConfig,
        is_live: bool,
        cdm_context: Option<&dyn DecoderCdmContext>,
        init_cb: Box<dyn FnOnce(DecoderStatus)>,
        output_cb: video_decoder::OutputCb,
        waiting_cb: WaitingCb,
    ) {
        VideoDecoderStreamTraits::initialize_decoder(
            self,
            decoder,
            config,
            is_live,
            cdm_context,
            init_cb,
            output_cb,
            waiting_cb,
        );
    }

    /// The C++ `SelectDecoderPriority` for video. A decoder is ranked by
    /// whether the frame is at least 360 pixels high, and by whether it is a
    /// platform decoder.
    fn select_decoder_priority(
        config: &VideoDecoderConfig,
        decoder: &dyn VideoDecoder,
    ) -> DecoderPriority {
        const SOFTWARE_DECODER_HEIGHT_CUTOFF: i32 = 360;

        // Only the height is checked, to prefer platform decoders.
        let at_or_above_software_cutoff =
            config.visible_rect().height() >= SOFTWARE_DECODER_HEIGHT_CUTOFF;

        // Platform decoders are deprioritized below the cutoff, and other
        // decoders above it.
        if at_or_above_software_cutoff == decoder.is_platform_decoder() {
            DecoderPriority::Normal
        } else {
            DecoderPriority::Deprioritized
        }
    }

    fn is_valid_config(config: &VideoDecoderConfig) -> bool {
        config.is_valid_config()
    }

    fn is_encrypted(config: &VideoDecoderConfig) -> bool {
        config.is_encrypted()
    }

    fn decoder_name(decoder: &dyn VideoDecoder) -> String {
        decoder.get_decoder_type().get_decoder_name().to_owned()
    }
}

impl SelectorStreamTraits for AudioDecoderStreamTraits {
    type Decoder = dyn AudioDecoder;
    type Config = AudioDecoderConfig;
    type OutputCb = audio_decoder::OutputCb;

    const STREAM_TYPE: DemuxerStreamType = DemuxerStreamType::Audio;

    fn get_decoder_config(&self, stream: &mut DynDemuxerStream) -> AudioDecoderConfig {
        AudioDecoderStreamTraits::get_decoder_config(self, &mut DynStream(stream))
    }

    fn initialize_decoder(
        &mut self,
        decoder: &Rc<RefCell<dyn AudioDecoder>>,
        config: &AudioDecoderConfig,
        is_live: bool,
        cdm_context: Option<&dyn DecoderCdmContext>,
        init_cb: Box<dyn FnOnce(DecoderStatus)>,
        output_cb: audio_decoder::OutputCb,
        waiting_cb: WaitingCb,
    ) {
        AudioDecoderStreamTraits::initialize_decoder(
            self,
            decoder,
            config,
            is_live,
            cdm_context,
            init_cb,
            output_cb,
            waiting_cb,
        );
    }

    /// The C++ `SelectDecoderPriority` for audio. Every decoder is `Normal`.
    fn select_decoder_priority(
        _config: &AudioDecoderConfig,
        _decoder: &dyn AudioDecoder,
    ) -> DecoderPriority {
        DecoderPriority::Normal
    }

    fn is_valid_config(config: &AudioDecoderConfig) -> bool {
        config.is_valid_config()
    }

    fn is_encrypted(config: &AudioDecoderConfig) -> bool {
        config.is_encrypted()
    }

    fn decoder_name(decoder: &dyn AudioDecoder) -> String {
        decoder.get_decoder_type().get_decoder_name().to_owned()
    }
}

/// `DecoderSelector<StreamType>`. See the module documentation.
pub struct DecoderSelector<T: SelectorStreamTraits> {
    inner: Rc<RefCell<SelectorState<T>>>,
}

/// The state of a [`DecoderSelector`]. The fields are the C++ members.
struct SelectorState<T: SelectorStreamTraits> {
    task_runner: Rc<TaskQueue>,
    create_decoders_cb: CreateDecodersCb<T::Decoder>,
    media_log: MediaLog,

    traits: Option<Rc<RefCell<T>>>,
    stream: Option<SharedDemuxerStream>,
    /// True when `stream` is the decrypting demuxer stream.
    stream_is_decrypting: bool,
    cdm: Option<CdmHandle>,
    waiting_cb: Option<WaitingCb>,

    /// `config_`: the config of the selection.
    config: Option<T::Config>,
    /// `decoders_`: the decoders still to try.
    decoders: Vec<Rc<RefCell<T::Decoder>>>,

    select_decoder_cb: Option<SelectDecoderCb<T::Decoder>>,
    output_cb: Option<T::OutputCb>,
    decoder: Option<Rc<RefCell<T::Decoder>>>,
    decrypting_demuxer_stream: Option<Rc<RefCell<DecryptingDemuxerStream>>>,

    /// `decode_failure_reinit_cause_`: the first decoder failure after a
    /// decoder was delivered. It is the root cause, if playback fails.
    decode_failure_reinit_cause: Option<DecoderStatus>,

    enable_priority_based_selection: bool,

    /// True when the first decoder of `decoders` is a platform decoder that
    /// keeps its place.
    prefer_prepended_platform_decoder: bool,

    /// True when Initialize() failed with `TooManyDecoders`.
    ran_out_of_decoders: bool,

    /// Incremented to invalidate the callbacks that are bound to the state.
    generation: u64,
}

impl<T: SelectorStreamTraits> DecoderSelector<T> {
    /// `DecoderSelector(task_runner, create_decoders_cb, media_log,
    /// enable_priority_based_selection)`.
    pub fn new(
        task_runner: Rc<TaskQueue>,
        create_decoders_cb: CreateDecodersCb<T::Decoder>,
        media_log: Option<&MediaLog>,
        enable_priority_based_selection: bool,
    ) -> Self {
        let media_log = MediaLog::clone_safely(media_log).unwrap_or_default();
        DecoderSelector {
            inner: Rc::new(RefCell::new(SelectorState {
                task_runner,
                create_decoders_cb,
                media_log,
                traits: None,
                stream: None,
                stream_is_decrypting: false,
                cdm: None,
                waiting_cb: None,
                config: None,
                decoders: Vec::new(),
                select_decoder_cb: None,
                output_cb: None,
                decoder: None,
                decrypting_demuxer_stream: None,
                decode_failure_reinit_cause: None,
                enable_priority_based_selection,
                prefer_prepended_platform_decoder: false,
                ran_out_of_decoders: false,
                generation: 0,
            })),
        }
    }

    /// `Initialize(traits, stream, cdm_context, waiting_cb)`. Called exactly
    /// once.
    pub fn initialize(
        &mut self,
        traits: Rc<RefCell<T>>,
        stream: SharedDemuxerStream,
        cdm: Option<CdmHandle>,
        waiting_cb: WaitingCb,
    ) {
        let mut inner = self.inner.borrow_mut();
        inner.traits = Some(traits);
        inner.stream = Some(stream);
        inner.cdm = cdm;
        inner.waiting_cb = Some(waiting_cb);
    }

    /// `BeginDecoderSelection(select_decoder_cb, output_cb)`: selects and
    /// initializes a decoder. The result is delivered by `select_decoder_cb`,
    /// as a posted task.
    ///
    /// # Panics
    ///
    /// Panics if another selection is pending.
    pub fn begin_decoder_selection(
        &mut self,
        select_decoder_cb: SelectDecoderCb<T::Decoder>,
        output_cb: T::OutputCb,
    ) {
        select_decoder_internal(&self.inner, select_decoder_cb, output_cb, true);
    }

    /// `ResumeDecoderSelection(select_decoder_cb, output_cb, reinit_cause)`:
    /// asks for another decoder, after a decoder failed to decode.
    pub fn resume_decoder_selection(
        &mut self,
        select_decoder_cb: SelectDecoderCb<T::Decoder>,
        output_cb: T::OutputCb,
        reinit_cause: DecoderStatus,
    ) {
        {
            let mut inner = self.inner.borrow_mut();
            if inner.decode_failure_reinit_cause.is_none() {
                inner.decode_failure_reinit_cause = Some(reinit_cause);
            }
        }
        select_decoder_internal(&self.inner, select_decoder_cb, output_cb, false);
    }

    /// `FinalizeDecoderSelection()`: the decoder works, so the remaining
    /// decoders are discarded.
    ///
    /// # Panics
    ///
    /// Panics if a selection is pending.
    pub fn finalize_decoder_selection(&mut self) {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.select_decoder_cb.is_none());
        // Discard the remaining decoders, as they are not used.
        inner.decoders.clear();
        inner.prefer_prepended_platform_decoder = false;
    }

    /// `PrependDecoder(decoder)`: adds a decoder ahead of the others. It must
    /// be uninitialized.
    ///
    /// # Panics
    ///
    /// Panics if the decoders are not empty.
    pub fn prepend_decoder(&mut self, decoder: Rc<RefCell<T::Decoder>>) {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.decoders.is_empty());
        // Prefer the existing decoder if it is a platform decoder, at any
        // resolution. This avoids glitches when the resolution goes below the
        // hardware decoder threshold for a moment.
        inner.prefer_prepended_platform_decoder = decoder.borrow().is_platform_decoder();
        inner.decoders.insert(0, decoder);
    }
}

impl<T: SelectorStreamTraits> Drop for DecoderSelector<T> {
    /// `~DecoderSelector()`: aborts a pending selection with `kFailed`.
    fn drop(&mut self) {
        let pending = self.inner.borrow().select_decoder_cb.is_some();
        if pending {
            return_selection_error(
                &self.inner,
                DecoderStatus::from_code(DecoderStatusCodes::Failed),
            );
        }
    }
}

/// `SelectDecoderInternal(select_decoder_cb, output_cb, needs_new_decoders)`.
///
/// # Panics
///
/// Panics if a selection is already pending.
fn select_decoder_internal<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
    select_decoder_cb: SelectDecoderCb<T::Decoder>,
    output_cb: T::OutputCb,
    needs_new_decoders: bool,
) {
    let config = {
        let mut inner = this.borrow_mut();
        assert!(
            inner.select_decoder_cb.is_none(),
            "a selection is already pending"
        );
        inner.select_decoder_cb = Some(select_decoder_cb);
        inner.output_cb = Some(output_cb);
        let Some(traits) = inner.traits.clone() else {
            panic!("the selector is not initialized");
        };
        let Some(stream) = inner.stream.clone() else {
            panic!("the selector is not initialized");
        };
        let config = traits
            .borrow()
            .get_decoder_config(&mut *stream.borrow_mut());
        config
    };
    this.borrow_mut().config = Some(config.clone());

    if !T::is_valid_config(&config) {
        // "Invalid stream config"
        return_selection_error(
            this,
            DecoderStatus::from_code(DecoderStatusCodes::UnsupportedConfig),
        );
        return;
    }

    if needs_new_decoders {
        let mut inner = this.borrow_mut();
        inner.decode_failure_reinit_cause = None;
        inner.ran_out_of_decoders = false;
        drop(inner);
        create_decoders(this);
    }

    get_and_initialize_next_decoder(this);
}

/// `CreateDecoders()`: adds the decoders from the creator, and sorts them.
fn create_decoders<T: SelectorStreamTraits + 'static>(this: &Rc<RefCell<SelectorState<T>>>) {
    let create = Rc::clone(&this.borrow().create_decoders_cb);
    // The creator runs without a borrow, since it may use the selector.
    let new_decoders = create();
    this.borrow_mut().decoders.extend(new_decoders);
    filter_and_sort_available_decoders(this);
}

/// `GetAndInitializeNextDecoder()`: initializes the first decoder of the list,
/// or, when there is none, falls back to a decrypting stream or returns an
/// error.
fn get_and_initialize_next_decoder<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
) {
    let (decoder, config, is_live, cdm, traits, output_cb, waiting_cb, generation, task_runner) = {
        let mut inner = this.borrow_mut();
        debug_assert!(inner.decoder.is_none());

        if inner.decoders.is_empty() {
            // Selection failed. If the stream is encrypted, try again with the
            // decrypting demuxer stream.
            let encrypted = inner.config.as_ref().is_some_and(T::is_encrypted);
            if encrypted && inner.cdm.is_some() {
                drop(inner);
                initialize_decrypting_demuxer_stream(this);
                return;
            }

            let error = if let Some(cause) = inner.decode_failure_reinit_cause.take() {
                cause
            } else if inner.ran_out_of_decoders {
                DecoderStatus::from_code(DecoderStatusCodes::TooManyDecoders)
            } else {
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedConfig)
            };
            drop(inner);
            return_selection_error(this, error);
            return;
        }

        // Initialize the first decoder of the list.
        let decoder = inner.decoders.remove(0);
        inner.decoder = Some(Rc::clone(&decoder));
        let Some(config) = inner.config.clone() else {
            return;
        };
        let Some(stream) = inner.stream.clone() else {
            return;
        };
        let is_live = stream.borrow().liveness() == StreamLiveness::Live;
        let cdm = inner.cdm.clone();
        let Some(traits) = inner.traits.clone() else {
            return;
        };
        let output_cb = inner.output_cb.clone();
        let waiting_cb = inner.waiting_cb.clone();
        (
            decoder,
            config,
            is_live,
            cdm,
            traits,
            output_cb,
            waiting_cb,
            inner.generation,
            Rc::clone(&inner.task_runner),
        )
    };
    let (Some(output_cb), Some(waiting_cb)) = (output_cb, waiting_cb) else {
        return;
    };

    // The C++ wraps `OnDecoderInitializeDone` in `BindPostTaskToCurrentDefault`.
    // The result is posted, so that a decoder may call back while it is still
    // being initialized, and the traits are not borrowed then.
    let weak = Rc::downgrade(this);
    let init_cb: Box<dyn FnOnce(DecoderStatus)> = Box::new(move |status| {
        task_runner.post(move || {
            if let Some(this) = weak.upgrade() {
                on_decoder_initialize_done(&this, generation, status);
            }
        });
    });
    // The C++ passes the CDM context pointer. Only its presence is passed on.
    let wrapper = cdm.as_ref().map(|_| DecoderCdm);
    let cdm_ref: Option<&dyn DecoderCdmContext> =
        wrapper.as_ref().map(|w| w as &dyn DecoderCdmContext);
    traits.borrow_mut().initialize_decoder(
        &decoder, &config, is_live, cdm_ref, init_cb, output_cb, waiting_cb,
    );
}

/// `OnDecoderInitializeDone(status)`.
fn on_decoder_initialize_done<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
    generation: u64,
    status: DecoderStatus,
) {
    let (decoder, media_log, type_name) = {
        let inner = this.borrow();
        if inner.generation != generation {
            return;
        }
        let Some(decoder) = inner.decoder.clone() else {
            return;
        };
        (decoder, inner.media_log.clone_log(), T::STREAM_TYPE.name())
    };

    if !status.is_ok() {
        if status.code() == Some(DecoderStatusCodes::TooManyDecoders) {
            this.borrow_mut().ran_out_of_decoders = true;
        }

        // A failure to initialize is not tracked as a decode status.
        let name = T::decoder_name(&decoder.borrow());
        media_base_s6::media_log!(
            Info,
            &media_log,
            "Cannot select {} for {} decoding. status={}",
            name,
            type_name,
            decoder_status_to_string(&status)
        );

        // Try the next decoder on the list.
        this.borrow_mut().decoder = None;
        get_and_initialize_next_decoder(this);
        return;
    }

    // Keep `decoder` and the decrypting stream until the posted task runs. They
    // are moved into the task then, so that they outlive the selector only as
    // long as the task.
    let (queue, weak) = {
        let inner = this.borrow();
        (Rc::clone(&inner.task_runner), Rc::downgrade(this))
    };
    let _ = queue.post(move || {
        if let Some(this) = weak.upgrade() {
            if this.borrow().generation == generation {
                deliver_selected_decoder(&this);
            }
        }
    });
}

/// `ReturnSelectionError(error)`: ends the selection with an error.
///
/// # Panics
///
/// Panics if `error` is ok, or no selection is pending.
fn return_selection_error<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
    error: DecoderStatus,
) {
    debug_assert!(!error.is_ok());
    let (select_cb, queue) = {
        let mut inner = this.borrow_mut();
        assert!(inner.select_decoder_cb.is_some(), "no selection is pending");

        // Cancel any pending initialization or delivery before the decoder and
        // the decrypting stream are dropped.
        inner.generation += 1;

        inner.decoder = None;
        if inner.stream_is_decrypting {
            inner.stream = None;
            inner.stream_is_decrypting = false;
        }
        inner.decrypting_demuxer_stream = None;
        inner.decoders.clear();
        inner.prefer_prepended_platform_decoder = false;

        let select_cb = inner.select_decoder_cb.take();
        (select_cb, Rc::clone(&inner.task_runner))
    };
    if let Some(select_cb) = select_cb {
        let _ = queue.post(move || select_cb(Err(error), None));
    }
}

/// `InitializeDecryptingDemuxerStream()`: creates the decrypting demuxer
/// stream for the encrypted stream, and initializes it.
fn initialize_decrypting_demuxer_stream<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
) {
    let (input, cdm, queue, media_log, waiting_cb, generation) = {
        let inner = this.borrow();
        debug_assert!(inner.decoders.is_empty());
        let Some(input) = inner.stream.clone() else {
            return;
        };
        let Some(cdm) = inner.cdm.clone() else {
            return;
        };
        let Some(waiting_cb) = inner.waiting_cb.clone() else {
            return;
        };
        (
            input,
            cdm,
            Rc::clone(&inner.task_runner),
            inner.media_log.clone_log(),
            waiting_cb,
            inner.generation,
        )
    };

    let dds = Rc::new(RefCell::new(DecryptingDemuxerStream::new(
        Rc::clone(&queue),
        Some(&media_log),
        waiting_cb,
    )));
    this.borrow_mut().decrypting_demuxer_stream = Some(Rc::clone(&dds));

    let weak = Rc::downgrade(this);
    let status_cb: PipelineStatusCallback = Box::new(move |status: PipelineStatus| {
        if let Some(this) = weak.upgrade() {
            on_decrypting_demuxer_stream_initialize_done(&this, generation, status);
        }
    });
    dds.borrow_mut()
        .initialize(input, &cdm.context, cdm.decryptor.clone(), status_cb);
}

/// `OnDecryptingDemuxerStreamInitializeDone(status)`.
fn on_decrypting_demuxer_stream_initialize_done<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
    generation: u64,
    status: PipelineStatus,
) {
    if this.borrow().generation != generation {
        return;
    }

    if !status.is_ok() {
        // The other decoders were tried without the decrypting stream, so
        // give up.
        let error = DecoderStatus::from_code_with_cause(
            DecoderStatusCodes::UnsupportedEncryptionMode,
            status,
        );
        return_selection_error(this, error);
        return;
    }

    // Once the decrypting stream is used, there is no going back.
    let traits = {
        let mut inner = this.borrow_mut();
        let Some(dds) = inner.decrypting_demuxer_stream.clone() else {
            return;
        };
        inner.stream = Some(dds as SharedDemuxerStream);
        inner.stream_is_decrypting = true;
        inner.cdm = None;
        let Some(traits) = inner.traits.clone() else {
            return;
        };
        traits
    };

    // Use the decrypted config from now on.
    let stream = this.borrow().stream.clone();
    if let Some(stream) = stream {
        let decrypted = traits
            .borrow()
            .get_decoder_config(&mut *stream.borrow_mut());
        debug_assert!(!T::is_encrypted(&decrypted));
        this.borrow_mut().config = Some(decrypted);
    }

    // Try the decoder selection again, now with the decrypting stream.
    create_decoders(this);
    get_and_initialize_next_decoder(this);
}

/// `DeliverSelectedDecoder()`: runs the selection callback with the decoder.
fn deliver_selected_decoder<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
) {
    let (select_cb, decoder, dds) = {
        let mut inner = this.borrow_mut();
        debug_assert!(inner.select_decoder_cb.is_some());
        let Some(decoder) = inner.decoder.take() else {
            return;
        };
        let select_cb = inner.select_decoder_cb.take();
        let dds = inner.decrypting_demuxer_stream.take();
        (select_cb, decoder, dds)
    };
    if let Some(select_cb) = select_cb {
        // Clear the state before the callback runs, since the callback may call
        // back into the selector.
        select_cb(Ok(decoder), dds);
    }
}

/// `FilterAndSortAvailableDecoders()`: drops the decoders that cannot be used,
/// and moves the deprioritized decoders to the end.
fn filter_and_sort_available_decoders<T: SelectorStreamTraits + 'static>(
    this: &Rc<RefCell<SelectorState<T>>>,
) {
    let (decoders, config, stream, enable_priority, prefer_prepended) = {
        let mut inner = this.borrow_mut();
        let decoders = std::mem::take(&mut inner.decoders);
        let Some(config) = inner.config.clone() else {
            inner.decoders = decoders;
            return;
        };
        (
            decoders,
            config,
            inner.stream.clone(),
            inner.enable_priority_based_selection,
            inner.prefer_prepended_platform_decoder,
        )
    };
    let Some(stream) = stream else {
        this.borrow_mut().decoders = decoders;
        return;
    };

    let mut kept: Vec<Rc<RefCell<T::Decoder>>> = Vec::new();
    let mut deprioritized: Vec<Rc<RefCell<T::Decoder>>> = Vec::new();
    for (index, decoder) in decoders.into_iter().enumerate() {
        let decoder_index = index + 1;
        let encrypted = T::is_encrypted(&config);
        let supports_decryption = decoder.borrow().supports_decryption();

        // If the config is encrypted, skip the decoders that cannot decrypt.
        if encrypted && !supports_decryption {
            continue;
        }

        // If the stream does not support config changes, the selection is
        // based on the resolution. This helps the rebuffering of src=
        // playback without config changes, and does not help media source
        // playback.
        // The C++ `||` does not ask the stream when priorities are disabled.
        if !enable_priority || stream.borrow_mut().supports_config_changes() {
            kept.push(decoder);
            continue;
        }

        if prefer_prepended && decoder_index == 1 {
            kept.push(decoder);
            continue;
        }

        let priority = T::select_decoder_priority(&config, &*decoder.borrow());
        match priority {
            DecoderPriority::Skipped => {}
            DecoderPriority::Normal => kept.push(decoder),
            DecoderPriority::Deprioritized => deprioritized.push(decoder),
        }
    }

    // The deprioritized decoders go at the end.
    kept.extend(deprioritized);
    this.borrow_mut().decoders = kept;
}

/// The selector of video streams.
pub type VideoDecoderSelector = DecoderSelector<VideoDecoderStreamTraits>;

/// The selector of audio streams.
pub type AudioDecoderSelector = DecoderSelector<AudioDecoderStreamTraits>;

#[cfg(test)]
mod tests;
