// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder_status.h` and `decoder_status.cc`.
//!
//! `DecoderStatus` is a `TypedStatus` with the codes of [`DecoderStatusCodes`].
//! The codes are persisted to logs, so their numbers must not change.
//!
//! The C++ `ScopedDecodeTrace` is a perfetto trace helper. Here its trace calls
//! go to a [`DecodeTraceSink`], which the caller installs per thread with
//! [`set_decode_trace_sink`]. Without a sink nothing is traced, as in C++ when
//! the "media" category is off.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::time::TimeDelta;
use media_base_s4::status::{
    StatusCodeType, StatusCodes, StatusGroupType, TypedStatus, TypedStatusTraits,
};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::GfxToString;

/// `DecoderStatus::Codes`. The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DecoderStatusCodes {
    // Shared & general errors.
    Ok = 0,
    Failed = 1,
    /// The C++ code does not say why an abort is a code. It is kept as is.
    Aborted = 2,
    InvalidArgument = 3,
    Interrupted = 4,
    /// Lost mojo connection, e.g. the remote crashed or was torn down.
    Disconnected = 5,
    OutOfMemory = 6,

    // Reasons for failing to decode.
    NotInitialized = 100,
    MissingCdm = 101,
    FailedToGetVideoFrame = 102,
    PlatformDecodeFailure = 103,
    MalformedBitstream = 104,
    FailedToGetDecoderBuffer = 107,
    DecoderStreamInErrorState = 108,
    DecoderStreamDemuxerError = 110,
    KeyFrameRequired = 111,
    MissingTimestamp = 112,

    // Reasons for failing to initialize.
    UnsupportedProfile = 200,
    UnsupportedCodec = 201,
    UnsupportedConfig = 202,
    UnsupportedEncryptionMode = 203,
    CantChangeCodec = 204,
    FailedToCreateDecoder = 205,
    TooManyDecoders = 206,
    MediaFoundationNotAvailable = 207,

    /// Success, but the downstream recipient must act.
    ElidedEndOfStreamForConfigChange = 300,
}

impl DecoderStatusCodes {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ElidedEndOfStreamForConfigChange;

    /// All codes, in the order of the C++ enum.
    const ALL: [Self; 26] = [
        Self::Ok,
        Self::Failed,
        Self::Aborted,
        Self::InvalidArgument,
        Self::Interrupted,
        Self::Disconnected,
        Self::OutOfMemory,
        Self::NotInitialized,
        Self::MissingCdm,
        Self::FailedToGetVideoFrame,
        Self::PlatformDecodeFailure,
        Self::MalformedBitstream,
        Self::FailedToGetDecoderBuffer,
        Self::DecoderStreamInErrorState,
        Self::DecoderStreamDemuxerError,
        Self::KeyFrameRequired,
        Self::MissingTimestamp,
        Self::UnsupportedProfile,
        Self::UnsupportedCodec,
        Self::UnsupportedConfig,
        Self::UnsupportedEncryptionMode,
        Self::CantChangeCodec,
        Self::FailedToCreateDecoder,
        Self::TooManyDecoders,
        Self::MediaFoundationNotAvailable,
        Self::ElidedEndOfStreamForConfigChange,
    ];

