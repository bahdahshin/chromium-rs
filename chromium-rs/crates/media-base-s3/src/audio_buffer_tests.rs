// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_buffer_unittest.cc`. The pointer-identity checks
//! of the C++ tests (a wrapped bus shares the buffer's memory) are not ported,
//! because `WrapOrCopyToAudioBus` always copies. See the module documentation.

use super::*;
use media_base_s1::channel_layout::channel_layout_to_channel_count;

fn spec(
    sample_format: SampleFormat,
    channel_layout: ChannelLayout,
    channel_count: i32,
    frame_count: i32,
) -> AudioBufferSpec {
    AudioBufferSpec {
        sample_format,
        channel_layout,
        channel_count,
        sample_rate: 8000,
        frame_count,
    }
}

fn bytes_of_f32(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

fn bytes_of_i16(values: &[i16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

#[test]
fn copy_from_interleaved_u8() {
    let data = [1u8, 2, 3, 4, 5, 6];
    let buffer = AudioBuffer::copy_from(
        spec(SampleFormat::U8, ChannelLayout::Stereo, 2, 3),
        &[&data],
        TimeDelta::from_micros(5),
        None,
    );
    assert_eq!(buffer.frame_count(), 3);
    assert_eq!(buffer.channel_count(), 2);
    assert_eq!(buffer.timestamp(), TimeDelta::from_micros(5));
    assert_eq!(buffer.interleaved_data(), &data);
    assert_eq!(buffer.data_size(), 6);
    assert!(!buffer.end_of_stream());
}

#[test]
fn copy_from_planar_s16_pads_channels() {
    let left = bytes_of_i16(&[1, 2, 3]);
    let right = bytes_of_i16(&[4, 5, 6]);
    let buffer = AudioBuffer::copy_from(
        spec(SampleFormat::PlanarS16, ChannelLayout::Stereo, 2, 3),
        &[&left, &right],
        NO_TIMESTAMP,
        None,
    );
    let planes = buffer.planar_data();
    assert_eq!(planes.len(), 2);
    assert_eq!(planes[0], left.as_slice());
    assert_eq!(planes[1], right.as_slice());
    assert_eq!(buffer.planar_channel_cast::<i16>(1), vec![4, 5, 6]);
}

#[test]
fn copy_from_audio_bus_is_planar_f32() {
    let mut bus = AudioBus::create(2, 4);
    for i in 0..4 {
        bus.channel_mut(0)[i] = i as f32 * 0.25;
        bus.channel_mut(1)[i] = -(i as f32) * 0.25;
    }
    let buffer = AudioBuffer::copy_from_audio_bus(
        ChannelLayout::Stereo,
        48000,
        TimeDelta::from_micros(0),
        &bus,
        None,
    );
    assert_eq!(buffer.sample_format(), SampleFormat::PlanarF32);
    assert_eq!(buffer.frame_count(), 4);
    assert_eq!(
        buffer.planar_channel_cast::<f32>(1),
        vec![0.0, -0.25, -0.5, -0.75]
    );
}

#[test]
fn copy_bitstream_from_keeps_bytes() {
    let data = [9u8, 8, 7, 6];
    let buffer = AudioBuffer::copy_bitstream_from(
        spec(SampleFormat::Ac3, ChannelLayout::Stereo, 2, 1536),
        &data,
        TimeDelta::from_micros(10),
        None,
    );
    assert!(buffer.is_bitstream_format());
    assert_eq!(buffer.bitstream_data(), &data);
    assert_eq!(buffer.data_size(), 4);
}

#[test]
fn create_bitstream_buffer_is_zeroed() {
    let buffer = AudioBuffer::create_bitstream_buffer(
        spec(SampleFormat::Dts, ChannelLayout::Stereo, 2, 512),
        16,
        None,
    );
    assert_eq!(buffer.bitstream_data(), &[0u8; 16]);
    assert_eq!(buffer.timestamp(), NO_TIMESTAMP);
}

#[test]
fn copy_bitstream_iec_dts_pads_to_forced_size() {
    let data = [1u8, 2, 3];
    // IEC DTS bursts have a fixed size: frames * bytes * channels.
    let buffer = AudioBuffer::copy_bitstream_from(
        spec(SampleFormat::IecDts, ChannelLayout::Stereo, 2, 4),
        &data,
        NO_TIMESTAMP,
        None,
    );
    assert_eq!(buffer.data_size(), 4 * 4 * 2);
    assert_eq!(&buffer.bitstream_data()[..3], &data);
    assert!(buffer.bitstream_data()[3..].iter().all(|&b| b == 0));
}

#[test]
fn create_from_external_memory_planar_f32_odd_frames() {
    let frames = 3;
    let channels = 2;
    let values = bytes_of_f32(&[0.5; 6]);
    let buffer = AudioBuffer::create_from_external_memory(
        spec(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            channels,
            frames,
        ),
        NO_TIMESTAMP,
        Box::new(OwnedMemory::new(values)),
    );
    assert_eq!(buffer.planar_channel_cast::<f32>(0), vec![0.5; 3]);
    assert_eq!(buffer.planar_channel_cast::<f32>(1), vec![0.5; 3]);
}

#[test]
fn create_from_external_memory_bitstream_uses_all_bytes() {
    let data = vec![1u8, 2, 3, 4, 5];
    let buffer = AudioBuffer::create_from_external_memory(
        spec(SampleFormat::Eac3, ChannelLayout::Stereo, 2, 1),
        NO_TIMESTAMP,
        Box::new(OwnedMemory::new(data.clone())),
    );
    assert_eq!(buffer.bitstream_data(), data.as_slice());
    assert_eq!(buffer.data_size(), 5);
}

#[test]
fn create_eos_buffer() {
    let buffer = AudioBuffer::create_eos_buffer();
    assert!(buffer.end_of_stream());
    assert_eq!(buffer.duration(), TimeDelta::ZERO);
    assert_eq!(buffer.timestamp(), NO_TIMESTAMP);
}

#[test]
fn frame_size_and_duration() {
    let buffer = AudioBuffer::create_buffer(
        spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 8000),
        None,
    );
    assert_eq!(buffer.data_size(), 8000 * 2 * 2);
    assert_eq!(buffer.duration(), TimeDelta::from_micros(1_000_000));
}

#[test]
fn adjust_sample_rate_changes_duration() {
    let mut buffer =
        AudioBuffer::create_buffer(spec(SampleFormat::U8, ChannelLayout::Mono, 1, 4000), None);
    buffer.adjust_sample_rate(16000);
    assert_eq!(buffer.sample_rate(), 16000);
    assert_eq!(buffer.duration(), TimeDelta::from_micros(250_000));
}

#[test]
fn read_bitstream_appends_to_bus() {
    let data = [1u8, 2, 3];
    let buffer = AudioBuffer::copy_bitstream_from(
        spec(SampleFormat::Ac3, ChannelLayout::Stereo, 2, 1536),
        &data,
        NO_TIMESTAMP,
        None,
    );
    let mut bus = AudioBus::create_bitstream(2, 1536);
    buffer.read_frames(1536, 0, 0, &mut bus);
    assert_eq!(bus.get_bitstream_frames(), 1536);
    assert_eq!(&bus.bitstream_data()[..3], &data);
}

#[test]
fn read_u8_interleaved() {
    // 128 is silence for unsigned 8-bit.
    let buffer = AudioBuffer::copy_from(
        spec(SampleFormat::U8, ChannelLayout::Stereo, 2, 2),
        &[&[128u8, 128, 255, 0]],
        NO_TIMESTAMP,
        None,
    );
    let mut bus = AudioBus::create(2, 2);
    buffer.read_frames(2, 0, 0, &mut bus);
    assert!(bus.channel(0)[0].abs() < 1e-6);
    assert!((bus.channel(0)[1] - 1.0).abs() < 1e-6);
    assert!((bus.channel(1)[1] + 1.0).abs() < 1e-6);
}

#[test]
fn read_s16_interleaved_offsets() {
    let samples = [0i16, 0, i16::MAX, i16::MIN, 0, 0];
    let buffer = AudioBuffer::copy_from(
        spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 3),
        &[&bytes_of_i16(&samples)],
        NO_TIMESTAMP,
        None,
    );
    let mut bus = AudioBus::create(2, 4);
    // Read frames 1..3 into dest frames 2..4.
    buffer.read_frames(2, 1, 2, &mut bus);
    assert!((bus.channel(0)[2] - 1.0).abs() < 1e-4);
    assert!((bus.channel(1)[2] + 1.0).abs() < 1e-4);
    assert_eq!(bus.channel(0)[0], 0.0);
}

#[test]
fn read_s32_planar_and_f32_planar() {
    let mut left = Vec::new();
    for v in [i32::MAX, 0] {
        left.extend_from_slice(&v.to_ne_bytes());
    }
    let right = bytes_of_f32(&[0.25, 2.0]);
    let buffer = AudioBuffer::copy_from(
        spec(SampleFormat::PlanarS32, ChannelLayout::Stereo, 2, 2),
        &[&left, &bytes_of_f32(&[0.0; 2])],
        NO_TIMESTAMP,
        None,
    );
    let mut bus = AudioBus::create(2, 2);
    buffer.read_frames(2, 0, 0, &mut bus);
    assert!((bus.channel(0)[0] - 1.0).abs() < 1e-6);

    let buffer = AudioBuffer::copy_from(
        spec(SampleFormat::PlanarF32, ChannelLayout::Stereo, 2, 2),
        &[&bytes_of_f32(&[0.0; 2]), &right],
        NO_TIMESTAMP,
        None,
    );
    buffer.read_frames(2, 0, 0, &mut bus);
    // Float input is copied as is, so values above 1.0 are not clipped on read.
    assert_eq!(bus.channel(1), &[0.25, 2.0]);
}

#[test]
fn read_from_empty_buffer_writes_silence() {
    let buffer = AudioBuffer::create_empty_buffer(ChannelLayout::Mono, 1, 8000, 4, NO_TIMESTAMP);
    let mut bus = AudioBus::create(1, 4);
    bus.channel_mut(0).fill(0.5);
    buffer.read_frames(4, 0, 0, &mut bus);
    assert_eq!(bus.channel(0), &[0.0; 4]);
}

#[test]
fn wrap_or_copy_to_audio_bus_copies_frames() {
    let samples = [0i16, 16384, -16384, 0];
    let buffer = AudioBuffer::copy_from(
        spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 2),
        &[&bytes_of_i16(&samples)],
        NO_TIMESTAMP,
        None,
    );
    let bus = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    assert_eq!(bus.frames(), 2);
    assert!((bus.channel(0)[1] + 0.5).abs() < 1e-4);
    assert!((bus.channel(1)[0] - 0.5).abs() < 1e-4);
}

