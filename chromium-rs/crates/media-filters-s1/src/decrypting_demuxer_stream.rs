// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decrypting_demuxer_stream.h` and `.cc`.
//!
//! [`DecryptingDemuxerStream`] is a `DemuxerStream` that decrypts the buffers
//! of an encrypted stream, and passes clear buffers on as they are.
//!
//! ## How the callbacks run
//!
//! The C++ class binds its callbacks to the task runner (`BindPostTaskToCurrentDefault`)
//! and to a `WeakPtr`. Here the task runner is a [`TaskQueue`]. Every callback
//! that the C++ posts is posted to the queue when it runs. The callbacks from the
//! decryptor and from the CDM hold a `Weak` of the state, so they do nothing
//! once the stream is gone, as the C++ `WeakPtr` does.
//!
//! The input stream must not call its read callback from inside `read()`. Real
//! demuxers call it later, and this class reads the input stream's config from
//! the callback. A callback that runs inside `read()` finds the input stream
//! borrowed, and this class panics.
//!
//! ## Differences from the C++
//!
//! - The C++ `scoped_refptr<DecoderBuffer>` is an `Rc<DecoderBuffer>`.
//! - The decryptor and the CDM are passed to [`DecryptingDemuxerStream::initialize`]
//!   as shared handles. The C++ keeps the pointer that `CdmContext::GetDecryptor()`
//!   returns, which a borrow cannot be kept as.
//! - Tracing and logging of `DVLOG` are left out.
//!
//! ## Panics
//!
//! The C++ `CHECK`s are `assert!`s. The `DCHECK`s are `debug_assert!`s.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::strings::hex_encode;
use chromium_base::task::TaskQueue;
use media_base_s10::callback_registry::CallbackRegistration;
use media_base_s10::cdm_context::{CdmContext, CdmEvent, EventCb};
use media_base_s10::decryptor::{Decryptor, DecryptorStatus, StreamType};
use media_base_s2::waiting::{WaitingCb, WaitingReason};
use media_base_s3::demuxer_stream::{
    DemuxerStream, DemuxerStreamStatus, DemuxerStreamType, ReadCb, StreamLiveness,
};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::pipeline_status::{PipelineStatus, PipelineStatusCallback, PipelineStatusCodes};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log;
use media_base_s6::media_log::MediaLog;
use media_base_s6::media_log_properties::AudioTracksProperty;

/// A stream of the input, as the decrypting stream reads it. Its buffers are
/// `Rc<DecoderBuffer>`, which is the C++ `scoped_refptr<DecoderBuffer>`.
pub type DynDemuxerStream = dyn DemuxerStream<
    DecoderBuffer = Rc<DecoderBuffer>,
    AudioDecoderConfig = AudioDecoderConfig,
    VideoDecoderConfig = VideoDecoderConfig,
>;

/// The input stream, shared, so that the decrypting stream can read it.
pub type SharedDemuxerStream = Rc<RefCell<DynDemuxerStream>>;

/// The decryptor of a CDM, shared. See the module documentation.
pub type SharedDecryptor = Rc<RefCell<dyn Decryptor>>;

/// The CDM context, shared, so that events can be registered and the
/// decoder selection can read the decryptor.
pub type SharedCdmContext = Rc<RefCell<dyn CdmContext>>;

/// The callback of `DemuxerStream::Read` for this stream.
pub type DecryptingReadCb = ReadCb<Rc<DecoderBuffer>>;

/// Posts `task` to `queue`. The C++ `BindPostTaskToCurrentDefault` posts to the
/// task runner of the caller, and that is this queue.
fn post(queue: &TaskQueue, task: impl FnOnce() + 'static) {
    let _ = queue.post(task);
}

/// `DecryptingDemuxerStream::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Uninitialized,
    Idle,
    PendingDemuxerRead,
    PendingDecrypt,
    WaitingForKey,
}

