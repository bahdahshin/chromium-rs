// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/speech/endpointer/energy_endpointer_params.{h,cc}`.
//!
//! The accessors and mutators of the C++ class are public fields here.

/// `EnergyEndpointerParams`: the settings of the energy endpointer.
///
/// All durations are in seconds, levels are RMS sample values, and
/// `sample_rate` is in hertz.
#[derive(Clone, Debug, PartialEq)]
pub struct EnergyEndpointerParams {
    /// Frame period.
    pub frame_period: f32,
    /// Window size.
    pub frame_duration: f32,
    /// Time to add on either side of endpoint threshold crossings.
    pub endpoint_margin: f32,
    /// Interval scanned for onset activity.
    pub onset_window: f32,
    /// Interval scanned for ongoing speech.
    pub speech_on_window: f32,
    /// Interval scanned for offset evidence.
    pub offset_window: f32,
    /// Total duration within `onset_window` required to enter the ONSET state.
    pub onset_detect_dur: f32,
    /// Total on time within `onset_window` required to enter the SPEECH_ON
    /// state.
    pub onset_confirm_dur: f32,
    /// Minimum duration in the SPEECH_ON state required to maintain the ON
    /// state.
    pub on_maintain_dur: f32,
    /// Silence duration required to confirm the offset.
    pub offset_confirm_dur: f32,
    /// Initial RMS detection threshold.
    pub decision_threshold: f32,
    /// Minimum RMS detection threshold.
    pub min_decision_threshold: f32,
    /// Period for the initial estimation of levels.
    pub fast_update_dur: f32,
    /// Expected sample rate.
    pub sample_rate: f32,
    /// Minimum fundamental frequency for autocorrelation.
    pub min_fundamental_frequency: f32,
    /// Maximum fundamental frequency for autocorrelation.
    pub max_fundamental_frequency: f32,
    /// Period after the start of user input in which above-threshold values
    /// are ignored. This is to reject audio feedback contamination.
    pub contamination_rejection_period: f32,
}

impl EnergyEndpointerParams {
    /// `EnergyEndpointerParams()`: creates the parameters with the defaults.
    pub fn new() -> Self {
        let mut params = Self {
            frame_period: 0.0,
            frame_duration: 0.0,
            endpoint_margin: 0.0,
            onset_window: 0.0,
            speech_on_window: 0.0,
            offset_window: 0.0,
            onset_detect_dur: 0.0,
            onset_confirm_dur: 0.0,
            on_maintain_dur: 0.0,
            offset_confirm_dur: 0.0,
            decision_threshold: 0.0,
            min_decision_threshold: 0.0,
            fast_update_dur: 0.0,
            sample_rate: 0.0,
            min_fundamental_frequency: 0.0,
            max_fundamental_frequency: 0.0,
            contamination_rejection_period: 0.0,
        };
        params.set_defaults();
        params
    }

    /// `SetDefaults`: sets every parameter to its default value.
    pub fn set_defaults(&mut self) {
        self.frame_period = 0.01;
        self.frame_duration = 0.01;
        self.endpoint_margin = 0.2;
        self.onset_window = 0.15;
        self.speech_on_window = 0.4;
        self.offset_window = 0.15;
        self.onset_detect_dur = 0.09;
        self.onset_confirm_dur = 0.075;
        self.on_maintain_dur = 0.10;
        self.offset_confirm_dur = 0.12;
        self.decision_threshold = 150.0;
        self.min_decision_threshold = 50.0;
        self.fast_update_dur = 0.2;
        self.sample_rate = 8000.0;
        self.min_fundamental_frequency = 57.143;
        self.max_fundamental_frequency = 400.0;
        self.contamination_rejection_period = 0.25;
    }
}

impl Default for EnergyEndpointerParams {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let params = EnergyEndpointerParams::new();
        assert_eq!(params.frame_period, 0.01);
        assert_eq!(params.frame_duration, 0.01);
        assert_eq!(params.endpoint_margin, 0.2);
        assert_eq!(params.onset_window, 0.15);
        assert_eq!(params.speech_on_window, 0.4);
        assert_eq!(params.offset_window, 0.15);
        assert_eq!(params.onset_detect_dur, 0.09);
        assert_eq!(params.onset_confirm_dur, 0.075);
        assert_eq!(params.on_maintain_dur, 0.10);
        assert_eq!(params.offset_confirm_dur, 0.12);
        assert_eq!(params.decision_threshold, 150.0);
        assert_eq!(params.min_decision_threshold, 50.0);
        assert_eq!(params.fast_update_dur, 0.2);
        assert_eq!(params.sample_rate, 8000.0);
        assert_eq!(params.min_fundamental_frequency, 57.143);
        assert_eq!(params.max_fundamental_frequency, 400.0);
        assert_eq!(params.contamination_rejection_period, 0.25);
        assert_eq!(params, EnergyEndpointerParams::default());
    }

    #[test]
    fn set_defaults_restores_values() {
        let mut params = EnergyEndpointerParams::new();
        params.sample_rate = 16000.0;
        params.decision_threshold = 1.0;
        params.set_defaults();
        assert_eq!(params, EnergyEndpointerParams::new());
    }

    #[test]
    fn copy_keeps_every_field() {
        let mut source = EnergyEndpointerParams::new();
        source.frame_period = 0.02;
        source.contamination_rejection_period = 0.5;
        let copy = source.clone();
        assert_eq!(copy, source);
    }
}