#[test]
fn trim_start_end_and_range_interleaved() {
    let samples: Vec<u8> = (0..8).collect();
    let mut buffer = AudioBuffer::copy_from(
        spec(SampleFormat::U8, ChannelLayout::Stereo, 2, 4),
        &[&samples],
        NO_TIMESTAMP,
        None,
    );
    buffer.trim_start(1);
    assert_eq!(buffer.frame_count(), 3);
    assert_eq!(buffer.interleaved_data(), &[2, 3, 4, 5, 6, 7]);

    buffer.trim_end(1);
    assert_eq!(buffer.frame_count(), 2);
    assert_eq!(buffer.interleaved_data(), &[2, 3, 4, 5]);

    let mut buffer = AudioBuffer::copy_from(
        spec(SampleFormat::U8, ChannelLayout::Stereo, 2, 4),
        &[&samples],
        NO_TIMESTAMP,
        None,
    );
    buffer.trim_range(1, 2);
    assert_eq!(buffer.frame_count(), 3);
    assert_eq!(buffer.interleaved_data(), &[0, 1, 4, 5, 6, 7]);
}

#[test]
fn trim_range_planar() {
    let left = [1u8, 2, 3, 4];
    let right = [5u8, 6, 7, 8];
    let mut buffer = AudioBuffer::copy_from(
        spec(SampleFormat::PlanarU8, ChannelLayout::Stereo, 2, 4),
        &[&left, &right],
        NO_TIMESTAMP,
        None,
    );
    buffer.trim_range(1, 3);
    assert_eq!(buffer.frame_count(), 2);
    assert_eq!(buffer.planar_channel(0), &[1, 4]);
    assert_eq!(buffer.planar_channel(1), &[5, 8]);
}

#[test]
fn trim_bitstream_buffer() {
    let frames = SAMPLE_RATE / 10;
    let trim_frames = SAMPLE_RATE / 100;
    let timestamp = TimeDelta::from_millis(25);
    let data = [0x0b_u8, 0x77, 0x01, 0x02];
    let mut bitstream = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            frames,
        ),
        &data,
        timestamp,
        None,
    );
    let initial_ptr = bitstream.bitstream_data().as_ptr() as usize;
    let initial_duration = bitstream.duration();

    // Trims of a bitstream are not applied, so the frames, the duration and
    // the memory stay as they were.
    bitstream.trim_start(trim_frames);
    bitstream.trim_end(trim_frames);
    bitstream.trim_range(0, trim_frames);
    assert_eq!(bitstream.frame_count(), frames);
    assert_eq!(bitstream.duration(), initial_duration);
    assert_eq!(bitstream.bitstream_data().as_ptr() as usize, initial_ptr);
    assert_eq!(bitstream.bitstream_data(), &data);
}

#[test]
fn memory_pool_reuses_buffers() {
    let pool = AudioBufferMemoryPool::new();
    let first = AudioBuffer::create_buffer(
        spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 16),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    drop(first);
    assert_eq!(pool.pool_size_for_testing(), 1);

    let second = AudioBuffer::create_buffer(
        spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 16),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    assert_eq!(second.interleaved_data(), &[0u8; 64]);
}

#[test]
fn memory_pool_alignment() {
    let pool = AudioBufferMemoryPool::with_alignment(64);
    assert_eq!(pool.channel_alignment(), 64);
    let buffer = AudioBuffer::create_buffer(
        spec(SampleFormat::PlanarF32, ChannelLayout::Stereo, 2, 3),
        Some(pool),
    );
    let planes = buffer.planar_data();
    assert_eq!(planes.len(), 2);
    assert_eq!(planes[0].len(), 12);
    let address = buffer.planar_channel(1).as_ptr() as usize;
    assert_eq!(address % 4, 0);
}

#[test]
fn planar_channel_spans_do_not_include_padding() {
    let buffer = AudioBuffer::create_buffer(
        spec(SampleFormat::PlanarS16, ChannelLayout::Stereo, 2, 3),
        None,
    );
    assert_eq!(buffer.planar_channel(0).len(), 6);
    assert_eq!(buffer.planar_channel(1).len(), 6);
}

#[test]
fn update_samples_through_casts() {
    let mut buffer = AudioBuffer::create_buffer(
        spec(SampleFormat::PlanarF32, ChannelLayout::Stereo, 2, 2),
        None,
    );
    buffer.update_planar_channel_cast::<f32>(1, &[0.5, 0.25]);
    assert_eq!(buffer.planar_channel_cast::<f32>(1), vec![0.5, 0.25]);
    assert_eq!(buffer.planar_channel_cast::<f32>(0), vec![0.0, 0.0]);

    let mut buffer =
        AudioBuffer::create_buffer(spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 2), None);
    buffer.update_interleaved_cast::<i16>(&[1, -1]);
    assert_eq!(buffer.interleaved_data_cast::<i16>(), vec![1, -1, 0, 0]);
}

#[test]
fn accessors_for_interleaved_and_bitstream() {
    let mut buffer =
        AudioBuffer::create_buffer(spec(SampleFormat::F32, ChannelLayout::Stereo, 2, 2), None);
    buffer.interleaved_data_mut()[0] = 7;
    assert_eq!(buffer.interleaved_data()[0], 7);
    assert_eq!(buffer.interleaved_data_cast::<f32>().len(), 4);
    assert!(!buffer.is_bitstream_format());

    let mut bitstream = AudioBuffer::create_bitstream_buffer(
        spec(SampleFormat::Dtse, ChannelLayout::Stereo, 2, 512),
        3,
        None,
    );
    bitstream.bitstream_data_mut()[2] = 4;
    assert_eq!(bitstream.bitstream_data(), &[0, 0, 4]);
    assert!(bitstream.is_bitstream_format());
}

#[test]
fn format_type_compatibility() {
    assert!(AudioBuffer::is_compatible_sample_format::<f32>(
        SampleFormat::F32
    ));
    assert!(AudioBuffer::is_compatible_sample_format::<f32>(
        SampleFormat::PlanarF32
    ));
    assert!(AudioBuffer::is_compatible_sample_format::<i16>(
        SampleFormat::PlanarS16
    ));
    assert!(AudioBuffer::is_compatible_sample_format::<i32>(
        SampleFormat::S24
    ));
    assert!(AudioBuffer::is_compatible_sample_format::<u8>(
        SampleFormat::U8
    ));
    assert!(!AudioBuffer::is_compatible_sample_format::<i16>(
        SampleFormat::F32
    ));
    assert!(!AudioBuffer::is_compatible_sample_format::<f32>(
        SampleFormat::Ac3
    ));
}

#[test]
#[should_panic]
fn planar_accessor_on_interleaved_panics() {
    let buffer =
        AudioBuffer::create_buffer(spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 2), None);
    let _ = buffer.planar_data();
}

#[test]
#[should_panic]
fn cast_to_wrong_type_panics() {
    let buffer =
        AudioBuffer::create_buffer(spec(SampleFormat::S16, ChannelLayout::Stereo, 2, 2), None);
    let _ = buffer.interleaved_data_cast::<f32>();
}

#[test]
#[should_panic]
fn external_memory_too_small_panics() {
    let _ = AudioBuffer::create_from_external_memory(
        spec(SampleFormat::F32, ChannelLayout::Stereo, 2, 4),
        NO_TIMESTAMP,
        Box::new(OwnedMemory::new(vec![0u8; 8])),
    );
}

// The tests below port the C++ tests of `audio_buffer_unittest.cc` that the
// first port left out. Their helpers are the C++ helpers of that file and of
// `media/base/test_helpers.cc`.

/// Tolerance of the float comparisons: a relative difference of 1e-5. The C++
/// tests use `ASSERT_FLOAT_EQ` (4 ULP).
const FLOAT_TOLERANCE: f32 = 1e-5;

const SAMPLE_RATE: i32 = 4800;

fn spec_at(
    sample_format: SampleFormat,
    channel_layout: ChannelLayout,
    channel_count: i32,
    sample_rate: i32,
    frame_count: i32,
) -> AudioBufferSpec {
    AudioBufferSpec {
        sample_format,
        channel_layout,
        channel_count,
        sample_rate,
        frame_count,
    }
}

/// `MakeAudioBuffer<T>`: `value(channel, frame)` gives each sample.
#[allow(clippy::too_many_arguments)]
fn make_buffer<T: SampleValue + 'static>(
    sample_format: SampleFormat,
    planar: bool,
    channel_layout: ChannelLayout,
    channel_count: i32,
    sample_rate: i32,
    frames: i32,
    timestamp: TimeDelta,
    value: impl Fn(usize, usize) -> T,
) -> AudioBuffer {
    let mut buffer = AudioBuffer::create_buffer(
        spec_at(
            sample_format,
            channel_layout,
            channel_count,
            sample_rate,
            frames,
        ),
        None,
    );
    buffer.set_timestamp(timestamp);
    let channels = channel_count as usize;
    let count = frames as usize;
    if planar {
        for ch in 0..channels {
            let samples: Vec<T> = (0..count).map(|i| value(ch, i)).collect();
            buffer.update_planar_channel_cast::<T>(ch, &samples);
        }
    } else {
        let samples: Vec<T> = (0..count * channels)
            .map(|k| value(k % channels, k / channels))
            .collect();
        buffer.update_interleaved_cast::<T>(&samples);
    }
    buffer
}

