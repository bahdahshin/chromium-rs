// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_bus.h` and `media/base/audio_bus.cc`.
//!
//! `AudioBus` owns its channel memory, or it wraps memory the caller owns
//! (`'a`). Owned channels start at a 16-byte aligned address, found from the
//! address of the `Vec`, without `unsafe`.
//!
//! The sample conversions of `audio_sample_types.h` are not ported. The
//! [`SampleTypeTraits`] trait takes their place, and the methods that take a
//! sample type are generic over it.

use crate::audio_parameters::AudioParameters;
use crate::limits;

/// `AudioBus::kChannelAlignment`: the guaranteed alignment of each channel.
pub const CHANNEL_ALIGNMENT: usize = 16;

/// Bytes per `f32`, the element of the channel memory.
const FLOAT_SIZE: usize = std::mem::size_of::<f32>();

/// A sample value stored in interleaved memory. `read` and `write` use the
/// native byte order, as the C++ reinterpretation does.
pub trait SampleValue: Copy + Default {
    /// The size of one value in bytes.
    const SIZE: usize;
    /// Reads one value from the first `SIZE` bytes of `bytes`.
    fn read(bytes: &[u8]) -> Self;
    /// Writes the value into the first `SIZE` bytes of `out`.
    fn write(self, out: &mut [u8]);
}

macro_rules! sample_value {
    ($($ty:ty),*) => {$(
        impl SampleValue for $ty {
            const SIZE: usize = std::mem::size_of::<$ty>();
            fn read(bytes: &[u8]) -> Self {
                let mut array = [0u8; std::mem::size_of::<$ty>()];
                array.copy_from_slice(&bytes[..Self::SIZE]);
                <$ty>::from_ne_bytes(array)
            }
            fn write(self, out: &mut [u8]) {
                out[..Self::SIZE].copy_from_slice(&self.to_ne_bytes());
            }
        }
    )*};
}
sample_value!(u8, i16, i32, f32);

/// The conversion of one sample type, which stands in for the
/// `SampleTypeTraits` of `audio_sample_types.h`.
pub trait SampleTypeTraits {
    /// The stored sample type.
    type ValueType: SampleValue;
    /// Converts a stored sample to a float.
    fn to_float(value: Self::ValueType) -> f32;
    /// Converts a float to a stored sample.
    fn from_float(value: f32) -> Self::ValueType;
}

/// `media::IsValidChannelCount` (`IsValidChannelCount` in `audio_bus.cc`).
///
/// # Panics
///
/// Panics when `channels` is not positive, as the C++ `CHECK` does.
fn is_valid_channel_count(channels: i32) -> bool {
    assert!(channels > 0);
    usize::try_from(channels).is_ok_and(|c| c <= limits::MAX_CHANNELS as usize)
}

/// `AlignFramesUp`: the frame count rounded up so that each channel starts
/// aligned.
fn align_frames_up(frames: usize) -> usize {
    const ALIGNMENT_FRAMES: usize = CHANNEL_ALIGNMENT / FLOAT_SIZE;
    frames.div_ceil(ALIGNMENT_FRAMES) * ALIGNMENT_FRAMES
}

/// `CalculateMemorySizeInternal`: the bytes for `channels` channels of
/// `frames` frames, or `None` on overflow.
fn calculate_memory_size_internal(channels: usize, frames: usize) -> Option<usize> {
    channels
        .checked_mul(align_frames_up(frames))?
        .checked_mul(FLOAT_SIZE)
}

/// Whether `address` is a multiple of [`CHANNEL_ALIGNMENT`].
fn is_aligned_address(address: usize) -> bool {
    address.is_multiple_of(CHANNEL_ALIGNMENT)
}

/// Allocates `total` floats plus the padding to reach an aligned address.
/// Returns the vector, with its length set to `offset + total`, and `offset`
/// in floats. `None` when the allocation fails.
fn aligned_floats(total: usize) -> Option<(Vec<f32>, usize)> {
    let padded = total.checked_add(CHANNEL_ALIGNMENT / FLOAT_SIZE - 1)?;
    let mut data: Vec<f32> = Vec::new();
    data.try_reserve_exact(padded).ok()?;
    let address = data.as_ptr() as usize;
    // Padding in bytes, then in floats. A `Vec<f32>` is 4-byte aligned, so the
    // padding is a whole number of floats.
    let padding_bytes = (CHANNEL_ALIGNMENT - address % CHANNEL_ALIGNMENT) % CHANNEL_ALIGNMENT;
    let offset = padding_bytes / FLOAT_SIZE;
    data.resize(offset + total, 0.0);
    Some((data, offset))
}

