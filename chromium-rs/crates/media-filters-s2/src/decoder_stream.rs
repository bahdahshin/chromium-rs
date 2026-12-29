// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decoder_stream.h` and `decoder_stream.cc`.
//!
//! [`DecoderStream`] wraps a demuxer stream and a list of decoders, and gives
//! decoded outputs to its client. The C++ class is a template over the stream
//! type. Here it is generic over [`DecoderStreamKind`], which is implemented for
//! the two stream traits of `gpu-command-buffer-s8`: the video and the audio
//! type. [`VideoDecoderStream`] and [`AudioDecoderStream`] are the two
//! instances.
//!
//! ## How the state is shared
//!
//! The C++ binds callbacks to `WeakPtr`s and invalidates them. Here the state
//! is `Rc<RefCell<Inner>>`, and each callback holds a `Weak` to it. The
//! fallback and the prepare callbacks also hold an epoch, which is bumped when
//! the C++ invalidates those `WeakPtr` factories. A callback whose epoch is
//! old does nothing.
//!
//! Callbacks and the calls into the decoder, the demuxer stream and the
//! decoder selector are made without a borrow of the state. The handles that a
//! call needs are cloned first.
//!
//! ## Buffers
//!
//! Decoders take `Arc<DecoderBuffer>`, and demuxer streams give
//! `Rc<DecoderBuffer>`. The buffers are converted when they are read from the
//! demuxer stream. The conversion takes the buffer out of its `Rc`, so it needs
//! the only reference. A buffer that is still shared is reported as
//! `DemuxerStreamStatus::Error`, so the read gets `DecoderStreamDemuxerError`.
//!
//! ## Differences from the C++
//!
//! - Tracing is left out, as in `decoder_selector`.
//! - `DVLOG` debug logging is left out.
//! - `MediaLog::NotifyError` is not called, since `TypedStatus` does not
//!   expose its data in `media-base-s6`. The `MEDIA_LOG` messages are kept.
//! - The config text in the `MEDIA_LOG` messages is left out, for video and for
//!   audio. The messages keep the stream type and the decoder name.
//! - Feature flags are read from the `FeatureList` given to the constructor, not
//!   from a process-wide list.
//! - A decoder whose state is borrowed by its own call (for example, when the
//!   output callback runs inside `decode`) is not queried. The cached maximum of
//!   decode requests and the platform flag are used instead, and a `can_read`
//!   query then reports false.
//! - A video frame that is still shared when its decoder outputs it is not passed
//!   to the traits' `OnDecodeDone` and `OnOutputReady`. The frame is delivered
//!   without the metadata that the traits set, and a `Drop` decision of the
//!   traits is not applied to it. The traits' calls need a unique frame.
#![allow(clippy::arc_with_non_send_sync)] // The decoder traits take Arc buffers by contract.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use gpu_command_buffer_s8::decoder_stream_traits::{
    AudioDecoderStreamTraits, PostDecodeAction, VideoDecoderStreamTraits,
};
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s2::media_switches::{
    FALLBACK_AFTER_DECODE_ERROR, RESOLUTION_BASED_DECODER_PRIORITY, VIDEO_DECODE_BATCHING,
};
use media_base_s2::waiting::WaitingCb;
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamStatus, DemuxerStreamType};
use media_base_s4::status::ok_status;
use media_base_s5::decoder::Decoder;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decoder_buffer_side_data::ConfigVariant;
use media_base_s5::pipeline_status::{
    EncryptionType, PipelineStatus, PipelineStatusCodes, StatisticsCb,
};
use media_base_s6::audio_decoder::AudioDecoder;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_base_s6::media_log_properties::{
    AudioDecoderNameProperty, IsAudioDecryptingDemuxerStreamProperty,
    IsPlatformAudioDecoderProperty, IsPlatformVideoDecoderProperty,
    IsVideoDecryptingDemuxerStreamProperty, VideoDecoderNameProperty,
};
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::VideoDecoder;
use media_filters_s1::decoder_selector::{
    CdmHandle, DecoderOrError, DecoderSelector, SelectDecoderCb, SelectorStreamTraits,
};
use media_filters_s1::decrypting_demuxer_stream::{
    DecryptingDemuxerStream, DynDemuxerStream, SharedDemuxerStream,
};

#[cfg(test)]
mod tests;

/// `kDurationTrackerWindow`.
const DURATION_TRACKER_WINDOW: usize = 8;

/// The result of a read: an output, or the reason it failed.
pub type ReadResult<O> = Result<O, DecoderStatus>;

/// `DecoderStream::ReadCB`.
pub type ReadCb<O> = Box<dyn FnOnce(ReadResult<O>)>;

/// `DecoderStream::InitCB`.
pub type InitCb = Box<dyn FnOnce(bool)>;

/// `DecoderStream::OutputReadyCB`.
pub type OutputReadyCb<O> = Box<dyn FnOnce(O)>;

/// `DecoderStream::PrepareCB`.
pub type PrepareCb<O> = Rc<dyn Fn(O, OutputReadyCb<O>)>;

/// `DecoderStream::ConfigChangeObserverCB`.
pub type ConfigChangeObserverCb<C> = Rc<dyn Fn(&C)>;

/// `DecoderStream::DecoderChangeObserverCB`: the selected decoder, or `None`.
pub type DecoderChangeObserverCb<D> = Rc<dyn Fn(Option<Rc<RefCell<D>>>)>;

/// The C++ `RepeatingPipelineStatusCallback`.
pub type FallbackCb = Rc<dyn Fn(PipelineStatus)>;

/// The callback of a decoder's `Decode`.
type DecodeDoneCb = Box<dyn FnOnce(DecoderStatus)>;

/// `DecoderStream::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Uninitialized,
    Initializing,
    /// Includes idle, pending decoder decode/reset.
    Normal,
    FlushingDecoder,
    ReinitializingDecoder,
    /// End of stream reached; returns EOS on all reads.
    EndOfStream,
    Error,
}

/// The stream as a `Sized` value, for the traits' generic methods. It forwards
/// every call to the trait object.
pub struct StreamRef<'a>(pub &'a mut DynDemuxerStream);