/// The integer values of `MakeAudioBuffer<T>` for integer `T`:
/// `start + ch * frames * increment + i * increment`.
fn int_value(start: i64, increment: i64, frames: usize) -> impl Fn(usize, usize) -> i64 {
    move |ch, i| start + (ch * frames) as i64 * increment + i as i64 * increment
}

/// The float values of `MakeAudioBuffer<float>`, divided by 65535.
fn float_value(start: f32, increment: f32, frames: usize) -> impl Fn(usize, usize) -> f32 {
    move |ch, i| {
        let v = start + (ch * frames) as f32 * increment;
        (v + i as f32 * increment) / 65535.0
    }
}

/// `MakeBitstreamAudioBuffer`: the bytes are `start + i * increment`.
#[allow(clippy::too_many_arguments)]
fn make_bitstream_buffer(
    sample_format: SampleFormat,
    channel_layout: ChannelLayout,
    channel_count: i32,
    sample_rate: i32,
    frames: i32,
    data_size: usize,
    start: u8,
    increment: u8,
    timestamp: TimeDelta,
) -> AudioBuffer {
    let mut buffer = AudioBuffer::create_bitstream_buffer(
        spec_at(
            sample_format,
            channel_layout,
            channel_count,
            sample_rate,
            frames,
        ),
        data_size,
        None,
    );
    buffer.set_timestamp(timestamp);
    let bytes = buffer.bitstream_data_mut();
    for (i, byte) in bytes.iter_mut().take(data_size).enumerate() {
        *byte = start.wrapping_add((i as u8).wrapping_mul(increment));
    }
    buffer
}

fn assert_close(expected: f32, actual: f32) {
    assert!(
        (expected - actual).abs() <= FLOAT_TOLERANCE * expected.abs().max(actual.abs()),
        "expected {expected}, actual {actual}"
    );
}

/// `VerifyBusWithOffset`.
fn verify_bus_with_offset(
    bus: &AudioBus<'_>,
    offset: usize,
    frames: usize,
    start: f32,
    start_offset: f32,
    increment: f32,
    float_type: bool,
) {
    for ch in 0..bus.channels() {
        let v = start_offset + start + (ch as f32 * bus.frames() as f32) * increment;
        let channel = bus.channel(ch);
        for (i, &actual) in channel.iter().enumerate().skip(offset).take(frames) {
            let mut expected = v + i as f32 * increment;
            if float_type {
                expected /= 65535.0;
            }
            assert_close(expected, actual);
        }
    }
}

/// `VerifyBus`.
fn verify_bus(bus: &AudioBus<'_>, frames: usize, start: f32, increment: f32, float_type: bool) {
    verify_bus_with_offset(bus, 0, frames, start, 0.0, increment, float_type);
}

/// `VerifyBitstreamAudioBus`.
fn verify_bitstream_bus(bus: &AudioBus<'_>, start: u8, increment: u8) {
    assert!(bus.is_bitstream_format());
    for (k, &datum) in bus.bitstream_data().iter().enumerate() {
        assert_eq!(datum, start.wrapping_add((k as u8).wrapping_mul(increment)));
    }
}

/// `VerifyBitstreamIECDtsAudioBus`.
fn verify_bitstream_iec_dts_bus(bus: &AudioBus<'_>, data_size: usize, start: u8, increment: u8) {
    assert!(bus.is_bitstream_format());
    let bytes = bus.bitstream_data();
    for (k, &datum) in bytes[..data_size].iter().enumerate() {
        assert_eq!(datum, start.wrapping_add((k as u8).wrapping_mul(increment)));
    }
    assert!(bytes[data_size..].iter().all(|&b| b == 0));
}

#[test]
fn copy_from_span_interleaved() {
    let data: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
    let buffer = AudioBuffer::copy_from(
        spec_at(SampleFormat::U8, ChannelLayout::Stereo, 2, SAMPLE_RATE, 4),
        &[&data],
        TimeDelta::from_micros(1337),
        None,
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(buffer.channel_count(), 2);
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.frame_count(), 4);
    assert_eq!(buffer.timestamp(), TimeDelta::from_micros(1337));
    assert_eq!(buffer.data_size(), data.len());
    assert!(!buffer.end_of_stream());
    assert_eq!(buffer.interleaved_data(), &data);
}

#[test]
fn copy_from_span_planar() {
    let left: [u8; 4] = [0, 1, 2, 3];
    let right: [u8; 4] = [4, 5, 6, 7];
    let buffer = AudioBuffer::copy_from(
        spec_at(
            SampleFormat::PlanarU8,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            4,
        ),
        &[&left, &right],
        TimeDelta::from_micros(1337),
        None,
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(buffer.channel_count(), 2);
    assert_eq!(buffer.frame_count(), 4);
    assert_eq!(buffer.timestamp(), TimeDelta::from_micros(1337));
    assert!(!buffer.end_of_stream());
    assert_eq!(buffer.planar_data().len(), 2);
    assert_eq!(buffer.planar_channel(0), &left);
    assert_eq!(buffer.planar_channel(1), &right);
}

#[test]
fn copy_from_audio_bus_guess_layout_copies_samples() {
    // An arbitrary U8 buffer is read into a bus, which is copied back.
    let temp = make_buffer::<u8>(
        SampleFormat::U8,
        false,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        480,
        TimeDelta::ZERO,
        |ch, i| int_value(1, 1, 480)(ch, i) as u8,
    );
    let mut bus = AudioBus::create(2, 480);
    temp.read_frames(480, 0, 0, &mut bus);

    let copy = AudioBuffer::copy_from_audio_bus_guess_layout(
        SAMPLE_RATE,
        TimeDelta::from_millis(123),
        &bus,
        None,
    );
    assert_eq!(copy.channel_count(), bus.channels());
    assert_eq!(copy.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(copy.frame_count(), bus.frames());
    assert_eq!(copy.timestamp(), TimeDelta::from_millis(123));
    assert_eq!(copy.sample_rate(), SAMPLE_RATE);
    assert_eq!(copy.sample_format(), SampleFormat::PlanarF32);
    assert!(!copy.end_of_stream());
    for ch in 0..bus.channels() {
        assert_eq!(
            copy.planar_channel_cast::<f32>(ch as usize),
            bus.channel(ch)
        );
    }
}

#[test]
fn copy_bitstream_from_dtse_keeps_size() {
    let data: Vec<u8> = (0..32).collect();
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Dtse,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            128,
        ),
        &data,
        TimeDelta::from_micros(1337),
        None,
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(buffer.channel_count(), 2);
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.frame_count(), 128);
    assert_eq!(buffer.timestamp(), TimeDelta::from_micros(1337));
    assert_eq!(buffer.data_size(), data.len());
    assert!(buffer.is_bitstream_format());
    assert!(!buffer.end_of_stream());
}

#[test]
fn wrap_external_memory_planar_u8_channels() {
    let frames = 10;
    let mut data = vec![1u8; frames];
    data.extend(std::iter::repeat_n(2u8, frames));
    let buffer = AudioBuffer::create_from_external_memory(
        spec_at(
            SampleFormat::PlanarU8,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            10,
        ),
        TimeDelta::from_micros(1337),
        Box::new(OwnedMemory::new(data)),
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.frame_count(), 10);
    assert_eq!(buffer.channel_count(), 2);
    assert_eq!(buffer.planar_data().len(), 2);
    assert_eq!(buffer.timestamp(), TimeDelta::from_micros(1337));
    assert!(!buffer.end_of_stream());
    assert_eq!(buffer.planar_channel(0), &[1u8; 10]);
    assert_eq!(buffer.planar_channel(1), &[2u8; 10]);
}

#[test]
fn create_from_external_memory_bitstream_payload_and_iec_dts_size() {
    let payload: [u8; 8] = [0x0b, 0x77, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06];
    let buffer = AudioBuffer::create_from_external_memory(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            128,
        ),
        NO_TIMESTAMP,
        Box::new(OwnedMemory::new(payload.to_vec())),
    );
    assert!(buffer.is_bitstream_format());
    assert_eq!(buffer.data_size(), payload.len());
    assert_eq!(buffer.bitstream_data(), &payload);
    let bus = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    assert!(bus.is_bitstream_format());
    assert_eq!(bus.get_bitstream_frames(), 128);
    assert_eq!(bus.bitstream_data(), &payload);

    // IEC DTS bursts have a fixed size of frames * channels * 4. Trailing
    // bytes of the external memory are not part of the buffer.
    let iec_dts_bytes = 128 * 2 * 4;
    let backing = vec![0x5au8; iec_dts_bytes + 16];
    let iec_dts = AudioBuffer::create_from_external_memory(
        spec_at(
            SampleFormat::IecDts,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            128,
        ),
        NO_TIMESTAMP,
        Box::new(OwnedMemory::new(backing)),
    );
    assert_eq!(iec_dts.data_size(), iec_dts_bytes);
    assert_eq!(iec_dts.bitstream_data().len(), iec_dts_bytes);
    let iec_dts_bus = AudioBuffer::wrap_or_copy_to_audio_bus(&iec_dts);
    assert_eq!(iec_dts_bus.bitstream_data().len(), iec_dts_bytes);
}

#[test]
fn create_bitstream_buffer_iec_dts() {
    let buffer = AudioBuffer::create_bitstream_buffer(
        spec_at(
            SampleFormat::IecDts,
            ChannelLayout::Mono,
            1,
            SAMPLE_RATE,
            512,
        ),
        2048,
        None,
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Mono);
    assert_eq!(buffer.frame_count(), 512);
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.timestamp(), NO_TIMESTAMP);
    assert!(buffer.is_bitstream_format());
    assert!(!buffer.end_of_stream());
}

#[test]
fn frame_size_from_copy_from() {
    let data: Vec<u8> = (0..32).collect();
    let buffer = AudioBuffer::copy_from(
        spec_at(SampleFormat::U8, ChannelLayout::Stereo, 2, SAMPLE_RATE, 16),
        &[&data],
        TimeDelta::from_micros(1337),
        None,
    );
    // 2 channels of 8-bit data.
    assert_eq!(buffer.frame_count(), 16);
    let buffer = AudioBuffer::copy_from(
        spec_at(
            SampleFormat::F32,
            ChannelLayout::FourZero,
            4,
            SAMPLE_RATE,
            2,
        ),
        &[&data],
        TimeDelta::from_micros(1337),
        None,
    );
    // 4 channels of 32-bit data.
    assert_eq!(buffer.frame_count(), 2);
}

