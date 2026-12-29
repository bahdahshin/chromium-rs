// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_buffer.h` and `media/base/audio_buffer.cc`.
//!
//! An [`AudioBuffer`] owns its bytes: a planar or interleaved PCM buffer, or
//! a compressed bitstream. The bytes come from an [`ExternalMemory`], which is
//! either memory the buffer allocated, memory from an
//! [`AudioBufferMemoryPool`], or memory the caller gave it.
//!
//! ## Differences from the C++
//!
//! - `scoped_refptr<AudioBuffer>` is an owned `AudioBuffer`. A caller that
//!   shares one wraps it in `Rc` or `Arc`. The pool is `Arc<AudioBufferMemoryPool>`.
//! - The sample data is bytes. Typed accessors (`interleaved_data_cast`,
//!   `planar_channel_cast`) return a copy of the samples, because a `&[u8]`
//!   cannot be viewed as `&[f32]` without `unsafe`. Writes go through
//!   `update_interleaved_cast` and `update_planar_channel_cast`.
//! - `WrapOrCopyToAudioBus` always copies. The C++ wraps the buffer's memory
//!   when it is aligned. Wrapping would need the buffer's float memory to be
//!   borrowed as `&mut [f32]` by the bus, and the bus would have to keep the
//!   buffer alive, which safe Rust does not allow here.
//! - `ExternalMemory` is a trait. The C++ base class is a view of memory that
//!   the subclass owns. [`OwnedMemory`] is the concrete form, and it owns its
//!   bytes.
//! - The sample traits of `audio_sample_types.h` are written in this file, for
//!   the four sample types that `ReadFrames` uses.
//! - `CHECK` is an `assert!`, and it panics. `DCHECK` is a `debug_assert!`.
//! - `DLOG(ERROR)` in the trims for bitstreams is not logged.
//! - The C++ `base::Time::kMicrosecondsPerSecond` duration rounding is
//!   kept: the duration is truncated to whole microseconds.

use std::any::TypeId;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::{AudioBus, SampleTypeTraits, SampleValue, CHANNEL_ALIGNMENT};
use media_base_s1::channel_layout::{
    channel_layout_to_channel_count, guess_channel_layout, ChannelLayout,
};
use media_base_s1::limits;
use media_base_s1::sample_format::{
    is_bitstream, is_interleaved, is_planar, sample_format_to_bytes_per_channel, SampleFormat,
};
use media_base_s1::timestamp_constants::NO_TIMESTAMP;

/// The memory of an [`AudioBuffer`]: the bytes it reads and writes.
pub trait ExternalMemory {
    /// `ExternalMemory::span`: the bytes.
    fn span(&self) -> &[u8];
    /// The bytes, for writing.
    fn span_mut(&mut self) -> &mut [u8];
}

/// Bytes that the caller hands to a buffer. The bytes start at `start`, so a
/// buffer can use a view of the middle of a vector.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnedMemory {
    bytes: Vec<u8>,
    start: usize,
}

impl OwnedMemory {
    /// Owns `bytes`, all of which are the buffer's memory.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, start: 0 }
    }

    /// Owns `bytes`, from index `start` on.
    ///
    /// # Panics
    ///
    /// Panics when `start` is past the end of `bytes`.
    pub fn with_start(bytes: Vec<u8>, start: usize) -> Self {
        assert!(start <= bytes.len(), "OwnedMemory: start is past the end");
        Self { bytes, start }
    }
}

impl ExternalMemory for OwnedMemory {
    fn span(&self) -> &[u8] {
        &self.bytes[self.start..]
    }

    fn span_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[self.start..]
    }
}

/// `base::AlignedHeapArray<uint8_t>`: bytes whose first byte is at an address
/// that is a multiple of `alignment`. The padding is found from the address
/// of the vector, so no `unsafe` is needed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AlignedBytes {
    bytes: Vec<u8>,
    offset: usize,
    len: usize,
}

impl AlignedBytes {
    /// `base::AlignedZeroed`: `len` zero bytes, aligned to `alignment`.
    ///
    /// # Panics
    ///
    /// Panics when the size overflows `usize`.
    fn zeroed(len: usize, alignment: usize) -> Self {
        let alignment = alignment.max(1);
        let total = len
            .checked_add(alignment)
            .unwrap_or_else(|| panic!("AudioBuffer: memory size overflows"));
        let bytes = vec![0u8; total];
        let address = bytes.as_ptr() as usize;
        let offset = (alignment - address % alignment) % alignment;
        Self { bytes, offset, len }
    }

    fn as_slice(&self) -> &[u8] {
        &self.bytes[self.offset..self.offset + self.len]
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        let (offset, len) = (self.offset, self.len);
        &mut self.bytes[offset..offset + len]
    }
}

/// The memory that a buffer allocated for itself (`SelfOwnedMemory`).
struct SelfOwnedMemory(AlignedBytes);

impl ExternalMemory for SelfOwnedMemory {
    fn span(&self) -> &[u8] {
        self.0.as_slice()
    }

    fn span_mut(&mut self) -> &mut [u8] {
        self.0.as_mut_slice()
    }
}

/// `AudioBufferMemoryPool::ExternalMemoryFromPool`: memory from a pool. It
/// goes back to the pool when it is dropped.
pub struct ExternalMemoryFromPool {
    memory: AlignedBytes,
    pool: Option<Arc<AudioBufferMemoryPool>>,
}

impl ExternalMemory for ExternalMemoryFromPool {
    fn span(&self) -> &[u8] {
        self.memory.as_slice()
    }

    fn span_mut(&mut self) -> &mut [u8] {
        self.memory.as_mut_slice()
    }
}

impl Drop for ExternalMemoryFromPool {
    fn drop(&mut self) {
        if let Some(pool) = self.pool.take() {
            pool.return_buffer(std::mem::take(&mut self.memory));
        }
    }
}

