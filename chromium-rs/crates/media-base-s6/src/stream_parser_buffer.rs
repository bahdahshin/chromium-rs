// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/stream_parser_buffer.h` and `stream_parser_buffer.cc`.
//!
//! [`DecodeTimestamp`] is a presentation-independent timestamp, which is used
//! for decode order. [`StreamParserBuffer`] is a `DecoderBuffer` that a stream
//! parser produces. It has a decode timestamp, a config ID, a stream type and a
//! track ID. The C++ class derives from `DecoderBuffer`; here it holds one, and
//! derefs to it.
//!
//! The C++ `base::PassKey` constructors are the `create_*` functions. The C++
//! `scoped_refptr` is an owned value here, since the buffer is changed after it
//! is made. A caller that shares one puts it in an `Arc` once it is finished.
//!
//! The copy path of the C++ `CopyFrom` asks the global media client for an
//! allocator. That global is not in this port, so the allocator is a
//! parameter: `None` takes the normal copy.

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s3::demuxer_stream::DemuxerStreamType;
use media_base_s5::decoder_buffer::{DecoderBuffer, ExternalMemory};
use media_base_s5::decoder_buffer_side_data::{ConfigVariant, DiscardPadding};
use media_base_s9::media_client::ExternalMemoryAllocator;
use std::ops::Deref;

/// `StreamParserBuffer::kInvalidConfigId`: the config ID when none is set.
pub const INVALID_CONFIG_ID: i32 = -1;

/// The C++ `StreamParserBuffer::Type` and `DemuxerStream::Type`.
pub type Type = DemuxerStreamType;

/// The C++ `StreamParser::TrackId`.
pub type TrackId = i32;

/// The C++ `DecodeTimestamp`: a timestamp for decode order. It is a
/// `TimeDelta` with the operators that the code uses.
///
/// The C++ type has a private constructor from `TimeDelta`. The conversion
/// from a presentation time is [`DecodeTimestamp::from_presentation_time`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DecodeTimestamp {
    ts: TimeDelta,
}

impl DecodeTimestamp {
    /// The C++ private constructor, which takes a `TimeDelta`.
    const fn new(ts: TimeDelta) -> Self {
        DecodeTimestamp { ts }
    }

    /// `FromSecondsD(seconds)`.
    pub fn from_seconds_d(seconds: f64) -> Self {
        Self::new(TimeDelta::from_secs_f64(seconds))
    }

    /// `FromMilliseconds(ms)`.
    pub const fn from_milliseconds(milliseconds: i64) -> Self {
        Self::new(TimeDelta::from_millis(milliseconds))
    }

    /// `FromMicroseconds(us)`.
    pub const fn from_microseconds(microseconds: i64) -> Self {
        Self::new(TimeDelta::from_micros(microseconds))
    }

    /// `FromPresentationTime(timestamp)`: the decode timestamp that a
    /// presentation time is used as. Call sites that do this are marked in C++.
    pub const fn from_presentation_time(timestamp: TimeDelta) -> Self {
        Self::new(timestamp)
    }

    /// `InSecondsF()`.
    pub fn in_seconds_f(self) -> f64 {
        self.ts.in_secs_f64()
    }

    /// `InMilliseconds()`.
    pub const fn in_milliseconds(self) -> i64 {
        self.ts.in_millis()
    }

    /// `InMicroseconds()`.
    pub const fn in_microseconds(self) -> i64 {
        self.ts.in_micros()
    }

    /// `is_inf()`: the value is the minimum or the maximum `TimeDelta`.
    pub const fn is_inf(self) -> bool {
        self.ts.is_infinite()
    }

    /// `ToPresentationTime()`. C++ calls this in places where a decode time is
    /// used as a presentation time.
    pub const fn to_presentation_time(self) -> TimeDelta {
        self.ts
    }

