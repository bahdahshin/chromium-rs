// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/prefetch/prefetch_mode_scheduler.{h,cc}`.
//!
//! The C++ `SEQUENCE_CHECKER` is not ported. The scheduler is not `Send`
//! in its owners, so it is used on one thread.

use chromium_base::time::TimeDelta;
use media_base_s10::read_aloud_constants::{
    AUDIO_BUFFER_MIN_DURATION, AUDIO_BUFFER_PREFETCH_WATERMARK, MAX_DECODED_AUDIO_DURATION,
};

/// `readaloud::PrefetchMode`.
///
/// - `Speed`: requests single canonical chunks for a short time to first audio.
/// - `Quality`: requests grouped canonical chunks once enough audio is buffered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrefetchMode {
    #[default]
    Speed = 0,
    Quality = 1,
}

/// `readaloud::PrefetchModeScheduler`: hysteresis between the two modes.
#[derive(Debug, Default)]
pub struct PrefetchModeScheduler {
    /// `current_mode_`.
    current_mode: PrefetchMode,
}

impl PrefetchModeScheduler {
    /// `PrefetchModeScheduler()`: starts in `Speed` mode.
    pub fn new() -> Self {
        Self::default()
    }

    /// `UpdateMode(current_buffered_duration)`.
    ///
    /// Switches from `Speed` to `Quality` at the watermark (15 s, inclusive).
    /// Switches back only when the duration drops below the minimum (5 s).
    pub fn update_mode(&mut self, current_buffered_duration: TimeDelta) -> PrefetchMode {
        match self.current_mode {
            PrefetchMode::Speed => {
                if current_buffered_duration >= AUDIO_BUFFER_PREFETCH_WATERMARK {
                    self.current_mode = PrefetchMode::Quality;
                }
            }
            PrefetchMode::Quality => {
                if current_buffered_duration < AUDIO_BUFFER_MIN_DURATION {
                    self.current_mode = PrefetchMode::Speed;
                }
            }
        }
        self.current_mode
    }

    /// `Reset()`: back to `Speed` mode.
    pub fn reset(&mut self) {
        self.current_mode = PrefetchMode::Speed;
    }

    /// `GetPrefetchMode()`.
    pub fn get_prefetch_mode(&self) -> PrefetchMode {
        self.current_mode
    }

    /// `GetTargetPrefetchDuration()`: 15 s in `Speed` mode, 50 s in `Quality`.
    pub fn get_target_prefetch_duration(&self) -> TimeDelta {
        match self.current_mode {
            PrefetchMode::Speed => AUDIO_BUFFER_PREFETCH_WATERMARK,
            PrefetchMode::Quality => MAX_DECODED_AUDIO_DURATION,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: f64) -> TimeDelta {
        TimeDelta::from_secs_f64(n)
    }

    #[test]
    fn default_mode_is_speed() {
        let scheduler = PrefetchModeScheduler::new();
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Speed);
        assert_eq!(
            scheduler.get_target_prefetch_duration(),
            AUDIO_BUFFER_PREFETCH_WATERMARK
        );
    }

    #[test]
    fn update_mode_upgrades_to_quality_at_watermark() {
        let mut scheduler = PrefetchModeScheduler::new();
        assert_eq!(scheduler.update_mode(secs(4.0)), PrefetchMode::Speed);
        assert_eq!(scheduler.update_mode(secs(14.0)), PrefetchMode::Speed);
        assert_eq!(scheduler.update_mode(secs(15.0)), PrefetchMode::Quality);
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Quality);
        assert_eq!(
            scheduler.get_target_prefetch_duration(),
            MAX_DECODED_AUDIO_DURATION
        );
    }

    #[test]
    fn update_mode_retains_quality_in_hysteresis_zone() {
        let mut scheduler = PrefetchModeScheduler::new();
        scheduler.update_mode(secs(15.0));
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Quality);
        assert_eq!(scheduler.update_mode(secs(10.0)), PrefetchMode::Quality);
        assert_eq!(scheduler.update_mode(secs(5.0)), PrefetchMode::Quality);
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Quality);
    }

    #[test]
    fn update_mode_downgrades_to_speed_below_min_duration() {
        let mut scheduler = PrefetchModeScheduler::new();
        scheduler.update_mode(secs(15.0));
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Quality);
        assert_eq!(scheduler.update_mode(secs(4.9)), PrefetchMode::Speed);
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Speed);
        assert_eq!(
            scheduler.get_target_prefetch_duration(),
            AUDIO_BUFFER_PREFETCH_WATERMARK
        );
    }

    #[test]
    fn reset_restores_speed_mode() {
        let mut scheduler = PrefetchModeScheduler::new();
        scheduler.update_mode(secs(15.0));
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Quality);
        scheduler.reset();
        assert_eq!(scheduler.get_prefetch_mode(), PrefetchMode::Speed);
        assert_eq!(
            scheduler.get_target_prefetch_duration(),
            AUDIO_BUFFER_PREFETCH_WATERMARK
        );
    }
}
