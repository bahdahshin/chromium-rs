// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/timer_factory/timer_factory.h`.

/// `ash::timer_factory::TimerFactory`: creates timers. Tests inject their own
/// factories. The timer type is an associated type, since the C++ type
/// `base::OneShotTimer` is not in the base crate.
pub trait TimerFactory {
    /// The type of the timers that this factory creates.
    type OneShotTimer;

    /// `CreateOneShotTimer()`.
    fn create_one_shot_timer(&mut self) -> Box<Self::OneShotTimer>;
}
