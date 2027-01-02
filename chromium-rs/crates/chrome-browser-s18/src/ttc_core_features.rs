// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/features.h` and `features.cc`.
//!
//! `ttc::kTtc` is declared in `components/ttc/features.h`, which is ported as
//! `components_critical_actions_s1::ttc_features::TTC`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;
use components_critical_actions_s1::ttc_features::TTC;

/// `ttc::kSessionInactivityTimeout`: default 5 minutes.
pub static SESSION_INACTIVITY_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC,
    name: "session_inactivity_timeout",
    default: TimeDelta::from_minutes(5),
};

/// `ttc::kSessionInactivityAudioEnergyThreshold`: default 0.05.
pub static SESSION_INACTIVITY_AUDIO_ENERGY_THRESHOLD: FeatureParam<f64> = FeatureParam {
    feature: &TTC,
    name: "session_inactivity_audio_energy_threshold",
    default: 0.05,
};

/// `ttc::kPlaybackStatusReportInterval`: default 200 milliseconds.
pub static PLAYBACK_STATUS_REPORT_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC,
    name: "playback_status_report_interval",
    default: TimeDelta::from_millis(200),
};

/// `ttc::kTtcFre`.
pub static TTC_FRE: Feature = Feature {
    name: "TtcFre",
    enabled_by_default: false,
};

/// `ttc::kTtcDebugTools`.
pub static TTC_DEBUG_TOOLS: Feature = Feature {
    name: "TtcDebugTools",
    enabled_by_default: false,
};

/// `ttc::kTtcInMemoryJournal`.
pub static TTC_IN_MEMORY_JOURNAL: Feature = Feature {
    name: "TtcInMemoryJournal",
    enabled_by_default: false,
};

/// `ttc::kTtcHotlClickConfirmation`.
pub static TTC_HOTL_CLICK_CONFIRMATION: Feature = Feature {
    name: "TtcHotlClickConfirmation",
    enabled_by_default: false,
};

/// `ttc::kHotlConfirmationTimeout`: default 10 seconds.
pub static HOTL_CONFIRMATION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC_HOTL_CLICK_CONFIRMATION,
    name: "confirmation_timeout",
    default: TimeDelta::from_secs(10),
};

/// `ttc::kHotlPlaybackDrainTimeout`: default 2 seconds.
pub static HOTL_PLAYBACK_DRAIN_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC_HOTL_CLICK_CONFIRMATION,
    name: "playback_drain_timeout",
    default: TimeDelta::from_secs(2),
};

/// `ttc::kHotlPlaybackDrainTailGuard`: default 250 milliseconds.
pub static HOTL_PLAYBACK_DRAIN_TAIL_GUARD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC_HOTL_CLICK_CONFIRMATION,
    name: "playback_drain_tail_guard",
    default: TimeDelta::from_millis(250),
};

/// `ttc::kHotlAmbiguousSpeechDebounce`: default 1 second.
pub static HOTL_AMBIGUOUS_SPEECH_DEBOUNCE: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC_HOTL_CLICK_CONFIRMATION,
    name: "ambiguous_speech_debounce",
    default: TimeDelta::from_secs(1),
};

/// `ttc::kTtcSpeakerVolumeWarning`.
pub static TTC_SPEAKER_VOLUME_WARNING: Feature = Feature {
    name: "TtcSpeakerVolumeWarning",
    enabled_by_default: true,
};

/// `ttc::kTtcSpeakerVolumeMinPercent`: default 20.
pub static TTC_SPEAKER_VOLUME_MIN_PERCENT: FeatureParam<i32> = FeatureParam {
    feature: &TTC_SPEAKER_VOLUME_WARNING,
    name: "min_volume_percent",
    default: 20,
};

/// `ttc::kTtcSpeakerVolumeResetHysteresisPercent`: default 5.
pub static TTC_SPEAKER_VOLUME_RESET_HYSTERESIS_PERCENT: FeatureParam<i32> = FeatureParam {
    feature: &TTC_SPEAKER_VOLUME_WARNING,
    name: "reset_hysteresis_percent",
    default: 5,
};

/// `ttc::kTtcHoldToSpeak`.
pub static TTC_HOLD_TO_SPEAK: Feature = Feature {
    name: "TtcHoldToSpeak",
    enabled_by_default: false,
};

/// `ttc::kTtcHoldToSpeakThreshold`: default 250 milliseconds.
pub static TTC_HOLD_TO_SPEAK_THRESHOLD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC_HOLD_TO_SPEAK,
    name: "hold_threshold",
    default: TimeDelta::from_millis(250),
};

/// `ttc::kTtcOpenUrlValidation`.
pub static TTC_OPEN_URL_VALIDATION: Feature = Feature {
    name: "TtcOpenUrlValidation",
    enabled_by_default: true,
};

/// `ttc::kTtcGetScreenshot`.
pub static TTC_GET_SCREENSHOT: Feature = Feature {
    name: "TtcGetScreenshot",
    enabled_by_default: false,
};

/// `ttc::kTtcAudioDucking`.
pub static TTC_AUDIO_DUCKING: Feature = Feature {
    name: "TtcAudioDucking",
    enabled_by_default: true,
};

/// `ttc::kTtcAudioDuckingUserSpeechUnduckDelay`: default 1 second.
pub static TTC_AUDIO_DUCKING_USER_SPEECH_UNDUCK_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &TTC_AUDIO_DUCKING,
    name: "user_speech_unduck_delay",
    default: TimeDelta::from_secs(1),
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert_eq!(
            SESSION_INACTIVITY_TIMEOUT.get(&features),
            TimeDelta::from_minutes(5)
        );
        assert_eq!(
            PLAYBACK_STATUS_REPORT_INTERVAL.get(&features),
            TimeDelta::from_millis(200)
        );
        assert!(!features.is_enabled(&TTC_FRE));
        assert!(!features.is_enabled(&TTC_HOTL_CLICK_CONFIRMATION));
        assert!(features.is_enabled(&TTC_SPEAKER_VOLUME_WARNING));
        assert!(features.is_enabled(&TTC_OPEN_URL_VALIDATION));
        assert!(features.is_enabled(&TTC_AUDIO_DUCKING));
        assert!(!features.is_enabled(&TTC_HOLD_TO_SPEAK));
        assert_eq!(TTC_SPEAKER_VOLUME_MIN_PERCENT.get(&features), 20);
        assert_eq!(
            TTC_SPEAKER_VOLUME_RESET_HYSTERESIS_PERCENT.get(&features),
            5
        );
        assert_eq!(
            TTC_HOLD_TO_SPEAK_THRESHOLD.get(&features),
            TimeDelta::from_millis(250)
        );
        assert_eq!(
            TTC_AUDIO_DUCKING_USER_SPEECH_UNDUCK_DELAY.get(&features),
            TimeDelta::from_secs(1)
        );
        assert_eq!(
            HOTL_CONFIRMATION_TIMEOUT.get(&features),
            TimeDelta::from_secs(10)
        );
        assert_eq!(
            HOTL_PLAYBACK_DRAIN_TIMEOUT.get(&features),
            TimeDelta::from_secs(2)
        );
        assert_eq!(
            HOTL_PLAYBACK_DRAIN_TAIL_GUARD.get(&features),
            TimeDelta::from_millis(250)
        );
        assert_eq!(
            HOTL_AMBIGUOUS_SPEECH_DEBOUNCE.get(&features),
            TimeDelta::from_secs(1)
        );
        assert_eq!(
            SESSION_INACTIVITY_AUDIO_ENERGY_THRESHOLD.get(&features),
            0.05
        );
    }
}