/// The sum of `index` and `count`, as the C++ `CheckAdd(...).ValueOrDie()`.
///
/// # Panics
///
/// Panics on overflow.
fn check_add(count: usize, offset: usize) -> usize {
    count
        .checked_add(offset)
        .unwrap_or_else(|| panic!("AudioBus: frame offset overflows"))
}

/// `base::checked_cast<size_t>`.
///
/// # Panics
///
/// Panics when `value` is negative.
fn to_size(value: i32) -> usize {
    usize::try_from(value).unwrap_or_else(|_| panic!("AudioBus: negative size or index"))
}

/// `vector_math::FCLAMP`: clamps to [-1, 1], and maps NaN to silence.
fn fclamp(src: &[f32], dest: &mut [f32]) {
    if src.is_empty() {
        return;
    }
    assert_eq!(src.len(), dest.len());
    for (out, &sample) in dest.iter_mut().zip(src) {
        let temp = if sample.is_nan() { 0.0 } else { sample };
        *out = temp.clamp(-1.0, 1.0);
    }
}

/// `media::AudioBus`: planar float audio, or the bytes of a compressed
/// bitstream.
pub struct AudioBus<'a> {
    /// `channels_`.
    channels: i32,
    /// `frames_`.
    frames: usize,
    is_bitstream_format: bool,
    /// `is_wrapper_`: set by `create_wrapper`, which is set up later.
    is_wrapper: bool,
    /// Owned PCM memory, with channel blocks `align_frames_up(frames)` apart,
    /// starting at `data_offset`.
    data: Vec<f32>,
    data_offset: usize,
    /// For each channel, the index of its block in `data`.
    channel_block: Vec<usize>,
    /// Channel views of a wrapper. Empty for owned memory.
    channel_views: Vec<&'a mut [f32]>,
    /// `reserved_memory_`: the bytes of a bitstream, when owned.
    reserved_bytes: Vec<u8>,
    /// `bitstream_data_`: the used part of the reserved bytes.
    bitstream_data_size: usize,
    /// `bitstream_frames_`.
    bitstream_frames: usize,
    /// `wrapped_data_deleter_cb_`, run on drop.
    wrapped_data_deleter: Option<Box<dyn FnOnce() + 'a>>,
}

impl Drop for AudioBus<'_> {
    fn drop(&mut self) {
        if let Some(deleter) = self.wrapped_data_deleter.take() {
            deleter();
        }
    }
}

impl<'a> AudioBus<'a> {
    /// The owned bus of `channels` by `frames`, with the given format.
    fn new_owned(channels: i32, frames: i32, is_bitstream_format: bool) -> Self {
        assert!(is_valid_channel_count(channels));
        let frames = to_size(frames);
        assert!(frames > 0);
        let channel_count = to_size(channels);
        // Over-allocate so that each channel can start at an aligned address.
        let total_samples = channel_count
            .checked_mul(align_frames_up(frames))
            .unwrap_or_else(|| panic!("AudioBus: memory size overflows"));
        let (data, data_offset, reserved_bytes) = if is_bitstream_format {
            let bytes = total_samples
                .checked_mul(FLOAT_SIZE)
                .unwrap_or_else(|| panic!("AudioBus: memory size overflows"));
            (Vec::new(), 0, vec![0u8; bytes])
        } else {
            let (data, offset) = aligned_floats(total_samples)
                .unwrap_or_else(|| panic!("AudioBus: allocation failed"));
            (data, offset, Vec::new())
        };
        Self {
            channels,
            frames,
            is_bitstream_format,
            is_wrapper: false,
            data,
            data_offset,
            channel_block: (0..channel_count).collect(),
            channel_views: Vec::new(),
            reserved_bytes,
            bitstream_data_size: 0,
            bitstream_frames: 0,
            wrapped_data_deleter: None,
        }
    }