impl DemuxerStream for StreamRef<'_> {
    type DecoderBuffer = Rc<DecoderBuffer>;
    type AudioDecoderConfig = <DynDemuxerStream as DemuxerStream>::AudioDecoderConfig;
    type VideoDecoderConfig = <DynDemuxerStream as DemuxerStream>::VideoDecoderConfig;

    fn read(
        &mut self,
        count: u32,
        read_cb: media_base_s3::demuxer_stream::ReadCb<Rc<DecoderBuffer>>,
    ) {
        self.0.read(count, read_cb);
    }

    fn audio_decoder_config(&mut self) -> Self::AudioDecoderConfig {
        self.0.audio_decoder_config()
    }

    fn video_decoder_config(&mut self) -> Self::VideoDecoderConfig {
        self.0.video_decoder_config()
    }

    fn stream_type(&self) -> DemuxerStreamType {
        self.0.stream_type()
    }

    fn liveness(&self) -> media_base_s3::demuxer_stream::StreamLiveness {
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

/// What differs between the audio and the video `DecoderStream`: the output
/// type, the decoder calls, and the stream traits.
pub trait DecoderStreamKind: SelectorStreamTraits + Sized {
    /// `DecoderStream::Output`: a decoded frame or buffer.
    type Output: Clone + 'static;

    /// The audio `ReadyOutput` path: `CanReadWithoutStalling` is always true
    /// for audio.
    const ALWAYS_CAN_READ: bool;

    /// `CreateEOSOutput()`. `None` only if no end-of-stream output can be made.
    fn create_eos_output() -> Option<Self::Output>;

    /// Converts the stream's output callback to the selector's type.
    fn output_cb(f: Rc<dyn Fn(Self::Output)>) -> Self::OutputCb;

    /// `output->timestamp()`.
    fn output_timestamp(output: &Self::Output) -> TimeDelta;

    /// `Decoder::Decode(buffer, decode_cb)`.
    fn decode(decoder: &mut Self::Decoder, buffer: Arc<DecoderBuffer>, decode_cb: DecodeDoneCb);

    /// `Decoder::Reset(closure)`.
    fn reset(decoder: &mut Self::Decoder, closure: Box<dyn FnOnce()>);

    /// `Decoder::GetMaxDecodeRequests()`. Audio is always 1.
    fn max_decode_requests(decoder: &Self::Decoder) -> i32;

    /// `Decoder::CanReadWithoutStalling()`.
    fn can_read_without_stalling(decoder: &Self::Decoder) -> bool;

    /// `Decoder::IsPlatformDecoder()`.
    fn is_platform_decoder(decoder: &Self::Decoder) -> bool;

    /// `Decoder::NeedsBitstreamConversion()`.
    fn needs_bitstream_conversion(decoder: &Self::Decoder) -> bool;

    /// `ToString()` of the traits, for the logs.
    fn type_name() -> &'static str;

    /// The track name of the trace events: `VideoDecoderStream` or
    /// `AudioDecoderStream`.
    fn tracing_name() -> &'static str;

    /// `DecoderBuffer::CreateEOSBuffer(config)`.
    fn eos_buffer(config: &Self::Config) -> DecoderBuffer;

    /// `MEDIA_LOG` properties of the selected decoder.
    fn set_decoder_properties(media_log: &MediaLog, decoder: &Self::Decoder, is_dds: bool);

    /// `traits_->SetIsPlatformDecoder`.
    fn set_is_platform_decoder(&self, is_platform_decoder: bool);
    /// `traits_->SetIsDecryptingDemuxerStream`.
    fn set_is_decrypting_demuxer_stream(&self, is_dds: bool);
    /// `traits_->SetEncryptionType`.
    fn set_encryption_type(&self, encryption_type: EncryptionType);
    /// `traits_->ReportStatistics(statistics_cb, bytes)`.
    fn report_statistics(&self, statistics_cb: &StatisticsCb, bytes_decoded: i32);
    /// `traits_->GetDecoderConfig(stream)`.
    fn decoder_config(&self, stream: &mut StreamRef<'_>) -> Self::Config;
    /// `traits_->OnStreamReset(stream)`.
    fn on_stream_reset(&mut self, stream: &mut StreamRef<'_>);
    /// `traits_->OnDecode(buffer)`.
    fn on_decode(&mut self, buffer: &DecoderBuffer);
    /// `traits_->OnDecodeDone(output)`.
    fn on_decode_done(&mut self, output: &mut Self::Output) -> PostDecodeAction;
    /// `traits_->OnOutputReady(output)`.
    fn on_output_ready(&self, output: &mut Self::Output);
}

/// The per-state data of a [`DecoderStream`]. The fields are the C++ members.
pub struct Inner<T: DecoderStreamKind> {
    traits: Rc<RefCell<T>>,
    task_runner: Rc<TaskQueue>,
    media_log: MediaLog,
    selector: Rc<RefCell<DecoderSelector<T>>>,

    state: State,

    statistics_cb: StatisticsCb,
    init_cb: Option<InitCb>,
    waiting_cb: Option<WaitingCb>,
    fallback_cb: Option<FallbackCb>,

    /// The pending read. When it is wrapped by `post_read`, it runs as a posted
    /// task, as the C++ `BindPostTaskToCurrentDefault` does.
    read_cb: Option<ReadCb<T::Output>>,
    reset_cb: Option<Box<dyn FnOnce()>>,

    stream: Option<SharedDemuxerStream>,
    cdm_context: Option<CdmHandle>,

    decoder: Option<Rc<RefCell<T::Decoder>>>,
    /// The maximum of decode requests of `decoder`, saved when it is set.
    decoder_max_decode_requests: i32,
    /// The platform flag of `decoder`, saved when it is set.
    decoder_is_platform: bool,
    decoder_produced_a_frame: bool,

    decrypting_demuxer_stream: Option<Rc<RefCell<DecryptingDemuxerStream>>>,

    config_change_observer_cb: Option<ConfigChangeObserverCb<T::Config>>,
    decoder_change_observer_cb: Option<DecoderChangeObserverCb<T::Decoder>>,

    decoding_eos: bool,

    prepare_cb: Option<PrepareCb<T::Output>>,
    preparing_output: bool,

    unprepared_outputs: VecDeque<T::Output>,
    ready_outputs: VecDeque<T::Output>,

    pending_decode_requests: i32,

    duration_tracker: MovingAverage,

    pending_buffers: VecDeque<Arc<DecoderBuffer>>,
    fallback_buffers: VecDeque<Arc<DecoderBuffer>>,

    received_config_change_during_reinit: bool,

    pending_demuxer_read: bool,

    skip_prepare_until_timestamp: TimeDelta,

    encryption_type_reported: bool,

    fallback_buffers_being_decoded: i32,

    last_buffer_timestamp: TimeDelta,

    /// Incremented when the fallback callbacks are invalidated.
    fallback_epoch: u64,
    /// Incremented when the prepare callbacks are invalidated.
    prepare_epoch: u64,

    /// `base::FeatureList` flags, read when the stream is made.
    features: FeatureList,
}

/// `base::MovingAverage<TimeDelta, TimeDelta>` with a window: the mean of the
/// last `window` samples. The sum saturates, as `TimeDelta` arithmetic does.
#[derive(Debug)]
struct MovingAverage {
    window: usize,
    samples: VecDeque<i64>,
    sum: i64,
}

impl MovingAverage {
    fn new(window: usize) -> Self {
        Self {
            window,
            samples: VecDeque::new(),
            sum: 0,
        }
    }

    fn add_sample(&mut self, sample: TimeDelta) {
        let micros = sample.in_micros();
        if self.samples.len() >= self.window {
            if let Some(oldest) = self.samples.pop_front() {
                self.sum = self.sum.saturating_sub(oldest);
            }
        }
        self.samples.push_back(micros);
        self.sum = self.sum.saturating_add(micros);
    }

    /// `MovingWindow::Mean()`. An empty window gives zero.
    fn mean(&self) -> TimeDelta {
        match i64::try_from(self.samples.len()) {
            Ok(count) if count > 0 => TimeDelta::from_micros(self.sum / count),
            _ => TimeDelta::ZERO,
        }
    }
}

/// Posts `cb(result)` to `task_runner`, as `BindPostTaskToCurrentDefault` does.
fn post_read<O: 'static>(task_runner: &Rc<TaskQueue>, cb: ReadCb<O>) -> ReadCb<O> {
    let task_runner = task_runner.clone();
    Box::new(move |result| {
        task_runner.post(move || cb(result));
    })
}

/// `DecoderStream<StreamType>`. See the module documentation.
pub struct DecoderStream<T: DecoderStreamKind> {
    inner: Rc<RefCell<Inner<T>>>,
}

/// `VideoDecoderStream`.
pub type VideoDecoderStream = DecoderStream<VideoDecoderStreamTraits>;
/// `AudioDecoderStream`.
pub type AudioDecoderStream = DecoderStream<AudioDecoderStreamTraits>;

/// `DecoderStream::DecoderStream`. `media_log` is cloned, as
/// `MediaLog::CloneSafely` does.
impl<T: DecoderStreamKind> DecoderStream<T> {
    pub fn new(
        traits: T,
        task_runner: Rc<TaskQueue>,
        create_decoders_cb: media_filters_s1::decoder_selector::CreateDecodersCb<T::Decoder>,
        media_log: Option<&MediaLog>,
        features: &FeatureList,
    ) -> Self {
        let media_log_copy = MediaLog::clone_safely(media_log).unwrap_or_default();
        let resolution_based = features.is_enabled(&RESOLUTION_BASED_DECODER_PRIORITY);
        let selector = DecoderSelector::new(
            task_runner.clone(),
            create_decoders_cb,
            media_log,
            resolution_based,
        );
        let inner = Inner {
            traits: Rc::new(RefCell::new(traits)),
            task_runner,
            media_log: media_log_copy,
            selector: Rc::new(RefCell::new(selector)),
            state: State::Uninitialized,
            statistics_cb: Rc::new(|_| {}),
            init_cb: None,
            waiting_cb: None,
            fallback_cb: None,
            read_cb: None,
            reset_cb: None,
            stream: None,
            cdm_context: None,
            decoder: None,
            decoder_max_decode_requests: 0,
            decoder_is_platform: false,
            decoder_produced_a_frame: false,
            decrypting_demuxer_stream: None,
            config_change_observer_cb: None,
            decoder_change_observer_cb: None,
            decoding_eos: false,
            prepare_cb: None,
            preparing_output: false,
            unprepared_outputs: VecDeque::new(),
            ready_outputs: VecDeque::new(),
            pending_decode_requests: 0,
            duration_tracker: MovingAverage::new(DURATION_TRACKER_WINDOW),
            pending_buffers: VecDeque::new(),
            fallback_buffers: VecDeque::new(),
            received_config_change_during_reinit: false,
            pending_demuxer_read: false,
            skip_prepare_until_timestamp: TimeDelta::ZERO,
            encryption_type_reported: false,
            fallback_buffers_being_decoded: 0,
            last_buffer_timestamp: NO_TIMESTAMP,
            fallback_epoch: 0,
            prepare_epoch: 0,
            features: features.clone(),
        };
        Self {
            inner: Rc::new(RefCell::new(inner)),
        }
    }

    /// `Initialize(stream, init_cb, cdm_context, statistics_cb, waiting_cb)`.
    /// `init_cb` is always called as a posted task.
    pub fn initialize(
        &self,
        stream: SharedDemuxerStream,
        init_cb: InitCb,
        cdm_context: Option<CdmHandle>,
        statistics_cb: StatisticsCb,
        waiting_cb: WaitingCb,
    ) {
        let (traits, selector) = {
            let mut s = self.inner.borrow_mut();
            debug_assert_eq!(s.state, State::Uninitialized);
            debug_assert!(s.init_cb.is_none());
            s.stream = Some(stream.clone());
            s.init_cb = Some(init_cb);
            s.cdm_context = cdm_context.clone();
            s.statistics_cb = statistics_cb;
            s.waiting_cb = Some(waiting_cb.clone());
            (s.traits.clone(), s.selector.clone())
        };

        {
            let mut demuxer = stream.borrow_mut();
            let mut stream_ref = StreamRef(&mut *demuxer);
            traits.borrow_mut().on_stream_reset(&mut stream_ref);
        }
        selector
            .borrow_mut()
            .initialize(traits, stream, cdm_context, waiting_cb);

        self.inner.borrow_mut().state = State::Initializing;
        begin_decoder_selection(&self.inner);
    }

    /// `Read(read_cb)`. `read_cb` is always called as a posted task, unless the
    /// output is delivered later by the decoder.
    pub fn read(&self, read_cb: ReadCb<T::Output>) {
        let this = &self.inner;
        debug_assert!({
            let s = this.borrow();
            s.state != State::Uninitialized && s.state != State::Initializing
        });
        debug_assert!(this.borrow().read_cb.is_none());
        debug_assert!(this.borrow().reset_cb.is_none());

        let state = this.borrow().state;
        if state == State::Error {
            {
                let mut s = this.borrow_mut();
                let posted = post_read(&s.task_runner, read_cb);
                s.read_cb = Some(posted);
            }
            satisfy_read(
                this,
                Err(DecoderStatus::from_code(
                    DecoderStatusCodes::DecoderStreamInErrorState,
                )),
            );
            return;
        }

        let (eos_now, has_ready) = {
            let s = this.borrow();
            (
                s.state == State::EndOfStream
                    && s.ready_outputs.is_empty()
                    && s.unprepared_outputs.is_empty(),
                !s.ready_outputs.is_empty(),
            )
        };

        if eos_now {
            let eos = T::create_eos_output();
            let posted = {
                let s = this.borrow();
                post_read(&s.task_runner, read_cb)
            };
            this.borrow_mut().read_cb = Some(posted);
            match eos {
                Some(output) => satisfy_read(this, Ok(output)),
                None => satisfy_read(
                    this,
                    Err(DecoderStatus::from_code(
                        DecoderStatusCodes::FailedToGetVideoFrame,
                    )),
                ),
            }
            return;
        }

        if has_ready {
            let posted = {
                let s = this.borrow();
                post_read(&s.task_runner, read_cb)
            };
            this.borrow_mut().read_cb = Some(posted);
            let output = {
                let mut s = this.borrow_mut();
                s.ready_outputs.pop_front()
            };
            if let Some(output) = output {
                satisfy_read(this, Ok(output));
            }
            maybe_prepare_another_output(this);
        } else {
            this.borrow_mut().read_cb = Some(read_cb);
        }

        let (normal, can_more) = {
            let s = this.borrow();
            (s.state == State::Normal, can_decode_more(this))
        };
        if normal && can_more {
            read_from_demuxer_stream(this);
        }
    }

    /// `Reset(closure)`. `closure` is always called as a posted task.
    pub fn reset(&self, closure: Box<dyn FnOnce()>) {
        reset_impl(&self.inner, closure);
    }

    /// `CanReadWithoutStalling()`.
    pub fn can_read_without_stalling(&self) -> bool {
        can_read_without_stalling(&self.inner)
    }

    /// `AverageDuration()`.
    pub fn average_duration(&self) -> TimeDelta {
        self.inner.borrow().duration_tracker.mean()
    }

    /// `SetPrepareCB(prepare_cb)`.
    pub fn set_prepare_cb(&self, prepare_cb: PrepareCb<T::Output>) {
        self.inner.borrow_mut().prepare_cb = Some(prepare_cb);
    }

    /// `SkipPrepareUntil(start_timestamp)`.
    pub fn skip_prepare_until(&self, start_timestamp: TimeDelta) {
        self.inner.borrow_mut().skip_prepare_until_timestamp = start_timestamp;
    }

    /// `set_config_change_observer`.
    pub fn set_config_change_observer(&self, observer: ConfigChangeObserverCb<T::Config>) {
        self.inner.borrow_mut().config_change_observer_cb = Some(observer);
    }

    /// `set_decoder_change_observer`.
    pub fn set_decoder_change_observer(&self, observer: DecoderChangeObserverCb<T::Decoder>) {
        self.inner.borrow_mut().decoder_change_observer_cb = Some(observer);
    }

    /// `set_fallback_observer`.
    pub fn set_fallback_observer(&self, fallback_cb: FallbackCb) {
        self.inner.borrow_mut().fallback_cb = Some(fallback_cb);
    }

    /// `get_pending_buffers_size_for_testing`.
    pub fn get_pending_buffers_size_for_testing(&self) -> i32 {
        i32::try_from(self.inner.borrow().pending_buffers.len()).unwrap_or(i32::MAX)
    }

    /// `get_fallback_buffers_size_for_testing`.
    pub fn get_fallback_buffers_size_for_testing(&self) -> i32 {
        i32::try_from(self.inner.borrow().fallback_buffers.len()).unwrap_or(i32::MAX)
    }

    /// `is_demuxer_read_pending`.
    pub fn is_demuxer_read_pending(&self) -> bool {
        self.inner.borrow().pending_demuxer_read
    }

    /// `GetDecoderSelectorForTesting`. The selector is shared with the stream.
    pub fn get_decoder_selector_for_testing(&self) -> Rc<RefCell<DecoderSelector<T>>> {
        self.inner.borrow().selector.clone()
    }
}

impl<T: DecoderStreamKind> Drop for Inner<T> {
    /// `~DecoderStream()`: fails a pending read with `kAborted`, and posts the
    /// init and reset callbacks. It runs when the last handle is dropped.
    fn drop(&mut self) {
        let task_runner = self.task_runner.clone();
        if let Some(init_cb) = self.init_cb.take() {
            task_runner.post(move || init_cb(false));
        }
        if let Some(read_cb) = self.read_cb.take() {
            let posted = post_read(&task_runner, read_cb);
            posted(Err(DecoderStatus::from_code(DecoderStatusCodes::Aborted)));
        }
        if let Some(reset_cb) = self.reset_cb.take() {
            task_runner.post(reset_cb);
        }
        // The weak pointers of the callbacks stop upgrading once the state is
        // dropped, which invalidates them.
    }
}

/// `Reset(closure)`, on the shared state. The C++ `Reset()` is this function.
fn reset_impl<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, closure: Box<dyn FnOnce()>) {
    {
        debug_assert_ne!(this.borrow().state, State::Uninitialized);
        debug_assert!(this.borrow().reset_cb.is_none());

        this.borrow_mut().reset_cb = Some(closure);

        let read = {
            let mut s = this.borrow_mut();
            s.read_cb.take().map(|cb| post_read(&s.task_runner, cb))
        };
        if let Some(read) = read {
            this.borrow_mut().read_cb = Some(read);
            satisfy_read(
                this,
                Err(DecoderStatus::from_code(DecoderStatusCodes::Aborted)),
            );
        }

        clear_outputs(this);
        let (stream, traits) = {
            let s = this.borrow();
            (s.stream.clone(), s.traits.clone())
        };
        if let Some(stream) = stream {
            let mut demuxer = stream.borrow_mut();
            let mut stream_ref = StreamRef(&mut *demuxer);
            traits.borrow_mut().on_stream_reset(&mut stream_ref);
        }

        let (state, pending_read, dds) = {
            let s = this.borrow();
            (
                s.state,
                s.pending_demuxer_read,
                s.decrypting_demuxer_stream.clone(),
            )
        };

        // It is possible to have received a DECODE_ERROR and entered kStateError
        // right before a Reset(). If a demuxer read is pending, OnBufferReady()
        // runs the reset callback.
        if state == State::Error && !pending_read {
            let cb = this.borrow_mut().reset_cb.take();
            if let Some(cb) = cb {
                let task_runner = this.borrow().task_runner.clone();
                task_runner.post(cb);
            }
            return;
        }

        // During decoder reinitialization, the decoder is not reset.
        if state == State::ReinitializingDecoder {
            return;
        }

        // The decrypting demuxer stream fires all its read requests when it
        // resets. The reset callback runs in ResetDecoder().
        if let Some(dds) = dds {
            let weak = Rc::downgrade(this);
            let closure: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    reset_decoder(&this);
                }
            });
            dds.borrow_mut().reset(closure);
            return;
        }

        // During a pending demuxer read, and without a DecryptingDemuxerStream,
        // the decoder is reset after the read returns (in OnBuffersReady()).
        if pending_read {
            return;
        }

        reset_decoder(this);
    }
}

