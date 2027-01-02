// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_bus_pool.h` and `.cc`: a pool that reuses
//! `AudioBus` objects.
//!
//! The C++ `base::Lock` is a `Mutex` here. The pool is not `Send` or `Sync`,
//! because `AudioBus` holds a boxed deleter that is not `Send`.

use std::sync::{Mutex, MutexGuard};

use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_parameters::AudioParameters;

/// `AudioBusPool`: thread-safe interface for reusing `AudioBus`es.
pub trait AudioBusPool {
    /// If there is an `AudioBus` in the pool, returns it. Otherwise allocates
    /// and returns a new `AudioBus` with the correct number of frames and
    /// channels.
    fn get_audio_bus(&self) -> AudioBus<'static>;

    /// If there is an `AudioBus` in the pool, returns it. Otherwise returns
    /// `None` without allocating.
    fn try_get_audio_bus(&self) -> Option<AudioBus<'static>>;

    /// Inserts an `AudioBus` into the pool, so that `get_audio_bus` or
    /// `try_get_audio_bus` can reuse it.
    ///
    /// # Panics
    ///
    /// Panics when the channel count or the frame count of `audio_bus` differs
    /// from the parameters that the pool was created with, as the C++ `CHECK`
    /// does.
    fn insert_audio_bus(&self, audio_bus: AudioBus<'static>);
}

/// `AudioBusPoolImpl`: the pool with a stack of free buses.
pub struct AudioBusPoolImpl {
    params: AudioParameters,
    max_capacity: usize,
    create_audio_bus: Box<dyn Fn(&AudioParameters) -> AudioBus<'static>>,
    // `std::stack`: the last bus inserted is the first one returned.
    audio_buses: Mutex<Vec<AudioBus<'static>>>,
}

impl AudioBusPoolImpl {
    /// Creates a pool that allocates its buses with `AudioBus::create_for_params`.
    /// `preallocated` buses are allocated now, and at most `max_capacity` buses
    /// are kept.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `max_capacity` is less than `preallocated`, as
    /// the C++ `DCHECK_GE` does.
    pub fn new(params: AudioParameters, preallocated: usize, max_capacity: usize) -> Self {
        Self::with_create_audio_bus(
            params,
            preallocated,
            max_capacity,
            Box::new(AudioBus::create_for_params),
        )
    }

