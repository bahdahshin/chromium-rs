// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/realtime_audio_thread.h` and `.cc`.
//!
//! The C++ class derives from `base::Thread`, which is not in `chromium-base`.
//! The thread is supplied by the caller as a `BaseThread`, which can stop
//! itself.

use chromium_base::time::TimeDelta;

/// The part of `base::Thread` that `RealtimeAudioThread` uses.
pub trait BaseThread {
    /// `base::Thread::Stop()`: stops the thread and waits for it.
    fn stop(&mut self);
}

/// `audio::RealtimeAudioThread`: a thread with a realtime period.
pub struct RealtimeAudioThread<T: BaseThread> {
    thread: T,
    /// `realtime_period_`. Read only by `GetRealtimePeriod()`, which is compiled
    /// for Apple only, so the name has a leading underscore.
    _realtime_period: TimeDelta,
}

impl<T: BaseThread> RealtimeAudioThread<T> {
    /// `RealtimeAudioThread(const std::string& name, base::TimeDelta
    /// realtime_period)`. `start_thread` creates the thread with `name`.
    pub fn new(
        name: &str,
        realtime_period: TimeDelta,
        start_thread: impl FnOnce(&str) -> T,
    ) -> Self {
        Self {
            thread: start_thread(name),
            _realtime_period: realtime_period,
        }
    }
}

impl<T: BaseThread> Drop for RealtimeAudioThread<T> {
    /// `~RealtimeAudioThread()`: calls `Stop()`, as the API contract says.
    fn drop(&mut self) {
        self.thread.stop();
    }
}