fn satisfy_read<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, result: ReadResult<T::Output>) {
    let cb = this.borrow_mut().read_cb.take();
    debug_assert!(cb.is_some());
    if let Some(cb) = cb {
        cb(result);
    }
}

/// `BeginDecoderSelection()`.
fn begin_decoder_selection<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) {
    let (selector, fallback_epoch) = {
        let s = this.borrow();
        (s.selector.clone(), s.fallback_epoch)
    };
    let select_cb = select_decoder_cb(this);
    let output_cb = output_cb(this, fallback_epoch);
    selector
        .borrow_mut()
        .begin_decoder_selection(select_cb, output_cb);
}

/// `ResumeDecoderSelection(reinit_cause)`.
fn resume_decoder_selection<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    reinit_cause: DecoderStatus,
) {
    let (selector, fallback_epoch) = {
        let s = this.borrow();
        (s.selector.clone(), s.fallback_epoch)
    };
    let select_cb = select_decoder_cb(this);
    let output_cb = output_cb(this, fallback_epoch);
    selector
        .borrow_mut()
        .resume_decoder_selection(select_cb, output_cb, reinit_cause);
}

/// The `OnDecoderSelected` callback, bound to the stream's `WeakPtr`.
fn select_decoder_cb<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
) -> SelectDecoderCb<T::Decoder> {
    let weak = Rc::downgrade(this);
    Box::new(move |decoder_or_error, dds| {
        if let Some(this) = weak.upgrade() {
            on_decoder_selected(&this, decoder_or_error, dds);
        }
    })
}

