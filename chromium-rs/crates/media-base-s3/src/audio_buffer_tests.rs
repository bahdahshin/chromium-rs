// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_buffer_unittest.cc`. The pointer-identity checks
//! of the C++ tests (a wrapped bus shares the buffer's memory) are not ported,
//! because `WrapOrCopyToAudioBus` always copies. See the module documentation.

use super::*;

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
fn trim_bitstream_is_ignored() {
    let data = [1u8, 2];
    let mut buffer = AudioBuffer::copy_bitstream_from(
        spec(SampleFormat::Ac3, ChannelLayout::Stereo, 2, 1536),
        &data,
        NO_TIMESTAMP,
        None,
    );
    buffer.trim_start(100);
    assert_eq!(buffer.bitstream_data(), &data);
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