#[test]
fn read_bitstream_ac3_into_bus() {
    let channels = channel_layout_to_channel_count(ChannelLayout::FourZero);
    let frames = 1024;
    let buffer = make_bitstream_buffer(
        SampleFormat::Eac3,
        ChannelLayout::FourZero,
        channels,
        SAMPLE_RATE,
        frames,
        frames as usize / 2,
        1,
        1,
        TimeDelta::ZERO,
    );
    assert!(buffer.is_bitstream_format());
    let mut bus = AudioBus::create_bitstream(channels, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    assert!(bus.is_bitstream_format());
    assert_eq!(bus.get_bitstream_frames(), frames);
    assert_eq!(bus.bitstream_data().len(), frames as usize / 2);
    verify_bitstream_bus(&bus, 1, 1);
}

#[test]
fn read_bitstream_iec_dts_into_bus() {
    let channels = channel_layout_to_channel_count(ChannelLayout::Mono);
    let frames = 512;
    let data_size = frames as usize / 2;
    let buffer = make_bitstream_buffer(
        SampleFormat::IecDts,
        ChannelLayout::Mono,
        channels,
        SAMPLE_RATE,
        frames,
        data_size,
        1,
        1,
        TimeDelta::ZERO,
    );
    assert!(buffer.is_bitstream_format());
    let mut bus = AudioBus::create_bitstream(channels, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    assert!(bus.is_bitstream_format());
    assert_eq!(bus.get_bitstream_frames(), frames);
    // DTS audio can allocate more than the data size it was given.
    assert_eq!(
        bus.bitstream_data().len(),
        frames as usize * channels as usize * 4
    );
    verify_bitstream_iec_dts_bus(&bus, data_size, 1, 1);
}

#[test]
fn read_bitstream_dtse_into_bus() {
    let channels = channel_layout_to_channel_count(ChannelLayout::Stereo);
    let frames = 1024;
    let data_size = frames as usize / 2;
    let buffer = make_bitstream_buffer(
        SampleFormat::Dtse,
        ChannelLayout::Stereo,
        channels,
        SAMPLE_RATE,
        frames,
        data_size,
        1,
        1,
        TimeDelta::ZERO,
    );
    assert!(buffer.is_bitstream_format());
    let mut bus = AudioBus::create_bitstream(channels, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    assert!(bus.is_bitstream_format());
    assert_eq!(bus.get_bitstream_frames(), frames);
    assert_eq!(bus.bitstream_data().len(), data_size);
    verify_bitstream_bus(&bus, 1, 1);
}

#[test]
fn read_u8_interleaved_four_channels() {
    let channels = 4;
    let frames = 10;
    let buffer = make_buffer::<u8>(
        SampleFormat::U8,
        false,
        ChannelLayout::FourZero,
        channels,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        |ch, i| int_value(128, 1, frames as usize)(ch, i) as u8,
    );
    let mut bus = AudioBus::create(channels, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, 1.0 / 127.0, false);

    // Now read the same data one frame at a time.
    bus.zero();
    for i in 0..frames {
        buffer.read_frames(1, i, i, &mut bus);
    }
    verify_bus(&bus, frames as usize, 0.0, 1.0 / 127.0, false);
}

#[test]
fn read_s16_interleaved_stereo() {
    let frames = 10;
    let buffer = make_buffer::<i16>(
        SampleFormat::S16,
        false,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        |ch, i| int_value(1, 1, frames as usize)(ch, i) as i16,
    );
    let inc = 1.0 / i16::MAX as f32;
    let mut bus = AudioBus::create(2, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, inc, inc, false);

    bus.zero();
    for i in 0..frames {
        buffer.read_frames(1, i, i, &mut bus);
    }
    verify_bus(&bus, frames as usize, inc, inc, false);
}

#[test]
fn read_s32_interleaved_stereo() {
    let frames = 20;
    let buffer = make_buffer::<i32>(
        SampleFormat::S32,
        false,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        |ch, i| int_value(1, 1, frames as usize)(ch, i) as i32,
    );
    let inc = 1.0 / i32::MAX as f32;
    let mut bus = AudioBus::create(2, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, inc, inc, false);

    // Read second 10 frames.
    bus.zero();
    buffer.read_frames(10, 10, 0, &mut bus);
    verify_bus(&bus, 10, 11.0 * inc, inc, false);
}

#[test]
fn read_f32_interleaved_stereo() {
    let frames = 20;
    let buffer = make_buffer::<f32>(
        SampleFormat::F32,
        false,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        float_value(1.0, 1.0, frames as usize),
    );
    let mut bus = AudioBus::create(2, frames);
    buffer.read_frames(10, 0, 0, &mut bus);
    verify_bus(&bus, 10, 1.0, 1.0, true);

    // Read second 10 frames.
    bus.zero();
    buffer.read_frames(10, 10, 0, &mut bus);
    verify_bus(&bus, 10, 11.0, 1.0, true);
}

#[test]
fn read_u8_planar_four_channels() {
    let channels = 4;
    let frames = 20;
    let buffer = make_buffer::<u8>(
        SampleFormat::PlanarU8,
        true,
        ChannelLayout::FourZero,
        channels,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        |ch, i| int_value(128, 1, frames as usize)(ch, i) as u8,
    );
    let inc = 1.0 / 127.0;
    let mut bus = AudioBus::create(channels, frames);
    buffer.read_frames(10, 0, 0, &mut bus);
    verify_bus(&bus, 10, 0.0, inc, false);

    // Read all the frames backwards, one by one.
    bus.zero();
    for i in (0..frames).rev() {
        buffer.read_frames(1, i, i, &mut bus);
    }
    verify_bus(&bus, frames as usize, 0.0, inc, false);

    // Reading 0 frames with different offsets leaves the bus unchanged.
    buffer.read_frames(0, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, inc, false);
    buffer.read_frames(0, 0, 10, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, inc, false);
    buffer.read_frames(0, 10, 0, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, inc, false);
}

#[test]
fn read_s16_planar_stereo() {
    let frames = 20;
    let buffer = make_buffer::<i16>(
        SampleFormat::PlanarS16,
        true,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        |ch, i| int_value(1, 1, frames as usize)(ch, i) as i16,
    );
    let inc = 1.0 / i16::MAX as f32;
    let mut bus = AudioBus::create(2, frames);
    buffer.read_frames(10, 0, 0, &mut bus);
    verify_bus(&bus, 10, inc, inc, false);

    bus.zero();
    for i in (0..frames).rev() {
        buffer.read_frames(1, i, i, &mut bus);
    }
    verify_bus(&bus, frames as usize, inc, inc, false);

    buffer.read_frames(0, 0, 0, &mut bus);
    buffer.read_frames(0, 0, 10, &mut bus);
    buffer.read_frames(0, 10, 0, &mut bus);
    verify_bus(&bus, frames as usize, inc, inc, false);
}

#[test]
fn read_s32_planar_stereo() {
    let frames = 20;
    let inc = 1.0 / i32::MAX as f32;
    let buffer = make_buffer::<i32>(
        SampleFormat::PlanarS32,
        true,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        |ch, i| int_value(1, 1, frames as usize)(ch, i) as i32,
    );
    let mut bus = AudioBus::create(2, frames);
    buffer.read_frames(10, 0, 0, &mut bus);
    verify_bus(&bus, 10, inc, inc, false);

    bus.zero();
    for i in (0..frames).rev() {
        buffer.read_frames(1, i, i, &mut bus);
    }
    verify_bus(&bus, frames as usize, inc, inc, false);

    buffer.read_frames(0, 0, 0, &mut bus);
    buffer.read_frames(0, 0, 10, &mut bus);
    buffer.read_frames(0, 10, 0, &mut bus);
    verify_bus(&bus, frames as usize, inc, inc, false);
}

#[test]
fn read_f32_planar_four_channels() {
    let channels = 4;
    let frames = 100;
    let buffer = make_buffer::<f32>(
        SampleFormat::PlanarF32,
        true,
        ChannelLayout::FourZero,
        channels,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        float_value(1.0, 1.0, frames as usize),
    );
    // F32 is planar, so channel 0 is 1, 2, 3, ..., channel 1 is 101, 102, ...
    let mut bus = AudioBus::create(channels, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, 1.0, 1.0, true);

    // Now read 20 frames from the middle of the buffer.
    bus.zero();
    buffer.read_frames(20, 50, 0, &mut bus);
    verify_bus(&bus, 20, 51.0, 1.0, true);
}

#[test]
fn wrap_or_copy_planar_f32_wraps_without_copy() {
    let frames = 100;
    let buffer = make_buffer::<f32>(
        SampleFormat::PlanarF32,
        true,
        ChannelLayout::FourZero,
        4,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        float_value(1.0, 1.0, frames as usize),
    );
    let bus = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    for ch in 0..4 {
        assert_eq!(
            bus.channel(ch),
            buffer.planar_channel_cast::<f32>(ch as usize)
        );
    }
    // The bus keeps the values after the buffer is dropped.
    drop(buffer);
    verify_bus(&bus, frames as usize, 1.0, 1.0, true);
}

#[test]
fn empty_buffer_frame_count_and_duration() {
    let channels = channel_layout_to_channel_count(ChannelLayout::FourZero);
    let frames = SAMPLE_RATE / 100;
    let buffer = AudioBuffer::create_empty_buffer(
        ChannelLayout::FourZero,
        channels,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
    );
    assert_eq!(buffer.frame_count(), frames);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.duration(), TimeDelta::from_millis(10));
    assert!(!buffer.end_of_stream());

    // Read all frames from the buffer. All data should be 0.
    let mut bus = AudioBus::create(channels, frames);
    bus.channel_mut(0).fill(123.0);
    buffer.read_frames(frames, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, 0.0, false);
}

#[test]
fn trim_empty_buffer() {
    let channels = channel_layout_to_channel_count(ChannelLayout::FourZero);
    let frames = SAMPLE_RATE / 10;
    let duration = TimeDelta::from_millis(100);
    let ten_ms = TimeDelta::from_millis(10);
    let mut buffer = AudioBuffer::create_empty_buffer(
        ChannelLayout::FourZero,
        channels,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
    );
    assert_eq!(buffer.frame_count(), frames);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.duration(), duration);
    assert!(!buffer.end_of_stream());

    let mut bus = AudioBus::create(channels, frames);
    buffer.read_frames(frames, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, 0.0, false);

    // Trim 10ms of frames from the middle of the buffer.
    let trim_start = frames / 2;
    let trim_length = SAMPLE_RATE / 100;
    buffer.trim_range(trim_start, trim_start + trim_length);
    assert_eq!(buffer.frame_count(), frames - trim_length);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.duration(), duration - ten_ms);
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, trim_start as usize, 0.0, 0.0, false);

    // Trim 10ms from the start via both `trim_start` and `trim_range(0, ...)`.
    buffer.trim_start(trim_length);
    assert_eq!(buffer.frame_count(), frames - 2 * trim_length);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(10 * 2));
    buffer.trim_range(0, trim_length);
    assert_eq!(buffer.frame_count(), frames - 3 * trim_length);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(10 * 3));
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, buffer.frame_count() as usize, 0.0, 0.0, false);

    // Trim all remaining frames to 0.
    buffer.trim_start(buffer.frame_count());
    assert_eq!(buffer.frame_count(), 0);
    assert_eq!(buffer.duration(), TimeDelta::ZERO);
}