/// The `OnDecodeOutputReady` callback, bound to the fallback `WeakPtr`.
fn output_cb<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, epoch: u64) -> T::OutputCb {
    let weak = Rc::downgrade(this);
    T::output_cb(Rc::new(move |output| {
        let Some(this) = weak.upgrade() else {
            return;
        };
        if this.borrow().fallback_epoch != epoch {
            return;
        }
        on_decode_output_ready(&this, output);
    }))
}

/// `DecoderStream::OnDecoderSelected`.
fn on_decoder_selected<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    decoder_or_error: DecoderOrError<T::Decoder>,
    decrypting_demuxer_stream: Option<Rc<RefCell<DecryptingDemuxerStream>>>,
) {
    let (state, traits, media_log, selector) = {
        let s = this.borrow();
        (
            s.state,
            s.traits.clone(),
            s.media_log.clone_log(),
            s.selector.clone(),
        )
    };
    debug_assert!(
        state == State::Initializing || state == State::ReinitializingDecoder,
        "{state:?}"
    );

    let is_decrypting_demuxer_stream_selected = decrypting_demuxer_stream.is_some();

    if let Some(dds) = decrypting_demuxer_stream {
        // Override the stream with the decrypted stream of the
        // DecryptingDemuxerStream, and clear the CDM context, since a stream
        // that is not encrypted has no CDM during reinitialization.
        let shared: SharedDemuxerStream = dds.clone();
        let mut s = this.borrow_mut();
        s.decrypting_demuxer_stream = Some(dds);
        s.stream = Some(shared);
        s.cdm_context = None;
    }

    let decoder_for_observer = decoder_or_error.as_ref().ok().cloned();
    let observer = this.borrow().decoder_change_observer_cb.clone();
    if let Some(observer) = observer {
        observer(decoder_for_observer);
    }

    // Known issue crbug.com/603713: config changes on decoder reinitialization
    // are not supported.
    let received_config_change = this.borrow().received_config_change_during_reinit;
    if received_config_change {
        complete_decoder_reinitialization(
            this,
            DecoderStatus::from_code(DecoderStatusCodes::Interrupted),
        );
        return;
    }

    // Attempt to decode buffers from previous decoders that have never output
    // a frame.
    {
        let mut s = this.borrow_mut();
        s.fallback_buffers = s.pending_buffers.clone();
    }

    let decoder = match decoder_or_error {
        Ok(decoder) => decoder,
        Err(status) => {
            if state == State::Initializing {
                let init_cb = {
                    let mut s = this.borrow_mut();
                    s.state = State::Uninitialized;
                    s.init_cb.take()
                };
                media_base_s6::media_log!(
                    Error,
                    &media_log,
                    "{} decoder initialization failed with {:?}",
                    T::type_name(),
                    status
                );
                if let Some(init_cb) = init_cb {
                    init_cb(false);
                }
                // The decoder is not lost: the selector keeps it for the case
                // that no other decoder initializes.
            } else {
                complete_decoder_reinitialization(this, status);
            }
            return;
        }
    };

    let is_platform = T::is_platform_decoder(&decoder.borrow());
    let max_requests = T::max_decode_requests(&decoder.borrow());
    let is_dds = {
        let mut s = this.borrow_mut();
        s.decoder = Some(decoder.clone());
        s.decoder_is_platform = is_platform;
        s.decoder_max_decode_requests = max_requests;
        s.decrypting_demuxer_stream.is_some()
    };

    // Send the logs and the statistics, including the decoder name.
    traits.borrow().set_is_platform_decoder(is_platform);
    traits.borrow().set_is_decrypting_demuxer_stream(is_dds);
    let statistics_cb = this.borrow().statistics_cb.clone();
    traits.borrow().report_statistics(&statistics_cb, 0);

    T::set_decoder_properties(&media_log, &decoder.borrow(), is_dds);

    if is_decrypting_demuxer_stream_selected {
        media_base_s6::media_log!(
            Info,
            &media_log,
            "Selected DecryptingDemuxerStream for {} decryption",
            T::type_name()
        );
    }

    media_base_s6::media_log!(
        Info,
        &media_log,
        "Selected {} for {} decoding",
        T::decoder_name(&decoder.borrow()),
        T::type_name()
    );

    let _ = &selector;

    if state == State::ReinitializingDecoder {
        complete_decoder_reinitialization(this, DecoderStatus::from(ok_status()));
        return;
    }

    // Initialization succeeded.
    let stream = {
        let mut s = this.borrow_mut();
        s.state = State::Normal;
        s.stream.clone()
    };
    if let Some(stream) = stream {
        if T::needs_bitstream_conversion(&decoder.borrow()) {
            stream.borrow_mut().enable_bitstream_converter();
        }
    }
    let init_cb = this.borrow_mut().init_cb.take();
    if let Some(init_cb) = init_cb {
        init_cb(true);
    }
}

/// `Decode(buffer)`. The buffer is saved for a fallback decoder while the
/// decoder has not output a frame.
fn decode<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, buffer: Arc<DecoderBuffer>) {
    let mut buffer = Some(buffer);
    {
        let mut s = this.borrow_mut();
        // The buffer might be reused if the decoder fails right after
        // Initialize(), so it is kept until a frame is output.
        if !s.decoder_produced_a_frame {
            if let Some(b) = buffer.clone() {
                s.pending_buffers.push_back(b);
            }
        }
    }

    // A buffer can arrive from the demuxer right after the fallback decoder
    // finished initialization. Then it is appended to the fallback buffers.
    let fallback_pending = {
        let s = this.borrow();
        !s.fallback_buffers.is_empty() || s.fallback_buffers_being_decoded > 0
    };
    if fallback_pending {
        if let Some(b) = buffer.take() {
            this.borrow_mut().fallback_buffers.push_back(b);
        }

        // Decoders can have different maximum decode requests, so check that
        // another buffer can be decoded.
        if !can_decode_more(this) {
            return;
        }
    }

    let next = {
        let mut s = this.borrow_mut();
        match s.fallback_buffers.pop_front() {
            Some(b) => {
                s.fallback_buffers_being_decoded += 1;
                Some(b)
            }
            None => None,
        }
    };
    let next = next.or(buffer);
    if let Some(next) = next {
        decode_internal(this, next);
    }
}

/// `DecodeInternal(buffer)`.
fn decode_internal<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, buffer: Arc<DecoderBuffer>) {
    let decoder = {
        let s = this.borrow();
        debug_assert!(
            s.state == State::Normal || s.state == State::FlushingDecoder,
            "{:?}",
            s.state
        );
        debug_assert!(s.reset_cb.is_none());
        s.decoder.clone()
    };
    let Some(decoder) = decoder else {
        return;
    };

    let traits = this.borrow().traits.clone();
    traits.borrow_mut().on_decode(&buffer);

    let is_eos = buffer.end_of_stream();
    {
        let mut s = this.borrow_mut();
        if is_eos {
            s.decoding_eos = true;
        } else {
            let mut duration = buffer.duration();
            let last = s.last_buffer_timestamp;
            if duration == NO_TIMESTAMP
                && last != NO_TIMESTAMP
                && !buffer.timestamp().is_infinite()
                && buffer.timestamp() >= last
            {
                duration = buffer.timestamp() - last;
            }
            // Ignore negative durations, and durations so large that summing the
            // window would saturate the sum.
            if duration >= TimeDelta::ZERO
                && duration
                    <= TimeDelta::from_micros(
                        INFINITE_DURATION.in_micros() / DURATION_TRACKER_WINDOW as i64,
                    )
            {
                s.duration_tracker.add_sample(duration);
            }
            if !buffer.timestamp().is_infinite() {
                s.last_buffer_timestamp = buffer.timestamp();
            }
        }
        s.pending_decode_requests += 1;
    }

    let decoding_eos = this.borrow().decoding_eos;
    let buffer_size = if is_eos {
        0
    } else {
        i32::try_from(buffer.size()).unwrap_or(i32::MAX)
    };
    let weak = Rc::downgrade(this);
    let epoch = this.borrow().fallback_epoch;
    let decode_cb: DecodeDoneCb = Box::new(move |status| {
        let Some(this) = weak.upgrade() else {
            return;
        };
        if this.borrow().fallback_epoch != epoch {
            return;
        }
        on_decode_done(&this, buffer_size, decoding_eos, status);
    });
    T::decode(&mut decoder.borrow_mut(), buffer, decode_cb);
}