    /// `AudioBus::Create(channels, frames)`.
    ///
    /// # Panics
    ///
    /// Panics when the channel count is invalid, `frames` is not positive or
    /// the memory cannot be allocated, as the C++ `CHECK`s do.
    pub fn create(channels: i32, frames: i32) -> Self {
        Self::new_owned(channels, frames, false)
    }

    /// `AudioBus::CreateBitstream(channels, frames)`.
    ///
    /// # Panics
    ///
    /// As [`AudioBus::create`].
    pub fn create_bitstream(channels: i32, frames: i32) -> Self {
        Self::new_owned(channels, frames, true)
    }

    /// `AudioBus::Create(params)`: a bus for `params`, bitstream when
    /// `params` is.
    ///
    /// # Panics
    ///
    /// As [`AudioBus::create`].
    pub fn create_for_params(params: &AudioParameters) -> Self {
        Self::new_owned(
            params.channels(),
            params.frames_per_buffer(),
            params.is_bitstream_format(),
        )
    }

    /// `AudioBus::TryCreate(channels, frames)`: `None` instead of a crash on
    /// an invalid channel count, `frames` not positive, overflow or failure
    /// to allocate. Bitstream formats are not supported.
    pub fn try_create(channels: i32, frames: i32) -> Option<Self> {
        if channels <= 0 || !is_valid_channel_count(channels) || frames <= 0 {
            return None;
        }
        let frames = to_size(frames);
        let channel_count = to_size(channels);
        // The memory size, as CalculateMemorySizeInternal, in floats.
        let total_samples = calculate_memory_size_internal(channel_count, frames)? / FLOAT_SIZE;
        let (data, data_offset) = aligned_floats(total_samples)?;
        Some(Self {
            channels,
            frames,
            is_bitstream_format: false,
            is_wrapper: false,
            data,
            data_offset,
            channel_block: (0..channel_count).collect(),
            channel_views: Vec::new(),
            reserved_bytes: Vec::new(),
            bitstream_data_size: 0,
            bitstream_frames: 0,
            wrapped_data_deleter: None,
        })
    }

    /// `AudioBus::TryCreate(params)`: `None` for invalid or bitstream
    /// parameters.
    pub fn try_create_for_params(params: &AudioParameters) -> Option<Self> {
        if !params.is_valid() || params.is_bitstream_format() {
            return None;
        }
        Self::try_create(params.channels(), params.frames_per_buffer())
    }