/// `media::AudioBufferMemoryPool`: keeps memory from buffers that have been
/// dropped, so that buffers of the same size can reuse it.
#[derive(Debug)]
pub struct AudioBufferMemoryPool {
    alignment: usize,
    entries: Mutex<VecDeque<AlignedBytes>>,
}

impl AudioBufferMemoryPool {
    /// `AudioBufferMemoryPool()`: a pool that aligns channels to
    /// [`CHANNEL_ALIGNMENT`].
    pub fn new() -> Arc<Self> {
        Self::with_alignment(CHANNEL_ALIGNMENT)
    }

    /// `AudioBufferMemoryPool(size_t alignment)`.
    pub fn with_alignment(alignment: usize) -> Arc<Self> {
        Arc::new(Self {
            alignment,
            entries: Mutex::new(VecDeque::new()),
        })
    }

    /// `AudioBufferMemoryPool::GetPoolSizeForTesting`: the number of buffers
    /// in the pool.
    pub fn pool_size_for_testing(&self) -> usize {
        self.lock().len()
    }

    /// `AudioBufferMemoryPool::GetChannelAlignment`.
    pub fn channel_alignment(&self) -> usize {
        self.alignment
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<AlignedBytes>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `AudioBufferMemoryPool::CreateBuffer`: a buffer of `size` bytes. A
    /// pooled buffer of the same size is reused, and the other pooled buffers
    /// that are passed on the way are dropped.
    fn create_buffer(pool: &Arc<Self>, size: usize) -> ExternalMemoryFromPool {
        let reused = {
            let mut entries = pool.lock();
            loop {
                match entries.pop_front() {
                    Some(entry) if entry.len == size => break Some(entry),
                    Some(_) => continue,
                    None => break None,
                }
            }
        };
        let memory = reused.unwrap_or_else(|| AlignedBytes::zeroed(size, pool.alignment));
        ExternalMemoryFromPool {
            memory,
            pool: Some(Arc::clone(pool)),
        }
    }

    /// `AudioBufferMemoryPool::ReturnBuffer`.
    fn return_buffer(&self, memory: AlignedBytes) {
        self.lock().push_back(memory);
    }
}

/// The format of a buffer. It is the argument of the factories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioBufferSpec {
    pub sample_format: SampleFormat,
    pub channel_layout: ChannelLayout,
    pub channel_count: i32,
    pub sample_rate: i32,
    pub frame_count: i32,
}

/// `media::AudioBuffer`.
pub struct AudioBuffer {
    sample_format: SampleFormat,
    channel_layout: ChannelLayout,
    channel_count: i32,
    sample_rate: i32,
    adjusted_frame_count: i32,
    end_of_stream: bool,
    timestamp: TimeDelta,
    duration: TimeDelta,
    data_size: usize,
    /// `data_`: the memory. `None` for the end-of-stream and empty buffers.
    data: Option<Box<dyn ExternalMemory>>,
    /// `channel_spans_`: `(start, len)` of each channel in the memory. One
    /// entry for interleaved and bitstream data.
    channel_spans: Vec<(usize, usize)>,
}

/// `CalculateDuration`: the duration of `frames` at `sample_rate`, truncated
/// to whole microseconds.
fn calculate_duration(frames: i32, sample_rate: i32) -> TimeDelta {
    debug_assert!(sample_rate > 0);
    let micros = (i64::from(frames) * 1_000_000) as f64 / f64::from(sample_rate);
    TimeDelta::from_micros(micros as i64)
}

/// `CHECK_LE` for `usize` values.
fn checked_mul(a: usize, b: usize) -> usize {
    a.checked_mul(b)
        .unwrap_or_else(|| panic!("AudioBuffer: size overflows"))
}

/// Whether `T` is a sample type that `format` stores.
fn is_compatible_with<T: 'static>(format: SampleFormat) -> bool {
    let t = TypeId::of::<T>();
    if t == TypeId::of::<f32>() {
        format == SampleFormat::F32 || format == SampleFormat::PlanarF32
    } else if t == TypeId::of::<i16>() {
        format == SampleFormat::S16 || format == SampleFormat::PlanarS16
    } else if t == TypeId::of::<i32>() {
        format == SampleFormat::S32
            || format == SampleFormat::PlanarS32
            || format == SampleFormat::S24
    } else if t == TypeId::of::<u8>() {
        format == SampleFormat::U8 || format == SampleFormat::PlanarU8
    } else {
        false
    }
}

/// Decodes `count` samples of `T` from `bytes`, from sample `start`.
fn read_samples<T: SampleValue>(bytes: &[u8], start: usize, count: usize) -> Vec<T> {
    let from = checked_mul(start, T::SIZE);
    let to = checked_mul(start + count, T::SIZE);
    bytes[from..to].chunks_exact(T::SIZE).map(T::read).collect()
}

/// Encodes `values` into `bytes`, from sample `start`.
fn write_samples<T: SampleValue>(bytes: &mut [u8], start: usize, values: &[T]) {
    let from = checked_mul(start, T::SIZE);
    let to = checked_mul(start + values.len(), T::SIZE);
    for (value, out) in values.iter().zip(bytes[from..to].chunks_exact_mut(T::SIZE)) {
        value.write(out);
    }
}

/// The sample conversions of `audio_sample_types.h` that `ReadFrames` uses.
mod sample_types {
    use super::SampleTypeTraits;

    /// `Float32SampleTypeTraits`: float samples, clipped to [-1, 1] on the
    /// way in. A NaN becomes silence.
    pub struct Float32;

    impl SampleTypeTraits for Float32 {
        type ValueType = f32;

        fn to_float(value: f32) -> f32 {
            value
        }

        fn from_float(value: f32) -> f32 {
            if value.is_nan() {
                0.0
            } else {
                value.clamp(-1.0, 1.0)
            }
        }
    }