/// `OnDecodeDone(buffer_size, end_of_stream, status)`.
fn on_decode_done<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    buffer_size: i32,
    end_of_stream: bool,
    status: DecoderStatus,
) {
    let (state, selector, traits, statistics_cb) = {
        let mut s = this.borrow_mut();
        debug_assert!(
            matches!(
                s.state,
                State::Normal | State::FlushingDecoder | State::Error
            ),
            "{:?}",
            s.state
        );
        debug_assert!(s.pending_decode_requests > 0);
        s.pending_decode_requests -= 1;
        (
            s.state,
            s.selector.clone(),
            s.traits.clone(),
            s.statistics_cb.clone(),
        )
    };

    if end_of_stream {
        {
            let mut s = this.borrow_mut();
            debug_assert_eq!(s.pending_decode_requests, 0);
            s.decoding_eos = false;
        }
        if status.is_ok()
            || status.code() == Some(DecoderStatusCodes::ElidedEndOfStreamForConfigChange)
        {
            // Even if no frames were decoded, completing a flush counts as
            // selecting a decoder. This allows back-to-back config changes to
            // select from all decoders.
            selector.borrow_mut().finalize_decoder_selection();
        }
    }

    if state == State::Error {
        debug_assert!(this.borrow().read_cb.is_none());
        return;
    }

    // Drop the result if Reset() was called during decoding. The resetting
    // process is handled when the decoder is reset.
    if this.borrow().reset_cb.is_some() {
        return;
    }

    let code = status.code();
    if code == Some(DecoderStatusCodes::Aborted) {
        // The decoder can abort during Reset() or during destruction.
        return;
    }

    if code == Some(DecoderStatusCodes::Ok) {
        // Any successful decode counts.
        if buffer_size > 0 {
            traits
                .borrow()
                .report_statistics(&statistics_cb, buffer_size);
        }

        {
            let mut s = this.borrow_mut();
            if s.fallback_buffers_being_decoded > 0 {
                s.fallback_buffers_being_decoded -= 1;
            }
        }

        if state == State::Normal {
            if end_of_stream {
                this.borrow_mut().state = State::EndOfStream;
                let (empty, has_read) = {
                    let s = this.borrow();
                    (
                        s.ready_outputs.is_empty() && s.unprepared_outputs.is_empty(),
                        s.read_cb.is_some(),
                    )
                };
                if empty && has_read {
                    if let Some(eos) = T::create_eos_output() {
                        satisfy_read(this, Ok(eos));
                    } else {
                        satisfy_read(
                            this,
                            Err(DecoderStatus::from_code(
                                DecoderStatusCodes::FailedToGetVideoFrame,
                            )),
                        );
                    }
                }
                return;
            }

            if can_decode_more(this) {
                read_from_demuxer_stream(this);
            }
            return;
        }

        let flushed = {
            let s = this.borrow();
            s.state == State::FlushingDecoder && s.pending_decode_requests == 0
        };
        if flushed {
            reinitialize_decoder(this);
        }
        return;
    }

    if code == Some(DecoderStatusCodes::ElidedEndOfStreamForConfigChange) {
        debug_assert!(end_of_stream);
        this.borrow_mut().state = State::Normal;
        if can_decode_more(this) {
            read_from_demuxer_stream(this);
        }
        return;
    }

    // Any other status is a decode error.
    let (produced, fallback_enabled, fallback_cb) = {
        let s = this.borrow();
        (
            s.decoder_produced_a_frame,
            s.features.is_enabled(&FALLBACK_AFTER_DECODE_ERROR),
            s.fallback_cb.clone(),
        )
    };
    if !produced && fallback_enabled {
        let (media_log, fallback_epoch) = {
            let s = this.borrow();
            (s.media_log.clone_log(), s.fallback_epoch)
        };
        media_base_s6::media_log!(
            Warning,
            &media_log,
            "{} decoder fallback after initial decode error.",
            T::type_name()
        );

        // Prevent all pending decode requests and their outputs from calling
        // back.
        {
            let mut s = this.borrow_mut();
            s.fallback_epoch = fallback_epoch + 1;
            s.pending_decode_requests = 0;
            s.decoding_eos = false;
            s.state = State::ReinitializingDecoder;
        }
        if let Some(fallback_cb) = fallback_cb {
            let fallback_status = PipelineStatus::from_code_with_cause(
                PipelineStatusCodes::PipelineErrorDecode,
                status.clone(),
            );
            fallback_cb(fallback_status);
        }
        resume_decoder_selection(this, status);
    } else {
        let media_log = this.borrow().media_log.clone_log();
        media_base_s6::media_log!(Error, &media_log, "{} decode error!", T::type_name());

        let read_pending = {
            let mut s = this.borrow_mut();
            s.state = State::Error;
            s.read_cb.is_some()
        };
        clear_outputs(this);
        if read_pending {
            satisfy_read(this, Err(status));
        }
    }
}

/// `OnDecodeOutputReady(output)`.
fn on_decode_output_ready<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    mut output: T::Output,
) {
    let (state, reset_pending, traits) = {
        let s = this.borrow();
        (s.state, s.reset_cb.is_some(), s.traits.clone())
    };
    debug_assert!(
        matches!(state, State::Normal | State::FlushingDecoder | State::Error),
        "{state:?}"
    );

    if state == State::Error {
        debug_assert!(this.borrow().read_cb.is_none());
        return;
    }

    // Drop the result if Reset() was called during decoding.
    if reset_pending {
        return;
    }

    // The decoder output a frame, so the buffers for a fallback decoder are no
    // longer needed. The fallback buffers, if any, are still read first.
    let finalize = {
        let mut s = this.borrow_mut();
        if !s.decoder_produced_a_frame {
            s.decoder_produced_a_frame = true;
            s.pending_buffers.clear();
            true
        } else {
            false
        }
    };
    if finalize {
        this.borrow()
            .selector
            .borrow_mut()
            .finalize_decoder_selection();
    }

    // Drop the frame if the traits say so; then decode another frame.
    if traits.borrow_mut().on_decode_done(&mut output) == PostDecodeAction::Drop {
        return;
    }

    let (prepare_cb, skip_until, average) = {
        let s = this.borrow();
        (
            s.prepare_cb.clone(),
            s.skip_prepare_until_timestamp,
            s.duration_tracker.mean(),
        )
    };
    if prepare_cb.is_some() && T::output_timestamp(&output) + average >= skip_until {
        this.borrow_mut().unprepared_outputs.push_back(output);
        maybe_prepare_another_output(this);
        return;
    }

    traits.borrow().on_output_ready(&mut output);

    let read_pending = this.borrow().read_cb.is_some();
    if read_pending {
        // If the ready outputs were not empty, the read would have been
        // satisfied by Read().
        debug_assert!(this.borrow().ready_outputs.is_empty());
        satisfy_read(this, Ok(output));
        return;
    }

    // Store the decoded output.
    this.borrow_mut().ready_outputs.push_back(output);
}

/// `ReadFromDemuxerStream()`.
fn read_from_demuxer_stream<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) {
    debug_assert_eq!(this.borrow().state, State::Normal);
    debug_assert!(can_decode_more(this));
    debug_assert!(this.borrow().reset_cb.is_none());

    let fallback = this.borrow_mut().fallback_buffers.pop_front();
    if let Some(buffer) = fallback {
        this.borrow_mut().fallback_buffers_being_decoded += 1;
        // Decode the buffer without appending it to the pending buffers again.
        decode_internal(this, buffer);
        return;
    }

    // A read may already be pending. Ignore this call.
    if this.borrow().pending_demuxer_read {
        return;
    }

    // The decoder queries borrow `this`, so they run before the mutable borrow.
    let platform = is_platform_decoder(this);
    let max_requests = max_decode_requests(this);
    let (stream, count) = {
        let mut s = this.borrow_mut();
        s.pending_demuxer_read = true;
        let stream = s.stream.clone();
        let mut count: u32 = 1;
        // Batching is not used with a software video decoder.
        if platform && s.features.is_enabled(&VIDEO_DECODE_BATCHING) {
            let requests = max_requests - s.pending_decode_requests;
            count = u32::try_from(requests).unwrap_or(0);
        }
        (stream, count)
    };
    let Some(stream) = stream else {
        return;
    };
    // Demuxer streams run `read_cb` from a posted task, never inside `read`.
    let weak = Rc::downgrade(this);
    stream.borrow_mut().read(
        count,
        Box::new(move |status, buffers| {
            if let Some(this) = weak.upgrade() {
                on_buffers_ready(&this, status, buffers);
            }
        }),
    );
}

/// Converts the buffers of the demuxer to the decoder's type. `None` when a
/// buffer is still shared.
fn into_arc_buffers(buffers: Vec<Rc<DecoderBuffer>>) -> Option<Vec<Arc<DecoderBuffer>>> {
    let mut out = Vec::with_capacity(buffers.len());
    for buffer in buffers {
        let buffer = Rc::try_unwrap(buffer).ok()?;
        out.push(Arc::new(buffer));
    }
    Some(out)
}

