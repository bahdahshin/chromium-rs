// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `audio_bus.rs`, from `media/base/audio_bus_unittest.cc`.
//!
//! The byte-span `WrapMemory` tests are not ported: viewing float memory as
//! bytes needs `unsafe`. The bitstream tests that wrap float memory are not
//! ported either, for the same reason.

use std::cell::Cell;
use std::rc::Rc;

use crate::audio_bus::{AudioBus, SampleTypeTraits, SampleValue, CHANNEL_ALIGNMENT};
use crate::audio_parameters::{AudioParameters, Format};
use crate::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use crate::limits;

const DEFAULT_CHANNELS: i32 = 6;
const CHANNEL_LAYOUT: ChannelLayout = ChannelLayout::FiveOne;
const FRAME_COUNT: i32 = (CHANNEL_ALIGNMENT * 32 - 1) as i32;
const SAMPLE_RATE: i32 = 48000;
const GUARD_VALUE: f32 = 123.456;

/// A float buffer with `len` aligned samples: the `Vec` and the start index.
fn aligned_buffer(len: usize) -> (Vec<f32>, usize) {
    let data = vec![GUARD_VALUE; len + CHANNEL_ALIGNMENT / 4];
    let offset =
        ((CHANNEL_ALIGNMENT - data.as_ptr() as usize % CHANNEL_ALIGNMENT) % CHANNEL_ALIGNMENT) / 4;
    (data, offset)
}

/// The aligned `len` samples of `(data, offset)`.
fn aligned_slice(data: &mut [f32], offset: usize, len: usize) -> &mut [f32] {
    &mut data[offset..offset + len]
}

fn verify_span_is_filled_with_value(data: &[f32], value: f32) {
    for (i, &sample) in data.iter().enumerate() {
        assert_eq!(value, sample, "i={i}");
    }
}

fn verify_are_equal_with_epsilon(result: &AudioBus, expected: &AudioBus, epsilon: f32) {
    assert_eq!(expected.channels(), result.channels());
    assert_eq!(expected.frames(), result.frames());
    assert_eq!(expected.is_bitstream_format(), result.is_bitstream_format());
    if expected.is_bitstream_format() {
        assert_eq!(
            expected.get_bitstream_frames(),
            result.get_bitstream_frames()
        );
        assert_eq!(expected.bitstream_data(), result.bitstream_data());
        return;
    }
    for ch in 0..result.channels() {
        for (i, (&e, &r)) in expected
            .channel(ch)
            .iter()
            .zip(result.channel(ch))
            .enumerate()
        {
            if epsilon == 0.0 {
                assert_eq!(e, r, "ch={ch}, i={i}");
            } else {
                assert!((e - r).abs() <= epsilon, "ch={ch}, i={i}");
            }
        }
    }
}

fn verify_are_equal(result: &AudioBus, expected: &AudioBus) {
    verify_are_equal_with_epsilon(result, expected, 0.0);
}

fn verify_channel_and_frame_count(bus: &AudioBus) {
    assert_eq!(DEFAULT_CHANNELS, bus.channels());
    assert_eq!(FRAME_COUNT, bus.frames());
}

/// Fills every channel with `value`, `value + 1` and so on, as the C++ tests do.
fn fill_channels(bus: &mut AudioBus, first_value: f32) {
    let mut value = first_value;
    for ch in 0..bus.channels() {
        bus.channel_mut(ch).fill(value);
        value += 1.0;
    }
}

fn verify_read_write_and_alignment(bus: &mut AudioBus) {
    for channel in bus.all_channels() {
        assert!(AudioBus::is_aligned(channel));
    }
    let mut value = 0.0;
    for ch in 0..bus.channels() {
        bus.channel_mut(ch).fill(value);
        value += 1.0;
    }
    for ch in 0..bus.channels() {
        verify_span_is_filled_with_value(bus.channel(ch), ch as f32);
    }
    bus.zero();
    for ch in 0..bus.channels() {
        verify_span_is_filled_with_value(bus.channel(ch), 0.0);
    }
}

fn copy_test(bus1: &mut AudioBus, bus2: &mut AudioBus) {
    if bus1.is_bitstream_format() {
        for (index, byte) in bus1.bitstream_data_mut().iter_mut().enumerate() {
            *byte = (index + 1) as u8;
        }
    } else {
        // The C++ test fills every channel with the same value.
        for ch in 0..bus1.channels() {
            bus1.channel_mut(ch).fill(1.0);
        }
    }
    bus2.zero();
    bus1.copy_to(bus2);
    verify_are_equal(bus1, bus2);
    bus1.zero();
    bus2.copy_to(bus1);
    verify_are_equal(bus2, bus1);
}