/// `Decryptor::StreamType` of a demuxer stream type.
fn decryptor_stream_type(stream_type: DemuxerStreamType) -> StreamType {
    if stream_type == DemuxerStreamType::Audio {
        return StreamType::Audio;
    }
    debug_assert_eq!(stream_type, DemuxerStreamType::Video);
    StreamType::Video
}

/// `IsStreamValid(stream)`: the stream is audio with a valid audio config, or
/// video with a valid video config.
fn is_stream_valid(stream: &mut DynDemuxerStream) -> bool {
    match stream.stream_type() {
        DemuxerStreamType::Audio => stream.audio_decoder_config().is_valid_config(),
        DemuxerStreamType::Video => stream.video_decoder_config().is_valid_config(),
        DemuxerStreamType::Unknown => false,
    }
}

/// The state of a [`DecryptingDemuxerStream`]. The fields are the C++ members.
struct Inner {
    task_runner: Rc<TaskQueue>,
    /// `media_log_`. `MediaLog::CloneSafely` of the constructor argument.
    media_log: MediaLog,
    waiting_cb: WaitingCb,

    state: State,

    init_cb: Option<PipelineStatusCallback>,
    read_cb: Option<DecryptingReadCb>,
    reset_cb: Option<Box<dyn FnOnce()>>,

    /// `demuxer_stream_`: the input stream, which feeds encrypted buffers.
    demuxer_stream: Option<SharedDemuxerStream>,

    audio_config: AudioDecoderConfig,
    video_config: VideoDecoderConfig,

    decryptor: Option<SharedDecryptor>,

    has_clear_lead: Option<bool>,

    switched_clear_to_encrypted: bool,

    /// The buffer from the demuxer that needs decrypting.
    pending_buffer_to_decrypt: Option<Rc<DecoderBuffer>>,

    /// Set when a key is added during a pending decryption. When `kNoKey` is
    /// then returned, decryption is tried again.
    key_added_while_decrypt_pending: bool,

    /// Keeps the CDM event callback registered.
    event_cb_registration: Option<Box<dyn CallbackRegistration>>,
}

/// `DecryptingDemuxerStream`.
pub struct DecryptingDemuxerStream {
    inner: Rc<RefCell<Inner>>,
}

impl DecryptingDemuxerStream {
    /// `DecryptingDemuxerStream(task_runner, media_log, waiting_cb)`.
    pub fn new(
        task_runner: Rc<TaskQueue>,
        media_log: Option<&MediaLog>,
        waiting_cb: WaitingCb,
    ) -> Self {
        let media_log = MediaLog::clone_safely(media_log).unwrap_or_default();
        let inner = Inner {
            task_runner,
            media_log,
            waiting_cb,
            state: State::Uninitialized,
            init_cb: None,
            read_cb: None,
            reset_cb: None,
            demuxer_stream: None,
            audio_config: AudioDecoderConfig::default(),
            video_config: VideoDecoderConfig::default(),
            decryptor: None,
            has_clear_lead: None,
            switched_clear_to_encrypted: false,
            pending_buffer_to_decrypt: None,
            key_added_while_decrypt_pending: false,
            event_cb_registration: None,
        };
        DecryptingDemuxerStream {
            inner: Rc::new(RefCell::new(inner)),
        }
    }

    /// `GetDisplayName()`: the name of the class, for logging.
    pub fn get_display_name(&self) -> String {
        "DecryptingDemuxerStream".to_owned()
    }