/// `OnBuffersReady(status, buffers)`.
fn on_buffers_ready<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    status: DemuxerStreamStatus,
    buffers: Vec<Rc<DecoderBuffer>>,
) {
    if status == DemuxerStreamStatus::Ok && buffers.is_empty() {
        let media_log = this.borrow().media_log.clone_log();
        media_base_s6::media_log!(Error, &media_log, "Empty buffer received.");
        this.borrow_mut().pending_demuxer_read = false;
        return;
    }

    debug_assert!(this.borrow().pending_demuxer_read);
    {
        let s = this.borrow();
        if !s.decoder_produced_a_frame {
            debug_assert!(matches!(
                s.state,
                State::Error | State::ReinitializingDecoder | State::Normal
            ));
        }
    }
    this.borrow_mut().pending_demuxer_read = false;

    // Shared buffers cannot be converted for the decoder. They are reported as
    // an error below.
    let (buffers, status) = if status == DemuxerStreamStatus::Ok {
        match into_arc_buffers(buffers) {
            Some(buffers) => (buffers, status),
            None => (Vec::new(), DemuxerStreamStatus::Error),
        }
    } else {
        (Vec::new(), status)
    };

    // If parallel decode requests are supported, several reads may be in
    // flight. The buffers can arrive while the decoder reinitializes after a
    // fallback on the first decode error.
    let (state, produced) = {
        let s = this.borrow();
        (s.state, s.decoder_produced_a_frame)
    };
    if state == State::ReinitializingDecoder && !produced {
        match status {
            DemuxerStreamStatus::Ok => {
                // Save the valid buffers for the new decoder. They are copied
                // to the fallback buffers in on_decoder_selected().
                this.borrow_mut().pending_buffers.extend(buffers);
            }
            DemuxerStreamStatus::ConfigChanged => {
                // Known issue crbug.com/603713: the config should be saved and played
                // back to the new decoder.
                let mut s = this.borrow_mut();
                s.received_config_change_during_reinit = true;
                s.pending_buffers.clear();
            }
            DemuxerStreamStatus::Aborted | DemuxerStreamStatus::Error => {
                // Reads from the demuxer stream again in on_decoder_selected().
                this.borrow_mut().pending_buffers.clear();
            }
        }
        return;
    }

    if status == DemuxerStreamStatus::Error {
        let media_log = this.borrow().media_log.clone_log();
        media_base_s6::media_log!(
            Error,
            &media_log,
            "{} demuxer stream read error!",
            T::type_name()
        );
        let read_pending = {
            let mut s = this.borrow_mut();
            s.state = State::Error;
            s.pending_buffers.clear();
            s.read_cb.is_some()
        };
        clear_outputs(this);
        if read_pending {
            satisfy_read(
                this,
                Err(DecoderStatus::from_code(
                    DecoderStatusCodes::DecoderStreamDemuxerError,
                )),
            );
        }
    }

    // Decoding has stopped.
    if this.borrow().state == State::Error {
        debug_assert!(this.borrow().read_cb.is_none());

        let reset = this.borrow_mut().reset_cb.take();
        if let Some(reset) = reset {
            // With a DecryptingDemuxerStream, its reset continues the resetting
            // process in its own callback.
            let dds = this.borrow().decrypting_demuxer_stream.is_some();
            if !dds {
                reset_again(this, reset);
            } else {
                this.borrow_mut().reset_cb = Some(reset);
            }
        }
        return;
    }

    this.borrow_mut().state = State::Normal;

    if status == DemuxerStreamStatus::ConfigChanged {
        let stream = this.borrow().stream.clone();
        if let Some(stream) = &stream {
            // The query is made in every build, so that a debug build does not
            // run a different sequence of calls on the stream.
            let supports = stream.borrow_mut().supports_config_changes();
            debug_assert!(supports);
        }

        // The pending buffers might not match the new config. Clearing them
        // keeps the state consistent, at the cost of dropping some frames.
        this.borrow_mut().pending_buffers.clear();

        let traits = this.borrow().traits.clone();
        let config = match &stream {
            Some(stream) => {
                let mut demuxer = stream.borrow_mut();
                let mut stream_ref = StreamRef(&mut *demuxer);
                traits.borrow().decoder_config(&mut stream_ref)
            }
            None => return,
        };

        let media_log = this.borrow().media_log.clone_log();
        media_base_s6::media_log!(
            Info,
            &media_log,
            "{} decoder config changed midstream",
            T::type_name()
        );

        let observer = this.borrow().config_change_observer_cb.clone();
        if let Some(observer) = observer {
            observer(&config);
        }

        this.borrow_mut().state = State::FlushingDecoder;
        let reset = this.borrow_mut().reset_cb.take();
        if let Some(reset) = reset {
            // With a DecryptingDemuxerStream, its reset continues the resetting
            // process in its own callback. Reinitialization follows the reset.
            let dds = this.borrow().decrypting_demuxer_stream.is_some();
            if !dds {
                reset_again(this, reset);
            } else {
                this.borrow_mut().reset_cb = Some(reset);
            }
        } else {
            // Flush the decoder with an EOS buffer that carries the new config.
            let eos = Arc::new(T::eos_buffer(&config));
            decode_internal(this, eos);
        }
        return;
    }

    let reset = this.borrow_mut().reset_cb.take();
    if let Some(reset) = reset {
        // With a DecryptingDemuxerStream, its reset continues the resetting
        // process in its own callback.
        let dds = this.borrow().decrypting_demuxer_stream.is_some();
        if !dds {
            reset_again(this, reset);
        } else {
            this.borrow_mut().reset_cb = Some(reset);
        }
        return;
    }

    if status == DemuxerStreamStatus::Aborted {
        let read_pending = this.borrow().read_cb.is_some();
        if read_pending {
            satisfy_read(
                this,
                Err(DecoderStatus::from_code(DecoderStatusCodes::Aborted)),
            );
        }
        return;
    }

    debug_assert_eq!(status, DemuxerStreamStatus::Ok);

    // Report the encryption type of the stream once, on the first buffer of the
    // first config.
    let report = {
        let mut s = this.borrow_mut();
        let report = !s.encryption_type_reported;
        s.encryption_type_reported = true;
        report
    };
    if report {
        if let Some(first) = buffers.first() {
            report_encryption_type(this, first);
        }
    }

    for buffer in buffers {
        decode(this, buffer);
    }

    // Read more data if the decoder supports several parallel decode requests.
    if can_decode_more(this) {
        read_from_demuxer_stream(this);
    }
}

/// `Reset(std::move(reset_cb_))` from the demuxer read path. The reset callback
/// is taken back and the reset runs again.
fn reset_again<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, reset: Box<dyn FnOnce()>) {
    reset_impl(this, reset);
}

/// `ReinitializeDecoder()`.
fn reinitialize_decoder<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) {
    debug_assert_eq!(this.borrow().state, State::FlushingDecoder);
    debug_assert_eq!(this.borrow().pending_decode_requests, 0);

    this.borrow_mut().state = State::ReinitializingDecoder;

    // Clear the remaining decoders in the selector. The selection then creates
    // a whole new decoder list.
    let (selector, decoder) = {
        let mut s = this.borrow_mut();
        (s.selector.clone(), s.decoder.take())
    };
    selector.borrow_mut().finalize_decoder_selection();

    // The existing decoder gets the first chance to handle configuration
    // changes. Some decoders depend on that.
    if let Some(decoder) = decoder {
        selector.borrow_mut().prepend_decoder(decoder);
    }

    begin_decoder_selection(this);
}

/// `CompleteDecoderReinitialization(status)`.
fn complete_decoder_reinitialization<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    status: DecoderStatus,
) {
    debug_assert_eq!(this.borrow().state, State::ReinitializingDecoder);

    let ok = status.is_ok();
    let (reset_cb, has_read, media_log) = {
        let mut s = this.borrow_mut();
        s.state = if ok { State::Normal } else { State::Error };
        (
            s.reset_cb.is_some(),
            s.read_cb.is_some(),
            s.media_log.clone_log(),
        )
    };

    // With a pending read and no pending reset, the error goes to the read.
    // Otherwise it goes to the MediaLog.
    if !ok && (reset_cb || !has_read) {
        media_base_s6::media_log!(
            Error,
            &media_log,
            "{} decoder reinitialization failed",
            T::type_name()
        );
    }

    let reset = this.borrow_mut().reset_cb.take();
    if let Some(reset) = reset {
        reset();
        return;
    }

    if !has_read {
        return;
    }

    if !ok {
        satisfy_read(this, Err(status));
        return;
    }

    // Re-enable the fallback to software after reinitialization. This is the
    // last place where that state is cleared.
    this.borrow_mut().decoder_produced_a_frame = false;

    // There may still be too many outputs for another demuxer read. The read is
    // started later, when enough outputs have been taken.
    if can_decode_more(this) {
        read_from_demuxer_stream(this);
    }
}

/// `ResetDecoder()`.
fn reset_decoder<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) {
    let (decoder, weak, epoch) = {
        let s = this.borrow();
        debug_assert!(matches!(
            s.state,
            State::Normal | State::FlushingDecoder | State::Error | State::EndOfStream
        ));
        debug_assert!(s.reset_cb.is_some());
        (s.decoder.clone(), Rc::downgrade(this), s.fallback_epoch)
    };
    let _ = epoch;
    let Some(decoder) = decoder else {
        return;
    };
    let closure: Box<dyn FnOnce()> = Box::new(move || {
        if let Some(this) = weak.upgrade() {
            on_decoder_reset(&this);
        }
    });
    T::reset(&mut decoder.borrow_mut(), closure);
}