#[test]
fn create() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    verify_channel_and_frame_count(&bus);
    verify_read_write_and_alignment(&mut bus);
}

#[test]
fn create_using_audio_parameters() {
    let params = AudioParameters::new(
        Format::PcmLinear,
        ChannelLayoutConfig::from_layout(CHANNEL_LAYOUT),
        SAMPLE_RATE,
        FRAME_COUNT,
    );
    let mut bus = AudioBus::create_for_params(&params);
    verify_channel_and_frame_count(&bus);
    verify_read_write_and_alignment(&mut bus);
}

#[test]
fn create_wrapper() {
    let mut buffers: Vec<(Vec<f32>, usize)> = (0..DEFAULT_CHANNELS)
        .map(|_| aligned_buffer(FRAME_COUNT as usize))
        .collect();
    let deleted = Rc::new(Cell::new(false));
    {
        let mut bus = AudioBus::create_wrapper(DEFAULT_CHANNELS);
        bus.set_frames(FRAME_COUNT);
        for (i, (data, offset)) in buffers.iter_mut().enumerate() {
            let channel = aligned_slice(data, *offset, FRAME_COUNT as usize);
            bus.set_channel_data(i as i32, channel);
        }
        let flag = Rc::clone(&deleted);
        bus.set_wrapped_data_deleter(Box::new(move || flag.set(true)));
        verify_channel_and_frame_count(&bus);
        verify_read_write_and_alignment(&mut bus);
        assert!(!deleted.get());
    }
    assert!(deleted.get());
}

#[test]
fn all_channels() {
    let mut buffers: Vec<(Vec<f32>, usize)> = (0..DEFAULT_CHANNELS)
        .map(|_| aligned_buffer(FRAME_COUNT as usize))
        .collect();
    let mut bus = AudioBus::create_wrapper(DEFAULT_CHANNELS);
    bus.set_frames(FRAME_COUNT);
    let mut value = 1.0;
    let mut channels = Vec::new();
    for (data, offset) in buffers.iter_mut() {
        let channel = aligned_slice(data, *offset, FRAME_COUNT as usize);
        channel.fill(value);
        value += 1.0;
        channels.push(channel);
    }
    bus.set_all_channels(channels);
    verify_channel_and_frame_count(&bus);
    let mut current_channel = 0;
    for channel in bus.all_channels() {
        assert_eq!(channel, bus.channel(current_channel));
        current_channel += 1;
    }
    assert_eq!(current_channel, DEFAULT_CHANNELS);
}

#[test]
fn wrap_memory() {
    let params = AudioParameters::new(
        Format::PcmLinear,
        ChannelLayoutConfig::from_layout(CHANNEL_LAYOUT),
        SAMPLE_RATE,
        FRAME_COUNT,
    );
    let total_frame_count = AudioBus::calculate_memory_size_for_params(&params) / 4;
    let (mut float_data, offset) = aligned_buffer(total_frame_count);
    let float_span = aligned_slice(&mut float_data, offset, total_frame_count);
    const TEST_VALUE: f32 = 3.0;
    float_span.fill(TEST_VALUE);
    let first_ptr = float_span.as_ptr() as usize;
    let len = float_span.len();
    let mut bus = AudioBus::wrap_memory_for_params(&params, float_span);
    for channel in bus.all_channels() {
        verify_span_is_filled_with_value(channel, TEST_VALUE);
    }
    verify_channel_and_frame_count(&bus);
    verify_read_write_and_alignment(&mut bus);
    let channels = bus.all_channels();
    let first = channels.first().map(|c| c.as_ptr() as usize).unwrap_or(0);
    let last_channel = channels
        .last()
        .map(|c| c.as_ptr() as usize + (c.len() - 1) * 4);
    assert!(first >= first_ptr);
    assert!(last_channel.unwrap_or(0) < first_ptr + len * 4);
}

#[test]
fn copy_to() {
    let params = AudioParameters::new(
        Format::PcmLinear,
        ChannelLayoutConfig::from_layout(CHANNEL_LAYOUT),
        SAMPLE_RATE,
        FRAME_COUNT,
    );
    let mut bus1 = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    {
        let mut bus2 = AudioBus::create_for_params(&params);
        copy_test(&mut bus1, &mut bus2);
    }
    {
        let memory_size = AudioBus::calculate_memory_size_for_params(&params);
        let (mut data, offset) = aligned_buffer(memory_size / 4);
        let mut bus2 = AudioBus::wrap_memory_for_params(
            &params,
            aligned_slice(&mut data, offset, memory_size / 4),
        );
        copy_test(&mut bus1, &mut bus2);
    }
}