    /// `IntDiv(rhs)` of the C++ `TimeDelta`. A finite value over a non-zero
    /// `rhs` is the integer quotient. Otherwise the result is the largest or
    /// smallest `i64`, by sign, as C++ gives. The C++ `CHECK`s that stop the
    /// process when both values are zero, or both are infinite, are `assert!`s.
    pub fn int_div(self, rhs: TimeDelta) -> i64 {
        let lhs = self.ts;
        assert!(
            lhs.in_micros() != 0 || rhs.in_micros() != 0,
            "0 / 0 is not defined"
        );
        assert!(
            !lhs.is_infinite() || !rhs.is_infinite(),
            "inf / inf is not defined"
        );
        if !lhs.is_infinite() && rhs.in_micros() != 0 {
            return lhs.in_micros() / rhs.in_micros();
        }
        if (lhs.in_micros() < 0) == (rhs.in_micros() < 0) {
            i64::MAX
        } else {
            i64::MIN
        }
    }

    /// `operator/(TimeDelta)`: the ratio of the two values.
    pub fn ratio(self, rhs: TimeDelta) -> f64 {
        self.ts.in_micros() as f64 / rhs.in_micros() as f64
    }
}

impl std::ops::Sub for DecodeTimestamp {
    type Output = TimeDelta;

    /// `operator-(DecodeTimestamp)`: the difference.
    fn sub(self, rhs: DecodeTimestamp) -> TimeDelta {
        self.ts - rhs.ts
    }
}

impl std::ops::Add<TimeDelta> for DecodeTimestamp {
    type Output = DecodeTimestamp;

    fn add(self, rhs: TimeDelta) -> DecodeTimestamp {
        DecodeTimestamp::new(self.ts + rhs)
    }
}

impl std::ops::Sub<TimeDelta> for DecodeTimestamp {
    type Output = DecodeTimestamp;

    fn sub(self, rhs: TimeDelta) -> DecodeTimestamp {
        DecodeTimestamp::new(self.ts - rhs)
    }
}

impl std::ops::AddAssign<TimeDelta> for DecodeTimestamp {
    fn add_assign(&mut self, rhs: TimeDelta) {
        self.ts = self.ts + rhs;
    }
}

impl std::ops::SubAssign<TimeDelta> for DecodeTimestamp {
    fn sub_assign(&mut self, rhs: TimeDelta) {
        self.ts = self.ts - rhs;
    }
}

/// `kNoDecodeTimestamp`: the decode timestamp of "not set".
pub const NO_DECODE_TIMESTAMP: DecodeTimestamp =
    DecodeTimestamp::from_presentation_time(NO_TIMESTAMP);

/// `kMaxDecodeTimestamp`: the largest decode timestamp.
pub const MAX_DECODE_TIMESTAMP: DecodeTimestamp =
    DecodeTimestamp::from_presentation_time(INFINITE_DURATION);

/// A `DecoderBuffer` that a stream parser produces. The C++ class
/// `StreamParserBuffer`. `DecoderBuffer` has no `Debug` impl, so this type has
/// none either.
pub struct StreamParserBuffer {
    /// The `DecoderBuffer` base of the C++ class.
    buffer: DecoderBuffer,
    /// The stream type, stored as in C++, which means it is meaningless for
    /// end-of-stream buffers.
    type_: Type,
    is_duration_estimated: bool,
    decode_timestamp: DecodeTimestamp,
    config_id: i32,
    track_id: TrackId,
    preroll_buffer: Option<Box<StreamParserBuffer>>,
}

impl Deref for StreamParserBuffer {
    type Target = DecoderBuffer;

    fn deref(&self) -> &DecoderBuffer {
        &self.buffer
    }
}

impl StreamParserBuffer {
    /// A buffer around `buffer`, with the given type and track. The C++
    /// constructors all set these fields the same way.
    fn wrap(buffer: DecoderBuffer, type_: Type, track_id: TrackId) -> Self {
        StreamParserBuffer {
            buffer,
            type_,
            is_duration_estimated: false,
            decode_timestamp: NO_DECODE_TIMESTAMP,
            config_id: INVALID_CONFIG_ID,
            track_id,
            preroll_buffer: None,
        }
    }

