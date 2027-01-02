// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::sync::Arc;

use media_base_s1::audio_bus::{AudioBus, SampleValue};
use media_base_s1::channel_layout::{channel_layout_to_channel_count, ChannelLayout};
use media_base_s1::sample_format::SampleFormat;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s3::audio_buffer::{AudioBuffer, AudioBufferSpec};

use super::AudioBufferQueue;

const SAMPLE_RATE: i32 = 44100;

#[derive(Clone, Copy, PartialEq)]
enum ValueType {
    Normal,
    Float,
}

// gtest's `ASSERT_FLOAT_EQ` for f32: the values may differ by up to 4 units in
// the last place.
fn float_eq(expected: f32, actual: f32) -> bool {
    fn biased(x: f32) -> i64 {
        let bits = x.to_bits();
        if bits & 0x8000_0000 != 0 {
            i64::from(!bits.wrapping_add(1))
        } else {
            i64::from(bits | 0x8000_0000)
        }
    }
    if expected.is_nan() || actual.is_nan() {
        return false;
    }
    (biased(expected) - biased(actual)).abs() <= 4
}

fn verify_bus(
    bus: &AudioBus<'_>,
    offset: i32,
    frames: i32,
    buffer_size: i32,
    start: f32,
    increment: f32,
    value_type: ValueType,
) {
    for ch in 0..bus.channels() {
        let v = start + ch as f32 * buffer_size as f32 * increment;
        let channel_data = bus.channel(ch);
        for i in offset..offset + frames {
            let mut expected_value = v + (i - offset) as f32 * increment;
            if value_type == ValueType::Float {
                expected_value /= f32::from(u16::MAX);
            }
            let actual = channel_data[i as usize];
            assert!(
                float_eq(expected_value, actual),
                "i={i}, ch={ch}: expected {expected_value}, got {actual}"
            );
        }
    }
}

// Fills a buffer of values that follow `start + ch * frames * increment +
// i * increment`, with every value converted by `convert`.
#[allow(clippy::arc_with_non_send_sync)] // The buffer is shared on one thread, as `scoped_refptr` is in C++.
fn fill_buffer<T: SampleValue + 'static>(
    mut output: AudioBuffer,
    format: SampleFormat,
    channels: i32,
    frames: i32,
    start: f32,
    increment: f32,
    convert: impl Fn(f32) -> T,
) -> Arc<AudioBuffer> {
    let is_planar = media_base_s1::sample_format::is_planar(format);
    let frames_usize = frames as usize;
    if is_planar {
        for ch in 0..channels {
            let v = start + ch as f32 * frames as f32 * increment;
            let samples: Vec<T> = (0..frames_usize)
                .map(|i| convert(v + i as f32 * increment))
                .collect();
            output.update_planar_channel_cast::<T>(ch as usize, &samples);
        }
    } else {
        let mut samples = vec![T::default(); frames_usize * channels as usize];
        for ch in 0..channels {
            let v = start + ch as f32 * frames as f32 * increment;
            for i in 0..frames_usize {
                samples[ch as usize + i * channels as usize] = convert(v + i as f32 * increment);
            }
        }
        output.update_interleaved_cast::<T>(&samples);
    }
    Arc::new(output)
}

fn make_float_buffer(
    format: SampleFormat,
    channel_layout: ChannelLayout,
    start: f32,
    increment: f32,
    frames: i32,
) -> Arc<AudioBuffer> {
    // `MakeAudioBuffer<float>` of media/base/test_helpers.cc: the values are
    // divided by the largest uint16 value.
    make_int_buffer::<f32>(format, channel_layout, start, increment, frames, |v| {
        v / f32::from(u16::MAX)
    })
}

fn make_int_buffer<T: SampleValue + 'static>(
    format: SampleFormat,
    channel_layout: ChannelLayout,
    start: f32,
    increment: f32,
    frames: i32,
    convert: impl Fn(f32) -> T,
) -> Arc<AudioBuffer> {
    let channels = channel_layout_to_channel_count(channel_layout);
    let spec = AudioBufferSpec {
        sample_format: format,
        channel_layout,
        channel_count: channels,
        sample_rate: SAMPLE_RATE,
        frame_count: frames,
    };
    let mut output = AudioBuffer::create_buffer(spec, None);
    output.set_timestamp(NO_TIMESTAMP);
    fill_buffer::<T>(output, format, channels, frames, start, increment, convert)
}