    /// `FixedSampleTypeTraits<SampleType>`: integer samples. The conversion
    /// scales the positive and negative halves of the range separately.
    macro_rules! fixed_traits {
        ($name:ident, $ty:ty, $min:expr, $max:expr) => {
            pub struct $name;

            impl $name {
                const MIN: $ty = $min;
                const MAX: $ty = $max;
                const ZERO_POINT: $ty = if Self::MIN == 0 { Self::MAX / 2 + 1 } else { 0 };
                const FOR_POSITIVE_INPUT: f32 = Self::MAX as f32 - Self::ZERO_POINT as f32;
                const FOR_NEGATIVE_INPUT: f32 = Self::ZERO_POINT as f32 - Self::MIN as f32;
                const INVERSE_FOR_POSITIVE_INPUT: f32 = 1.0 / Self::FOR_POSITIVE_INPUT;
                const INVERSE_FOR_NEGATIVE_INPUT: f32 = 1.0 / Self::FOR_NEGATIVE_INPUT;
            }

            impl SampleTypeTraits for $name {
                type ValueType = $ty;

                fn to_float(value: $ty) -> f32 {
                    let offset = (i64::from(value) - i64::from(Self::ZERO_POINT)) as f32;
                    if offset < 0.0 {
                        offset * Self::INVERSE_FOR_NEGATIVE_INPUT
                    } else {
                        offset * Self::INVERSE_FOR_POSITIVE_INPUT
                    }
                }

                fn from_float(value: f32) -> $ty {
                    if value.is_nan() {
                        return Self::ZERO_POINT;
                    }
                    if value < 0.0 {
                        if value <= -1.0 {
                            return Self::MIN;
                        }
                        (value * Self::FOR_NEGATIVE_INPUT + Self::ZERO_POINT as f32) as $ty
                    } else {
                        if value >= 1.0 {
                            return Self::MAX;
                        }
                        (value * Self::FOR_POSITIVE_INPUT + Self::ZERO_POINT as f32) as $ty
                    }
                }
            }
        };
    }

    fixed_traits!(UnsignedInt8, u8, u8::MIN, u8::MAX);
    fixed_traits!(SignedInt16, i16, i16::MIN, i16::MAX);
    fixed_traits!(SignedInt32, i32, i32::MIN, i32::MAX);
}

use sample_types::{Float32, SignedInt16, SignedInt32, UnsignedInt8};

/// The parameters that the two constructors of `AudioBuffer` share.
#[derive(Clone, Copy)]
struct Shape {
    sample_format: SampleFormat,
    channel_layout: ChannelLayout,
    channel_count: i32,
    sample_rate: i32,
    frame_count: i32,
}

impl AudioBuffer {
    /// `AudioBuffer::CopyFrom(sample_format, channel_layout, channel_count,
    /// sample_rate, frame_count, data, timestamp, pool)`. `data` has one
    /// slice per channel for planar formats, and one for interleaved ones.
    ///
    /// # Panics
    ///
    /// Panics when `frame_count` is not positive, or `data` is empty.
    pub fn copy_from(
        spec: AudioBufferSpec,
        data: &[&[u8]],
        timestamp: TimeDelta,
        pool: Option<Arc<AudioBufferMemoryPool>>,
    ) -> Self {
        assert!(spec.frame_count > 0, "frame_count must be positive"); // Otherwise looks like an EOF buffer.
        assert!(!data.is_empty(), "data must not be empty");
        assert!(!data[0].is_empty(), "data must not be empty");
        Self::from_allocated(Shape::from(spec), true, data, 0, timestamp, pool.as_ref())
    }

    /// `AudioBuffer::CopyFrom(channel_layout, sample_rate, timestamp,
    /// audio_bus, pool)`: a planar float buffer with the samples of `bus`.
    ///
    /// # Panics
    ///
    /// Panics when `bus` has no frames.
    pub fn copy_from_audio_bus(
        channel_layout: ChannelLayout,
        sample_rate: i32,
        timestamp: TimeDelta,
        audio_bus: &AudioBus<'_>,
        pool: Option<Arc<AudioBufferMemoryPool>>,
    ) -> Self {
        debug_assert!(audio_bus.frames() > 0);
        let channel_count = audio_bus.channels();
        // The float samples are copied as their native bytes.
        let channel_bytes: Vec<Vec<u8>> = (0..channel_count)
            .map(|ch| {
                audio_bus
                    .channel(ch)
                    .iter()
                    .flat_map(|sample| sample.to_ne_bytes())
                    .collect()
            })
            .collect();
        let channel_spans: Vec<&[u8]> = channel_bytes.iter().map(Vec::as_slice).collect();
        Self::copy_from(
            AudioBufferSpec {
                sample_format: SampleFormat::PlanarF32,
                channel_layout,
                channel_count,
                sample_rate,
                frame_count: audio_bus.frames(),
            },
            &channel_spans,
            timestamp,
            pool,
        )
    }

    /// `AudioBuffer::CopyFrom(sample_rate, timestamp, audio_bus, pool)`: as
    /// [`AudioBuffer::copy_from_audio_bus`], with the layout guessed from the
    /// channel count.
    pub fn copy_from_audio_bus_guess_layout(
        sample_rate: i32,
        timestamp: TimeDelta,
        audio_bus: &AudioBus<'_>,
        pool: Option<Arc<AudioBufferMemoryPool>>,
    ) -> Self {
        let channel_layout = guess_channel_layout(audio_bus.channels());
        Self::copy_from_audio_bus(channel_layout, sample_rate, timestamp, audio_bus, pool)
    }

    /// `AudioBuffer::CopyBitstreamFrom`: a bitstream buffer with a copy of
    /// `data`.
    ///
    /// # Panics
    ///
    /// Panics when `frame_count` is not positive, or `data` is empty.
    pub fn copy_bitstream_from(
        spec: AudioBufferSpec,
        data: &[u8],
        timestamp: TimeDelta,
        pool: Option<Arc<AudioBufferMemoryPool>>,
    ) -> Self {
        assert!(spec.frame_count > 0, "frame_count must be positive"); // Otherwise looks like an EOF buffer.
        assert!(!data.is_empty(), "data must not be empty");
        Self::from_allocated(
            Shape::from(spec),
            true,
            &[data],
            data.len(),
            timestamp,
            pool.as_ref(),
        )
    }