    /// `Initialize(stream, cdm_context, status_cb)`.
    ///
    /// `decryptor` is the decryptor of the CDM, which the C++ gets with
    /// `cdm_context->GetDecryptor()`. `None` means the CDM has no decryptor, and
    /// `status_cb` then gets `DECODER_ERROR_NOT_SUPPORTED`.
    ///
    /// # Panics
    ///
    /// Panics if the stream is already initialized (a `DCHECK`).
    pub fn initialize(
        &mut self,
        stream: SharedDemuxerStream,
        cdm_context: &SharedCdmContext,
        decryptor: Option<SharedDecryptor>,
        status_cb: PipelineStatusCallback,
    ) {
        let this = &self.inner;
        let mut inner = this.borrow_mut();
        debug_assert_eq!(inner.state, State::Uninitialized);
        debug_assert!(inner.demuxer_stream.is_none());

        inner.demuxer_stream = Some(Rc::clone(&stream));
        inner.init_cb = Some(status_cb);

        initialize_decoder_config(&mut inner, &stream);

        let Some(decryptor) = decryptor else {
            inner.state = State::Uninitialized;
            let init_cb = inner.init_cb.take();
            drop(inner);
            if let Some(init_cb) = init_cb {
                post_init_cb(
                    this,
                    init_cb,
                    PipelineStatus::from_code(PipelineStatusCodes::DecoderErrorNotSupported),
                );
            }
            return;
        };

        inner.decryptor = Some(decryptor);

        let weak = Rc::downgrade(this);
        let event_cb: EventCb = Rc::new(move |event| {
            if let Some(this) = weak.upgrade() {
                on_cdm_context_event(&this, event);
            }
        });
        let registration = cdm_context.borrow_mut().register_event_cb(event_cb);
        inner.event_cb_registration = registration;

        inner.state = State::Idle;
        let init_cb = inner.init_cb.take();
        drop(inner);
        if let Some(init_cb) = init_cb {
            post_init_cb(this, init_cb, PipelineStatus::default());
        }
    }

    /// `Reset(closure)`: cancels all pending operations, and runs `closure`
    /// when the stream is idle again.
    ///
    /// # Panics
    ///
    /// Panics if the stream is not initialized, or a reset is pending.
    pub fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        let this = &self.inner;
        let (decryptor, stream_type) = {
            let mut inner = this.borrow_mut();
            debug_assert!(inner.state != State::Uninitialized);
            debug_assert!(inner.reset_cb.is_none());

            inner.reset_cb = Some(closure);
            let stream_type = inner.demuxer_stream_type();
            (inner.decryptor.clone(), stream_type)
        };

        if let Some(decryptor) = decryptor {
            decryptor
                .borrow_mut()
                .cancel_decrypt(decryptor_stream_type(stream_type));
        }

        // Reset() cannot complete while the read callback is pending. The reset
        // is deferred, and runs after the read callback, see
        // OnBufferReadFromDemuxerStream() and OnBufferDecrypted().
        let state = this.borrow().state;
        if state == State::PendingDemuxerRead || state == State::PendingDecrypt {
            debug_assert!(this.borrow().read_cb.is_some());
            return;
        }

        if state == State::WaitingForKey {
            this.borrow_mut().complete_waiting_for_decryption_key();
            let read_cb = {
                let mut inner = this.borrow_mut();
                debug_assert!(inner.read_cb.is_some());
                inner.pending_buffer_to_decrypt = None;
                inner.read_cb.take()
            };
            if let Some(read_cb) = read_cb {
                post_read_cb(this, read_cb, DemuxerStreamStatus::Aborted, Vec::new());
            }
        }

        debug_assert!(this.borrow().read_cb.is_none());
        do_reset(this);
    }

    /// `HasClearLead()`: whether the stream starts with clear buffers. False
    /// until the first buffer is read.
    pub fn has_clear_lead(&self) -> bool {
        self.inner.borrow().has_clear_lead.unwrap_or(false)
    }
}

impl Inner {
    /// The type of the input stream. The stream is set by `initialize`.
    fn demuxer_stream_type(&self) -> DemuxerStreamType {
        match &self.demuxer_stream {
            Some(stream) => stream.borrow().stream_type(),
            None => DemuxerStreamType::Unknown,
        }
    }

    /// `CompleteWaitingForDecryptionKey()`: the trace end, which is left out.
    fn complete_waiting_for_decryption_key(&mut self) {
        debug_assert_eq!(self.state, State::WaitingForKey);
    }
}