#[test]
fn zero() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    fill_channels(&mut bus, 1.0);
    assert!(!bus.are_frames_zero());
    let half = (FRAME_COUNT / 2) as usize;
    bus.zero_frames(FRAME_COUNT / 2);
    let mut value = 1.0;
    for ch in 0..bus.channels() {
        let (first_half, second_half) = bus.channel(ch).split_at(half);
        verify_span_is_filled_with_value(first_half, 0.0);
        verify_span_is_filled_with_value(second_half, value);
        value += 1.0;
    }
    assert!(!bus.are_frames_zero());
    fill_channels(&mut bus, 1.0);
    let remaining = FRAME_COUNT - FRAME_COUNT / 2;
    bus.zero_frames_partial(FRAME_COUNT / 2, remaining);
    let mut value = 1.0;
    for ch in 0..bus.channels() {
        let (first_half, second_half) = bus.channel(ch).split_at(half);
        verify_span_is_filled_with_value(first_half, value);
        verify_span_is_filled_with_value(second_half, 0.0);
        value += 1.0;
    }
    assert!(!bus.are_frames_zero());
    fill_channels(&mut bus, 1.0);
    bus.zero();
    for ch in 0..bus.channels() {
        verify_span_is_filled_with_value(bus.channel(ch), 0.0);
    }
    assert!(bus.are_frames_zero());
}

// The interleaved conversion tests follow.

const TYPED_CHANNELS: i32 = 2;
const TYPED_FRAMES: i32 = 5;
const TYPED_GUARD: f32 = GUARD_VALUE;

/// The expected planar data, one array per channel.
fn expected_planar() -> Vec<Vec<f32>> {
    vec![
        vec![-1.0, 1.0, 0.5, 0.0, 0.0],
        vec![0.0, -1.0, -0.5, 1.0, 0.0],
    ]
}

/// The conversion of one sample type, and its test data.
trait TestSample: SampleTypeTraits {
    /// The interleaved test vector, `TYPED_CHANNELS * TYPED_FRAMES` values.
    fn interleaved() -> Vec<Self::ValueType>;
    /// The tolerance for the planar comparisons. 0 means exact.
    fn epsilon() -> f32;
    /// The alternate valid result of `to_interleaved` for the 32-bit type.
    fn alternate() -> Option<Vec<Self::ValueType>> {
        None
    }
}

/// `UnsignedInt8SampleTypeTraits`: unsigned 8-bit with a bias of 128.
struct UnsignedInt8;
/// `SignedInt16SampleTypeTraits`.
struct SignedInt16;
/// `SignedInt32SampleTypeTraits`.
struct SignedInt32;
/// `Float32SampleTypeTraits`: samples are clipped to [-1, 1] going out, and NaN
/// is silence.
struct Float32;
/// `Float32SampleTypeTraitsNoClip`.
struct Float32NoClip;

macro_rules! fixed_sample_traits {
    ($name:ident, $ty:ty, $min:expr, $max:expr, $zero:expr) => {
        impl SampleTypeTraits for $name {
            type ValueType = $ty;
            fn to_float(value: $ty) -> f32 {
                let for_positive = $max as f32 - $zero as f32;
                let for_negative = $zero as f32 - $min as f32;
                let offset = (i64::from(value) - i64::from($zero)) as f32;
                if offset < 0.0 {
                    offset * (1.0 / for_negative)
                } else {
                    offset * (1.0 / for_positive)
                }
            }
            fn from_float(value: f32) -> $ty {
                let for_positive = $max as f32 - $zero as f32;
                let for_negative = $zero as f32 - $min as f32;
                let zero = $zero as f32;
                if value < 0.0 {
                    if value <= -1.0 {
                        $min
                    } else {
                        (value * for_negative + zero) as $ty
                    }
                } else if value >= 1.0 {
                    $max
                } else {
                    (value * for_positive + zero) as $ty
                }
            }
        }
    };
}
fixed_sample_traits!(UnsignedInt8, u8, 0u8, u8::MAX, 128u8);
fixed_sample_traits!(SignedInt16, i16, i16::MIN, i16::MAX, 0i16);
fixed_sample_traits!(SignedInt32, i32, i32::MIN, i32::MAX, 0i32);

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

