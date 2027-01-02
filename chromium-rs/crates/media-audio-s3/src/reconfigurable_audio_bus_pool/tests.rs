// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `reconfigurable_audio_bus_pool_unittest.cc`.
//!
//! The C++ test compares pointers to the buses. Here a bus is identified by
//! the address of its first channel, which does not change while the bus
//! lives.

use super::*;

use chromium_base::time::TimeDelta;
use media_base_s1::audio_parameters::Format;
use media_base_s1::channel_layout::ChannelLayoutConfig;

const K_AUDIO_BUS_POOL_DURATION_MS: i64 = 500;

fn pool() -> ReconfigurableAudioBusPoolImpl {
    ReconfigurableAudioBusPoolImpl::new(TimeDelta::from_millis(K_AUDIO_BUS_POOL_DURATION_MS))
}

/// The identity of a bus: the address of its first channel.
fn bus_id(bus: &AudioBus<'static>) -> *const f32 {
    bus.channel(0).as_ptr()
}

#[test]
fn reconfigure() {
    let original_parameters =
        AudioParameters::new(Format::PcmLinear, ChannelLayoutConfig::stereo(), 1000, 100);
    let mut pool = pool();
    pool.reconfigure(&original_parameters);

    let original_audio_bus = pool.get_audio_bus();
    assert_eq!(
        original_audio_bus.channels(),
        original_parameters.channels()
    );
    assert_eq!(
        original_audio_bus.frames(),
        original_parameters.frames_per_buffer()
    );

    let new_parameters =
        AudioParameters::new(Format::PcmLinear, ChannelLayoutConfig::mono(), 2000, 200);
    pool.reconfigure(&new_parameters);

    let new_audio_bus = pool.get_audio_bus();
    assert_eq!(new_audio_bus.channels(), new_parameters.channels());
    assert_eq!(new_audio_bus.frames(), new_parameters.frames_per_buffer());

    let new_audio_bus_id = bus_id(&new_audio_bus);
    pool.insert_audio_bus(new_audio_bus);
    pool.insert_audio_bus(original_audio_bus);

    // The original bus is discarded from the pool, because the pool has been
    // reconfigured with different parameters.
    let recycled_audio_bus = pool.get_audio_bus();
    assert_eq!(new_audio_bus_id, bus_id(&recycled_audio_bus));
}

#[test]
fn max_capacity() {
    // Allocating 500ms worth of buffers with a sample rate of 1000 and frames
    // per buffer of 250 should result in a max capacity of two buffers.
    let audio_parameters =
        AudioParameters::new(Format::PcmLinear, ChannelLayoutConfig::stereo(), 1000, 250);
    let mut pool = pool();
    pool.reconfigure(&audio_parameters);

    let first_audio_bus = pool.get_audio_bus();
    let second_audio_bus = pool.get_audio_bus();
    let third_audio_bus = pool.get_audio_bus();

    // Insert the three buses back into the pool.
    let first_audio_bus_id = bus_id(&first_audio_bus);
    pool.insert_audio_bus(first_audio_bus);
    let second_audio_bus_id = bus_id(&second_audio_bus);
    pool.insert_audio_bus(second_audio_bus);
    pool.insert_audio_bus(third_audio_bus);

    assert_eq!(second_audio_bus_id, bus_id(&pool.get_audio_bus()));
    assert_eq!(first_audio_bus_id, bus_id(&pool.get_audio_bus()));
}

#[test]
fn try_get_audio_bus_returns_none_when_empty() {
    // Allocating 500ms worth of buffers with a sample rate of 1000 and frames
    // per buffer of 250 results in two preallocated buffers.
    let audio_parameters =
        AudioParameters::new(Format::PcmLinear, ChannelLayoutConfig::stereo(), 1000, 250);
    let mut pool = pool();
    pool.reconfigure(&audio_parameters);

    let first_audio_bus = pool.try_get_audio_bus();
    assert!(first_audio_bus.is_some());
    let second_audio_bus = pool.try_get_audio_bus();
    assert!(second_audio_bus.is_some());

    // The pool is exhausted.
    assert!(pool.try_get_audio_bus().is_none());

    // Inserting a bus allows `try_get_audio_bus` to succeed again.
    let first_audio_bus = first_audio_bus.unwrap_or_else(|| panic!("first bus"));
    let first_audio_bus_id = bus_id(&first_audio_bus);
    pool.insert_audio_bus(first_audio_bus);
    let again = pool.try_get_audio_bus();
    assert_eq!(Some(first_audio_bus_id), again.as_ref().map(bus_id));
    assert!(pool.try_get_audio_bus().is_none());
}

#[test]
fn reconfigure_with_large_buffer_duration_allocates_at_least_one_bus() {
    // A 600ms buffer exceeds the 500ms pool duration, so the pool should still
    // allocate at least one AudioBus.
    let audio_parameters =
        AudioParameters::new(Format::PcmLinear, ChannelLayoutConfig::stereo(), 1000, 600);
    let mut pool = pool();
    pool.reconfigure(&audio_parameters);

    let audio_bus = pool.try_get_audio_bus();
    assert!(audio_bus.is_some());
    let audio_bus = audio_bus.unwrap_or_else(|| panic!("a bus"));
    assert_eq!(audio_bus.channels(), audio_parameters.channels());
    assert_eq!(audio_bus.frames(), audio_parameters.frames_per_buffer());
    assert!(pool.try_get_audio_bus().is_none());
}