#[test]
fn trim_planar_f32_stereo_four_channels() {
    let channels = 4;
    let frames = SAMPLE_RATE / 10;
    let ten_ms_frames = SAMPLE_RATE / 100;
    let ten_ms = TimeDelta::from_millis(10);
    let duration = TimeDelta::from_millis(100);
    let mut buffer = make_buffer::<f32>(
        SampleFormat::PlanarF32,
        true,
        ChannelLayout::FourZero,
        channels,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        float_value(0.0, 1.0, frames as usize),
    );
    assert_eq!(buffer.frame_count(), frames);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.duration(), duration);

    let mut bus = AudioBus::create(channels, frames);
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, 1.0, true);

    // Trim off 10ms of frames from the start.
    buffer.trim_start(ten_ms_frames);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.frame_count(), frames - ten_ms_frames);
    assert_eq!(buffer.duration(), duration - ten_ms);
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(
        &bus,
        buffer.frame_count() as usize,
        ten_ms_frames as f32,
        1.0,
        true,
    );

    // Trim off 10ms of frames from the end.
    buffer.trim_end(ten_ms_frames);
    assert_eq!(buffer.frame_count(), frames - 2 * ten_ms_frames);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(10 * 2));
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(
        &bus,
        buffer.frame_count() as usize,
        ten_ms_frames as f32,
        1.0,
        true,
    );

    // Trim off 40ms more from the start.
    buffer.trim_start(4 * ten_ms_frames);
    assert_eq!(buffer.frame_count(), frames - 6 * ten_ms_frames);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(10 * 6));
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(
        &bus,
        buffer.frame_count() as usize,
        5.0 * ten_ms_frames as f32,
        1.0,
        true,
    );

    // Trim off the final 40ms from the end.
    buffer.trim_end(4 * ten_ms_frames);
    assert_eq!(buffer.frame_count(), 0);
    assert_eq!(buffer.timestamp(), TimeDelta::ZERO);
    assert_eq!(buffer.duration(), TimeDelta::ZERO);
}

#[test]
fn memory_pool_planar_buffers_are_pooled() {
    let pool = AudioBufferMemoryPool::new();
    assert_eq!(pool.pool_size_for_testing(), 0);
    let channel_layout = ChannelLayout::Mono;
    let frames = SAMPLE_RATE / 100;
    let buffer = make_buffer::<f32>(
        SampleFormat::PlanarF32,
        true,
        channel_layout,
        1,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        float_value(1.0, 1.0, frames as usize),
    );
    // Creating and returning a buffer should increase the pool size.
    let planes = buffer.planar_data();
    let b1 = AudioBuffer::copy_from(
        spec_at(
            SampleFormat::PlanarF32,
            channel_layout,
            1,
            SAMPLE_RATE,
            frames,
        ),
        &planes,
        TimeDelta::ZERO,
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    drop(b1);
    assert_eq!(pool.pool_size_for_testing(), 1);

    // Even (especially) when used with create_buffer.
    let mut b1 = AudioBuffer::create_buffer(
        spec_at(SampleFormat::U8, channel_layout, 1, SAMPLE_RATE, frames),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    // Mark the pool for destruction and ensure the buffer is still valid.
    drop(pool);
    b1.interleaved_data_mut().fill(0);
    drop(b1);
}

#[test]
fn memory_pool_alignment_planar_channels() {
    let pool = AudioBufferMemoryPool::with_alignment(512);
    let channel_layout = ChannelLayout::SixOne;
    let channel_count = channel_layout_to_channel_count(channel_layout);
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarU8,
            channel_layout,
            channel_count,
            SAMPLE_RATE,
            SAMPLE_RATE,
        ),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(buffer.planar_data().len(), channel_count as usize);
    for i in 0..channel_count as usize {
        assert_eq!(
            buffer.planar_channel(i).as_ptr() as usize % 512,
            0,
            "channel {i}"
        );
    }
    drop(buffer);
    assert_eq!(pool.pool_size_for_testing(), 1);
}

#[test]
fn unpooled_buffers_are_channel_aligned() {
    let channel_layout = ChannelLayout::SixOne;
    let channel_count = channel_layout_to_channel_count(channel_layout);
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarU8,
            channel_layout,
            channel_count,
            SAMPLE_RATE,
            SAMPLE_RATE,
        ),
        None,
    );
    assert_eq!(buffer.planar_data().len(), channel_count as usize);
    for i in 0..channel_count as usize {
        assert_eq!(
            buffer.planar_channel(i).as_ptr() as usize % CHANNEL_ALIGNMENT,
            0,
            "channel {i}"
        );
    }
}

#[test]
fn wrap_or_copy_bitstream_keeps_frame_count() {
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100000,
        ),
        &[0x42],
        TimeDelta::from_micros(1),
        None,
    );
    assert_eq!(buffer.frame_count(), 100000);
    assert_eq!(buffer.data_size(), 1);
    assert!(buffer.is_bitstream_format());
    let bus = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    assert!(bus.is_bitstream_format());
    assert_eq!(bus.frames(), 100000);
    assert_eq!(bus.bitstream_data().len(), 1);
    assert_eq!(bus.get_bitstream_frames(), 100000);
}

#[test]
fn planar_accessors_match_each_other() {
    let frames = 100;
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            frames,
        ),
        None,
    );
    let planar = buffer.planar_data();
    assert_eq!(planar.len(), 2);
    for (ch, plane) in planar.iter().enumerate() {
        let channel = buffer.planar_channel(ch);
        assert_eq!(plane.as_ptr(), channel.as_ptr());
        assert_eq!(plane.len(), channel.len());
        assert_eq!(channel.len(), frames as usize * 4);
    }
}

#[test]
fn trim_updates_data_spans() {
    let mut planar = make_buffer::<f32>(
        SampleFormat::PlanarF32,
        true,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        100,
        TimeDelta::ZERO,
        |ch, i| (ch * 1000 + i) as f32,
    );
    let mut interleaved = make_buffer::<i16>(
        SampleFormat::S16,
        false,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        100,
        TimeDelta::ZERO,
        |ch, i| (ch * 1000 + i) as i16,
    );
    // The memory position of frame 0 of each channel, before any trim. A
    // trim from the start moves the data span forward in place.
    let planar_base = [
        planar.planar_channel(0).as_ptr() as usize,
        planar.planar_channel(1).as_ptr() as usize,
    ];
    let interleaved_base = interleaved.interleaved_data().as_ptr() as usize;
    // The frames that remain. Each frame i has the values i and 1000 + i.
    let mut model: Vec<usize> = (0..100).collect();
    // Both buffers have the same frames, so one model serves for both. The
    // data span starts at the first frame that remains, which is `model[0]`.
    fn check_planar(buffer: &AudioBuffer, model: &[usize], base: [usize; 2]) {
        assert_eq!(buffer.frame_count() as usize, model.len());
        for (ch, &base_ch) in base.iter().enumerate() {
            let want: Vec<f32> = model.iter().map(|&i| (ch * 1000 + i) as f32).collect();
            assert_eq!(buffer.planar_channel_cast::<f32>(ch), want);
            assert_eq!(buffer.planar_channel(ch).len(), model.len() * 4);
            if let Some(&first) = model.first() {
                assert_eq!(
                    buffer.planar_channel(ch).as_ptr() as usize,
                    base_ch + first * 4
                );
            }
        }
    }
    fn check_interleaved(buffer: &AudioBuffer, model: &[usize], base: usize) {
        assert_eq!(buffer.frame_count() as usize, model.len());
        let want: Vec<i16> = model
            .iter()
            .flat_map(|&i| [i as i16, (1000 + i) as i16])
            .collect();
        assert_eq!(buffer.interleaved_data_cast::<i16>(), want);
        assert_eq!(buffer.interleaved_data().len(), model.len() * 4);
        if let Some(&first) = model.first() {
            assert_eq!(
                buffer.interleaved_data().as_ptr() as usize,
                base + first * 4
            );
        }
    }

    // Same steps for both buffers.
    planar.trim_end(20);
    interleaved.trim_end(20);
    model.truncate(80);
    check_planar(&planar, &model, planar_base);
    check_interleaved(&interleaved, &model, interleaved_base);
    planar.trim_start(10);
    interleaved.trim_start(10);
    model.drain(..10);
    check_planar(&planar, &model, planar_base);
    check_interleaved(&interleaved, &model, interleaved_base);
    planar.trim_range(0, 5);
    interleaved.trim_range(0, 5);
    model.drain(..5);
    check_planar(&planar, &model, planar_base);
    check_interleaved(&interleaved, &model, interleaved_base);
    // Interior trim: frames 10..30 of the remaining buffer. The start stays.
    planar.trim_range(10, 30);
    interleaved.trim_range(10, 30);
    model.drain(10..30);
    check_planar(&planar, &model, planar_base);
    check_interleaved(&interleaved, &model, interleaved_base);
    // Trim all remaining frames, then 0-frame trims stay safe.
    let remaining = planar.frame_count();
    planar.trim_start(remaining);
    interleaved.trim_start(remaining);
    model.clear();
    check_planar(&planar, &model, planar_base);
    check_interleaved(&interleaved, &model, interleaved_base);
    planar.trim_start(0);
    planar.trim_end(0);
    check_planar(&planar, &model, planar_base);
}