impl SampleTypeTraits for Float32NoClip {
    type ValueType = f32;
    fn to_float(value: f32) -> f32 {
        value
    }
    fn from_float(value: f32) -> f32 {
        value
    }
}

impl TestSample for UnsignedInt8 {
    fn interleaved() -> Vec<u8> {
        vec![0, 128, 255, 0, 191, 64, 128, 255, 128, 128]
    }
    fn epsilon() -> f32 {
        1.0 / (255.0 - 1.0)
    }
}

impl TestSample for SignedInt16 {
    fn interleaved() -> Vec<i16> {
        vec![
            i16::MIN,
            0,
            i16::MAX,
            i16::MIN,
            i16::MAX / 2,
            i16::MIN / 2,
            0,
            i16::MAX,
            0,
            0,
        ]
    }
    fn epsilon() -> f32 {
        1.0 / (f32::from(u16::MAX) + 1.0)
    }
}

impl TestSample for SignedInt32 {
    fn interleaved() -> Vec<i32> {
        vec![
            i32::MIN,
            0,
            i32::MAX,
            i32::MIN,
            i32::MAX / 2,
            i32::MIN / 2,
            0,
            i32::MAX,
            0,
            0,
        ]
    }
    fn epsilon() -> f32 {
        1.0 / u32::MAX as f32
    }
    fn alternate() -> Option<Vec<i32>> {
        let mut array = Self::interleaved();
        // The float conversion can round up, so this is also valid.
        array[4] = i32::MAX / 2 + 1;
        Some(array)
    }
}

impl TestSample for Float32 {
    fn interleaved() -> Vec<f32> {
        vec![-1.0, 0.0, 1.0, -1.0, 0.5, -0.5, 0.0, 1.0, 0.0, 0.0]
    }
    fn epsilon() -> f32 {
        0.0
    }
}

/// The samples of `values` in native byte order.
fn encode<V: SampleValue>(values: &[V]) -> Vec<u8> {
    let mut bytes = vec![0u8; values.len() * V::SIZE];
    for (value, chunk) in values.iter().zip(bytes.chunks_exact_mut(V::SIZE)) {
        value.write(chunk);
    }
    bytes
}

/// The planar bus of `expected_planar()`.
fn planar_bus<T: TestSample>() -> AudioBus<'static> {
    let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
    for (ch, samples) in expected_planar().iter().enumerate() {
        bus.channel_mut(ch as i32).copy_from_slice(samples);
    }
    bus
}

fn verify_planar(bus: &AudioBus, expected: &[Vec<f32>], epsilon: f32) {
    assert_eq!(TYPED_CHANNELS, bus.channels());
    for (ch, samples) in expected.iter().enumerate() {
        for (i, (&e, &r)) in samples.iter().zip(bus.channel(ch as i32)).enumerate() {
            if epsilon == 0.0 {
                assert_eq!(e, r, "ch={ch}, i={i}");
            } else {
                assert!((e - r).abs() <= epsilon, "ch={ch}, i={i}");
            }
        }
    }
}

fn check_from_interleaved<T: TestSample>() {
    let interleaved = T::interleaved();
    {
        let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
        bus.zero();
        bus.from_interleaved::<T>(&interleaved, false);
        verify_planar(&bus, &expected_planar(), T::epsilon());
    }
    {
        let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
        bus.zero();
        bus.from_interleaved_bytes::<T>(&encode(&interleaved), false);
        verify_planar(&bus, &expected_planar(), T::epsilon());
    }
}

fn check_from_interleaved_zero<T: TestSample>() {
    const PARTIAL_FRAMES: usize = 3;
    let mut expected = expected_planar();
    for channel in expected.iter_mut() {
        channel[PARTIAL_FRAMES..].fill(0.0);
    }
    let interleaved = T::interleaved();
    let subspan = &interleaved[..TYPED_CHANNELS as usize * PARTIAL_FRAMES];
    {
        let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
        bus.channel_mut(0).fill(TYPED_GUARD);
        bus.channel_mut(1).fill(TYPED_GUARD);
        bus.from_interleaved::<T>(subspan, true);
        verify_planar(&bus, &expected, T::epsilon());
    }
    {
        let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
        bus.channel_mut(0).fill(TYPED_GUARD);
        bus.channel_mut(1).fill(TYPED_GUARD);
        bus.from_interleaved_bytes::<T>(&encode(subspan), true);
        verify_planar(&bus, &expected, T::epsilon());
    }
}