/// `DemuxerStream` methods that read the input stream only. Each of them takes
/// the input stream borrowed for the call.
impl DemuxerStream for DecryptingDemuxerStream {
    type DecoderBuffer = Rc<DecoderBuffer>;
    type AudioDecoderConfig = AudioDecoderConfig;
    type VideoDecoderConfig = VideoDecoderConfig;

    /// `Read(count, read_cb)`. `count` is ignored, as in C++: one buffer is
    /// read at a time.
    ///
    /// # Panics
    ///
    /// Panics if a read is already pending (`CHECK`).
    fn read(&mut self, _count: u32, read_cb: DecryptingReadCb) {
        let this = &self.inner;
        let stream = {
            let mut inner = this.borrow_mut();
            debug_assert_eq!(inner.state, State::Idle);
            assert!(
                inner.read_cb.is_none(),
                "Overlapping reads are not supported."
            );

            inner.read_cb = Some(read_cb);
            inner.state = State::PendingDemuxerRead;
            match &inner.demuxer_stream {
                Some(stream) => Rc::clone(stream),
                None => panic!("the stream is not initialized"),
            }
        };

        // The input stream calls back later, and the callback holds a Weak.
        let weak = Rc::downgrade(this);
        stream.borrow_mut().read(
            1,
            Box::new(move |status, buffers| {
                if let Some(this) = weak.upgrade() {
                    on_buffers_read_from_demuxer_stream(&this, status, buffers);
                }
            }),
        );
    }

    /// `audio_decoder_config()`.
    ///
    /// # Panics
    ///
    /// Panics if the stream is not initialized, or it is not audio.
    fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
        let inner = self.inner.borrow();
        debug_assert!(inner.state != State::Uninitialized);
        assert_eq!(inner.demuxer_stream_type(), DemuxerStreamType::Audio);
        inner.audio_config.clone()
    }

    /// `video_decoder_config()`.
    ///
    /// # Panics
    ///
    /// Panics if the stream is not initialized, or it is not video.
    fn video_decoder_config(&mut self) -> VideoDecoderConfig {
        let inner = self.inner.borrow();
        debug_assert!(inner.state != State::Uninitialized);
        assert_eq!(inner.demuxer_stream_type(), DemuxerStreamType::Video);
        inner.video_config.clone()
    }

    /// `type()`.
    fn stream_type(&self) -> DemuxerStreamType {
        self.inner.borrow().demuxer_stream_type()
    }

    /// `liveness()`.
    fn liveness(&self) -> StreamLiveness {
        let inner = self.inner.borrow();
        debug_assert!(inner.state != State::Uninitialized);
        match &inner.demuxer_stream {
            Some(stream) => stream.borrow().liveness(),
            None => StreamLiveness::Unknown,
        }
    }

    /// `EnableBitstreamConverter()`: passed on to the input stream.
    fn enable_bitstream_converter(&mut self) {
        if let Some(stream) = self.inner.borrow().demuxer_stream.clone() {
            stream.borrow_mut().enable_bitstream_converter();
        }
    }

    /// `SupportsConfigChanges()`: that of the input stream.
    fn supports_config_changes(&mut self) -> bool {
        match self.inner.borrow().demuxer_stream.clone() {
            Some(stream) => stream.borrow_mut().supports_config_changes(),
            None => false,
        }
    }
}