/// `OnDecoderReset()`.
fn on_decoder_reset<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) {
    {
        let mut s = this.borrow_mut();
        debug_assert!(matches!(
            s.state,
            State::Normal | State::FlushingDecoder | State::Error | State::EndOfStream
        ));
        debug_assert!(s.read_cb.is_none());
        debug_assert!(s.reset_cb.is_some());

        // Read directly from the demuxer after a reset.
        s.fallback_buffers.clear();
        s.pending_buffers.clear();
        s.fallback_buffers_being_decoded = 0;
        s.last_buffer_timestamp = NO_TIMESTAMP;
    }

    if this.borrow().state != State::FlushingDecoder {
        this.borrow_mut().state = State::Normal;
        // A pending read, on failure, could have fired the reset callback.
        let reset = this.borrow_mut().reset_cb.take();
        if let Some(reset) = reset {
            reset();
        }
        return;
    }

    // The resetting process continues in reinitialization.
    reinitialize_decoder(this);
}

/// `ClearOutputs()`.
fn clear_outputs<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) {
    let preparing = this.borrow().preparing_output;
    if preparing {
        complete_prepare(this, None);
    }
    let mut s = this.borrow_mut();
    s.ready_outputs.clear();
    s.unprepared_outputs.clear();
    s.prepare_epoch += 1;
}

/// `MaybePrepareAnotherOutput()`.
fn maybe_prepare_another_output<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) {
    let (prepare_cb, output, ready_len, max_ready, prepare_epoch) = {
        let s = this.borrow();
        debug_assert!(matches!(
            s.state,
            State::Normal
                | State::FlushingDecoder
                | State::EndOfStream
                | State::ReinitializingDecoder
        ));
        // Nothing to prepare, or a prepare is under way.
        if s.prepare_cb.is_none() || s.unprepared_outputs.is_empty() || s.preparing_output {
            return;
        }
        (
            s.prepare_cb.clone(),
            s.unprepared_outputs.front().cloned(),
            s.ready_outputs.len(),
            max_ready_outputs(this, &s),
            s.prepare_epoch,
        )
    };
    let (Some(prepare_cb), Some(output)) = (prepare_cb, output) else {
        return;
    };
    // Too many ready outputs.
    if ready_len >= usize::try_from(max_ready).unwrap_or(0) {
        return;
    }

    this.borrow_mut().preparing_output = true;
    let weak = Rc::downgrade(this);
    let ready_cb: OutputReadyCb<T::Output> = Box::new(move |output| {
        let Some(this) = weak.upgrade() else {
            return;
        };
        if this.borrow().prepare_epoch != prepare_epoch {
            return;
        }
        on_prepared_output_ready(&this, output);
    });
    prepare_cb(output, ready_cb);
}

/// `OnPreparedOutputReady(output)`.
fn on_prepared_output_ready<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    mut output: T::Output,
) {
    {
        let s = this.borrow();
        debug_assert!(matches!(
            s.state,
            State::Normal
                | State::FlushingDecoder
                | State::EndOfStream
                | State::ReinitializingDecoder
        ));
        debug_assert!(s.reset_cb.is_none());
        debug_assert!(!s.unprepared_outputs.is_empty());
        debug_assert!(s.preparing_output);
    }

    let traits = this.borrow().traits.clone();
    traits.borrow().on_output_ready(&mut output);
    let output_ts = T::output_timestamp(&output);
    complete_prepare(this, Some(output_ts));
    this.borrow_mut().unprepared_outputs.pop_front();

    let read_pending = this.borrow().read_cb.is_some();
    if !read_pending {
        this.borrow_mut().ready_outputs.push_back(output);
    } else {
        satisfy_read(this, Ok(output));
    }

    maybe_prepare_another_output(this);

    // The decoding may have been stalled by unprepared outputs. Queue another
    // decode here if one has been returned.
    let (normal, can_more) = {
        let s = this.borrow();
        (s.state == State::Normal, can_decode_more(this))
    };
    if normal && can_more {
        read_from_demuxer_stream(this);
    }
}

/// `CompletePrepare(output)`. The output is only used for the trace.
fn complete_prepare<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, output: Option<TimeDelta>) {
    let _ = output;
    let mut s = this.borrow_mut();
    debug_assert!(s.preparing_output);
    s.preparing_output = false;
}

/// `ReportEncryptionType(buffer)`.
fn report_encryption_type<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    buffer: &Arc<DecoderBuffer>,
) {
    let (dds, stream, traits, media_log, statistics_cb) = {
        let s = this.borrow();
        (
            s.decrypting_demuxer_stream.clone(),
            s.stream.clone(),
            s.traits.clone(),
            s.media_log.clone_log(),
            s.statistics_cb.clone(),
        )
    };

    let mut encryption_type = EncryptionType::Clear;
    if let Some(dds) = dds {
        encryption_type = if dds.borrow().has_clear_lead() {
            EncryptionType::EncryptedWithClearLead
        } else {
            EncryptionType::Encrypted
        };
    } else if let Some(stream) = stream {
        let config = {
            let mut demuxer = stream.borrow_mut();
            let mut stream_ref = StreamRef(&mut *demuxer);
            traits.borrow().decoder_config(&mut stream_ref)
        };
        if T::is_encrypted(&config) {
            // Treat EOS as a clear buffer, which is rare.
            let is_buffer_encrypted = !buffer.end_of_stream() && buffer.decrypt_config().is_some();
            encryption_type = if is_buffer_encrypted {
                EncryptionType::Encrypted
            } else {
                EncryptionType::EncryptedWithClearLead
            };
        }
    }

    if encryption_type == EncryptionType::EncryptedWithClearLead {
        media_base_s6::media_log!(
            Info,
            &media_log,
            "{} stream is encrypted with clear lead",
            T::type_name()
        );
    }

    traits.borrow().set_encryption_type(encryption_type);
    traits.borrow().report_statistics(&statistics_cb, 0);
}

/// `CanDecodeMore()`.
fn can_decode_more<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) -> bool {
    let s = this.borrow();
    let buffers_left = !(s.fallback_buffers.is_empty() && s.decoding_eos);
    // Limit the total number of outputs stored and being decoded. It only makes
    // sense to saturate the decoder when the output queues are empty.
    let num_decodes = s.ready_outputs.len() as i64
        + s.unprepared_outputs.len() as i64
        + i64::from(s.pending_decode_requests);
    buffers_left && num_decodes < i64::from(max_decode_requests_locked(this, &s))
}

/// `GetMaxDecodeRequests()`. During reinitialization the decoder is owned by
/// the selector, so no decode request is allowed.
fn max_decode_requests<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) -> i32 {
    let s = this.borrow();
    max_decode_requests_locked(this, &s)
}

fn max_decode_requests_locked<T: DecoderStreamKind>(
    this: &Rc<RefCell<Inner<T>>>,
    s: &Inner<T>,
) -> i32 {
    let _ = this;
    if s.state == State::ReinitializingDecoder {
        return 0;
    }
    match &s.decoder {
        Some(decoder) => match decoder.try_borrow() {
            Ok(decoder) => T::max_decode_requests(&decoder),
            Err(_) => s.decoder_max_decode_requests,
        },
        None => 0,
    }
}

/// `IsPlatformDecoder()`. False during reinitialization, and while unknown.
fn is_platform_decoder<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) -> bool {
    let s = this.borrow();
    if s.state == State::ReinitializingDecoder {
        return false;
    }
    match &s.decoder {
        Some(decoder) => match decoder.try_borrow() {
            Ok(decoder) => T::is_platform_decoder(&decoder),
            Err(_) => s.decoder_is_platform,
        },
        None => false,
    }
}

/// `GetMaxReadyOutputs()`. Video uses the decoder's maximum decode requests,
/// and audio uses 1 as the C++ specialization does.
fn max_ready_outputs<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>, s: &Inner<T>) -> i32 {
    let _ = this;
    if s.state == State::ReinitializingDecoder {
        return 1;
    }
    match &s.decoder {
        Some(decoder) => match decoder.try_borrow() {
            Ok(decoder) => T::max_decode_requests(&decoder),
            Err(_) => s.decoder_max_decode_requests,
        },
        None => 1,
    }
}

/// `CanReadWithoutStalling()`.
fn can_read_without_stalling<T: DecoderStreamKind>(this: &Rc<RefCell<Inner<T>>>) -> bool {
    if T::ALWAYS_CAN_READ {
        return true;
    }
    let s = this.borrow();
    if !s.ready_outputs.is_empty() || !s.unprepared_outputs.is_empty() {
        return true;
    }
    match &s.decoder {
        Some(decoder) => match decoder.try_borrow() {
            Ok(decoder) => T::can_read_without_stalling(&decoder),
            Err(_) => false,
        },
        None => false,
    }
}

impl<T: DecoderStreamKind> DecoderStream<T> {
    /// `CanDecodeMore()`, for the tests.
    pub fn can_decode_more_for_testing(&self) -> bool {
        can_decode_more(&self.inner)
    }
}

impl DecoderStreamKind for VideoDecoderStreamTraits {
    type Output = Rc<VideoFrame>;
    const ALWAYS_CAN_READ: bool = false;