fn check_from_interleaved_partial<T: TestSample>() {
    const OFFSET: usize = 1;
    const COUNT: usize = 2;
    let mut expected = vec![vec![TYPED_GUARD; TYPED_FRAMES as usize]; 2];
    for (channel, planar) in expected.iter_mut().zip(expected_planar()) {
        channel[OFFSET..OFFSET + COUNT].copy_from_slice(&planar[OFFSET..OFFSET + COUNT]);
    }
    let interleaved = T::interleaved();
    let data =
        &interleaved[TYPED_CHANNELS as usize * OFFSET..TYPED_CHANNELS as usize * (OFFSET + COUNT)];
    {
        let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
        bus.channel_mut(0).fill(TYPED_GUARD);
        bus.channel_mut(1).fill(TYPED_GUARD);
        bus.from_interleaved_partial::<T>(data, OFFSET);
        verify_planar(&bus, &expected, T::epsilon());
    }
    {
        let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
        bus.channel_mut(0).fill(TYPED_GUARD);
        bus.channel_mut(1).fill(TYPED_GUARD);
        bus.from_interleaved_bytes_partial::<T>(&encode(data), OFFSET);
        verify_planar(&bus, &expected, T::epsilon());
    }
}

/// Whether `dest` is the interleaved vector of `expected`, or its alternate.
fn matches_interleaved<T: TestSample>(
    dest: &[T::ValueType],
    expected: &[T::ValueType],
    alternate: Option<&[T::ValueType]>,
) -> bool
where
    T::ValueType: PartialEq,
{
    dest == expected || alternate.is_some_and(|alt| dest == alt)
}

fn check_to_interleaved<T: TestSample>()
where
    T::ValueType: PartialEq + std::fmt::Debug,
{
    let expected = T::interleaved();
    let alternate = T::alternate();
    let bus = planar_bus::<T>();
    {
        let mut dest = vec![Default::default(); expected.len()];
        bus.to_interleaved::<T>(&mut dest);
        assert!(
            matches_interleaved::<T>(&dest, &expected, alternate.as_deref()),
            "{dest:?}"
        );
    }
    {
        let mut dest = vec![0u8; expected.len() * <T::ValueType as SampleValue>::SIZE];
        bus.to_interleaved_bytes::<T>(&mut dest);
        let values: Vec<T::ValueType> = dest
            .chunks_exact(<T::ValueType as SampleValue>::SIZE)
            .map(<T::ValueType as SampleValue>::read)
            .collect();
        assert!(
            matches_interleaved::<T>(&values, &expected, alternate.as_deref()),
            "{values:?}"
        );
    }
}

fn check_to_interleaved_partial<T: TestSample>()
where
    T::ValueType: PartialEq + std::fmt::Debug,
{
    const OFFSET: usize = 1;
    const COUNT: usize = 2;
    let all = T::interleaved();
    let expected =
        all[TYPED_CHANNELS as usize * OFFSET..TYPED_CHANNELS as usize * (OFFSET + COUNT)].to_vec();
    let alternate = T::alternate().map(|alt| {
        alt[TYPED_CHANNELS as usize * OFFSET..TYPED_CHANNELS as usize * (OFFSET + COUNT)].to_vec()
    });
    let bus = planar_bus::<T>();
    {
        let mut dest = vec![Default::default(); expected.len()];
        bus.to_interleaved_partial::<T>(OFFSET, &mut dest);
        assert!(
            matches_interleaved::<T>(&dest, &expected, alternate.as_deref()),
            "{dest:?}"
        );
    }
    {
        let mut dest = vec![0u8; expected.len() * <T::ValueType as SampleValue>::SIZE];
        bus.to_interleaved_bytes_partial::<T>(OFFSET, &mut dest);
        let values: Vec<T::ValueType> = dest
            .chunks_exact(<T::ValueType as SampleValue>::SIZE)
            .map(<T::ValueType as SampleValue>::read)
            .collect();
        assert!(
            matches_interleaved::<T>(&values, &expected, alternate.as_deref()),
            "{values:?}"
        );
    }
}

#[test]
fn typed_from_interleaved_u8() {
    check_from_interleaved::<UnsignedInt8>();
    check_from_interleaved_zero::<UnsignedInt8>();
    check_from_interleaved_partial::<UnsignedInt8>();
    check_to_interleaved::<UnsignedInt8>();
    check_to_interleaved_partial::<UnsignedInt8>();
}

