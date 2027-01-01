// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/dictation/features.{h,cc}`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kDictation`: enables the dictation feature.
pub static DICTATION: Feature = Feature {
    name: "Dictation",
    enabled_by_default: false,
};

/// `kDictationEvalMode`.
pub static DICTATION_EVAL_MODE: FeatureParam<bool> = FeatureParam {
    feature: &DICTATION,
    name: "eval_mode",
    default: false,
};

/// `kUseComponentExtension`.
pub static DICTATION_USE_COMPONENT_EXTENSION: FeatureParam<bool> = FeatureParam {
    feature: &DICTATION,
    name: "use_component_extension",
    default: true,
};

/// `kSendContextAsync`.
pub static DICTATION_SEND_CONTEXT_ASYNC: FeatureParam<bool> = FeatureParam {
    feature: &DICTATION,
    name: "send_context_async",
    default: false,
};

/// `kShowPartials`.
pub static DICTATION_SHOW_PARTIALS: FeatureParam<bool> = FeatureParam {
    feature: &DICTATION,
    name: "show_partials",
    default: false,
};

/// `kSecondaryRoutingKey`.
pub static DICTATION_SECONDARY_ROUTING_KEY: FeatureParam<&'static str> = FeatureParam {
    feature: &DICTATION,
    name: "secondary_routing_key",
    default: "",
};

/// `kAutoSessionEndDelay`.
pub static DICTATION_AUTO_SESSION_END_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &DICTATION,
    name: "auto_session_end_delay",
    default: TimeDelta::from_millis(300),
};

/// `kDictationConnectorTag`.
pub static DICTATION_CONNECTOR_TAG: FeatureParam<&'static str> = FeatureParam {
    feature: &DICTATION,
    name: "connector_tag",
    default: "",
};

/// `kPopulateEditContextHosts`.
pub static DICTATION_POPULATE_EDIT_CONTEXT_HOSTS: FeatureParam<&'static str> = FeatureParam {
    feature: &DICTATION,
    name: "populate_edit_context_hosts",
    default: "docs.google.com",
};

/// `kDictationPressAndHold`: enables press-and-hold (push-to-talk) hotkey
/// support for Dictation.
pub static DICTATION_PRESS_AND_HOLD: Feature = Feature {
    name: "DictationPressAndHold",
    enabled_by_default: false,
};

/// `kDictationPressAndHoldThreshold`.
pub static DICTATION_PRESS_AND_HOLD_THRESHOLD: FeatureParam<TimeDelta> = FeatureParam {
    feature: &DICTATION_PRESS_AND_HOLD,
    name: "hold_threshold",
    default: TimeDelta::from_millis(250),
};

/// `kDictationSharedHotkeyPressAndHoldThreshold`.
pub static DICTATION_SHARED_HOTKEY_PRESS_AND_HOLD_THRESHOLD: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &DICTATION_PRESS_AND_HOLD,
        name: "shared_hotkey_hold_threshold",
        default: TimeDelta::from_millis(500),
    };

/// `kDictationOnDeviceSetting`: enables the "Use on-device model" toggle in
/// chrome://settings/ai/dictation.
pub static DICTATION_ON_DEVICE_SETTING: Feature = Feature {
    name: "DictationOnDeviceSetting",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_without_overrides() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&DICTATION));
        assert!(!features.is_enabled(&DICTATION_PRESS_AND_HOLD));
        assert!(!features.is_enabled(&DICTATION_ON_DEVICE_SETTING));
        assert!(!DICTATION_EVAL_MODE.get(&features));
        assert!(DICTATION_USE_COMPONENT_EXTENSION.get(&features));
        assert!(!DICTATION_SEND_CONTEXT_ASYNC.get(&features));
        assert!(!DICTATION_SHOW_PARTIALS.get(&features));
        assert_eq!(DICTATION_SECONDARY_ROUTING_KEY.get_string(&features), "");
        assert_eq!(
            DICTATION_AUTO_SESSION_END_DELAY.get(&features),
            TimeDelta::from_millis(300)
        );
        assert_eq!(DICTATION_CONNECTOR_TAG.get_string(&features), "");
        assert_eq!(
            DICTATION_POPULATE_EDIT_CONTEXT_HOSTS.get_string(&features),
            "docs.google.com"
        );
        assert_eq!(
            DICTATION_PRESS_AND_HOLD_THRESHOLD.get(&features),
            TimeDelta::from_millis(250)
        );
        assert_eq!(
            DICTATION_SHARED_HOTKEY_PRESS_AND_HOLD_THRESHOLD.get(&features),
            TimeDelta::from_millis(500)
        );
    }

    #[test]
    fn params_apply_when_the_feature_is_enabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&DICTATION, true);
        features.set_param(&DICTATION, "eval_mode", "true");
        features.set_param(&DICTATION, "auto_session_end_delay", "1s");
        assert!(DICTATION_EVAL_MODE.get(&features));
        assert_eq!(
            DICTATION_AUTO_SESSION_END_DELAY.get(&features),
            TimeDelta::from_secs(1)
        );
    }

    #[test]
    fn press_and_hold_params_need_their_own_feature() {
        let mut features = FeatureList::default();
        features.set_param(&DICTATION_PRESS_AND_HOLD, "hold_threshold", "900ms");
        // The feature is still off, so the default is used.
        assert_eq!(
            DICTATION_PRESS_AND_HOLD_THRESHOLD.get(&features),
            TimeDelta::from_millis(250)
        );
        features.set_enabled(&DICTATION_PRESS_AND_HOLD, true);
        assert_eq!(
            DICTATION_PRESS_AND_HOLD_THRESHOLD.get(&features),
            TimeDelta::from_millis(900)
        );
    }
}