    /// `CreateEOSBuffer(next_config)`: an end-of-stream buffer. Its type is
    /// `Unknown` and its track is -1.
    pub fn create_eos_buffer(next_config: Option<ConfigVariant>) -> Self {
        Self::wrap(
            DecoderBuffer::create_eos_buffer(next_config),
            Type::Unknown,
            -1,
        )
    }

    /// `CopyFrom(data, is_key_frame, type, track_id)`. With an allocator, the
    /// data is copied with it, as the C++ code does with the media client's
    /// allocator. If the allocator gives nothing, the data is copied normally.
    pub fn copy_from<A>(
        allocator: Option<&mut A>,
        data: &[u8],
        is_key_frame: bool,
        type_: Type,
        track_id: TrackId,
    ) -> Self
    where
        A: ExternalMemoryAllocator,
        A::ExternalMemory: ExternalMemory + 'static,
    {
        if let Some(alloc) = allocator {
            if let Some(external_memory) = alloc.copy_from(data) {
                let external_memory: Box<dyn ExternalMemory> = external_memory;
                if let Some(buffer) =
                    Self::from_external_memory(external_memory, is_key_frame, type_, track_id)
                {
                    return buffer;
                }
            }
        }

        let mut buffer = DecoderBuffer::copy_from(data);
        // The C++ constructor sets the duration only for data that is not
        // empty.
        if !data.is_empty() {
            buffer.set_duration(NO_TIMESTAMP);
        }
        if is_key_frame {
            buffer.set_is_key_frame(true);
        }
        Self::wrap(buffer, type_, track_id)
    }

    /// `FromExternalMemory(external_memory, is_key_frame, type, track_id)`.
    /// Returns `None` if the memory is empty, since `DecoderBuffer` does not
    /// take empty external memory.
    pub fn from_external_memory(
        external_memory: Box<dyn ExternalMemory>,
        is_key_frame: bool,
        type_: Type,
        track_id: TrackId,
    ) -> Option<Self> {
        let mut buffer = DecoderBuffer::from_external_memory(external_memory)?;
        buffer.set_duration(NO_TIMESTAMP);
        buffer.set_is_key_frame(is_key_frame);
        Some(Self::wrap(buffer, type_, track_id))
    }

    /// `FromArray(heap_array, is_key_frame, type, track_id)`.
    pub fn from_array(data: Vec<u8>, is_key_frame: bool, type_: Type, track_id: TrackId) -> Self {
        let mut buffer = DecoderBuffer::from_array(data);
        buffer.set_duration(NO_TIMESTAMP);
        buffer.set_is_key_frame(is_key_frame);
        Self::wrap(buffer, type_, track_id)
    }

    /// `GetDecodeTimestamp()`: the decode timestamp if it is set, else the
    /// presentation timestamp.
    pub fn get_decode_timestamp(&self) -> DecodeTimestamp {
        if self.decode_timestamp == NO_DECODE_TIMESTAMP {
            return DecodeTimestamp::from_presentation_time(self.buffer.timestamp());
        }
        self.decode_timestamp
    }

    /// `SetDecodeTimestamp(timestamp)`. The preroll buffer gets it too.
    pub fn set_decode_timestamp(&mut self, timestamp: DecodeTimestamp) {
        self.decode_timestamp = timestamp;
        if let Some(preroll) = self.preroll_buffer.as_mut() {
            preroll.set_decode_timestamp(timestamp);
        }
    }

    /// `GetConfigId()`.
    pub fn get_config_id(&self) -> i32 {
        self.config_id
    }

    /// `SetConfigId(config_id)`. The preroll buffer gets it too.
    pub fn set_config_id(&mut self, config_id: i32) {
        self.config_id = config_id;
        if let Some(preroll) = self.preroll_buffer.as_mut() {
            preroll.set_config_id(config_id);
        }
    }

    /// `type()`: the stream type. Its value is meaningless for end-of-stream
    /// buffers.
    pub fn type_(&self) -> Type {
        self.type_
    }