#[test]
fn typed_from_interleaved_s16() {
    check_from_interleaved::<SignedInt16>();
    check_from_interleaved_zero::<SignedInt16>();
    check_from_interleaved_partial::<SignedInt16>();
    check_to_interleaved::<SignedInt16>();
    check_to_interleaved_partial::<SignedInt16>();
}

#[test]
fn typed_from_interleaved_s32() {
    check_from_interleaved::<SignedInt32>();
    check_from_interleaved_zero::<SignedInt32>();
    check_from_interleaved_partial::<SignedInt32>();
    check_to_interleaved::<SignedInt32>();
    check_to_interleaved_partial::<SignedInt32>();
}

#[test]
fn typed_from_interleaved_f32() {
    check_from_interleaved::<Float32>();
    check_from_interleaved_zero::<Float32>();
    check_from_interleaved_partial::<Float32>();
    check_to_interleaved::<Float32>();
    check_to_interleaved_partial::<Float32>();
}

#[test]
fn to_interleaved_sanitized() {
    let invalid = [
        -5.0f32,
        0.0,
        5.0,
        -1.0,
        0.5,
        -0.5,
        0.0,
        f32::INFINITY,
        f32::NAN,
        f32::NAN,
    ];
    let sanitized = [-1.0f32, 0.0, 1.0, -1.0, 0.5, -0.5, 0.0, 1.0, 0.0, 0.0];
    let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
    bus.from_interleaved::<Float32>(&invalid, false);
    assert_eq!(bus.channel(0)[0], invalid[0]);
    let mut test_array = [0.0f32; 10];
    bus.to_interleaved::<Float32>(&mut test_array);
    assert_eq!(sanitized, test_array);
    bus.to_interleaved::<Float32NoClip>(&mut test_array);
    for (i, &value) in test_array.iter().enumerate() {
        if value.is_nan() {
            assert!(invalid[i].is_nan());
        } else {
            assert_eq!(value, invalid[i]);
        }
    }
}

#[test]
fn copy_and_clip_to() {
    let mut bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
    bus.from_interleaved::<Float32NoClip>(
        &[
            -5.0,
            0.0,
            5.0,
            -1.0,
            0.5,
            -0.5,
            0.0,
            f32::INFINITY,
            f32::NAN,
            f32::NAN,
        ],
        false,
    );
    let mut expected = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
    expected.from_interleaved::<Float32>(
        &[-1.0, 0.0, 1.0, -1.0, 0.5, -0.5, 0.0, 1.0, 0.0, 0.0],
        false,
    );
    assert_eq!(bus.channel(0)[0], -5.0);
    let mut copy_to_bus = AudioBus::create(TYPED_CHANNELS, TYPED_FRAMES);
    bus.copy_and_clip_to(&mut copy_to_bus);
    for ch in 0..expected.channels() {
        assert_eq!(copy_to_bus.channel(ch), expected.channel(ch));
    }
    assert_eq!(expected.channels(), copy_to_bus.channels());
    assert_eq!(expected.frames(), copy_to_bus.frames());
    assert_eq!(
        expected.is_bitstream_format(),
        copy_to_bus.is_bitstream_format()
    );
}

#[test]
fn scale() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    for ch in 0..bus.channels() {
        bus.channel_mut(ch).fill(1.0);
    }
    bus.scale(-1.0);
    for ch in 0..bus.channels() {
        verify_span_is_filled_with_value(bus.channel(ch), 1.0);
    }
    bus.scale(0.5);
    for ch in 0..bus.channels() {
        verify_span_is_filled_with_value(bus.channel(ch), 0.5);
    }
    bus.scale(0.0);
    for ch in 0..bus.channels() {
        verify_span_is_filled_with_value(bus.channel(ch), 0.0);
    }
}

#[test]
fn swap_channels() {
    const FIRST: i32 = 0;
    const SECOND: i32 = DEFAULT_CHANNELS - 1;
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    for ch in 0..bus.channels() {
        bus.channel_mut(ch).fill((ch + 1) as f32);
    }
    let orig_first = bus.channel(FIRST).as_ptr();
    let orig_second = bus.channel(SECOND).as_ptr();
    bus.swap_channels(FIRST, SECOND);
    assert_eq!(bus.channel(FIRST).as_ptr(), orig_second);
    assert_eq!(bus.channel(SECOND).as_ptr(), orig_first);
    for ch in 0..bus.channels() {
        let expected_ch = if ch == FIRST {
            SECOND
        } else if ch == SECOND {
            FIRST
        } else {
            ch
        };
        verify_span_is_filled_with_value(bus.channel(ch), (expected_ch + 1) as f32);
    }
    bus.swap_channels(SECOND, FIRST);
    assert_eq!(bus.channel(FIRST).as_ptr(), orig_first);
    assert_eq!(bus.channel(SECOND).as_ptr(), orig_second);
    for ch in 0..bus.channels() {
        verify_span_is_filled_with_value(bus.channel(ch), (ch + 1) as f32);
    }
}