#[test]
fn trim_start_then_wrap_or_copy_to_audio_bus() {
    let frames = 100;
    let frames_per_alignment = (CHANNEL_ALIGNMENT / 4) as i32;
    let unaligned_trim: i32 = 3;
    assert!(unaligned_trim < frames_per_alignment);
    let mut buffer = make_buffer::<f32>(
        SampleFormat::PlanarF32,
        true,
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        frames,
        TimeDelta::from_millis(10),
        float_value(1.0, 1.0, frames as usize),
    );
    let mut expected = AudioBus::create(2, frames);
    buffer.read_frames(frames, 0, 0, &mut expected);

    // Trimming by a non-aligned number of frames, then copying.
    buffer.trim_start(unaligned_trim);
    let copied = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    assert_eq!(copied.frames(), frames - unaligned_trim);
    for ch in 0..2 {
        assert_eq!(
            copied.channel(ch),
            &expected.channel(ch)[unaligned_trim as usize..]
        );
    }

    // Trimming to an aligned offset, then wrapping in place.
    buffer.trim_start(frames_per_alignment - unaligned_trim);
    let wrapped = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    assert_eq!(wrapped.frames(), frames - frames_per_alignment);
    for ch in 0..2 {
        assert_eq!(
            wrapped.channel(ch),
            &expected.channel(ch)[frames_per_alignment as usize..]
        );
    }
    drop(buffer);
    for ch in 0..2 {
        assert_eq!(
            wrapped.channel(ch),
            &expected.channel(ch)[frames_per_alignment as usize..]
        );
    }
}

#[test]
fn trim_bitstream_buffer_keeps_frames_and_duration() {
    let frames = SAMPLE_RATE / 10;
    let trim_frames = SAMPLE_RATE / 100;
    let data: [u8; 4] = [0x0b, 0x77, 0x01, 0x02];
    let mut bitstream = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            frames,
        ),
        &data,
        TimeDelta::from_millis(25),
        None,
    );
    let initial_duration = bitstream.duration();
    bitstream.trim_start(trim_frames);
    bitstream.trim_end(trim_frames);
    bitstream.trim_range(0, trim_frames);
    assert_eq!(bitstream.frame_count(), frames);
    assert_eq!(bitstream.duration(), initial_duration);
    assert_eq!(bitstream.bitstream_data(), &data);
}

#[test]
fn interleaved_accessors_size() {
    let frames = 100;
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::F32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            frames,
        ),
        None,
    );
    assert_eq!(buffer.interleaved_data().len(), buffer.data_size());
    assert_eq!(buffer.interleaved_data().len(), 2 * frames as usize * 4);
}

fn check_interleaved_cast<T>(sample_format: SampleFormat, value: fn(usize) -> T)
where
    T: SampleValue + std::fmt::Debug + PartialEq + 'static,
{
    let frames = 100;
    let total = 2 * frames as usize;
    let mut buffer = AudioBuffer::create_buffer(
        spec_at(sample_format, ChannelLayout::Stereo, 2, SAMPLE_RATE, frames),
        None,
    );
    let values: Vec<T> = (0..total).map(value).collect();
    buffer.update_interleaved_cast::<T>(&values);
    assert_eq!(buffer.interleaved_data_cast::<T>(), values);
}

#[test]
fn interleaved_data_cast_roundtrip() {
    check_interleaved_cast::<u8>(SampleFormat::U8, |i| i as u8);
    check_interleaved_cast::<i16>(SampleFormat::S16, |i| i as i16);
    check_interleaved_cast::<i32>(SampleFormat::S32, |i| i as i32);
    check_interleaved_cast::<i32>(SampleFormat::S24, |i| i as i32);
    check_interleaved_cast::<f32>(SampleFormat::F32, |i| i as f32);
}

#[test]
fn bitstream_accessors_return_copied_bytes() {
    let data: [u8; 4] = [0x01, 0x02, 0x03, 0x04];
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        &data,
        TimeDelta::from_micros(1),
        None,
    );
    assert_eq!(buffer.bitstream_data().len(), data.len());
    assert_eq!(buffer.data_size(), data.len());
    assert_eq!(buffer.bitstream_data(), &data);
}

#[test]
fn is_compatible_sample_format_all_formats() {
    // Every SampleFormat value, from Unknown (0) to Dtse (16).
    for value in 0..=16 {
        let format = match value {
            0 => SampleFormat::Unknown,
            1 => SampleFormat::U8,
            2 => SampleFormat::S16,
            3 => SampleFormat::S32,
            4 => SampleFormat::F32,
            5 => SampleFormat::PlanarS16,
            6 => SampleFormat::PlanarF32,
            7 => SampleFormat::PlanarS32,
            8 => SampleFormat::S24,
            9 => SampleFormat::Ac3,
            10 => SampleFormat::Eac3,
            11 => SampleFormat::MpegHAudio,
            12 => SampleFormat::PlanarU8,
            13 => SampleFormat::Dts,
            14 => SampleFormat::DtsxP2,
            15 => SampleFormat::IecDts,
            _ => SampleFormat::Dtse,
        };
        let is_u8 = matches!(format, SampleFormat::U8 | SampleFormat::PlanarU8);
        let is_s16 = matches!(format, SampleFormat::S16 | SampleFormat::PlanarS16);
        let is_s32 = matches!(
            format,
            SampleFormat::S32 | SampleFormat::PlanarS32 | SampleFormat::S24
        );
        let is_f32 = matches!(format, SampleFormat::F32 | SampleFormat::PlanarF32);
        assert_eq!(
            AudioBuffer::is_compatible_sample_format::<u8>(format),
            is_u8
        );
        assert_eq!(
            AudioBuffer::is_compatible_sample_format::<i16>(format),
            is_s16
        );
        assert_eq!(
            AudioBuffer::is_compatible_sample_format::<i32>(format),
            is_s32
        );
        assert_eq!(
            AudioBuffer::is_compatible_sample_format::<f32>(format),
            is_f32
        );
    }
}

#[test]
#[should_panic]
fn interleaved_accessor_on_planar_panics() {
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        None,
    );
    let _ = buffer.interleaved_data();
}

#[test]
#[should_panic]
fn bitstream_accessor_on_planar_panics() {
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        None,
    );
    let _ = buffer.bitstream_data();
}

#[test]
#[should_panic]
fn planar_channel_out_of_range_panics() {
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        None,
    );
    let _ = buffer.planar_channel(2);
}

#[test]
#[should_panic]
fn planar_channel_cast_wrong_size_panics() {
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        None,
    );
    let _ = buffer.planar_channel_cast::<i16>(0);
}

#[test]
#[should_panic]
fn interleaved_cast_of_same_size_wrong_type_panics() {
    // The sizes match (4 bytes), but the types do not.
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::F32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        None,
    );
    let _ = buffer.interleaved_data_cast::<i32>();
}

#[test]
#[should_panic]
fn bitstream_buffer_interleaved_accessor_panics() {
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        &[1, 2, 3, 4],
        TimeDelta::from_micros(1),
        None,
    );
    let _ = buffer.interleaved_data();
}

#[test]
#[should_panic]
fn eos_buffer_data_accessor_panics() {
    let buffer = AudioBuffer::create_eos_buffer();
    let _ = buffer.bitstream_data();
}

#[test]
#[should_panic]
fn empty_buffer_data_accessor_panics() {
    let buffer = AudioBuffer::create_empty_buffer(
        ChannelLayout::Stereo,
        2,
        SAMPLE_RATE,
        100,
        TimeDelta::ZERO,
    );
    let _ = buffer.interleaved_data();
}

#[test]
#[should_panic]
fn read_pcm_into_bitstream_bus_panics() {
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::S16,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        None,
    );
    let mut bus = AudioBus::create_bitstream(2, 100);
    buffer.read_frames(100, 0, 0, &mut bus);
}

#[test]
#[should_panic]
fn read_bitstream_into_pcm_bus_panics() {
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100,
        ),
        &[1, 2, 3, 4],
        TimeDelta::from_micros(1),
        None,
    );
    let mut bus = AudioBus::create(2, 100);
    buffer.read_frames(100, 0, 0, &mut bus);
}

#[test]
#[should_panic]
fn create_from_external_memory_misaligned_s16_panics() {
    let memory = OwnedMemory::with_start(vec![0u8; 2 * 16 * 2 + 1], 1);
    let _ = AudioBuffer::create_from_external_memory(
        spec_at(SampleFormat::S16, ChannelLayout::Stereo, 2, SAMPLE_RATE, 16),
        NO_TIMESTAMP,
        Box::new(memory),
    );
}

#[test]
#[should_panic]
fn create_from_external_memory_misaligned_planar_f32_panics() {
    let memory = OwnedMemory::with_start(vec![0u8; 2 * 16 * 4 + 1], 1);
    let _ = AudioBuffer::create_from_external_memory(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            16,
        ),
        NO_TIMESTAMP,
        Box::new(memory),
    );
}

#[test]
fn create_from_external_memory_misaligned_byte_formats_work() {
    // Byte-sized and bitstream formats do not need multi-byte alignment.
    let memory = OwnedMemory::with_start(vec![7u8; 2 * 16 * 4 + 1], 1);
    let buffer = AudioBuffer::create_from_external_memory(
        spec_at(SampleFormat::U8, ChannelLayout::Stereo, 2, SAMPLE_RATE, 16),
        NO_TIMESTAMP,
        Box::new(memory),
    );
    assert_eq!(buffer.interleaved_data(), &[7u8; 32]);

    let memory = OwnedMemory::with_start(vec![9u8; 2 * 16 * 4 + 1], 1);
    let buffer = AudioBuffer::create_from_external_memory(
        spec_at(
            SampleFormat::IecDts,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            16,
        ),
        NO_TIMESTAMP,
        Box::new(memory),
    );
    assert_eq!(buffer.bitstream_data(), &[9u8; 128]);
}