    fn tracing_name() -> &'static str {
        "VideoDecoderStream"
    }

    fn type_name() -> &'static str {
        VideoDecoderStreamTraits::type_name()
    }

    fn create_eos_output() -> Option<Rc<VideoFrame>> {
        VideoDecoderStreamTraits::create_eos_output()
    }

    fn output_cb(f: Rc<dyn Fn(Rc<VideoFrame>)>) -> Self::OutputCb {
        f
    }

    fn output_timestamp(output: &Rc<VideoFrame>) -> TimeDelta {
        output.timestamp()
    }

    fn decode(decoder: &mut Self::Decoder, buffer: Arc<DecoderBuffer>, decode_cb: DecodeDoneCb) {
        VideoDecoder::decode(decoder, buffer, decode_cb);
    }

    fn reset(decoder: &mut Self::Decoder, closure: Box<dyn FnOnce()>) {
        VideoDecoder::reset(decoder, closure);
    }

    fn max_decode_requests(decoder: &Self::Decoder) -> i32 {
        VideoDecoder::get_max_decode_requests(decoder)
    }

    fn can_read_without_stalling(decoder: &Self::Decoder) -> bool {
        VideoDecoder::can_read_without_stalling(decoder)
    }

    fn is_platform_decoder(decoder: &Self::Decoder) -> bool {
        Decoder::is_platform_decoder(decoder)
    }

    fn needs_bitstream_conversion(decoder: &Self::Decoder) -> bool {
        VideoDecoder::needs_bitstream_conversion(decoder)
    }

    fn eos_buffer(config: &Self::Config) -> DecoderBuffer {
        DecoderBuffer::create_eos_buffer(Some(ConfigVariant::Video(Box::new(config.clone()))))
    }

    fn set_decoder_properties(media_log: &MediaLog, decoder: &Self::Decoder, is_dds: bool) {
        media_log
            .set_property::<VideoDecoderNameProperty>(&VideoDecoder::get_decoder_type(decoder));
        media_log
            .set_property::<IsPlatformVideoDecoderProperty>(&Decoder::is_platform_decoder(decoder));
        media_log.set_property::<IsVideoDecryptingDemuxerStreamProperty>(&is_dds);
    }

    fn set_is_platform_decoder(&self, is_platform_decoder: bool) {
        VideoDecoderStreamTraits::set_is_platform_decoder(self, is_platform_decoder);
    }

    fn set_is_decrypting_demuxer_stream(&self, is_dds: bool) {
        VideoDecoderStreamTraits::set_is_decrypting_demuxer_stream(self, is_dds);
    }

    fn set_encryption_type(&self, encryption_type: EncryptionType) {
        VideoDecoderStreamTraits::set_encryption_type(self, encryption_type);
    }

    fn report_statistics(&self, statistics_cb: &StatisticsCb, bytes_decoded: i32) {
        VideoDecoderStreamTraits::report_statistics(self, statistics_cb, bytes_decoded);
    }

    fn decoder_config(&self, stream: &mut StreamRef<'_>) -> Self::Config {
        VideoDecoderStreamTraits::get_decoder_config(self, stream)
    }

    fn on_stream_reset(&mut self, stream: &mut StreamRef<'_>) {
        VideoDecoderStreamTraits::on_stream_reset(self, stream);
    }

    fn on_decode(&mut self, buffer: &DecoderBuffer) {
        VideoDecoderStreamTraits::on_decode(self, buffer);
    }

    fn on_decode_done(&mut self, output: &mut Rc<VideoFrame>) -> PostDecodeAction {
        // The traits set the metadata of the frame, which needs a unique frame.
        match Rc::get_mut(output) {
            Some(frame) => VideoDecoderStreamTraits::on_decode_done(self, frame),
            None => PostDecodeAction::Deliver,
        }
    }

    fn on_output_ready(&self, output: &mut Rc<VideoFrame>) {
        if let Some(frame) = Rc::get_mut(output) {
            VideoDecoderStreamTraits::on_output_ready(self, frame);
        }
    }
}

impl DecoderStreamKind for AudioDecoderStreamTraits {
    type Output = Arc<AudioBuffer>;
    const ALWAYS_CAN_READ: bool = true;

    fn tracing_name() -> &'static str {
        "AudioDecoderStream"
    }

    fn type_name() -> &'static str {
        AudioDecoderStreamTraits::type_name()
    }

    fn create_eos_output() -> Option<Arc<AudioBuffer>> {
        Some(Arc::new(AudioDecoderStreamTraits::create_eos_output()))
    }

    fn output_cb(f: Rc<dyn Fn(Arc<AudioBuffer>)>) -> Self::OutputCb {
        f
    }

    fn output_timestamp(output: &Arc<AudioBuffer>) -> TimeDelta {
        output.timestamp()
    }

    fn decode(decoder: &mut Self::Decoder, buffer: Arc<DecoderBuffer>, decode_cb: DecodeDoneCb) {
        AudioDecoder::decode(decoder, buffer, decode_cb);
    }

    fn reset(decoder: &mut Self::Decoder, closure: Box<dyn FnOnce()>) {
        AudioDecoder::reset(decoder, closure);
    }

    /// Audio decodes one buffer at a time, as the C++ specialization does.
    fn max_decode_requests(_decoder: &Self::Decoder) -> i32 {
        1
    }

    fn can_read_without_stalling(_decoder: &Self::Decoder) -> bool {
        true
    }

    fn is_platform_decoder(decoder: &Self::Decoder) -> bool {
        Decoder::is_platform_decoder(decoder)
    }

    fn needs_bitstream_conversion(decoder: &Self::Decoder) -> bool {
        AudioDecoder::needs_bitstream_conversion(decoder)
    }

    fn eos_buffer(config: &Self::Config) -> DecoderBuffer {
        DecoderBuffer::create_eos_buffer(Some(ConfigVariant::Audio(config.clone())))
    }

    fn set_decoder_properties(media_log: &MediaLog, decoder: &Self::Decoder, is_dds: bool) {
        media_log
            .set_property::<AudioDecoderNameProperty>(&AudioDecoder::get_decoder_type(decoder));
        media_log
            .set_property::<IsPlatformAudioDecoderProperty>(&Decoder::is_platform_decoder(decoder));
        media_log.set_property::<IsAudioDecryptingDemuxerStreamProperty>(&is_dds);
    }

    fn set_is_platform_decoder(&self, is_platform_decoder: bool) {
        AudioDecoderStreamTraits::set_is_platform_decoder(self, is_platform_decoder);
    }

    fn set_is_decrypting_demuxer_stream(&self, is_dds: bool) {
        AudioDecoderStreamTraits::set_is_decrypting_demuxer_stream(self, is_dds);
    }

    fn set_encryption_type(&self, encryption_type: EncryptionType) {
        AudioDecoderStreamTraits::set_encryption_type(self, encryption_type);
    }

    fn report_statistics(&self, statistics_cb: &StatisticsCb, bytes_decoded: i32) {
        AudioDecoderStreamTraits::report_statistics(self, statistics_cb, bytes_decoded);
    }

    fn decoder_config(&self, stream: &mut StreamRef<'_>) -> Self::Config {
        AudioDecoderStreamTraits::get_decoder_config(self, stream)
    }

    fn on_stream_reset(&mut self, stream: &mut StreamRef<'_>) {
        AudioDecoderStreamTraits::on_stream_reset(self, stream);
    }

    fn on_decode(&mut self, buffer: &DecoderBuffer) {
        AudioDecoderStreamTraits::on_decode(self, buffer);
    }

    fn on_decode_done(&mut self, output: &mut Arc<AudioBuffer>) -> PostDecodeAction {
        AudioDecoderStreamTraits::on_decode_done(self, output)
    }

    fn on_output_ready(&self, output: &mut Arc<AudioBuffer>) {
        AudioDecoderStreamTraits::on_output_ready(self, output);
    }
}

/// `GetStatusString`: the status of a read, for the end of the `Read` trace event.
pub fn get_status_string<O>(result: &ReadResult<O>) -> &'static str {
    match result {
        Ok(_) => "okay",
        Err(status) if status.code() == Some(DecoderStatusCodes::Aborted) => "aborted",
        Err(_) => "decode_error",
    }
}

/// `GetDecodeTraceString<StreamType>()`.
pub fn get_decode_trace_string<T: DecoderStreamKind>() -> String {
    format!("{}::Decode", T::tracing_name())
}

/// `GetReadTraceString<StreamType>()`.
pub fn get_read_trace_string<T: DecoderStreamKind>() -> String {
    format!("{}::Read", T::tracing_name())
}

/// `GetDemuxerReadTraceString<StreamType>()`.
pub fn get_demuxer_read_trace_string<T: DecoderStreamKind>() -> String {
    format!("{}::ReadFromDemuxerStream", T::tracing_name())
}

/// `GetPrepareTraceString<StreamType>()`.
pub fn get_prepare_trace_string<T: DecoderStreamKind>() -> String {
    format!("{}::PrepareOutput", T::tracing_name())
}

/// `perfetto::NamedTrack`: a track name with the identity of one object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamedTrack {
    pub name: &'static str,
    pub id: usize,
}

/// `GetTracingTrack(stream)`: the track of one stream, named by its type.
pub fn get_tracing_track<T: DecoderStreamKind>(stream: &DecoderStream<T>) -> NamedTrack {
    NamedTrack {
        name: T::tracing_name(),
        id: Rc::as_ptr(&stream.inner) as usize,
    }
}