#[test]
fn bitstream() {
    const DATA_SIZE: usize = FRAME_COUNT as usize / 2;
    let mut bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    assert!(bus.is_bitstream_format());
    assert_eq!(1, bus.channels());
    assert_eq!(FRAME_COUNT, bus.frames());
    assert_eq!(0, bus.bitstream_data().len());
    bus.set_bitstream_size(DATA_SIZE);
    assert_eq!(DATA_SIZE, bus.bitstream_data().len());
    assert_eq!(0, bus.get_bitstream_frames());
    bus.set_bitstream_frames(FRAME_COUNT as usize);
    assert_eq!(FRAME_COUNT, bus.get_bitstream_frames());

    let mut bus2 = AudioBus::create_bitstream(1, FRAME_COUNT);
    copy_test(&mut bus, &mut bus2);
    bus.zero();
    assert_eq!(0, bus.bitstream_data().len());
    assert_eq!(0, bus.get_bitstream_frames());

    let bitstream_params = AudioParameters::new(
        Format::BitstreamAc3,
        ChannelLayoutConfig::from_layout(CHANNEL_LAYOUT),
        SAMPLE_RATE,
        FRAME_COUNT,
    );
    let mut params_bus = AudioBus::create_for_params(&bitstream_params);
    assert!(params_bus.is_bitstream_format());
    assert_eq!(DEFAULT_CHANNELS, params_bus.channels());
    assert_eq!(FRAME_COUNT, params_bus.frames());
    // Wrapping float memory for a bitstream is not ported, see the module
    // documentation. The copy is checked between two owned buses.
    let mut bus3 = AudioBus::create_bitstream(DEFAULT_CHANNELS, FRAME_COUNT);
    bus3.set_bitstream_size(DATA_SIZE);
    bus3.set_bitstream_frames(FRAME_COUNT as usize);
    copy_test(&mut bus3, &mut params_bus);
}

#[test]
#[should_panic]
fn bitstream_data_on_pcm_bus_panics() {
    let pcm_bus = AudioBus::create(1, FRAME_COUNT);
    let _ = pcm_bus.bitstream_data();
}

#[test]
#[should_panic]
fn set_bitstream_size_on_pcm_bus_panics() {
    let mut pcm_bus = AudioBus::create(1, FRAME_COUNT);
    pcm_bus.set_bitstream_size(0);
}

#[test]
#[should_panic]
fn get_bitstream_frames_on_pcm_bus_panics() {
    let pcm_bus = AudioBus::create(1, FRAME_COUNT);
    let _ = pcm_bus.get_bitstream_frames();
}

#[test]
#[should_panic]
fn channel_on_bitstream_bus_panics() {
    let bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    let _ = bus.channel(0);
}

#[test]
#[should_panic]
fn zero_frames_on_bitstream_bus_panics() {
    let mut bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    bus.zero_frames(FRAME_COUNT);
}

#[test]
#[should_panic]
fn copy_to_between_formats_panics() {
    let pcm_bus = AudioBus::create(1, FRAME_COUNT);
    let mut bitstream_bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    pcm_bus.copy_to(&mut bitstream_bus);
}

#[test]
#[should_panic]
fn swap_channels_with_negative_index_panics() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    bus.swap_channels(-1, 0);
}

#[test]
#[should_panic]
fn swap_channels_with_same_index_panics() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    bus.swap_channels(0, 0);
}

#[test]
#[should_panic]
fn swap_channels_on_bitstream_bus_panics() {
    let mut bus = AudioBus::create_bitstream(DEFAULT_CHANNELS, FRAME_COUNT);
    bus.swap_channels(0, 1);
}