// `MakeBitstreamAudioBuffer` of media/base/test_helpers.cc.
#[allow(clippy::arc_with_non_send_sync)] // The buffer is shared on one thread, as `scoped_refptr` is in C++.
fn make_bitstream_buffer(
    format: SampleFormat,
    channel_layout: ChannelLayout,
    sample_rate: i32,
    start: u8,
    increment: u8,
    frames: i32,
    data_size: usize,
) -> Arc<AudioBuffer> {
    let spec = AudioBufferSpec {
        sample_format: format,
        channel_layout,
        channel_count: channel_layout_to_channel_count(channel_layout),
        sample_rate,
        frame_count: frames,
    };
    let mut output = AudioBuffer::create_bitstream_buffer(spec, data_size, None);
    output.set_timestamp(NO_TIMESTAMP);
    let buffer = output.bitstream_data_mut();
    for (i, byte) in buffer.iter_mut().enumerate().take(data_size) {
        *byte = (usize::from(start) + i * usize::from(increment)) as u8;
    }
    Arc::new(output)
}

// `VerifyBitstreamAudioBus` of media/base/test_helpers.cc.
fn verify_bitstream_audio_bus(bus: &AudioBus<'_>, start: u8, increment: u8) {
    assert!(bus.is_bitstream_format());
    let mut expected_value = start;
    for &datum in bus.bitstream_data() {
        assert_eq!(datum, expected_value);
        expected_value = expected_value.wrapping_add(increment);
    }
}

// `VerifyBitstreamIECDtsAudioBus` of media/base/test_helpers.cc.
fn verify_bitstream_iec_dts_audio_bus(
    bus: &AudioBus<'_>,
    data_size: usize,
    start: u8,
    increment: u8,
) {
    assert!(bus.is_bitstream_format());
    let mut expected_value = start;
    for &datum in bus.bitstream_data().iter().take(data_size) {
        assert_eq!(datum, expected_value);
        expected_value = expected_value.wrapping_add(increment);
    }
}

#[test]
fn append_and_clear() {
    let channel_layout = ChannelLayout::Mono;
    let mut buffer = AudioBufferQueue::new();
    assert_eq!(0, buffer.frames());
    buffer.append(make_int_buffer::<u8>(
        SampleFormat::U8,
        channel_layout,
        10.0,
        1.0,
        8,
        |v| v as u8,
    ));
    assert_eq!(8, buffer.frames());
    buffer.clear();
    assert_eq!(0, buffer.frames());
    buffer.append(make_int_buffer::<u8>(
        SampleFormat::U8,
        channel_layout,
        20.0,
        1.0,
        8,
        |v| v as u8,
    ));
    assert_eq!(8, buffer.frames());
}

#[test]
fn multiple_append() {
    let channel_layout = ChannelLayout::Mono;
    let mut buffer = AudioBufferQueue::new();
    for expected in [8, 16, 24, 32, 40] {
        buffer.append(make_int_buffer::<u8>(
            SampleFormat::U8,
            channel_layout,
            10.0,
            1.0,
            8,
            |v| v as u8,
        ));
        assert_eq!(expected, buffer.frames());
    }
}

#[test]
fn iterator_check() {
    let channel_layout = ChannelLayout::Mono;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();
    let mut bus = AudioBus::create(channels, 100);

    // Append 40 frames in 5 buffers. Intersperse ReadFrames() to make the
    // iterator is pointing to the correct position.
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        10.0,
        1.0,
        8,
    ));
    assert_eq!(8, buffer.frames());

    assert_eq!(4, buffer.read_frames(4, 0, &mut bus));
    assert_eq!(4, buffer.frames());
    let frames = bus.frames();
    verify_bus(&bus, 0, 4, frames, 10.0, 1.0, ValueType::Float);

    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        20.0,
        1.0,
        8,
    ));
    assert_eq!(12, buffer.frames());
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        30.0,
        1.0,
        8,
    ));
    assert_eq!(20, buffer.frames());

    buffer.seek_frames(16);
    assert_eq!(4, buffer.read_frames(4, 0, &mut bus));
    assert_eq!(0, buffer.frames());
    let frames = bus.frames();
    verify_bus(&bus, 0, 4, frames, 34.0, 1.0, ValueType::Float);

    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        40.0,
        1.0,
        8,
    ));
    assert_eq!(8, buffer.frames());
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        50.0,
        1.0,
        8,
    ));
    assert_eq!(16, buffer.frames());

    assert_eq!(4, buffer.read_frames(4, 0, &mut bus));
    let frames = bus.frames();
    verify_bus(&bus, 0, 4, frames, 40.0, 1.0, ValueType::Float);

    // Read off the end of the buffer.
    assert_eq!(12, buffer.frames());
    buffer.seek_frames(8);
    assert_eq!(4, buffer.read_frames(100, 0, &mut bus));
    let frames = bus.frames();
    verify_bus(&bus, 0, 4, frames, 54.0, 1.0, ValueType::Float);
}