impl Drop for DecryptingDemuxerStream {
    /// `~DecryptingDemuxerStream()`: cancels all pending operations, and fires
    /// the callbacks that are pending, as posted tasks.
    fn drop(&mut self) {
        let this = &self.inner;
        let state = this.borrow().state;
        if state == State::Uninitialized {
            return;
        }

        if state == State::WaitingForKey {
            this.borrow_mut().complete_waiting_for_decryption_key();
        }
        if state == State::PendingDecrypt {
            complete_pending_decrypt(&this.borrow());
        }

        let decryptor = this.borrow_mut().decryptor.take();
        if let Some(decryptor) = decryptor {
            let stream_type = this.borrow().demuxer_stream_type();
            decryptor
                .borrow_mut()
                .cancel_decrypt(decryptor_stream_type(stream_type));
        }

        let (init_cb, read_cb, reset_cb) = {
            let mut inner = this.borrow_mut();
            inner.pending_buffer_to_decrypt = None;
            (
                inner.init_cb.take(),
                inner.read_cb.take(),
                inner.reset_cb.take(),
            )
        };
        if let Some(init_cb) = init_cb {
            post_init_cb(
                this,
                init_cb,
                PipelineStatus::from_code(PipelineStatusCodes::PipelineErrorAbort),
            );
        }
        if let Some(read_cb) = read_cb {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Aborted, Vec::new());
        }
        if let Some(reset_cb) = reset_cb {
            let queue = Rc::clone(&this.borrow().task_runner);
            post(&queue, reset_cb);
        }
    }
}

/// Runs an init callback as a posted task.
fn post_init_cb(
    this: &Rc<RefCell<Inner>>,
    init_cb: PipelineStatusCallback,
    status: PipelineStatus,
) {
    let queue = Rc::clone(&this.borrow().task_runner);
    post(&queue, move || init_cb(status));
}

/// Runs a read callback as a posted task.
fn post_read_cb(
    this: &Rc<RefCell<Inner>>,
    read_cb: DecryptingReadCb,
    status: DemuxerStreamStatus,
    buffers: Vec<Rc<DecoderBuffer>>,
) {
    let queue = Rc::clone(&this.borrow().task_runner);
    post(&queue, move || read_cb(status, buffers));
}

/// `InitializeDecoderConfig()`: copies the config of the input stream, and
/// clears its encryption flag.
fn initialize_decoder_config(inner: &mut Inner, stream: &SharedDemuxerStream) {
    // The decoder selector or the upstream demuxer make sure the stream is valid.
    debug_assert!(is_stream_valid(&mut *stream.borrow_mut()));

    // This stream is a decrypted version of the input, so its configs are the
    // decrypted versions of the input configs.
    let mut stream_ref = stream.borrow_mut();
    match stream_ref.stream_type() {
        DemuxerStreamType::Audio => {
            let mut config = stream_ref.audio_decoder_config();
            if config.is_encrypted() {
                config.set_is_encrypted(false);
            }
            inner.audio_config = config;
        }
        DemuxerStreamType::Video => {
            let mut config = stream_ref.video_decoder_config();
            if config.is_encrypted() {
                config.set_is_encrypted(false);
            }
            inner.video_config = config;
        }
        DemuxerStreamType::Unknown => {
            debug_assert!(false, "unknown stream type");
        }
    }
    drop(stream_ref);
    log_metadata(inner);
}

/// `LogMetadata()`: sets the track properties of the log.
fn log_metadata(inner: &mut Inner) {
    let Some(stream) = inner.demuxer_stream.clone() else {
        return;
    };
    if !is_stream_valid(&mut *stream.borrow_mut()) {
        return;
    }

    let should_log_encrypted_config = inner
        .has_clear_lead
        .is_some_and(|has_clear_lead| !has_clear_lead || inner.switched_clear_to_encrypted);

    let stream_type = stream.borrow().stream_type();
    match stream_type {
        DemuxerStreamType::Audio => {
            let config = if should_log_encrypted_config {
                stream.borrow_mut().audio_decoder_config()
            } else {
                inner.audio_config.clone()
            };
            inner
                .media_log
                .set_property::<AudioTracksProperty>(&vec![config]);
        }
        // The C++ logs kVideoTracks here. `VideoDecoderConfig` has no
        // `MediaSerialize` impl in `media_base_s6`, so that log is not written.
        DemuxerStreamType::Video => {
            let _ = should_log_encrypted_config;
        }
        DemuxerStreamType::Unknown => {}
    }
}