    /// `AudioBus::CreateWrapper(channels)`: a bus with no frames yet. Set the
    /// frames with [`AudioBus::set_frames`] and the channels with
    /// [`AudioBus::set_channel_data`].
    ///
    /// # Panics
    ///
    /// Panics when the channel count is invalid.
    pub fn create_wrapper(channels: i32) -> Self {
        assert!(is_valid_channel_count(channels));
        let channel_count = to_size(channels);
        Self {
            channels,
            frames: 0,
            is_bitstream_format: false,
            is_wrapper: true,
            data: Vec::new(),
            data_offset: 0,
            channel_block: Vec::new(),
            channel_views: (0..channel_count)
                .map(|_| -> &'a mut [f32] { &mut [] })
                .collect(),
            reserved_bytes: Vec::new(),
            bitstream_data_size: 0,
            bitstream_frames: 0,
            wrapped_data_deleter: None,
        }
    }

    /// `AudioBus::WrapMemory(channels, frames, data)`: a bus over `data`,
    /// which must be aligned and hold [`AudioBus::calculate_memory_size`]
    /// bytes.
    ///
    /// # Panics
    ///
    /// Panics when `data` is not aligned or too small, as the C++ `CHECK`s do.
    pub fn wrap_memory(channels: i32, frames: i32, data: &'a mut [f32]) -> Self {
        // `data` must be aligned by CHANNEL_ALIGNMENT.
        assert!(is_aligned(data));
        let channel_count = to_size(channels);
        let frames = to_size(frames);
        assert!(is_valid_channel_count(channels));
        assert!(frames > 0);
        assert!(!data.is_empty());
        let required = calculate_memory_size_internal(channel_count, frames)
            .unwrap_or_else(|| panic!("AudioBus: memory size overflows"));
        assert!(data.len() * FLOAT_SIZE >= required);

        // The channels are views of `data`, `align_frames_up(frames)` apart.
        let stride = align_frames_up(frames);
        let mut channel_views = Vec::with_capacity(channel_count);
        let mut rest: &'a mut [f32] = data;
        for _ in 0..channel_count {
            let (block, tail) = rest.split_at_mut(stride);
            channel_views.push(block.split_at_mut(frames).0);
            rest = tail;
        }
        Self {
            channels,
            frames,
            is_bitstream_format: false,
            is_wrapper: false,
            data: Vec::new(),
            data_offset: 0,
            channel_block: Vec::new(),
            channel_views,
            reserved_bytes: Vec::new(),
            bitstream_data_size: 0,
            bitstream_frames: 0,
            wrapped_data_deleter: None,
        }
    }

    /// `AudioBus::WrapMemory(params, data)` for float memory. Only PCM
    /// parameters are supported. A bitstream format would need its float
    /// memory viewed as bytes, which safe Rust does not do.
    ///
    /// # Panics
    ///
    /// Panics when `params` is a bitstream format, or as
    /// [`AudioBus::wrap_memory`].
    pub fn wrap_memory_for_params(params: &AudioParameters, data: &'a mut [f32]) -> Self {
        assert!(!params.is_bitstream_format());
        Self::wrap_memory(params.channels(), params.frames_per_buffer(), data)
    }

    /// `AudioBus::CalculateMemorySize(channels, frames)`: the bytes of
    /// contiguous memory the channels need.
    ///
    /// # Panics
    ///
    /// Panics on overflow.
    pub fn calculate_memory_size(channels: i32, frames: i32) -> usize {
        calculate_memory_size_internal(to_size(channels), to_size(frames))
            .unwrap_or_else(|| panic!("AudioBus: memory size overflows"))
    }

    /// `AudioBus::CalculateMemorySize(params)`.
    ///
    /// # Panics
    ///
    /// Panics on overflow.
    pub fn calculate_memory_size_for_params(params: &AudioParameters) -> usize {
        Self::calculate_memory_size(params.channels(), params.frames_per_buffer())
    }

    /// `AudioBus::IsAligned(void*)`: whether `ptr` is aligned for channel data.
    pub fn is_aligned_ptr<T>(ptr: *const T) -> bool {
        is_aligned_address(ptr as usize)
    }

    /// `AudioBus::IsAligned(span<float>)`.
    pub fn is_aligned(span: &[f32]) -> bool {
        is_aligned(span)
    }

    /// `set_frames`: the frames of a wrapper.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a wrapper or `frames` is negative.
    pub fn set_frames(&mut self, frames: i32) {
        assert!(self.is_wrapper);
        self.frames = to_size(frames);
    }

    /// `SetChannelData`: the memory of one channel of a wrapper.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a wrapper, `set_frames` was not called, the
    /// size differs from the frames, `channel` is out of range, or `data` is not
    /// aligned.
    pub fn set_channel_data(&mut self, channel: i32, data: &'a mut [f32]) {
        assert!(self.is_wrapper);
        assert_ne!(self.frames, 0);
        assert_eq!(data.len(), self.frames);
        let index = to_size(channel);
        assert!(index < self.channel_views.len());
        assert!(is_aligned(data));
        if let Some(view) = self.channel_views.get_mut(index) {
            *view = data;
        }
    }

    /// `SetAllChannels`: the memory of every channel of a wrapper.
    ///
    /// # Panics
    ///
    /// Panics when the checks of [`AudioBus::set_channel_data`] fail for any
    /// channel, or the count differs from the channels.
    pub fn set_all_channels(&mut self, channels: Vec<&'a mut [f32]>) {
        assert!(self.is_wrapper);
        assert_ne!(self.frames, 0);
        assert!(!channels.is_empty());
        assert_eq!(channels.len(), self.channel_views.len());
        for channel in &channels {
            assert!(is_aligned(channel));
            assert_eq!(channel.len(), self.frames);
        }
        self.channel_views = channels;
    }

    /// `SetWrappedDataDeleter`: runs `deleter` when this bus is dropped.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a wrapper or a deleter is already set.
    pub fn set_wrapped_data_deleter(&mut self, deleter: Box<dyn FnOnce() + 'a>) {
        assert!(self.is_wrapper);
        assert!(self.wrapped_data_deleter.is_none());
        self.wrapped_data_deleter = Some(deleter);
    }

    /// `is_bitstream_format`.
    pub fn is_bitstream_format(&self) -> bool {
        self.is_bitstream_format
    }

    /// `SetBitstreamSize`: the bytes of bitstream data in use.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a bitstream or `data_size` is too large.
    pub fn set_bitstream_size(&mut self, data_size: usize) {
        assert!(self.is_bitstream_format);
        assert!(data_size <= self.reserved_bytes.len());
        self.bitstream_data_size = data_size;
    }

    /// `GetBitstreamFrames`.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a bitstream.
    pub fn get_bitstream_frames(&self) -> i32 {
        assert!(self.is_bitstream_format);
        // The C++ `size_t` converts to `int` by truncation.
        self.bitstream_frames as i32
    }

    /// `SetBitstreamFrames`.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a bitstream.
    pub fn set_bitstream_frames(&mut self, frames: usize) {
        assert!(self.is_bitstream_format);
        self.bitstream_frames = frames;
    }

    /// `bitstream_data()`: the bitstream bytes in use.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a bitstream.
    pub fn bitstream_data(&self) -> &[u8] {
        assert!(self.is_bitstream_format);
        &self.reserved_bytes[..self.bitstream_data_size]
    }

    /// `bitstream_data()` for writing.
    ///
    /// # Panics
    ///
    /// Panics when the bus is not a bitstream.
    pub fn bitstream_data_mut(&mut self) -> &mut [u8] {
        assert!(self.is_bitstream_format);
        let size = self.bitstream_data_size;
        &mut self.reserved_bytes[..size]
    }

    /// The index in `data` of the first sample of logical channel `channel`.
    fn owned_range(&self, channel: usize) -> std::ops::Range<usize> {
        let block = self.channel_block[channel];
        let start = self.data_offset + block * align_frames_up(self.frames);
        start..start + self.frames
    }

    /// The samples of a channel, which must not be a bitstream.
    fn channel_slice(&self, channel: usize) -> &[f32] {
        if !self.channel_views.is_empty() {
            &self.channel_views[channel][..]
        } else {
            &self.data[self.owned_range(channel)]
        }
    }

    /// The samples of a channel for writing, which must not be a bitstream.
    fn channel_slice_mut(&mut self, channel: usize) -> &mut [f32] {
        if !self.channel_views.is_empty() {
            &mut self.channel_views[channel][..]
        } else {
            let range = self.owned_range(channel);
            &mut self.data[range]
        }
    }

    /// Converts interleaved samples into this bus, at `write_offset`.
    fn copy_convert_from_interleaved<T: SampleTypeTraits>(
        &mut self,
        source: &[T::ValueType],
        write_offset: usize,
    ) {
        let channels = to_size(self.channels);
        let frame_count = source.len() / channels;
        let total_offset = check_add(frame_count, write_offset);
        assert!(total_offset <= self.frames);
        for ch in 0..channels {
            let channel_data = &mut self.channel_slice_mut(ch)[write_offset..total_offset];
            for (dest_idx, out) in channel_data.iter_mut().enumerate() {
                let sample = source[ch + dest_idx * channels];
                *out = T::to_float(sample);
            }
        }
    }

    /// Converts this bus into interleaved samples, from `read_offset`.
    fn copy_convert_to_interleaved<T: SampleTypeTraits>(
        &self,
        read_offset: usize,
        dest: &mut [T::ValueType],
    ) {
        let channels = to_size(self.channels);
        let frame_count = dest.len() / channels;
        let total_offset = check_add(frame_count, read_offset);
        assert!(total_offset <= self.frames);
        for ch in 0..channels {
            let channel_data = &self.channel_slice(ch)[read_offset..total_offset];
            for (src_idx, &sample) in channel_data.iter().enumerate() {
                dest[ch + src_idx * channels] = T::from_float(sample);
            }
        }
    }

    /// `FromInterleaved`: overwrites every frame with `source`, which is laid
    /// out as `[ch0, ch1, ..., chN, ch0, ...]`. Frames `source` does not reach
    /// are zeroed when `zero_remaining_frames` is set.
    ///
    /// # Panics
    ///
    /// Panics when `source` does not hold whole frames, is longer than the bus,
    /// or is shorter while `zero_remaining_frames` is false.
    pub fn from_interleaved<T: SampleTypeTraits>(
        &mut self,
        source: &[T::ValueType],
        zero_remaining_frames: bool,
    ) {
        let source_frame_count = self.get_frame_count(source.len());
        assert!(source_frame_count <= self.frames);
        self.from_interleaved_partial::<T>(source, 0);
        let remaining_frames = self.frames - source_frame_count;
        if remaining_frames == 0 {
            return;
        }
        // `source` must have the exact size when the rest is not zeroed.
        assert!(zero_remaining_frames);
        self.zero_frames_partial_usize(source_frame_count, remaining_frames);
    }

    /// `FromInterleavedPartial`: overwrites the frames of `source` from
    /// `write_offset`, and leaves the others as they are.
    ///
    /// # Panics
    ///
    /// Panics when the frames would pass the end of the bus.
    pub fn from_interleaved_partial<T: SampleTypeTraits>(
        &mut self,
        source: &[T::ValueType],
        write_offset: usize,
    ) {
        let frame_count = self.get_frame_count(source.len());
        let total_offset = check_add(frame_count, write_offset);
        assert!(total_offset <= self.frames);
        self.copy_convert_from_interleaved::<T>(source, write_offset);
    }

    /// `ToInterleaved`: fills `dest` with every frame, interleaved.
    ///
    /// # Panics
    ///
    /// Panics when `dest` does not hold exactly the frames of the bus.
    pub fn to_interleaved<T: SampleTypeTraits>(&self, dest: &mut [T::ValueType]) {
        let frames_count = self.get_frame_count(dest.len());
        assert_eq!(frames_count, self.frames);
        self.copy_convert_to_interleaved::<T>(0, dest);
    }

    /// `ToInterleavedPartial`: fills `dest` from `read_offset`. `dest` holds a
    /// whole number of frames, which need not reach the end of the bus.
    ///
    /// # Panics
    ///
    /// Panics when the frames would pass the end of the bus.
    pub fn to_interleaved_partial<T: SampleTypeTraits>(
        &self,
        read_offset: usize,
        dest: &mut [T::ValueType],
    ) {
        let frame_count = self.get_frame_count(dest.len());
        let total_offset = check_add(frame_count, read_offset);
        assert!(total_offset <= self.frames);
        self.copy_convert_to_interleaved::<T>(read_offset, dest);
    }

    /// `FromInterleavedBytes`: [`AudioBus::from_interleaved`] for native-order
    /// bytes.
    ///
    /// # Panics
    ///
    /// Panics when `source` is not a whole number of values, or as
    /// [`AudioBus::from_interleaved`].
    pub fn from_interleaved_bytes<T: SampleTypeTraits>(
        &mut self,
        source: &[u8],
        zero_remaining_frames: bool,
    ) {
        let values = decode_values::<T::ValueType>(source);
        self.from_interleaved::<T>(&values, zero_remaining_frames);
    }

    /// `FromInterleavedBytesPartial`.
    ///
    /// # Panics
    ///
    /// Panics as [`AudioBus::from_interleaved_bytes`] and
    /// [`AudioBus::from_interleaved_partial`].
    pub fn from_interleaved_bytes_partial<T: SampleTypeTraits>(
        &mut self,
        source: &[u8],
        write_offset: usize,
    ) {
        let values = decode_values::<T::ValueType>(source);
        self.from_interleaved_partial::<T>(&values, write_offset);
    }

    /// `ToInterleavedBytes`: [`AudioBus::to_interleaved`] into native-order
    /// bytes.
    ///
    /// # Panics
    ///
    /// Panics when `dest` is not a whole number of values, or as
    /// [`AudioBus::to_interleaved`].
    pub fn to_interleaved_bytes<T: SampleTypeTraits>(&self, dest: &mut [u8]) {
        assert_eq!(dest.len() % <T::ValueType as SampleValue>::SIZE, 0);
        let mut values =
            vec![T::ValueType::default(); dest.len() / <T::ValueType as SampleValue>::SIZE];
        self.to_interleaved::<T>(&mut values);
        encode_values(&values, dest);
    }

    /// `ToInterleavedBytesPartial`.
    ///
    /// # Panics
    ///
    /// Panics as [`AudioBus::to_interleaved_bytes`] and
    /// [`AudioBus::to_interleaved_partial`].
    pub fn to_interleaved_bytes_partial<T: SampleTypeTraits>(
        &self,
        read_offset: usize,
        dest: &mut [u8],
    ) {
        assert_eq!(dest.len() % <T::ValueType as SampleValue>::SIZE, 0);
        let mut values =
            vec![T::ValueType::default(); dest.len() / <T::ValueType as SampleValue>::SIZE];
        self.to_interleaved_partial::<T>(read_offset, &mut values);
        encode_values(&values, dest);
    }

    /// `get_frame_count`: the frames in `len` interleaved values.
    ///
    /// # Panics
    ///
    /// Panics when `len` is not a multiple of the channel count.
    fn get_frame_count(&self, len: usize) -> usize {
        let channels = to_size(self.channels);
        assert_eq!(len % channels, 0);
        len / channels
    }

    /// `CopyTo`: copies the channels, or the bitstream, to `dest`.
    ///
    /// # Panics
    ///
    /// Panics when the two buses differ in format, frames or channels.
    pub fn copy_to(&self, dest: &mut AudioBus<'_>) {
        assert_eq!(self.is_bitstream_format, dest.is_bitstream_format);
        if self.is_bitstream_format {
            dest.set_bitstream_size(self.bitstream_data_size);
            dest.set_bitstream_frames(self.bitstream_frames);
            dest.bitstream_data_mut()
                .copy_from_slice(self.bitstream_data());
            return;
        }
        self.copy_partial_frames_to(0, self.frames(), 0, dest);
    }

    /// `CopyAndClipTo`: as [`AudioBus::copy_to`], clamped to [-1, 1].
    ///
    /// # Panics
    ///
    /// Panics on a bitstream, or when the channels or frames differ.
    pub fn copy_and_clip_to(&self, dest: &mut AudioBus<'_>) {
        assert!(!self.is_bitstream_format);
        assert_eq!(self.channels, dest.channels);
        assert!(self.frames <= dest.frames);
        for ch in 0..to_size(self.channels) {
            fclamp(self.channel_slice(ch), dest.channel_slice_mut(ch));
        }
    }

    /// `CopyPartialFramesTo`: copies `frame_count` frames from
    /// `source_start_frame` of this bus to `dest_start_frame` of `dest`.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream, when the channel counts differ, or when a range
    /// is out of bounds.
    pub fn copy_partial_frames_to(
        &self,
        source_start_frame: i32,
        frame_count: i32,
        dest_start_frame: i32,
        dest: &mut AudioBus<'_>,
    ) {
        assert!(!self.is_bitstream_format);
        assert_eq!(self.channels, dest.channels);
        let source_offset = to_size(source_start_frame);
        let dest_offset = to_size(dest_start_frame);
        let count = to_size(frame_count);
        for ch in 0..to_size(self.channels) {
            let source = &self.channel_slice(ch)[source_offset..check_add(count, source_offset)];
            let target =
                &mut dest.channel_slice_mut(ch)[dest_offset..check_add(count, dest_offset)];
            target.copy_from_slice(source);
        }
    }

    /// `channel(int)`: the samples of channel `channel`.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream, or when `channel` is out of range.
    pub fn channel(&self, channel: i32) -> &[f32] {
        assert!(!self.is_bitstream_format);
        self.channel_slice(to_size(channel))
    }

    /// `channel(int)` for writing.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream, or when `channel` is out of range.
    pub fn channel_mut(&mut self, channel: i32) -> &mut [f32] {
        assert!(!self.is_bitstream_format);
        self.channel_slice_mut(to_size(channel))
    }

    /// `AllChannels()`: the samples of every channel, in order.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream.
    pub fn all_channels(&self) -> Vec<&[f32]> {
        assert!(!self.is_bitstream_format);
        (0..to_size(self.channels))
            .map(|ch| self.channel_slice(ch))
            .collect()
    }

    /// `channels()`.
    pub fn channels(&self) -> i32 {
        self.channels
    }

    /// `frames()`.
    ///
    /// # Panics
    ///
    /// Panics when the frame count does not fit an `i32`.
    pub fn frames(&self) -> i32 {
        i32::try_from(self.frames)
            .unwrap_or_else(|_| panic!("AudioBus: frame count does not fit an int"))
    }

    /// `Zero()`: zeroes every channel, or the bitstream.
    pub fn zero(&mut self) {
        if self.is_bitstream_format {
            self.zero_bitstream();
            return;
        }
        self.zero_frames(self.frames());
    }

    /// `ZeroFrames(frames)`: zeroes the first `frames` frames.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream or when `frames` is out of range.
    pub fn zero_frames(&mut self, frames: i32) {
        assert!(!self.is_bitstream_format);
        self.zero_frames_partial(0, frames);
    }

    /// `ZeroFramesPartial(start, frames)`.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream or when the range is out of bounds.
    pub fn zero_frames_partial(&mut self, start: i32, frames: i32) {
        assert!(!self.is_bitstream_format);
        self.zero_frames_partial_usize(to_size(start), to_size(frames));
    }

    fn zero_frames_partial_usize(&mut self, start: usize, frames: usize) {
        if frames == 0 {
            // Nothing to do.
            return;
        }
        let end = check_add(frames, start);
        for ch in 0..to_size(self.channels) {
            self.channel_slice_mut(ch)[start..end].fill(0.0);
        }
    }

    /// `ZeroBitstream`.
    fn zero_bitstream(&mut self) {
        assert!(self.is_bitstream_format);
        self.set_bitstream_size(0);
        self.set_bitstream_frames(0);
    }

    /// `AreFramesZero`: whether every sample is zero.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream.
    pub fn are_frames_zero(&self) -> bool {
        assert!(!self.is_bitstream_format);
        (0..to_size(self.channels))
            .all(|ch| self.channel_slice(ch).iter().all(|&frame| frame == 0.0))
    }

    /// `Scale(volume)`: multiplies by `volume`, which must not be negative.
    /// A volume of 0 zeroes the bus. Other values are ignored.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream.
    pub fn scale(&mut self, volume: f32) {
        assert!(!self.is_bitstream_format);
        if volume > 0.0 && volume != 1.0 {
            for ch in 0..to_size(self.channels) {
                // `vector_math::FMUL` in place: `dest = src * scale`.
                for sample in self.channel_slice_mut(ch) {
                    *sample *= volume;
                }
            }
        } else if volume == 0.0 {
            self.zero();
        }
    }

    /// `SwapChannels(a, b)`: swaps two different channels.
    ///
    /// # Panics
    ///
    /// Panics on a bitstream, when `a` or `b` is out of range or they are equal.
    pub fn swap_channels(&mut self, a: i32, b: i32) {
        assert!(!self.is_bitstream_format);
        assert!(a >= 0 && a < self.channels);
        assert!(b >= 0 && b < self.channels);
        assert_ne!(a, b);
        let (a, b) = (to_size(a), to_size(b));
        if !self.channel_views.is_empty() {
            self.channel_views.swap(a, b);
        } else {
            self.channel_block.swap(a, b);
        }
    }
}

/// Whether `span` starts at an address aligned for channel data.
fn is_aligned(span: &[f32]) -> bool {
    is_aligned_address(span.as_ptr() as usize)
}

/// Decodes whole native-order values from `bytes`.
///
/// # Panics
///
/// Panics when `bytes` is not a whole number of values.
fn decode_values<V: SampleValue>(bytes: &[u8]) -> Vec<V> {
    assert_eq!(bytes.len() % V::SIZE, 0);
    bytes.chunks_exact(V::SIZE).map(V::read).collect()
}

/// Encodes `values` as native-order bytes into `out`.
fn encode_values<V: SampleValue>(values: &[V], out: &mut [u8]) {
    for (value, chunk) in values.iter().zip(out.chunks_exact_mut(V::SIZE)) {
        value.write(chunk);
    }
}

// The tests are in `audio_bus_tests.rs`.
#[cfg(test)]
#[path = "audio_bus_tests.rs"]
mod tests;