#[test]
fn seek() {
    let channel_layout = ChannelLayout::Stereo;
    let mut buffer = AudioBufferQueue::new();

    // Add 6 frames of data.
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        1.0,
        1.0,
        6,
    ));
    assert_eq!(6, buffer.frames());

    // Seek past 2 frames.
    buffer.seek_frames(2);
    assert_eq!(4, buffer.frames());

    // Seek to end of data.
    buffer.seek_frames(4);
    assert_eq!(0, buffer.frames());

    // At end, seek now fails unless 0 specified.
    buffer.seek_frames(0);
}

#[test]
fn read_bitstream() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 24 frames of data.
    buffer.append(make_bitstream_buffer(
        SampleFormat::Eac3,
        channel_layout,
        SAMPLE_RATE,
        1,
        1,
        4,
        2,
    ));
    buffer.append(make_bitstream_buffer(
        SampleFormat::Eac3,
        channel_layout,
        SAMPLE_RATE,
        9,
        1,
        20,
        10,
    ));
    assert_eq!(24, buffer.frames());

    // The first audio buffer contains 4 frames.
    let mut bus = AudioBus::create_bitstream(channels, buffer.frames());
    assert_eq!(4, buffer.read_frames(buffer.frames(), 0, &mut bus));
    verify_bitstream_audio_bus(&bus, 1, 1);

    // The second audio buffer contains 20 frames.
    assert_eq!(20, buffer.read_frames(buffer.frames(), 0, &mut bus));
    verify_bitstream_audio_bus(&bus, 9, 1);
}

#[test]
fn read_bitstream_iec_dts() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();
    let first_data_size = 4 * std::mem::size_of::<f32>() * channels as usize;
    let second_data_size = 20 * std::mem::size_of::<f32>() * channels as usize;

    // Add 4 frames of data.
    buffer.append(make_bitstream_buffer(
        SampleFormat::IecDts,
        channel_layout,
        SAMPLE_RATE,
        1,
        1,
        4,
        first_data_size,
    ));
    buffer.append(make_bitstream_buffer(
        SampleFormat::IecDts,
        channel_layout,
        SAMPLE_RATE,
        9,
        1,
        20,
        second_data_size,
    ));
    assert_eq!(24, buffer.frames());

    // The first audio buffer contains 4 frames.
    let mut bus = AudioBus::create_bitstream(channels, buffer.frames());
    assert_eq!(4, buffer.read_frames(buffer.frames(), 0, &mut bus));
    verify_bitstream_iec_dts_audio_bus(&bus, first_data_size, 1, 1);

    // The second audio buffer contains 20 frames.
    assert_eq!(20, buffer.read_frames(buffer.frames(), 0, &mut bus));
    verify_bitstream_iec_dts_audio_bus(&bus, second_data_size, 9, 1);
}

#[test]
fn read_f32() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 76 frames of data.
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        1.0,
        1.0,
        6,
    ));
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        13.0,
        1.0,
        10,
    ));
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        33.0,
        1.0,
        60,
    ));
    assert_eq!(76, buffer.frames());

    // Read 3 frames from the buffer.
    let mut bus = AudioBus::create(channels, 100);
    assert_eq!(3, buffer.read_frames(3, 0, &mut bus));
    assert_eq!(73, buffer.frames());
    verify_bus(&bus, 0, 3, 6, 1.0, 1.0, ValueType::Float);

    // Now read 5 frames, which will span buffers. Append the data into AudioBus.
    assert_eq!(5, buffer.read_frames(5, 3, &mut bus));
    assert_eq!(68, buffer.frames());
    verify_bus(&bus, 0, 6, 6, 1.0, 1.0, ValueType::Float);
    verify_bus(&bus, 6, 2, 10, 13.0, 1.0, ValueType::Float);

    // Now skip into the third buffer.
    buffer.seek_frames(20);
    assert_eq!(48, buffer.frames());

    // Now read 2 frames, which are in the third buffer.
    assert_eq!(2, buffer.read_frames(2, 0, &mut bus));
    verify_bus(&bus, 0, 2, 60, 45.0, 1.0, ValueType::Float);
}