/// `OnBuffersReadFromDemuxerStream(status, buffers)`.
fn on_buffers_read_from_demuxer_stream(
    this: &Rc<RefCell<Inner>>,
    status: DemuxerStreamStatus,
    buffers: Vec<Rc<DecoderBuffer>>,
) {
    debug_assert!(
        buffers.len() <= 1,
        "DecryptingDemuxerStream only reads a single-buffer."
    );
    let buffer = buffers.into_iter().next();
    on_buffer_read_from_demuxer_stream(this, status, buffer);
}

/// `OnBufferReadFromDemuxerStream(status, buffer)`.
fn on_buffer_read_from_demuxer_stream(
    this: &Rc<RefCell<Inner>>,
    status: DemuxerStreamStatus,
    buffer: Option<Rc<DecoderBuffer>>,
) {
    let (stream, read_cb_present) = {
        let inner = this.borrow();
        debug_assert_eq!(inner.state, State::PendingDemuxerRead);
        debug_assert_eq!(buffer.is_some(), status == DemuxerStreamStatus::Ok);
        (inner.demuxer_stream.clone(), inner.read_cb.is_some())
    };
    debug_assert!(read_cb_present);
    let Some(stream) = stream else {
        return;
    };

    // Even when a reset is pending, the caller gets ConfigChanged, so that the
    // downstream decoder can be reinitialized.
    if status == DemuxerStreamStatus::ConfigChanged {
        {
            let mut inner = this.borrow_mut();
            debug_assert_eq!(
                stream.borrow().stream_type() == DemuxerStreamType::Audio,
                inner.audio_config.is_valid_config()
            );
            debug_assert_eq!(
                stream.borrow().stream_type() == DemuxerStreamType::Video,
                inner.video_config.is_valid_config()
            );

            // Update the config. The decoder reads it when it is told of
            // ConfigChanged.
            initialize_decoder_config(&mut inner, &stream);

            inner.state = State::Idle;
        }
        let read_cb = this.borrow_mut().read_cb.take();
        if let Some(read_cb) = read_cb {
            post_read_cb(
                this,
                read_cb,
                DemuxerStreamStatus::ConfigChanged,
                Vec::new(),
            );
        }
        let has_reset = this.borrow().reset_cb.is_some();
        if has_reset {
            do_reset(this);
        }
        return;
    }

    let has_reset = this.borrow().reset_cb.is_some();
    if has_reset {
        let read_cb = this.borrow_mut().read_cb.take();
        if let Some(read_cb) = read_cb {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Aborted, Vec::new());
        }
        do_reset(this);
        return;
    }

    if status == DemuxerStreamStatus::Aborted || status == DemuxerStreamStatus::Error {
        if status == DemuxerStreamStatus::Error {
            let inner = this.borrow();
            media_log!(
                Error,
                &inner.media_log,
                "{}: demuxer stream read error.",
                "DecryptingDemuxerStream"
            );
        }
        let read_cb = {
            let mut inner = this.borrow_mut();
            inner.state = State::Idle;
            inner.read_cb.take()
        };
        if let Some(read_cb) = read_cb {
            post_read_cb(this, read_cb, status, Vec::new());
        }
        return;
    }

    debug_assert_eq!(status, DemuxerStreamStatus::Ok);
    let Some(buffer) = buffer else {
        return;
    };

    if buffer.end_of_stream() {
        let read_cb = {
            let mut inner = this.borrow_mut();
            inner.state = State::Idle;
            inner.read_cb.take()
        };
        if let Some(read_cb) = read_cb {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Ok, vec![buffer]);
        }
        return;
    }

    // One time set of `has_clear_lead_`.
    {
        let mut inner = this.borrow_mut();
        if inner.has_clear_lead.is_none() {
            let has_clear_lead = buffer.decrypt_config().is_none();
            inner.has_clear_lead = Some(has_clear_lead);
            if !has_clear_lead {
                log_metadata(&mut inner);
            }
        }
    }

    if buffer.decrypt_config().is_none() {
        let read_cb = {
            let mut inner = this.borrow_mut();
            inner.state = State::Idle;
            inner.read_cb.take()
        };
        if let Some(read_cb) = read_cb {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Ok, vec![buffer]);
        }
        return;
    }

    {
        let mut inner = this.borrow_mut();
        inner.pending_buffer_to_decrypt = Some(buffer);
        inner.state = State::PendingDecrypt;
    }
    decrypt_pending_buffer(this);
}