#[test]
fn try_create() {
    let mut bus = AudioBus::try_create(2, 512).expect("bus");
    assert_eq!(2, bus.channels());
    assert_eq!(512, bus.frames());
    verify_read_write_and_alignment(&mut bus);

    let params = AudioParameters::new(Format::PcmLinear, ChannelLayoutConfig::stereo(), 48000, 512);
    let mut params_bus = AudioBus::try_create_for_params(&params).expect("bus");
    assert_eq!(2, params_bus.channels());
    assert_eq!(512, params_bus.frames());
    verify_read_write_and_alignment(&mut params_bus);

    let mut dest_bus = AudioBus::try_create(2, 512).expect("bus");
    copy_test(&mut bus, &mut dest_bus);

    let max_channels_bus = AudioBus::try_create(limits::MAX_CHANNELS, 128).expect("bus");
    assert_eq!(limits::MAX_CHANNELS, max_channels_bus.channels());
    assert_eq!(128, max_channels_bus.frames());

    assert!(AudioBus::try_create(0, 512).is_none());
    assert!(AudioBus::try_create(-1, 512).is_none());
    assert!(AudioBus::try_create(limits::MAX_CHANNELS + 1, 512).is_none());
    assert!(AudioBus::try_create(2, 0).is_none());
    assert!(AudioBus::try_create(2, -1).is_none());

    let invalid_params = AudioParameters::default();
    assert!(AudioBus::try_create_for_params(&invalid_params).is_none());
    let bitstream_params = AudioParameters::new(
        Format::BitstreamAc3,
        ChannelLayoutConfig::stereo(),
        48000,
        512,
    );
    assert!(AudioBus::try_create_for_params(&bitstream_params).is_none());
}

#[test]
#[should_panic]
fn set_bitstream_frames_on_pcm_bus_panics() {
    let mut pcm_bus = AudioBus::create(1, FRAME_COUNT);
    pcm_bus.set_bitstream_frames(0);
}

#[test]
#[should_panic]
fn all_channels_on_bitstream_bus_panics() {
    let bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    let _ = bus.all_channels();
}

#[test]
#[should_panic]
fn zero_frames_partial_on_bitstream_bus_panics() {
    let mut bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    bus.zero_frames_partial(0, FRAME_COUNT);
}

#[test]
#[should_panic]
fn are_frames_zero_on_bitstream_bus_panics() {
    let bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    let _ = bus.are_frames_zero();
}

#[test]
#[should_panic]
fn scale_on_bitstream_bus_panics() {
    let mut bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    bus.scale(0.5);
}

#[test]
#[should_panic]
fn copy_to_from_bitstream_to_pcm_panics() {
    let bitstream_bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    let mut pcm_bus = AudioBus::create(1, FRAME_COUNT);
    bitstream_bus.copy_to(&mut pcm_bus);
}

#[test]
#[should_panic]
fn copy_partial_frames_to_bitstream_panics() {
    let pcm_bus = AudioBus::create(1, FRAME_COUNT);
    let mut bitstream_bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    pcm_bus.copy_partial_frames_to(0, FRAME_COUNT, 0, &mut bitstream_bus);
}

#[test]
#[should_panic]
fn copy_and_clip_to_bitstream_panics() {
    let pcm_bus = AudioBus::create(1, FRAME_COUNT);
    let mut bitstream_bus = AudioBus::create_bitstream(1, FRAME_COUNT);
    pcm_bus.copy_and_clip_to(&mut bitstream_bus);
}

#[test]
#[should_panic]
fn swap_channels_past_the_last_channel_panics() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    bus.swap_channels(DEFAULT_CHANNELS, 0);
}

#[test]
#[should_panic]
fn swap_channels_with_second_past_the_last_channel_panics() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    bus.swap_channels(0, DEFAULT_CHANNELS);
}

#[test]
#[should_panic]
fn swap_channels_with_negative_second_index_panics() {
    let mut bus = AudioBus::create(DEFAULT_CHANNELS, FRAME_COUNT);
    bus.swap_channels(0, -1);
}

#[test]
#[should_panic]
fn set_channel_data_on_owned_bus_panics() {
    let (mut data, offset) = aligned_buffer(FRAME_COUNT as usize);
    let mut bus = AudioBus::create(1, FRAME_COUNT);
    bus.set_channel_data(0, aligned_slice(&mut data, offset, FRAME_COUNT as usize));
}

#[test]
fn is_aligned_detects_an_unaligned_start() {
    let (mut data, offset) = aligned_buffer(FRAME_COUNT as usize + 1);
    // One sample past the aligned start is not aligned.
    assert!(!AudioBus::is_aligned(aligned_slice(
        &mut data,
        offset + 1,
        4
    )));
}