    /// `AudioBuffer::CreateBuffer`: a buffer of zeroed memory.
    ///
    /// # Panics
    ///
    /// Panics when `frame_count` is not positive.
    pub fn create_buffer(spec: AudioBufferSpec, pool: Option<Arc<AudioBufferMemoryPool>>) -> Self {
        assert!(spec.frame_count > 0, "frame_count must be positive"); // Otherwise looks like an EOF buffer.
        Self::from_allocated(Shape::from(spec), true, &[], 0, NO_TIMESTAMP, pool.as_ref())
    }

    /// `AudioBuffer::CreateBitstreamBuffer`: a bitstream buffer of
    /// `data_size` zeroed bytes.
    ///
    /// # Panics
    ///
    /// Panics when `frame_count` is not positive.
    pub fn create_bitstream_buffer(
        spec: AudioBufferSpec,
        data_size: usize,
        pool: Option<Arc<AudioBufferMemoryPool>>,
    ) -> Self {
        assert!(spec.frame_count > 0, "frame_count must be positive"); // Otherwise looks like an EOF buffer.
        Self::from_allocated(
            Shape::from(spec),
            true,
            &[],
            data_size,
            NO_TIMESTAMP,
            pool.as_ref(),
        )
    }

    /// `AudioBuffer::CreateEmptyBuffer`: a float buffer with no memory. Reads
    /// give silence.
    ///
    /// # Panics
    ///
    /// Panics when `frame_count` is not positive.
    pub fn create_empty_buffer(
        channel_layout: ChannelLayout,
        channel_count: i32,
        sample_rate: i32,
        frame_count: i32,
        timestamp: TimeDelta,
    ) -> Self {
        assert!(frame_count > 0, "frame_count must be positive"); // Otherwise looks like an EOF buffer.
        Self::from_allocated(
            Shape {
                sample_format: SampleFormat::F32,
                channel_layout,
                channel_count,
                sample_rate,
                frame_count,
            },
            false,
            &[],
            0,
            timestamp,
            None,
        )
    }

    /// `AudioBuffer::CreateFromExternalMemory`: a buffer over `external_memory`.
    ///
    /// # Panics
    ///
    /// Panics when the memory does not hold the frames, or does not match the
    /// sample format, as the C++ `CHECK`s do.
    pub fn create_from_external_memory(
        spec: AudioBufferSpec,
        timestamp: TimeDelta,
        external_memory: Box<dyn ExternalMemory>,
    ) -> Self {
        assert!(spec.frame_count > 0, "frame_count must be positive");
        Self::from_external(Shape::from(spec), timestamp, external_memory)
    }

    /// `AudioBuffer::CreateEOSBuffer`: the end-of-stream buffer.
    pub fn create_eos_buffer() -> Self {
        Self::from_allocated(
            Shape {
                sample_format: SampleFormat::Unknown,
                channel_layout: ChannelLayout::None,
                channel_count: 0,
                sample_rate: 0,
                frame_count: 0,
            },
            false,
            &[],
            0,
            NO_TIMESTAMP,
            None,
        )
    }