#[test]
fn read_u8() {
    let channel_layout = ChannelLayout::FourZero;
    let channels = channel_layout_to_channel_count(channel_layout);
    let frames = 4;
    let mut buffer = AudioBufferQueue::new();

    // Add 4 frames of data.
    buffer.append(make_int_buffer::<u8>(
        SampleFormat::U8,
        channel_layout,
        128.0,
        1.0,
        frames,
        |v| v as u8,
    ));

    // Read all 4 frames from the buffer.
    let mut bus = AudioBus::create(channels, frames);
    assert_eq!(frames, buffer.read_frames(frames, 0, &mut bus));
    assert_eq!(0, buffer.frames());
    let bus_frames = bus.frames();
    verify_bus(
        &bus,
        0,
        frames,
        bus_frames,
        0.0,
        1.0 / 127.0,
        ValueType::Normal,
    );
}

#[test]
fn read_s16() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 24 frames of data.
    buffer.append(make_int_buffer::<i16>(
        SampleFormat::S16,
        channel_layout,
        1.0,
        1.0,
        4,
        |v| v as i16,
    ));
    buffer.append(make_int_buffer::<i16>(
        SampleFormat::S16,
        channel_layout,
        9.0,
        1.0,
        20,
        |v| v as i16,
    ));
    assert_eq!(24, buffer.frames());

    // Read 6 frames from the buffer.
    let frames = 6;
    let mut bus = AudioBus::create(channels, buffer.frames());
    assert_eq!(frames, buffer.read_frames(frames, 0, &mut bus));
    assert_eq!(18, buffer.frames());
    let inc = 1.0 / f32::from(i16::MAX);
    verify_bus(&bus, 0, 4, 4, inc, inc, ValueType::Normal);
    verify_bus(
        &bus,
        4,
        2,
        20,
        9.0 / f32::from(i16::MAX),
        inc,
        ValueType::Normal,
    );
}

#[test]
fn read_s32() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 24 frames of data.
    buffer.append(make_int_buffer::<i32>(
        SampleFormat::S32,
        channel_layout,
        1.0,
        1.0,
        4,
        |v| v as i32,
    ));
    buffer.append(make_int_buffer::<i32>(
        SampleFormat::S32,
        channel_layout,
        9.0,
        1.0,
        20,
        |v| v as i32,
    ));
    assert_eq!(24, buffer.frames());

    // Read 6 frames from the buffer.
    let mut bus = AudioBus::create(channels, 100);
    assert_eq!(6, buffer.read_frames(6, 0, &mut bus));
    assert_eq!(18, buffer.frames());
    let inc = 1.0 / i32::MAX as f32;
    verify_bus(&bus, 0, 4, 4, inc, inc, ValueType::Normal);
    verify_bus(&bus, 4, 2, 20, 9.0 * inc, inc, ValueType::Normal);

    // Read the next 2 frames.
    assert_eq!(2, buffer.read_frames(2, 0, &mut bus));
    assert_eq!(16, buffer.frames());
    verify_bus(&bus, 0, 2, 20, 11.0 * inc, inc, ValueType::Normal);
}

#[test]
fn read_f32_planar() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 14 frames of data.
    buffer.append(make_float_buffer(
        SampleFormat::PlanarF32,
        channel_layout,
        1.0,
        1.0,
        4,
    ));
    buffer.append(make_float_buffer(
        SampleFormat::PlanarF32,
        channel_layout,
        50.0,
        1.0,
        10,
    ));
    assert_eq!(14, buffer.frames());

    // Read 6 frames from the buffer.
    let mut bus = AudioBus::create(channels, 100);
    assert_eq!(6, buffer.read_frames(6, 0, &mut bus));
    assert_eq!(8, buffer.frames());
    verify_bus(&bus, 0, 4, 4, 1.0, 1.0, ValueType::Float);
    verify_bus(&bus, 4, 2, 10, 50.0, 1.0, ValueType::Float);
}

#[test]
fn read_s16_planar() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 24 frames of data.
    buffer.append(make_int_buffer::<i16>(
        SampleFormat::PlanarS16,
        channel_layout,
        1.0,
        1.0,
        4,
        |v| v as i16,
    ));
    buffer.append(make_int_buffer::<i16>(
        SampleFormat::PlanarS16,
        channel_layout,
        5.0,
        1.0,
        20,
        |v| v as i16,
    ));
    assert_eq!(24, buffer.frames());

    // Read 6 frames from the buffer.
    let mut bus = AudioBus::create(channels, 100);
    assert_eq!(6, buffer.read_frames(6, 0, &mut bus));
    assert_eq!(18, buffer.frames());
    let inc = 1.0 / f32::from(i16::MAX);
    verify_bus(&bus, 0, 4, 4, inc, inc, ValueType::Normal);
    verify_bus(
        &bus,
        4,
        2,
        20,
        5.0 / f32::from(i16::MAX),
        inc,
        ValueType::Normal,
    );
}