    /// The C++ name of the code, as `DecoderStatus::Codes::kName`. The C++
    /// `STRINGIFY` macro in `GetDecodeStatusString` produces this text.
    pub fn stringify(self) -> &'static str {
        match self {
            Self::Ok => "DecoderStatus::Codes::kOk",
            Self::Failed => "DecoderStatus::Codes::kFailed",
            Self::Aborted => "DecoderStatus::Codes::kAborted",
            Self::InvalidArgument => "DecoderStatus::Codes::kInvalidArgument",
            Self::Interrupted => "DecoderStatus::Codes::kInterrupted",
            Self::Disconnected => "DecoderStatus::Codes::kDisconnected",
            Self::OutOfMemory => "DecoderStatus::Codes::kOutOfMemory",
            Self::NotInitialized => "DecoderStatus::Codes::kNotInitialized",
            Self::MissingCdm => "DecoderStatus::Codes::kMissingCDM",
            Self::FailedToGetVideoFrame => "DecoderStatus::Codes::kFailedToGetVideoFrame",
            Self::PlatformDecodeFailure => "DecoderStatus::Codes::kPlatformDecodeFailure",
            Self::MalformedBitstream => "DecoderStatus::Codes::kMalformedBitstream",
            Self::FailedToGetDecoderBuffer => "DecoderStatus::Codes::kFailedToGetDecoderBuffer",
            Self::DecoderStreamInErrorState => "DecoderStatus::Codes::kDecoderStreamInErrorState",
            Self::DecoderStreamDemuxerError => "DecoderStatus::Codes::kDecoderStreamDemuxerError",
            Self::KeyFrameRequired => "DecoderStatus::Codes::kKeyFrameRequired",
            Self::MissingTimestamp => "DecoderStatus::Codes::kMissingTimestamp",
            Self::UnsupportedProfile => "DecoderStatus::Codes::kUnsupportedProfile",
            Self::UnsupportedCodec => "DecoderStatus::Codes::kUnsupportedCodec",
            Self::UnsupportedConfig => "DecoderStatus::Codes::kUnsupportedConfig",
            Self::UnsupportedEncryptionMode => "DecoderStatus::Codes::kUnsupportedEncryptionMode",
            Self::CantChangeCodec => "DecoderStatus::Codes::kCantChangeCodec",
            Self::FailedToCreateDecoder => "DecoderStatus::Codes::kFailedToCreateDecoder",
            Self::TooManyDecoders => "DecoderStatus::Codes::kTooManyDecoders",
            Self::MediaFoundationNotAvailable => {
                "DecoderStatus::Codes::kMediaFoundationNotAvailable"
            }
            Self::ElidedEndOfStreamForConfigChange => {
                "DecoderStatus::Codes::kElidedEndOfStreamForConfigChange"
            }
        }
    }
}

impl StatusCodes for DecoderStatusCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|code| code.to_status_code() == value)
    }
}

/// `DecoderStatusTraits`. The group is `DecoderStatus`.
pub struct DecoderStatusTraits;

impl TypedStatusTraits for DecoderStatusTraits {
    type Codes = DecoderStatusCodes;

    fn group() -> StatusGroupType {
        "DecoderStatus"
    }

    fn ok_enum_value() -> Option<Self::Codes> {
        Some(DecoderStatusCodes::Ok)
    }
}

/// `DecoderStatus`: a `TypedStatus` with the codes of [`DecoderStatusTraits`].
pub type DecoderStatus = TypedStatus<DecoderStatusTraits>;

/// `operator<<(std::ostream&, const DecoderStatus&)`: the name of the code, as
/// `DecoderStatus::Codes::kName`. A status whose code is not in the enum gives
/// `DecoderStatus::Codes::<unknown>`.
pub fn decoder_status_to_string(status: &DecoderStatus) -> String {
    match status.code() {
        Some(code) => code.stringify().to_owned(),
        None => "DecoderStatus::Codes::<unknown>".to_owned(),
    }
}

/// The value of one trace argument. The C++ trace macros take a `bool`, an
/// `int64_t` or a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceArg<'a> {
    Bool(bool),
    Int(i64),
    Str(&'a str),
}

/// The track of an asynchronous decode trace: the C++ `perfetto::Track` made
/// from `base::trace_event::GetNextGlobalTraceId()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DecodeTraceTrack(u64);

impl DecodeTraceTrack {
    /// The trace id.
    pub fn id(self) -> u64 {
        self.0
    }
}