    /// `AudioBuffer::WrapOrCopyToAudioBus`: an `AudioBus` with the frames of
    /// `buffer`. The frames are always copied. See the module documentation.
    ///
    /// # Panics
    ///
    /// Panics when the buffer has no channels or no frames.
    pub fn wrap_or_copy_to_audio_bus(buffer: &AudioBuffer) -> AudioBus<'static> {
        let channels = buffer.channel_count();
        let frames = buffer.frame_count();
        assert!(channels > 0);
        assert!(frames > 0);
        let mut audio_bus = if buffer.is_bitstream_format() {
            AudioBus::create_bitstream(channels, frames)
        } else {
            AudioBus::create(channels, frames)
        };
        buffer.read_frames(frames, 0, 0, &mut audio_bus);
        audio_bus
    }

    /// `AudioBuffer::ExternalMemory` allocation for a buffer of `size` bytes,
    /// from `pool` when there is one (`AllocateMemory` otherwise).
    fn allocate(size: usize, pool: Option<&Arc<AudioBufferMemoryPool>>) -> Box<dyn ExternalMemory> {
        match pool {
            Some(pool) => Box::new(AudioBufferMemoryPool::create_buffer(pool, size)),
            None => Box::new(SelfOwnedMemory(AlignedBytes::zeroed(
                size,
                CHANNEL_ALIGNMENT,
            ))),
        }
    }

    /// The constructor that allocates the memory, and copies `data` into it
    /// when `create_buffer` is true (`AudioBuffer(PassKey, ..., create_buffer,
    /// data, data_size, timestamp, pool)`).
    fn from_allocated(
        shape: Shape,
        create_buffer: bool,
        data: &[&[u8]],
        data_size: usize,
        timestamp: TimeDelta,
        pool: Option<&Arc<AudioBufferMemoryPool>>,
    ) -> Self {
        let Shape {
            sample_format,
            channel_layout,
            channel_count,
            sample_rate,
            frame_count,
        } = shape;
        let end_of_stream = !create_buffer && data.is_empty() && frame_count == 0;
        let duration = if end_of_stream {
            TimeDelta::ZERO
        } else {
            calculate_duration(frame_count, sample_rate)
        };
        let mut buffer = Self {
            sample_format,
            channel_layout,
            channel_count,
            sample_rate,
            adjusted_frame_count: frame_count,
            end_of_stream,
            timestamp,
            duration,
            data_size,
            data: None,
            channel_spans: Vec::new(),
        };

        assert!(channel_count >= 0);
        assert!(channel_count <= limits::MAX_CHANNELS);
        assert!(frame_count >= 0);
        assert!(
            channel_layout == ChannelLayout::Discrete
                || channel_layout_to_channel_count(channel_layout) == channel_count
        );
        let bytes_per_channel = sample_format_to_bytes_per_channel(sample_format) as usize;
        let channel_alignment = pool.map_or(CHANNEL_ALIGNMENT, |p| p.channel_alignment());
        assert!(bytes_per_channel <= channel_alignment);
        if !create_buffer {
            return buffer;
        }
        assert!(sample_format != SampleFormat::Unknown);
        let frames = frame_count as usize;
        let channels = channel_count as usize;

        if sample_format == SampleFormat::IecDts {
            // The IEC-61937 burst has a fixed size, which can be larger than
            // the data it was given.
            let forced_data_size = checked_mul(checked_mul(frames, bytes_per_channel), channels);
            assert!(data_size <= forced_data_size);
            buffer.data_size = forced_data_size;
            let mut memory = Self::allocate(forced_data_size, pool);
            buffer.channel_spans.push((0, forced_data_size));
            let span = memory.span_mut();
            if data.is_empty() {
                span.fill(0);
            } else {
                assert_eq!(data.len(), 1);
                assert_eq!(data[0].len(), data_size);
                let (portion, zero_portion) = span.split_at_mut(data_size);
                portion.copy_from_slice(data[0]);
                zero_portion.fill(0);
            }
            buffer.data = Some(memory);
            return buffer;
        }

        let data_size_per_channel = checked_mul(frames, bytes_per_channel);
        if is_planar(sample_format) {
            debug_assert!(!buffer.is_bitstream_format());
            if !data.is_empty() {
                assert_eq!(data.len(), channels);
            }
            let block_size_per_channel =
                data_size_per_channel.div_ceil(channel_alignment) * channel_alignment;
            assert!(block_size_per_channel >= data_size_per_channel);
            buffer.data_size = checked_mul(channels, block_size_per_channel);
            let mut memory = Self::allocate(buffer.data_size, pool);
            let mut start = 0usize;
            for ch in 0..channels {
                let channel_start = start;
                start += block_size_per_channel;
                let span = memory.span_mut();
                let block = &mut span[channel_start..channel_start + block_size_per_channel];
                let (channel, padding) = block.split_at_mut(data_size_per_channel);
                match data.get(ch) {
                    Some(source) => {
                        assert_eq!(source.len(), data_size_per_channel);
                        channel.copy_from_slice(source);
                    }
                    None => channel.fill(0),
                }
                padding.fill(0);
                buffer
                    .channel_spans
                    .push((channel_start, data_size_per_channel));
            }
            assert_eq!(start, memory.span().len());
            buffer.data = Some(memory);
            return buffer;
        }

        if is_bitstream_format(sample_format) {
            debug_assert!(buffer.data_size > 0);
        } else {
            assert!(is_interleaved(sample_format));
            buffer.data_size = checked_mul(data_size_per_channel, channels);
        }
        let mut memory = Self::allocate(buffer.data_size, pool);
        buffer.channel_spans.push((0, buffer.data_size));
        if data.is_empty() {
            memory.span_mut().fill(0);
        } else {
            assert_eq!(data.len(), 1);
            assert_eq!(data[0].len(), buffer.data_size);
            memory.span_mut().copy_from_slice(data[0]);
        }
        buffer.data = Some(memory);
        buffer
    }

    /// The constructor over external memory (`AudioBuffer(PassKey, ...,
    /// external_memory)`).
    fn from_external(
        shape: Shape,
        timestamp: TimeDelta,
        external_memory: Box<dyn ExternalMemory>,
    ) -> Self {
        let Shape {
            sample_format,
            channel_layout,
            channel_count,
            sample_rate,
            frame_count,
        } = shape;
        assert!(channel_count >= 0);
        assert!(channel_count <= limits::MAX_CHANNELS);
        assert!(frame_count >= 0);
        assert!(sample_format != SampleFormat::Unknown);
        assert!(
            channel_layout == ChannelLayout::Discrete
                || channel_layout_to_channel_count(channel_layout) == channel_count
        );
        let bytes_per_channel = sample_format_to_bytes_per_channel(sample_format) as usize;
        let frames = frame_count as usize;
        let channels = channel_count as usize;
        let memory_len = external_memory.span().len();
        let mut buffer = Self {
            sample_format,
            channel_layout,
            channel_count,
            sample_rate,
            adjusted_frame_count: frame_count,
            end_of_stream: false,
            timestamp,
            duration: calculate_duration(frame_count, sample_rate),
            data_size: 0,
            data: Some(external_memory),
            channel_spans: Vec::new(),
        };

        if is_bitstream_format(sample_format) {
            buffer.data_size = memory_len;
            if sample_format == SampleFormat::IecDts {
                buffer.data_size = checked_mul(checked_mul(frames, bytes_per_channel), channels);
                assert!(memory_len >= buffer.data_size);
            }
            assert!(buffer.data_size > 0);
            buffer.channel_spans.push((0, buffer.data_size));
            return buffer;
        }

        let data_size_per_channel = checked_mul(frames, bytes_per_channel);
        buffer.data_size = checked_mul(channels, data_size_per_channel);
        assert!(memory_len >= buffer.data_size);
        let address = buffer.span_bytes().as_ptr() as usize;
        assert!(
            address.is_multiple_of(bytes_per_channel),
            "AudioBuffer: misaligned memory"
        );
        if is_interleaved(sample_format) {
            buffer.channel_spans.push((0, buffer.data_size));
            return buffer;
        }
        // Planar: the channels follow each other.
        assert!(is_planar(sample_format), "unknown sample format");
        for i in 0..channels {
            buffer
                .channel_spans
                .push((i * data_size_per_channel, data_size_per_channel));
        }
        buffer
    }

    /// The whole memory, or nothing when there is none.
    fn span_bytes(&self) -> &[u8] {
        match &self.data {
            Some(memory) => memory.span(),
            None => &[],
        }
    }

    /// The whole memory, mutable, or nothing when there is none.
    fn span_bytes_mut(&mut self) -> &mut [u8] {
        match &mut self.data {
            Some(memory) => memory.span_mut(),
            None => &mut [],
        }
    }

    /// The bytes of channel `index` (`channel_spans_[index]`).
    fn channel_bytes(&self, index: usize) -> &[u8] {
        let (start, len) = self.channel_spans[index];
        &self.span_bytes()[start..start + len]
    }

    /// `AudioBuffer::AdjustSampleRate`: changes the sample rate, and the
    /// duration with it.
    pub fn adjust_sample_rate(&mut self, sample_rate: i32) {
        debug_assert!(!self.end_of_stream);
        self.sample_rate = sample_rate;
        self.duration = calculate_duration(self.adjusted_frame_count, self.sample_rate);
    }

    /// `AudioBuffer::ReadFrames`: copies `frames_to_copy` frames from frame
    /// `source_frame_offset` of this buffer, to frame `dest_frame_offset` of
    /// `dest`. The samples are converted to float. A buffer with no memory
    /// writes silence.
    ///
    /// # Panics
    ///
    /// Panics when the ranges do not fit, the channel counts or formats do
    /// not match, or the sample format is not supported.
    pub fn read_frames(
        &self,
        frames_to_copy: i32,
        source_frame_offset: i32,
        dest_frame_offset: i32,
        dest: &mut AudioBus<'_>,
    ) {
        debug_assert!(!self.end_of_stream());
        assert_eq!(dest.channels(), self.channel_count);
        assert!(
            i64::from(source_frame_offset) + i64::from(frames_to_copy)
                <= i64::from(self.adjusted_frame_count)
        );
        assert!(
            i64::from(dest_frame_offset) + i64::from(frames_to_copy) <= i64::from(dest.frames())
        );
        assert_eq!(dest.is_bitstream_format(), self.is_bitstream_format());

        if self.is_bitstream_format() {
            assert_eq!(source_frame_offset, 0);
            assert!(dest_frame_offset == 0 || dest_frame_offset == dest.get_bitstream_frames());
            let append_data = dest_frame_offset == dest.get_bitstream_frames();
            let dest_size = if append_data {
                dest.bitstream_data().len()
            } else {
                0
            };
            let new_dest_size = dest_size + self.data_size();
            dest.set_bitstream_size(new_dest_size);
            dest.bitstream_data_mut()[dest_size..new_dest_size]
                .copy_from_slice(&self.channel_bytes(0)[..self.data_size()]);
            dest.set_bitstream_frames(to_usize(dest_frame_offset) + to_usize(self.frame_count()));
            return;
        }

        if self.data.is_none() {
            dest.zero_frames_partial(dest_frame_offset, frames_to_copy);
            return;
        }

        let dest_offset = to_usize(dest_frame_offset);
        let source_offset = to_usize(source_frame_offset);
        let frames = to_usize(frames_to_copy);
        match self.sample_format {
            SampleFormat::PlanarF32 => {
                self.planar_read::<Float32>(dest, dest_offset, source_offset, frames)
            }
            SampleFormat::PlanarU8 => {
                self.planar_read::<UnsignedInt8>(dest, dest_offset, source_offset, frames)
            }
            SampleFormat::PlanarS16 => {
                self.planar_read::<SignedInt16>(dest, dest_offset, source_offset, frames)
            }
            SampleFormat::PlanarS32 => {
                self.planar_read::<SignedInt32>(dest, dest_offset, source_offset, frames)
            }
            _ => {
                let channels = to_usize(self.channel_count);
                let sample_offset = checked_mul(source_offset, channels);
                let sample_count = checked_mul(frames, channels);
                let bytes = self.channel_bytes(0);
                match self.sample_format {
                    SampleFormat::F32 => dest.from_interleaved_partial::<Float32>(
                        &read_samples::<f32>(bytes, sample_offset, sample_count),
                        dest_offset,
                    ),
                    SampleFormat::U8 => dest.from_interleaved_partial::<UnsignedInt8>(
                        &read_samples::<u8>(bytes, sample_offset, sample_count),
                        dest_offset,
                    ),
                    SampleFormat::S16 => dest.from_interleaved_partial::<SignedInt16>(
                        &read_samples::<i16>(bytes, sample_offset, sample_count),
                        dest_offset,
                    ),
                    SampleFormat::S24 | SampleFormat::S32 => dest
                        .from_interleaved_partial::<SignedInt32>(
                            &read_samples::<i32>(bytes, sample_offset, sample_count),
                            dest_offset,
                        ),
                    _ => panic!("Unsupported audio sample type: {:?}", self.sample_format),
                }
            }
        }
    }

    /// `PlanarRead<SampleTypeTraits>`: converts the planar samples of every
    /// channel to float.
    fn planar_read<T: SampleTypeTraits>(
        &self,
        dest: &mut AudioBus<'_>,
        dest_offset: usize,
        source_offset: usize,
        frames: usize,
    ) {
        assert_eq!(dest.channels(), self.channel_count);
        for ch in 0..self.channel_count {
            let source = read_samples::<T::ValueType>(
                self.channel_bytes(ch as usize),
                source_offset,
                frames,
            );
            let dest_channel = dest.channel_mut(ch);
            let out = &mut dest_channel[dest_offset..dest_offset + frames];
            for (sample, value) in out.iter_mut().zip(source) {
                *sample = T::to_float(value);
            }
        }
    }

    /// `AudioBuffer::TrimStart`: removes frames from the start, without
    /// moving the data.
    pub fn trim_start(&mut self, frames_to_trim: i32) {
        self.trim_frames(frames_to_trim, TrimMode::FromStart);
    }

    /// `AudioBuffer::TrimEnd`: removes frames from the end.
    pub fn trim_end(&mut self, frames_to_trim: i32) {
        self.trim_frames(frames_to_trim, TrimMode::FromEnd);
    }

    /// `AudioBuffer::TrimFrames`.
    fn trim_frames(&mut self, frames_to_trim: i32, mode: TrimMode) {
        assert!(frames_to_trim >= 0);
        assert!(frames_to_trim <= self.adjusted_frame_count);
        if self.is_bitstream_format() {
            // Bitstream buffers are not trimmed. The C++ logs an error here.
            return;
        }
        self.adjusted_frame_count -= frames_to_trim;
        self.duration = calculate_duration(self.adjusted_frame_count, self.sample_rate);
        if self.channel_spans.is_empty() {
            return;
        }
        let bytes_per_channel = sample_format_to_bytes_per_channel(self.sample_format) as usize;
        let mut new_size = to_usize(self.adjusted_frame_count) * bytes_per_channel;
        if !is_planar(self.sample_format) {
            assert!(is_interleaved(self.sample_format));
            assert_eq!(self.channel_spans.len(), 1);
            new_size *= to_usize(self.channel_count);
        }
        for span in &mut self.channel_spans {
            let (start, len) = *span;
            *span = match mode {
                TrimMode::FromStart => (start + len - new_size, new_size),
                TrimMode::FromEnd => (start, new_size),
            };
        }
    }

    /// `AudioBuffer::TrimRange`: removes frames `[start, end)`. The frames
    /// after `end` move down to `start`.
    pub fn trim_range(&mut self, start: i32, end: i32) {
        assert!(start >= 0);
        assert!(end <= self.adjusted_frame_count);
        assert!(start <= end);
        if start == 0 {
            self.trim_start(end);
            return;
        }
        if self.is_bitstream_format() {
            // Bitstream buffers are not trimmed. The C++ logs an error here.
            return;
        }
        let frames_to_trim = to_usize(end - start);
        assert!(frames_to_trim <= to_usize(self.adjusted_frame_count));
        let bytes_per_channel = sample_format_to_bytes_per_channel(self.sample_format) as usize;
        let frames_to_copy = if self.data.is_some() {
            to_usize(self.adjusted_frame_count - end)
        } else {
            0
        };
        if frames_to_copy > 0 {
            let start_frame = to_usize(start);
            let end_frame = to_usize(end);
            match self.sample_format {
                SampleFormat::PlanarU8
                | SampleFormat::PlanarS16
                | SampleFormat::PlanarF32
                | SampleFormat::PlanarS32 => {
                    let memory_size = bytes_per_channel * frames_to_copy;
                    let start_offset = start_frame * bytes_per_channel;
                    let end_offset = end_frame * bytes_per_channel;
                    let spans = self.channel_spans.clone();
                    for (channel_start, _) in spans {
                        self.span_bytes_mut().copy_within(
                            channel_start + end_offset..channel_start + end_offset + memory_size,
                            channel_start + start_offset,
                        );
                    }
                }
                SampleFormat::U8
                | SampleFormat::S16
                | SampleFormat::S24
                | SampleFormat::S32
                | SampleFormat::F32 => {
                    let frame_size = to_usize(self.channel_count) * bytes_per_channel;
                    let copy_size = frames_to_copy * frame_size;
                    let (channel_start, _) = self.channel_spans[0];
                    self.span_bytes_mut().copy_within(
                        channel_start + end_frame * frame_size
                            ..channel_start + end_frame * frame_size + copy_size,
                        channel_start + start_frame * frame_size,
                    );
                }
                _ => panic!("Invalid sample format!"),
            }
        } else {
            assert_eq!(frames_to_copy, 0);
        }
        self.trim_end(end - start);
    }

    /// `AudioBuffer::IsBitstreamFormat`.
    pub fn is_bitstream_format(&self) -> bool {
        is_bitstream_format(self.sample_format)
    }

    /// `AudioBuffer::channel_count`.
    pub fn channel_count(&self) -> i32 {
        self.channel_count
    }

    /// `AudioBuffer::frame_count`: the frames that are left after trims.
    pub fn frame_count(&self) -> i32 {
        self.adjusted_frame_count
    }

    /// `AudioBuffer::sample_rate`.
    pub fn sample_rate(&self) -> i32 {
        self.sample_rate
    }

    /// `AudioBuffer::sample_format`.
    pub fn sample_format(&self) -> SampleFormat {
        self.sample_format
    }

    /// `AudioBuffer::channel_layout`.
    pub fn channel_layout(&self) -> ChannelLayout {
        self.channel_layout
    }

    /// `AudioBuffer::timestamp`.
    pub fn timestamp(&self) -> TimeDelta {
        self.timestamp
    }

    /// `AudioBuffer::duration`.
    pub fn duration(&self) -> TimeDelta {
        self.duration
    }

    /// `AudioBuffer::set_timestamp`.
    pub fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.timestamp = timestamp;
    }

    /// `AudioBuffer::end_of_stream`.
    pub fn end_of_stream(&self) -> bool {
        self.end_of_stream
    }

    /// `AudioBuffer::bitstream_data`.
    ///
    /// # Panics
    ///
    /// Panics when the buffer is not a bitstream with memory.
    pub fn bitstream_data(&self) -> &[u8] {
        assert!(!self.end_of_stream);
        assert!(self.is_bitstream_format());
        assert!(self.data.is_some());
        assert_eq!(self.channel_spans.len(), 1);
        self.channel_bytes(0)
    }

    /// `AudioBuffer::bitstream_data`, for writing.
    ///
    /// # Panics
    ///
    /// As [`AudioBuffer::bitstream_data`].
    pub fn bitstream_data_mut(&mut self) -> &mut [u8] {
        assert!(!self.end_of_stream);
        assert!(self.is_bitstream_format());
        assert!(self.data.is_some());
        assert_eq!(self.channel_spans.len(), 1);
        let (start, len) = self.channel_spans[0];
        &mut self.span_bytes_mut()[start..start + len]
    }

    /// `AudioBuffer::interleaved_data`.
    ///
    /// # Panics
    ///
    /// Panics when the buffer is not interleaved with memory.
    pub fn interleaved_data(&self) -> &[u8] {
        assert!(!self.end_of_stream);
        assert!(is_interleaved(self.sample_format));
        assert!(self.data.is_some());
        assert_eq!(self.channel_spans.len(), 1);
        self.channel_bytes(0)
    }

    /// `AudioBuffer::interleaved_data`, for writing.
    ///
    /// # Panics
    ///
    /// As [`AudioBuffer::interleaved_data`].
    pub fn interleaved_data_mut(&mut self) -> &mut [u8] {
        assert!(!self.end_of_stream);
        assert!(is_interleaved(self.sample_format));
        assert!(self.data.is_some());
        assert_eq!(self.channel_spans.len(), 1);
        let (start, len) = self.channel_spans[0];
        &mut self.span_bytes_mut()[start..start + len]
    }

    /// `AudioBuffer::IsCompatibleSampleFormat<SampleType>`: whether `T` is the
    /// sample type of `format`. `f32`, `i16`, `i32` and `u8` are the sample
    /// types, and `i32` also holds 24-bit samples. Other types are not.
    pub fn is_compatible_sample_format<T: 'static>(format: SampleFormat) -> bool {
        is_compatible_with::<T>(format)
    }

    /// `AudioBuffer::interleaved_data_cast<SampleType>`: the interleaved
    /// samples, as a copy.
    ///
    /// # Panics
    ///
    /// Panics when `T` is not the sample type of the buffer, or the buffer is
    /// not interleaved with memory.
    pub fn interleaved_data_cast<T: SampleValue + 'static>(&self) -> Vec<T> {
        assert!(is_compatible_with::<T>(self.sample_format));
        let bytes = self.interleaved_data();
        read_samples::<T>(bytes, 0, bytes.len() / T::SIZE)
    }

    /// Writes `samples` to the interleaved samples, from the start. Samples
    /// past `samples.len()` are not changed.
    ///
    /// # Panics
    ///
    /// As [`AudioBuffer::interleaved_data_cast`], and when `samples` is longer
    /// than the buffer.
    pub fn update_interleaved_cast<T: SampleValue + 'static>(&mut self, samples: &[T]) {
        assert!(is_compatible_with::<T>(self.sample_format));
        let bytes = self.interleaved_data_mut();
        assert!(samples.len() * T::SIZE <= bytes.len());
        write_samples(bytes, 0, samples);
    }

    /// `AudioBuffer::planar_data`: one slice per channel.
    ///
    /// # Panics
    ///
    /// Panics when the buffer is not planar with memory.
    pub fn planar_data(&self) -> Vec<&[u8]> {
        assert!(!self.end_of_stream);
        assert!(is_planar(self.sample_format));
        assert!(self.data.is_some());
        assert_eq!(self.channel_spans.len(), to_usize(self.channel_count));
        (0..self.channel_spans.len())
            .map(|index| self.channel_bytes(index))
            .collect()
    }

    /// `AudioBuffer::planar_channel`: the bytes of channel `channel`.
    ///
    /// # Panics
    ///
    /// As [`AudioBuffer::planar_data`], and when `channel` is out of range.
    pub fn planar_channel(&self, channel: usize) -> &[u8] {
        assert!(!self.end_of_stream);
        assert!(is_planar(self.sample_format));
        assert!(self.data.is_some());
        assert!(channel < self.channel_spans.len());
        self.channel_bytes(channel)
    }

    /// `AudioBuffer::planar_channel`, for writing.
    ///
    /// # Panics
    ///
    /// As [`AudioBuffer::planar_channel`].
    pub fn planar_channel_mut(&mut self, channel: usize) -> &mut [u8] {
        assert!(!self.end_of_stream);
        assert!(is_planar(self.sample_format));
        assert!(self.data.is_some());
        assert!(channel < self.channel_spans.len());
        let (start, len) = self.channel_spans[channel];
        &mut self.span_bytes_mut()[start..start + len]
    }

    /// `AudioBuffer::planar_channel_cast<SampleType>`: the samples of channel
    /// `channel`, as a copy.
    ///
    /// # Panics
    ///
    /// As [`AudioBuffer::planar_channel`], and when `T` is not the sample type
    /// of the buffer.
    pub fn planar_channel_cast<T: SampleValue + 'static>(&self, channel: usize) -> Vec<T> {
        assert!(is_compatible_with::<T>(self.sample_format));
        let bytes = self.planar_channel(channel);
        read_samples::<T>(bytes, 0, bytes.len() / T::SIZE)
    }

    /// Writes `samples` to channel `channel`, from the start. Samples past
    /// `samples.len()` are not changed.
    ///
    /// # Panics
    ///
    /// As [`AudioBuffer::planar_channel_cast`], and when `samples` is longer
    /// than the channel.
    pub fn update_planar_channel_cast<T: SampleValue + 'static>(
        &mut self,
        channel: usize,
        samples: &[T],
    ) {
        assert!(is_compatible_with::<T>(self.sample_format));
        let bytes = self.planar_channel_mut(channel);
        assert!(samples.len() * T::SIZE <= bytes.len());
        write_samples(bytes, 0, samples);
    }

    /// `AudioBuffer::data_size`: the bytes of the data.
    pub fn data_size(&self) -> usize {
        self.data_size
    }
}

/// Whether `format` is a compressed bitstream (`media::IsBitstream`).
fn is_bitstream_format(format: SampleFormat) -> bool {
    is_bitstream(format)
}

/// `TrimMode`: which end of the buffer a trim removes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrimMode {
    FromStart,
    FromEnd,
}

impl From<AudioBufferSpec> for Shape {
    fn from(spec: AudioBufferSpec) -> Self {
        Self {
            sample_format: spec.sample_format,
            channel_layout: spec.channel_layout,
            channel_count: spec.channel_count,
            sample_rate: spec.sample_rate,
            frame_count: spec.frame_count,
        }
    }
}

/// `base::checked_cast<size_t>`.
///
/// # Panics
///
/// Panics when `value` is negative.
fn to_usize(value: i32) -> usize {
    usize::try_from(value).unwrap_or_else(|_| panic!("AudioBuffer: negative size or index"))
}

#[cfg(test)]
#[path = "audio_buffer_tests.rs"]
mod tests;