/// `DecryptPendingBuffer()`: sends the pending buffer to the decryptor.
fn decrypt_pending_buffer(this: &Rc<RefCell<Inner>>) {
    let (buffer, decryptor, stream_type, queue) = {
        let mut inner = this.borrow_mut();
        debug_assert_eq!(inner.state, State::PendingDecrypt);
        let Some(buffer) = inner.pending_buffer_to_decrypt.clone() else {
            return;
        };
        debug_assert!(!buffer.end_of_stream());

        if !DecoderBuffer::do_subsamples_match(&buffer) {
            media_log!(
                Error,
                &inner.media_log,
                "DecryptingDemuxerStream: Subsamples for Buffer do not match"
            );
            inner.state = State::Idle;
            let read_cb = inner.read_cb.take();
            inner.pending_buffer_to_decrypt = None;
            let queue = Rc::clone(&inner.task_runner);
            drop(inner);
            if let Some(read_cb) = read_cb {
                post(&queue, move || {
                    read_cb(DemuxerStreamStatus::Error, Vec::new())
                });
            }
            return;
        }

        let stream_type = inner.demuxer_stream_type();
        let has_clear_lead = inner.has_clear_lead.unwrap_or(false);
        if has_clear_lead && !inner.switched_clear_to_encrypted && buffer.is_encrypted() {
            media_log!(
                Info,
                &inner.media_log,
                "{} stream: First switch from clear to encrypted buffers.",
                stream_type.name()
            );
            inner.switched_clear_to_encrypted = true;
            log_metadata(&mut inner);
        }

        let Some(decryptor) = inner.decryptor.clone() else {
            return;
        };
        (
            buffer,
            decryptor,
            stream_type,
            Rc::clone(&inner.task_runner),
        )
    };

    let weak = Rc::downgrade(this);
    let queue_for_cb = Rc::clone(&queue);
    decryptor.borrow_mut().decrypt(
        decryptor_stream_type(stream_type),
        buffer,
        Box::new(move |status, decrypted| {
            // The C++ binds this callback to the task runner and to a WeakPtr.
            post(&queue_for_cb, move || {
                if let Some(this) = weak.upgrade() {
                    on_buffer_decrypted(&this, status, decrypted);
                }
            });
        }),
    );
}