/// Receives the asynchronous events of [`ScopedDecodeTrace`]. The C++ code
/// writes them to perfetto in the "media" category. The caller provides the
/// implementation: a sink that writes to a trace, or one that records the events.
pub trait DecodeTraceSink {
    /// `TRACE_EVENT_BEGIN(category, name, track, args...)`.
    fn begin(
        &self,
        category: &str,
        name: &str,
        track: DecodeTraceTrack,
        args: &[(&str, TraceArg<'_>)],
    );

    /// `TRACE_EVENT_END(category, track, args...)`.
    fn end(&self, category: &str, track: DecodeTraceTrack, args: &[(&str, TraceArg<'_>)]);
}

/// The category of the decode traces, `"media"` in C++.
pub const DECODE_TRACE_CATEGORY: &str = "media";

thread_local! {
    static DECODE_TRACE_SINK: RefCell<Option<Rc<dyn DecodeTraceSink>>> = const { RefCell::new(None) };
}

/// The next trace id. It is process wide, as `GetNextGlobalTraceId` is.
static NEXT_GLOBAL_TRACE_ID: AtomicU64 = AtomicU64::new(1);

/// Installs the sink of the current thread, and returns the one that was there.
/// `None` turns the tracing off.
pub fn set_decode_trace_sink(
    sink: Option<Rc<dyn DecodeTraceSink>>,
) -> Option<Rc<dyn DecodeTraceSink>> {
    DECODE_TRACE_SINK.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), sink))
}

/// The sink of the current thread. The borrow ends before the sink runs, so a
/// sink may call back into the tracing.
fn current_decode_trace_sink() -> Option<Rc<dyn DecodeTraceSink>> {
    DECODE_TRACE_SINK.with(|slot| slot.borrow().clone())
}

fn next_global_trace_id() -> u64 {
    NEXT_GLOBAL_TRACE_ID.fetch_add(1, Ordering::Relaxed)
}

/// `ScopedDecodeTrace`: an asynchronous trace of a Decode() call. The track is
/// unique, so an aborted Decode() is closed when the value is dropped.
///
/// The C++ class keeps the trace name, which it uses only when it begins the
/// trace. Here the name is used at the start and not kept.
#[derive(Debug)]
pub struct ScopedDecodeTrace {
    closed: bool,
    trace_track: DecodeTraceTrack,
}

impl ScopedDecodeTrace {
    /// Begins an asynchronous trace with a key frame flag and a timestamp.
    pub fn new(trace_name: &str, is_key_frame: bool, timestamp: TimeDelta) -> Self {
        let trace_track = DecodeTraceTrack(next_global_trace_id());
        Self::begin(
            trace_name,
            trace_track,
            &[
                ("is_key_frame", TraceArg::Bool(is_key_frame)),
                ("timestamp_us", TraceArg::Int(timestamp.in_micros())),
            ],
        );
        Self {
            closed: false,
            trace_track,
        }
    }

    /// Begins an asynchronous trace with the human readable string of the
    /// buffer. The C++ constructor takes a `DecoderBuffer`. The `gfx` calls that
    /// the string of an end of stream buffer needs are passed by the caller.
    pub fn new_for_buffer<S: GfxToString>(
        trace_name: &str,
        buffer: &DecoderBuffer,
        gfx: &S,
    ) -> Self {
        let trace_track = DecodeTraceTrack(next_global_trace_id());
        let description = buffer.as_human_readable_string(gfx, true);
        Self::begin(
            trace_name,
            trace_track,
            &[("decoder_buffer", TraceArg::Str(&description))],
        );
        Self {
            closed: false,
            trace_track,
        }
    }

    /// Begins an asynchronous trace for an end of stream decode.
    pub fn new_eos(trace_name: &str) -> Self {
        let trace_track = DecodeTraceTrack(next_global_trace_id());
        Self::begin(
            trace_name,
            trace_track,
            &[("decoder_buffer", TraceArg::Str("EOS"))],
        );
        Self {
            closed: false,
            trace_track,
        }
    }

    /// The track of this trace.
    pub fn track(&self) -> &DecodeTraceTrack {
        &self.trace_track
    }

    /// Completes the Decode() trace with the given status.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the trace is already completed (the C++
    /// `DCHECK(!closed_)`).
    pub fn end_trace(&mut self, status: &DecoderStatus) {
        debug_assert!(!self.closed, "the trace is already completed");
        self.closed = true;
        let status_text = decoder_status_to_string(status);
        if let Some(sink) = current_decode_trace_sink() {
            sink.end(
                DECODE_TRACE_CATEGORY,
                self.trace_track,
                &[("status", TraceArg::Str(&status_text))],
            );
        }
    }

    fn begin(trace_name: &str, trace_track: DecodeTraceTrack, args: &[(&str, TraceArg<'_>)]) {
        if let Some(sink) = current_decode_trace_sink() {
            sink.begin(DECODE_TRACE_CATEGORY, trace_name, trace_track, args);
        }
    }
}

impl Drop for ScopedDecodeTrace {
    /// The C++ destructor ends a trace that was not completed with `kAborted`.
    fn drop(&mut self) {
        if !self.closed {
            self.end_trace(&DecoderStatus::from_code(DecoderStatusCodes::Aborted));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the events, so a test can read them.
    #[derive(Default)]
    struct RecordingSink {
        events: RefCell<Vec<String>>,
    }

    impl DecodeTraceSink for RecordingSink {
        fn begin(
            &self,
            category: &str,
            name: &str,
            track: DecodeTraceTrack,
            args: &[(&str, TraceArg<'_>)],
        ) {
            self.events
                .borrow_mut()
                .push(format!("B {category} {name} {} {args:?}", track.id()));
        }

        fn end(&self, category: &str, track: DecodeTraceTrack, args: &[(&str, TraceArg<'_>)]) {
            self.events
                .borrow_mut()
                .push(format!("E {category} {} {args:?}", track.id()));
        }
    }

    fn install(sink: &Rc<RecordingSink>) -> Option<Rc<dyn DecodeTraceSink>> {
        let dyn_sink: Rc<dyn DecodeTraceSink> = sink.clone();
        set_decode_trace_sink(Some(dyn_sink))
    }

    #[test]
    fn key_frame_trace_begins_with_its_arguments_and_is_aborted_on_drop() {
        let sink = Rc::new(RecordingSink::default());
        let previous = install(&sink);
        let track_id;
        {
            let trace = ScopedDecodeTrace::new("Decode", true, TimeDelta::from_micros(1500));
            track_id = trace.track().id();
            assert!(track_id > 0);
        }
        set_decode_trace_sink(previous);
        assert_eq!(
            *sink.events.borrow(),
            vec![
                format!(
                    "B media Decode {track_id} [(\"is_key_frame\", Bool(true)), (\"timestamp_us\", Int(1500))]"
                ),
                format!(
                    "E media {track_id} [(\"status\", Str(\"DecoderStatus::Codes::kAborted\"))]"
                ),
            ]
        );
    }

    #[test]
    fn end_trace_completes_once_and_drop_adds_nothing() {
        let sink = Rc::new(RecordingSink::default());
        let previous = install(&sink);
        {
            let mut trace = ScopedDecodeTrace::new_eos("DecodeEos");
            trace.end_trace(&DecoderStatus::from_code(DecoderStatusCodes::Ok));
        }
        set_decode_trace_sink(previous);
        let events = sink.events.borrow();
        assert_eq!(events.len(), 2);
        assert!(events[0].contains("[(\"decoder_buffer\", Str(\"EOS\"))]"));
        assert!(events[1].ends_with("[(\"status\", Str(\"DecoderStatus::Codes::kOk\"))]"));
    }

    #[test]
    fn tracks_are_unique() {
        let a = ScopedDecodeTrace::new_eos("A");
        let b = ScopedDecodeTrace::new_eos("B");
        assert_ne!(a.track(), b.track());
    }

    #[test]
    fn no_sink_means_no_events_and_no_panic() {
        let previous = set_decode_trace_sink(None);
        {
            let mut trace = ScopedDecodeTrace::new("Decode", false, TimeDelta::from_micros(0));
            trace.end_trace(&DecoderStatus::from_code(DecoderStatusCodes::Failed));
        }
        set_decode_trace_sink(previous);
    }

    #[test]
    fn every_code_has_its_c_name() {
        for code in DecoderStatusCodes::ALL {
            let status = DecoderStatus::from_code(code);
            assert_eq!(
                decoder_status_to_string(&status),
                code.stringify(),
                "code {code:?}"
            );
            assert!(code.stringify().starts_with("DecoderStatus::Codes::k"));
        }
    }

    #[test]
    fn ok_status_is_named_ok() {
        let status = DecoderStatus::from_code(DecoderStatusCodes::Ok);
        assert_eq!(
            decoder_status_to_string(&status),
            "DecoderStatus::Codes::kOk"
        );
    }

    #[test]
    fn max_value_is_the_last_code() {
        assert_eq!(
            DecoderStatusCodes::MAX_VALUE.to_status_code(),
            DecoderStatusCodes::ALL
                .iter()
                .map(|c| c.to_status_code())
                .max()
                .unwrap()
        );
    }
}