    /// The constructor with a callback that creates the buses. This is the
    /// constructor that the tests use.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `max_capacity` is less than `preallocated`, as
    /// the C++ `DCHECK_GE` does.
    pub fn with_create_audio_bus(
        params: AudioParameters,
        preallocated: usize,
        max_capacity: usize,
        create_audio_bus: Box<dyn Fn(&AudioParameters) -> AudioBus<'static>>,
    ) -> Self {
        debug_assert!(
            max_capacity >= preallocated,
            "max_capacity must not be less than preallocated"
        );
        let mut audio_buses = Vec::with_capacity(preallocated);
        for _ in 0..preallocated {
            audio_buses.push(create_audio_bus(&params));
        }
        Self {
            params,
            max_capacity,
            create_audio_bus,
            audio_buses: Mutex::new(audio_buses),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<AudioBus<'static>>> {
        // A panic while the lock is held leaves the stack in a valid state, so
        // the poison flag is ignored.
        self.audio_buses
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl AudioBusPool for AudioBusPoolImpl {
    fn get_audio_bus(&self) -> AudioBus<'static> {
        if let Some(bus) = self.try_get_audio_bus() {
            return bus;
        }
        (self.create_audio_bus)(&self.params)
    }

    fn try_get_audio_bus(&self) -> Option<AudioBus<'static>> {
        self.lock().pop()
    }

    fn insert_audio_bus(&self, audio_bus: AudioBus<'static>) {
        assert_eq!(audio_bus.channels(), self.params.channels());
        assert_eq!(audio_bus.frames(), self.params.frames_per_buffer());
        let mut audio_buses = self.lock();
        if audio_buses.len() < self.max_capacity {
            audio_buses.push(audio_bus);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use media_base_s1::audio_parameters::Format;
    use media_base_s1::channel_layout::ChannelLayoutConfig;

    use super::*;

    fn params() -> AudioParameters {
        AudioParameters::new(Format::PcmLinear, ChannelLayoutConfig::stereo(), 1000, 100)
    }

    /// A pool whose create callback counts its calls, as `OnCreateAudioBus`
    /// does in the C++ test.
    fn tracked_pool(
        preallocated: usize,
        max_capacity: usize,
    ) -> (AudioBusPoolImpl, Rc<Cell<usize>>) {
        let created = Rc::new(Cell::new(0));
        let counter = Rc::clone(&created);
        let expected = params();
        let pool = AudioBusPoolImpl::with_create_audio_bus(
            params(),
            preallocated,
            max_capacity,
            Box::new(move |p: &AudioParameters| {
                assert!(p.equals(&expected));
                counter.set(counter.get() + 1);
                AudioBus::create_for_params(p)
            }),
        );
        (pool, created)
    }

    #[test]
    fn public_constructor() {
        let pool = AudioBusPoolImpl::new(params(), 0, 10);
        let audio_bus = pool.get_audio_bus();
        assert_eq!(audio_bus.channels(), params().channels());
        assert_eq!(audio_bus.frames(), params().frames_per_buffer());
    }

    #[test]
    fn reuse_audio_buses_in_lifo_order() {
        let (pool, created) = tracked_pool(0, 10);
        assert_eq!(created.get(), 0);
        let mut audio_bus_1 = AudioBus::create(2, 100);
        let mut audio_bus_2 = AudioBus::create(2, 100);
        audio_bus_1.channel_mut(0)[0] = 123.0;
        audio_bus_2.channel_mut(0)[0] = 456.0;
        pool.insert_audio_bus(audio_bus_1);
        pool.insert_audio_bus(audio_bus_2);
        assert_eq!(456.0, pool.get_audio_bus().channel(0)[0]);
        assert_eq!(123.0, pool.get_audio_bus().channel(0)[0]);
        assert_eq!(created.get(), 0);
    }

    #[test]
    fn preallocate() {
        // Five buses are created while preallocating.
        let (pool, created) = tracked_pool(5, 10);
        assert_eq!(created.get(), 5);
        // The first five calls do not need a new bus.
        for _ in 0..5 {
            pool.get_audio_bus();
        }
        assert_eq!(created.get(), 5);
        // The pool has run out, so a new bus is created.
        pool.get_audio_bus();
        assert_eq!(created.get(), 6);
    }

    #[test]
    fn max_capacity() {
        const MAX_CAPACITY: usize = 10;
        let (pool, created) = tracked_pool(0, MAX_CAPACITY);
        // Insert 15 buses, but the max capacity is only 10.
        for _ in 0..15 {
            pool.insert_audio_bus(AudioBus::create_for_params(&params()));
        }
        for _ in 0..10 {
            pool.get_audio_bus();
        }
        assert_eq!(created.get(), 0);
        // The stored buses are used up, so a new one is created.
        pool.get_audio_bus();
        assert_eq!(created.get(), 1);
    }

    #[test]
    fn try_get_audio_bus_returns_none_when_empty() {
        let (pool, created) = tracked_pool(2, 2);
        assert_eq!(created.get(), 2);
        // try_get_audio_bus never allocates.
        let bus_1 = pool.try_get_audio_bus();
        let Some(bus_1) = bus_1 else {
            panic!("the pool holds two buses");
        };
        assert_eq!(bus_1.channels(), params().channels());
        assert_eq!(bus_1.frames(), params().frames_per_buffer());
        assert!(pool.try_get_audio_bus().is_some());
        // The pool is empty, so try_get_audio_bus returns None without
        // allocating.
        assert!(pool.try_get_audio_bus().is_none());
        assert_eq!(created.get(), 2);
        // A reinserted bus is available to try_get_audio_bus again.
        let bus_1_ptr = bus_1.channel(0).as_ptr();
        pool.insert_audio_bus(bus_1);
        let recycled = pool.try_get_audio_bus();
        let Some(recycled) = recycled else {
            panic!("the reinserted bus is available");
        };
        assert_eq!(recycled.channel(0).as_ptr(), bus_1_ptr);
        assert!(pool.try_get_audio_bus().is_none());
    }
}
