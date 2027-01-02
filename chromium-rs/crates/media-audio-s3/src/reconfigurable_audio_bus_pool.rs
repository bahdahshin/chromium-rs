// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/reconfigurable_audio_bus_pool.h` and `.cc`.
//!
//! The pool is an [`AudioBusPoolImpl`] for the last parameters that it was
//! reconfigured with. Buses that come back after a reconfiguration, with other
//! parameters, are dropped.
//!
//! `Reconfigure` takes `&mut self`, because the C++ code says that it must not
//! run at the same time as the other calls. The other calls take `&self`, as
//! the trait does.

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s14::reentrancy_checker::{NonReentrantScope, ReentrancyChecker};
use media_base_s15::audio_bus_pool::{AudioBusPool, AudioBusPoolImpl};

/// `ReconfigurableAudioBusPoolImpl`.
pub struct ReconfigurableAudioBusPoolImpl {
    /// `audio_bus_pool_`. `None` until `reconfigure` has run.
    audio_bus_pool: Option<AudioBusPoolImpl>,
    audio_parameters: AudioParameters,
    preallocated_audio_bus_pool_duration: TimeDelta,
    reentrancy_checker: ReentrancyChecker,
}

impl ReconfigurableAudioBusPoolImpl {
    pub fn new(preallocated_audio_bus_pool_duration: TimeDelta) -> Self {
        Self {
            audio_bus_pool: None,
            audio_parameters: AudioParameters::default(),
            preallocated_audio_bus_pool_duration,
            reentrancy_checker: ReentrancyChecker::new(),
        }
    }

    /// The pool, which must have been set by `reconfigure` first (`CHECK`).
    fn pool(&self) -> &AudioBusPoolImpl {
        match &self.audio_bus_pool {
            Some(pool) => pool,
            None => panic!("Reconfigure() must be called before the pool is used"),
        }
    }

    /// `Reconfigure`. Creates a new pool unless the parameters are the same
    /// as the ones of the current pool.
    pub fn reconfigure(&mut self, audio_parameters: &AudioParameters) {
        let _scope = NonReentrantScope::new(&self.reentrancy_checker);
        if self.audio_bus_pool.is_none() || !audio_parameters.equals(&self.audio_parameters) {
            self.audio_parameters = audio_parameters.clone();
            // The number of buses is the pool duration divided by the buffer
            // duration, and at least one.
            let buffer_micros = audio_parameters.get_buffer_duration().in_micros();
            let pool_micros = self.preallocated_audio_bus_pool_duration.in_micros();
            let num_audio_buses =
                usize::try_from(pool_micros.checked_div(buffer_micros).unwrap_or(0).max(1))
                    .unwrap_or(usize::MAX);
            self.audio_bus_pool = Some(AudioBusPoolImpl::new(
                audio_parameters.clone(),
                num_audio_buses,
                num_audio_buses,
            ));
        }
    }
}

impl AudioBusPool for ReconfigurableAudioBusPoolImpl {
    fn get_audio_bus(&self) -> AudioBus<'static> {
        let pool = self.pool();
        let _scope = NonReentrantScope::new(&self.reentrancy_checker);
        pool.get_audio_bus()
    }

    fn try_get_audio_bus(&self) -> Option<AudioBus<'static>> {
        let pool = self.pool();
        let _scope = NonReentrantScope::new(&self.reentrancy_checker);
        pool.try_get_audio_bus()
    }

    fn insert_audio_bus(&self, audio_bus: AudioBus<'static>) {
        let pool = self.pool();
        if audio_bus.channels() != self.audio_parameters.channels()
            || audio_bus.frames() != self.audio_parameters.frames_per_buffer()
        {
            // Drop an in-flight audio bus if the pool has been reconfigured.
            return;
        }
        pool.insert_audio_bus(audio_bus);
    }
}

#[cfg(test)]
mod tests;