    /// `GetTypeName()`: the name of the stream type.
    pub fn get_type_name(&self) -> &'static str {
        self.type_.name()
    }

    /// `track_id()`. Its value is meaningless for end-of-stream buffers.
    pub fn track_id(&self) -> TrackId {
        self.track_id
    }

    /// `SetPrerollBuffer(preroll)`: sets a buffer that must be decoded before
    /// this one. The preroll buffer is marked for discard, and every later
    /// change of timestamp, decode timestamp, config ID applies to it too.
    /// The C++ `DCHECK`s are `debug_assert`s here.
    pub fn set_preroll_buffer(&mut self, mut preroll: StreamParserBuffer) {
        debug_assert!(self.preroll_buffer.is_none());
        debug_assert!(!self.buffer.end_of_stream());
        debug_assert!(!preroll.buffer.end_of_stream());
        debug_assert!(preroll.preroll_buffer.is_none());
        debug_assert!(preroll.buffer.timestamp() <= self.buffer.timestamp());
        debug_assert!(preroll.buffer.discard_padding().is_none());
        debug_assert_eq!(preroll.type_, self.type_);
        debug_assert_eq!(preroll.track_id, self.track_id);

        preroll.set_timestamp(self.buffer.timestamp());
        preroll.set_config_id(self.get_config_id());
        preroll.set_decode_timestamp(self.get_decode_timestamp());
        // Mark the entire buffer for discard.
        let padding: DiscardPadding = (INFINITE_DURATION, TimeDelta::default());
        preroll.buffer.set_discard_padding(padding);
        self.preroll_buffer = Some(Box::new(preroll));
    }

    /// `preroll_buffer()`: the preroll buffer, if one is set.
    pub fn preroll_buffer(&self) -> Option<&StreamParserBuffer> {
        self.preroll_buffer.as_deref()
    }

    /// `set_timestamp(timestamp)`: sets the presentation timestamp. The
    /// preroll buffer gets it too.
    pub fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.buffer.set_timestamp(timestamp);
        if let Some(preroll) = self.preroll_buffer.as_mut() {
            preroll.set_timestamp(timestamp);
        }
    }

    /// `is_duration_estimated()`.
    pub fn is_duration_estimated(&self) -> bool {
        self.is_duration_estimated
    }

    /// `set_is_duration_estimated(is_estimated)`.
    pub fn set_is_duration_estimated(&mut self, is_estimated: bool) {
        self.is_duration_estimated = is_estimated;
    }

    /// `GetMemoryUsage()`: the memory of the buffer, plus the memory of the
    /// preroll buffer. The C++ code swaps the size of `DecoderBuffer` for the
    /// size of `StreamParserBuffer`. Here the sizes are the Rust sizes.
    pub fn get_memory_usage(&self) -> usize {
        let base = self.buffer.get_memory_usage();
        let mut memory_usage = base
            .saturating_sub(std::mem::size_of::<DecoderBuffer>())
            .saturating_add(std::mem::size_of::<StreamParserBuffer>());
        if let Some(preroll) = self.preroll_buffer.as_ref() {
            memory_usage += preroll.get_memory_usage();
        }
        memory_usage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(micros: i64) -> DecodeTimestamp {
        DecodeTimestamp::from_microseconds(micros)
    }

    #[test]
    fn int_div_of_finite_values_is_the_quotient() {
        assert_eq!(ts(7_000_000).int_div(TimeDelta::from_micros(2)), 3_500_000);
        assert_eq!(ts(-7).int_div(TimeDelta::from_micros(2)), -3);
    }

    #[test]
    fn int_div_by_zero_is_the_extreme_by_sign() {
        assert_eq!(ts(5).int_div(TimeDelta::default()), i64::MAX);
        assert_eq!(ts(-5).int_div(TimeDelta::default()), i64::MIN);
    }

    #[test]
    fn int_div_of_infinite_value_is_the_extreme_by_sign() {
        assert_eq!(
            DecodeTimestamp::from_presentation_time(TimeDelta::from_micros(i64::MAX))
                .int_div(TimeDelta::from_micros(1)),
            i64::MAX
        );
        assert_eq!(
            DecodeTimestamp::from_presentation_time(TimeDelta::from_micros(i64::MIN))
                .int_div(TimeDelta::from_micros(1)),
            i64::MIN
        );
    }
}