#[test]
fn read_many_channels() {
    let channel_layout = ChannelLayout::Octagonal;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 76 frames of data.
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        0.0,
        1.0,
        6,
    ));
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        6.0 * channels as f32,
        1.0,
        10,
    ));
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        16.0 * channels as f32,
        1.0,
        60,
    ));
    assert_eq!(76, buffer.frames());

    // Read 30 frames from the buffer.
    let mut bus = AudioBus::create(channels, 100);
    assert_eq!(30, buffer.read_frames(30, 0, &mut bus));
    assert_eq!(46, buffer.frames());
    verify_bus(&bus, 0, 6, 6, 0.0, 1.0, ValueType::Float);
    verify_bus(
        &bus,
        6,
        10,
        10,
        6.0 * channels as f32,
        1.0,
        ValueType::Float,
    );
    verify_bus(
        &bus,
        16,
        14,
        60,
        16.0 * channels as f32,
        1.0,
        ValueType::Float,
    );
}

#[test]
fn peek() {
    let channel_layout = ChannelLayout::FourZero;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 60 frames of data.
    let frames = 60;
    buffer.append(make_float_buffer(
        SampleFormat::F32,
        channel_layout,
        0.0,
        1.0,
        frames,
    ));
    assert_eq!(frames, buffer.frames());

    // Peek at the first 30 frames.
    let mut bus1 = AudioBus::create(channels, frames);
    assert_eq!(frames, buffer.frames());
    assert_eq!(frames, buffer.peek_frames(60, 0, 0, &mut bus1));
    assert_eq!(30, buffer.peek_frames(30, 0, 0, &mut bus1));
    assert_eq!(frames, buffer.frames());
    let bus1_frames = bus1.frames();
    verify_bus(&bus1, 0, 30, bus1_frames, 0.0, 1.0, ValueType::Float);

    // Now read the next 30 frames (which should be the same as those peeked at).
    let mut bus2 = AudioBus::create(channels, frames);
    assert_eq!(30, buffer.read_frames(30, 0, &mut bus2));
    let bus2_frames = bus2.frames();
    verify_bus(&bus2, 0, 30, bus2_frames, 0.0, 1.0, ValueType::Float);

    // Peek 10 frames forward.
    bus1.zero();
    assert_eq!(5, buffer.peek_frames(5, 10, 0, &mut bus1));
    verify_bus(&bus1, 0, 5, bus1_frames, 40.0, 1.0, ValueType::Float);

    // Peek to the end of the buffer.
    assert_eq!(30, buffer.frames());
    assert_eq!(30, buffer.peek_frames(60, 0, 0, &mut bus1));
    assert_eq!(30, buffer.peek_frames(30, 0, 0, &mut bus1));
}

#[test]
fn peek_bitstream() {
    let channel_layout = ChannelLayout::Stereo;
    let channels = channel_layout_to_channel_count(channel_layout);
    let mut buffer = AudioBufferQueue::new();

    // Add 24 frames of data in two bitstream buffers.
    buffer.append(make_bitstream_buffer(
        SampleFormat::Eac3,
        channel_layout,
        SAMPLE_RATE,
        1,
        1,
        4,
        2,
    ));
    buffer.append(make_bitstream_buffer(
        SampleFormat::Eac3,
        channel_layout,
        SAMPLE_RATE,
        9,
        1,
        20,
        10,
    ));
    assert_eq!(24, buffer.frames());

    // Peeking copies the whole first buffer and does not advance the position.
    let mut bus = AudioBus::create_bitstream(channels, buffer.frames());
    assert_eq!(4, buffer.peek_frames(buffer.frames(), 0, 0, &mut bus));
    assert_eq!(24, buffer.frames());
    verify_bitstream_audio_bus(&bus, 1, 1);

    // Peeking again gives the same buffer.
    let mut bus = AudioBus::create_bitstream(channels, buffer.frames());
    assert_eq!(4, buffer.peek_frames(buffer.frames(), 0, 0, &mut bus));
    verify_bitstream_audio_bus(&bus, 1, 1);

    // Reading then takes the first buffer, and the next peek sees the second.
    let mut bus = AudioBus::create_bitstream(channels, buffer.frames());
    assert_eq!(4, buffer.read_frames(buffer.frames(), 0, &mut bus));
    assert_eq!(20, buffer.frames());
    let mut bus = AudioBus::create_bitstream(channels, buffer.frames());
    assert_eq!(20, buffer.peek_frames(buffer.frames(), 0, 0, &mut bus));
    verify_bitstream_audio_bus(&bus, 9, 1);
}