/// Checks that `f` panics. It is the check of `EXPECT_CHECK_DEATH`.
fn assert_panics(what: &str, f: impl FnOnce()) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    assert!(result.is_err(), "expected a panic: {what}");
}

#[test]
fn bitstream_bus_partial_copy_panics() {
    // WrapOrCopyToAudioBus() of a bitstream buffer with a huge frame count:
    // the bus cannot be copied into PCM frames.
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            100000,
        ),
        &[0x42],
        TimeDelta::from_micros(1),
        None,
    );
    let bus = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    let mut dest = AudioBus::create(2, 100000);
    assert_panics("CopyPartialFramesTo of a bitstream bus", || {
        bus.copy_partial_frames_to(0, 100000, 0, &mut dest);
    });
}

#[test]
fn incompatible_accessors_panic() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = 2;
    let frames = 100;
    let data = [0x01u8, 0x02, 0x03, 0x04];

    // A planar buffer disallows interleaved and bitstream accessors, a
    // planar_channel index that is out of range, and cast to a wrong type.
    let planar = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarF32,
            channel_layout,
            channels,
            SAMPLE_RATE,
            frames,
        ),
        None,
    );
    assert_panics("planar interleaved_data", || {
        let _ = planar.interleaved_data();
    });
    assert_panics("planar bitstream_data", || {
        let _ = planar.bitstream_data();
    });
    assert_panics("planar planar_channel out of range", || {
        let _ = planar.planar_channel(channels as usize);
    });
    assert_panics("planar planar_channel_cast<i16>", || {
        let _ = planar.planar_channel_cast::<i16>(0);
    });
    // The sizes match (4 bytes), but the types do not.
    assert_panics("planar planar_channel_cast<i32>", || {
        let _ = planar.planar_channel_cast::<i32>(0);
    });
    assert_panics("planar interleaved_data_cast<f32>", || {
        let _ = planar.interleaved_data_cast::<f32>();
    });

    // An interleaved buffer disallows planar and bitstream accessors.
    let interleaved = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::F32,
            channel_layout,
            channels,
            SAMPLE_RATE,
            frames,
        ),
        None,
    );
    assert_panics("interleaved planar_data", || {
        let _ = interleaved.planar_data();
    });
    assert_panics("interleaved planar_channel", || {
        let _ = interleaved.planar_channel(0);
    });
    assert_panics("interleaved bitstream_data", || {
        let _ = interleaved.bitstream_data();
    });
    assert_panics("interleaved interleaved_data_cast<i16>", || {
        let _ = interleaved.interleaved_data_cast::<i16>();
    });
    assert_panics("interleaved interleaved_data_cast<i32>", || {
        let _ = interleaved.interleaved_data_cast::<i32>();
    });
    assert_panics("interleaved planar_channel_cast<f32>", || {
        let _ = interleaved.planar_channel_cast::<f32>(0);
    });

    // A bitstream buffer disallows planar and interleaved accessors.
    let bitstream = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            channel_layout,
            channels,
            SAMPLE_RATE,
            frames,
        ),
        &data,
        TimeDelta::from_micros(1),
        None,
    );
    assert_panics("bitstream interleaved_data", || {
        let _ = bitstream.interleaved_data();
    });
    assert_panics("bitstream planar_data", || {
        let _ = bitstream.planar_data();
    });
    assert_panics("bitstream planar_channel", || {
        let _ = bitstream.planar_channel(0);
    });

    // An end-of-stream buffer disallows all data accessors.
    let eos = AudioBuffer::create_eos_buffer();
    assert_panics("eos interleaved_data", || {
        let _ = eos.interleaved_data();
    });
    assert_panics("eos planar_data", || {
        let _ = eos.planar_data();
    });
    assert_panics("eos planar_channel", || {
        let _ = eos.planar_channel(0);
    });
    assert_panics("eos bitstream_data", || {
        let _ = eos.bitstream_data();
    });

    // An empty buffer disallows all data accessors.
    let empty = AudioBuffer::create_empty_buffer(
        channel_layout,
        channels,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
    );
    assert_panics("empty interleaved_data", || {
        let _ = empty.interleaved_data();
    });
    assert_panics("empty planar_data", || {
        let _ = empty.planar_data();
    });
    assert_panics("empty planar_channel", || {
        let _ = empty.planar_channel(0);
    });
    assert_panics("empty bitstream_data", || {
        let _ = empty.bitstream_data();
    });

    // Reading PCM into a bitstream bus, or a bitstream into a PCM bus.
    let mut pcm_bus = AudioBus::create(channels, frames);
    let mut bitstream_bus = AudioBus::create_bitstream(channels, frames);
    assert_panics("planar ReadFrames into bitstream bus", || {
        planar.read_frames(frames, 0, 0, &mut bitstream_bus);
    });
    assert_panics("bitstream ReadFrames into PCM bus", || {
        bitstream.read_frames(frames, 0, 0, &mut pcm_bus);
    });
}

#[test]
fn create_from_external_memory_misaligned_panics_for_multi_byte_formats() {
    // The C++ test uses a span that starts at byte 1 of its array.
    let channels = 2;
    let frames = 16;
    let make = |format: SampleFormat| {
        let memory = OwnedMemory::with_start(vec![0u8; 2 * 16 * 4 + 1], 1);
        AudioBuffer::create_from_external_memory(
            spec_at(format, ChannelLayout::Stereo, channels, SAMPLE_RATE, frames),
            NO_TIMESTAMP,
            Box::new(memory),
        )
    };
    // Byte-sized and bitstream formats do not require multi-byte alignment.
    assert_eq!(make(SampleFormat::U8).interleaved_data().len(), 32);
    assert_eq!(make(SampleFormat::IecDts).bitstream_data().len(), 128);
    // Multi-byte interleaved and planar formats require sample alignment.
    assert_panics("S16 misaligned", || {
        let _ = make(SampleFormat::S16);
    });
    assert_panics("F32 misaligned", || {
        let _ = make(SampleFormat::F32);
    });
    assert_panics("PlanarF32 misaligned", || {
        let _ = make(SampleFormat::PlanarF32);
    });
}

/// `TrimRangeTest`: the same steps for planar and interleaved F32.
fn trim_range_test(planar: bool) {
    let channel_layout = ChannelLayout::FourZero;
    let channels = channel_layout_to_channel_count(channel_layout);
    let frames: i32 = SAMPLE_RATE / 10;
    let timestamp = TimeDelta::ZERO;
    let duration = TimeDelta::from_millis(100);
    let sample_format = if planar {
        SampleFormat::PlanarF32
    } else {
        SampleFormat::F32
    };
    let mut buffer = make_buffer::<f32>(
        sample_format,
        planar,
        channel_layout,
        channels,
        SAMPLE_RATE,
        frames,
        timestamp,
        float_value(0.0, 1.0, frames as usize),
    );
    assert_eq!(buffer.frame_count(), frames);
    assert_eq!(buffer.timestamp(), timestamp);
    assert_eq!(buffer.duration(), duration);

    let mut bus = AudioBus::create(channels, frames);
    // Verify all frames before trimming.
    buffer.read_frames(frames, 0, 0, &mut bus);
    verify_bus(&bus, frames as usize, 0.0, 1.0, true);

    // Trim 10ms of frames from the middle of the buffer.
    let mut trim_start = frames / 2;
    let trim_length = SAMPLE_RATE / 100;
    let trim_duration = TimeDelta::from_millis(10);
    buffer.trim_range(trim_start, trim_start + trim_length);
    assert_eq!(buffer.frame_count(), frames - trim_length);
    assert_eq!(buffer.timestamp(), timestamp);
    assert_eq!(buffer.duration(), duration - trim_duration);
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, trim_start as usize, 0.0, 1.0, true);
    verify_bus_with_offset(
        &bus,
        trim_start as usize,
        (buffer.frame_count() - trim_start) as usize,
        0.0,
        trim_length as f32,
        1.0,
        true,
    );

    // Trim 10ms of frames from the start, which adjusts the start offset.
    buffer.trim_start(trim_length);
    trim_start -= trim_length;
    assert_eq!(buffer.frame_count(), frames - 2 * trim_length);
    assert_eq!(buffer.timestamp(), timestamp);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(20));
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, trim_start as usize, trim_length as f32, 1.0, true);
    verify_bus_with_offset(
        &bus,
        trim_start as usize,
        (buffer.frame_count() - trim_start) as usize,
        trim_length as f32,
        trim_length as f32,
        1.0,
        true,
    );

    // Trim 10ms of frames from the end, which adjusts the frame count.
    buffer.trim_end(trim_length);
    assert_eq!(buffer.frame_count(), frames - 3 * trim_length);
    assert_eq!(buffer.timestamp(), timestamp);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(30));
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, trim_start as usize, trim_length as f32, 1.0, true);
    verify_bus_with_offset(
        &bus,
        trim_start as usize,
        (buffer.frame_count() - trim_start) as usize,
        trim_length as f32,
        trim_length as f32,
        1.0,
        true,
    );

    // Trim another 10ms from the inner portion of the buffer.
    buffer.trim_range(trim_start, trim_start + trim_length);
    assert_eq!(buffer.frame_count(), frames - 4 * trim_length);
    assert_eq!(buffer.timestamp(), timestamp);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(40));
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, trim_start as usize, trim_length as f32, 1.0, true);
    verify_bus_with_offset(
        &bus,
        trim_start as usize,
        (buffer.frame_count() - trim_start) as usize,
        trim_length as f32,
        (trim_length * 2) as f32,
        1.0,
        true,
    );

    // Trim off the end using trim_range() to ensure the end index is exclusive.
    buffer.trim_range(buffer.frame_count() - trim_length, buffer.frame_count());
    assert_eq!(buffer.frame_count(), frames - 5 * trim_length);
    assert_eq!(buffer.timestamp(), timestamp);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(50));
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(&bus, trim_start as usize, trim_length as f32, 1.0, true);
    verify_bus_with_offset(
        &bus,
        trim_start as usize,
        (buffer.frame_count() - trim_start) as usize,
        trim_length as f32,
        (trim_length * 2) as f32,
        1.0,
        true,
    );

    // Trim off the start using trim_range() to ensure the start index is inclusive.
    buffer.trim_range(0, trim_length);
    trim_start -= trim_length;
    assert_eq!(buffer.frame_count(), frames - 6 * trim_length);
    assert_eq!(buffer.timestamp(), timestamp);
    assert_eq!(buffer.duration(), duration - TimeDelta::from_millis(60));
    bus.zero();
    buffer.read_frames(buffer.frame_count(), 0, 0, &mut bus);
    verify_bus(
        &bus,
        trim_start as usize,
        (2 * trim_length) as f32,
        1.0,
        true,
    );
    verify_bus_with_offset(
        &bus,
        trim_start as usize,
        (buffer.frame_count() - trim_start) as usize,
        (trim_length * 2) as f32,
        (trim_length * 2) as f32,
        1.0,
        true,
    );
}