/// `OnBufferDecrypted(status, decrypted_buffer)`.
fn on_buffer_decrypted(
    this: &Rc<RefCell<Inner>>,
    status: DecryptorStatus,
    decrypted_buffer: Option<Rc<DecoderBuffer>>,
) {
    {
        let inner = this.borrow();
        debug_assert_eq!(inner.state, State::PendingDecrypt);
        debug_assert!(inner.read_cb.is_some());
        debug_assert!(inner.pending_buffer_to_decrypt.is_some());
    }
    complete_pending_decrypt(&this.borrow());

    let need_to_try_again_if_nokey = {
        let mut inner = this.borrow_mut();
        let value = inner.key_added_while_decrypt_pending;
        inner.key_added_while_decrypt_pending = false;
        value
    };

    let has_reset = this.borrow().reset_cb.is_some();
    if has_reset {
        let read_cb = {
            let mut inner = this.borrow_mut();
            inner.pending_buffer_to_decrypt = None;
            inner.read_cb.take()
        };
        if let Some(read_cb) = read_cb {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Aborted, Vec::new());
        }
        do_reset(this);
        return;
    }

    debug_assert_eq!(
        status == DecryptorStatus::Success,
        decrypted_buffer.is_some()
    );

    if status == DecryptorStatus::Error || status == DecryptorStatus::NeedMoreData {
        let read_cb = {
            let mut inner = this.borrow_mut();
            media_log!(
                Error,
                &inner.media_log,
                "{}: decrypt error {:?}",
                "DecryptingDemuxerStream",
                status
            );
            inner.pending_buffer_to_decrypt = None;
            inner.state = State::Idle;
            inner.read_cb.take()
        };
        if let Some(read_cb) = read_cb {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Error, Vec::new());
        }
        return;
    }

    if status == DecryptorStatus::NoKey {
        {
            let inner = this.borrow();
            let key_id = inner
                .pending_buffer_to_decrypt
                .as_ref()
                .and_then(|b| b.decrypt_config().map(|c| c.key_id().to_vec()))
                .unwrap_or_default();
            let log_message = format!(
                "no key for key ID {}; will resume decrypting after new usable key is available",
                hex_encode(&key_id)
            );
            media_log!(
                Info,
                &inner.media_log,
                "{}: {}",
                "DecryptingDemuxerStream",
                log_message
            );
        }

        if need_to_try_again_if_nokey {
            // The state is still kPendingDecrypt.
            {
                let inner = this.borrow();
                media_log!(
                    Info,
                    &inner.media_log,
                    "{}: key was added, resuming decrypt",
                    "DecryptingDemuxerStream"
                );
            }
            decrypt_pending_buffer(this);
            return;
        }

        this.borrow_mut().state = State::WaitingForKey;
        let waiting_cb = this.borrow().waiting_cb.clone();
        waiting_cb(WaitingReason::NoDecryptionKey);
        return;
    }

    debug_assert_eq!(status, DecryptorStatus::Success);

    let read_cb = {
        let mut inner = this.borrow_mut();
        inner.pending_buffer_to_decrypt = None;
        inner.state = State::Idle;
        inner.read_cb.take()
    };
    if let Some(read_cb) = read_cb {
        if let Some(buffer) = decrypted_buffer {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Ok, vec![buffer]);
        } else {
            post_read_cb(this, read_cb, DemuxerStreamStatus::Ok, Vec::new());
        }
    }
}

/// `OnCdmContextEvent(event)`.
fn on_cdm_context_event(this: &Rc<RefCell<Inner>>, event: CdmEvent) {
    if event != CdmEvent::HasAdditionalUsableKey {
        return;
    }

    let state = this.borrow().state;
    if state == State::PendingDecrypt {
        this.borrow_mut().key_added_while_decrypt_pending = true;
        return;
    }

    // Nothing to do.
    if state != State::WaitingForKey {
        return;
    }

    {
        let mut inner = this.borrow_mut();
        inner.complete_waiting_for_decryption_key();
        media_log!(
            Info,
            &inner.media_log,
            "{}: key was added, resuming decrypt",
            "DecryptingDemuxerStream"
        );
        inner.state = State::PendingDecrypt;
    }
    decrypt_pending_buffer(this);
}

/// `DoReset()`: resets the state to idle, and runs the reset callback.
fn do_reset(this: &Rc<RefCell<Inner>>) {
    let reset_cb = {
        let mut inner = this.borrow_mut();
        debug_assert!(inner.state != State::Uninitialized);
        debug_assert!(inner.init_cb.is_none());
        debug_assert!(inner.read_cb.is_none());

        inner.state = State::Idle;
        inner.reset_cb.take()
    };
    if let Some(reset_cb) = reset_cb {
        let queue = Rc::clone(&this.borrow().task_runner);
        post(&queue, reset_cb);
    }
}

/// `CompletePendingDecrypt(status)`: the end of a decrypt trace, which is left
/// out. It checks the state only.
fn complete_pending_decrypt(inner: &Inner) {
    debug_assert_eq!(inner.state, State::PendingDecrypt);
}

#[cfg(test)]
mod tests;