#[test]
fn trim_range_planar_f32() {
    trim_range_test(true);
}

#[test]
fn trim_range_interleaved_f32() {
    trim_range_test(false);
}

#[test]
fn copy_from_copies_buffer_properties() {
    let channel_layout = ChannelLayout::Mono;
    let original = make_buffer::<u8>(
        SampleFormat::U8,
        false,
        channel_layout,
        1,
        SAMPLE_RATE,
        SAMPLE_RATE / 100,
        TimeDelta::ZERO,
        |ch, i| int_value(0, 1, (SAMPLE_RATE / 100) as usize)(ch, i) as u8,
    );
    let spans = original.interleaved_data();
    let copy = AudioBuffer::copy_from(
        spec_at(
            SampleFormat::U8,
            original.channel_layout(),
            original.channel_count(),
            original.sample_rate(),
            original.frame_count(),
        ),
        &[spans],
        original.timestamp(),
        None,
    );
    assert_eq!(copy.frame_count(), original.frame_count());
    assert_eq!(copy.timestamp(), original.timestamp());
    assert_eq!(copy.duration(), original.duration());
    assert_eq!(copy.sample_rate(), original.sample_rate());
    assert_eq!(copy.channel_count(), original.channel_count());
    assert_eq!(copy.channel_layout(), original.channel_layout());
    assert!(!original.end_of_stream());
    assert_eq!(copy.interleaved_data(), original.interleaved_data());
}

#[test]
fn copy_bitstream_from_ac3_metadata() {
    let data: Vec<u8> = (0..32).collect();
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            128,
        ),
        &data,
        TimeDelta::from_micros(1337),
        None,
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(buffer.channel_count(), 2);
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.frame_count(), 128);
    assert_eq!(buffer.timestamp(), TimeDelta::from_micros(1337));
    assert_eq!(buffer.data_size(), data.len());
    assert!(buffer.is_bitstream_format());
    assert!(!buffer.end_of_stream());
    assert_eq!(buffer.bitstream_data(), &data);
}

#[test]
fn copy_bitstream_from_iec_dts_metadata() {
    let data: Vec<u8> = (0..32).collect();
    let buffer = AudioBuffer::copy_bitstream_from(
        spec_at(
            SampleFormat::IecDts,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            512,
        ),
        &data,
        TimeDelta::from_micros(1337),
        None,
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(buffer.channel_count(), 2);
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.frame_count(), 512);
    assert_eq!(buffer.timestamp(), TimeDelta::from_micros(1337));
    // The size is frames * 4 bytes * channels, not the size of the data.
    assert_eq!(buffer.data_size(), 512 * 4 * 2);
    assert!(buffer.is_bitstream_format());
    assert!(!buffer.end_of_stream());
}

#[test]
fn create_bitstream_buffer_metadata() {
    let buffer = AudioBuffer::create_bitstream_buffer(
        spec_at(
            SampleFormat::Ac3,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            128,
        ),
        32,
        None,
    );
    assert_eq!(buffer.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(buffer.frame_count(), 128);
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.timestamp(), NO_TIMESTAMP);
    assert!(buffer.is_bitstream_format());
    assert!(!buffer.end_of_stream());
}

#[test]
fn create_from_external_memory_planar_f32_odd_frames_values() {
    let frames = 5;
    let channel0: [f32; 5] = [0.1, 0.2, 0.3, 0.4, 0.5];
    let channel1: [f32; 5] = [-0.1, -0.2, -0.3, -0.4, -0.5];
    let mut bytes = Vec::new();
    for v in channel0.iter().chain(channel1.iter()) {
        bytes.extend_from_slice(&v.to_ne_bytes());
    }
    let buffer = AudioBuffer::create_from_external_memory(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            frames,
        ),
        TimeDelta::from_micros(1337),
        Box::new(OwnedMemory::new(bytes)),
    );
    assert_eq!(buffer.planar_channel_cast::<f32>(0), channel0.to_vec());
    assert_eq!(buffer.planar_channel_cast::<f32>(1), channel1.to_vec());
    let mut read_bus = AudioBus::create(2, frames);
    buffer.read_frames(frames, 0, 0, &mut read_bus);
    for i in 0..frames as usize {
        assert_close(channel0[i], read_bus.channel(0)[i]);
        assert_close(channel1[i], read_bus.channel(1)[i]);
    }
    // Plane 1 starts at byte offset 20, which is not aligned for a bus, so
    // wrap_or_copy copies the samples.
    let copied = AudioBuffer::wrap_or_copy_to_audio_bus(&buffer);
    for i in 0..frames as usize {
        assert_close(channel0[i], copied.channel(0)[i]);
        assert_close(channel1[i], copied.channel(1)[i]);
    }
}

#[test]
fn memory_pool_copy_from_and_create_buffer_counts() {
    let pool = AudioBufferMemoryPool::new();
    assert_eq!(pool.pool_size_for_testing(), 0);
    let channel_layout = ChannelLayout::Mono;
    let frames = SAMPLE_RATE / 100;
    let buffer = make_buffer::<u8>(
        SampleFormat::U8,
        false,
        channel_layout,
        1,
        SAMPLE_RATE,
        frames,
        TimeDelta::ZERO,
        |ch, i| int_value(0, 1, frames as usize)(ch, i) as u8,
    );
    // Creating and returning a buffer should increase the pool size.
    let b1 = AudioBuffer::copy_from(
        spec_at(SampleFormat::U8, channel_layout, 1, SAMPLE_RATE, frames),
        &[buffer.interleaved_data()],
        buffer.timestamp(),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    drop(b1);
    assert_eq!(pool.pool_size_for_testing(), 1);

    // Even (especially) when used with create_buffer.
    let b1 = AudioBuffer::create_buffer(
        spec_at(SampleFormat::U8, channel_layout, 1, SAMPLE_RATE, frames),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    let b2 = AudioBuffer::create_buffer(
        spec_at(SampleFormat::U8, channel_layout, 1, SAMPLE_RATE, frames),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    drop(b2);
    assert_eq!(pool.pool_size_for_testing(), 1);
    drop(b1);
    assert_eq!(pool.pool_size_for_testing(), 2);

    // A buffer of a different size does not reuse a pooled buffer.
    let mut b2 = AudioBuffer::create_buffer(
        spec_at(SampleFormat::U8, channel_layout, 1, SAMPLE_RATE, frames / 2),
        Some(Arc::clone(&pool)),
    );
    assert_eq!(pool.pool_size_for_testing(), 0);
    // Mark the pool for destruction and ensure the buffer is still valid.
    drop(pool);
    let frame_count = b2.frame_count() as usize;
    b2.interleaved_data_mut()[..frame_count].fill(0);
    drop(b2);
}

#[test]
fn planar_channel_spans_exclude_padding_f32() {
    // Three frames of F32 is 12 bytes per channel, which is not a multiple of
    // the channel alignment.
    let frames = 3;
    let data_size_per_channel = frames as usize * 4;
    let expected_block_size = data_size_per_channel.div_ceil(CHANNEL_ALIGNMENT) * CHANNEL_ALIGNMENT;
    assert!(expected_block_size > data_size_per_channel);
    let buffer = AudioBuffer::create_buffer(
        spec_at(
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            frames,
        ),
        None,
    );
    assert_eq!(buffer.data_size(), 2 * expected_block_size);
    for ch in 0..2 {
        assert_eq!(buffer.planar_channel(ch).len(), data_size_per_channel);
        assert_eq!(buffer.planar_data()[ch].len(), data_size_per_channel);
    }
}

fn planar_channel_cast_test<T>(sample_format: SampleFormat, value: fn(usize) -> T)
where
    T: SampleValue + std::fmt::Debug + PartialEq + 'static,
{
    let frames = 128;
    let mut buffer = AudioBuffer::create_buffer(
        spec_at(sample_format, ChannelLayout::Stereo, 2, SAMPLE_RATE, frames),
        None,
    );
    // Write distinct values to each channel.
    for ch in 0..2usize {
        let samples: Vec<T> = (0..frames as usize).map(|_| value(ch + 1)).collect();
        buffer.update_planar_channel_cast::<T>(ch, &samples);
    }
    for ch in 0..2usize {
        let channel = buffer.planar_channel_cast::<T>(ch);
        assert_eq!(channel.len(), frames as usize);
        assert!(channel.iter().all(|&s| s == value(ch + 1)));
    }
}

#[test]
fn planar_channel_cast_all_types() {
    planar_channel_cast_test::<u8>(SampleFormat::PlanarU8, |v| v as u8);
    planar_channel_cast_test::<i16>(SampleFormat::PlanarS16, |v| v as i16);
    planar_channel_cast_test::<i32>(SampleFormat::PlanarS32, |v| v as i32);
    planar_channel_cast_test::<f32>(SampleFormat::PlanarF32, |v| v as f32);
}
