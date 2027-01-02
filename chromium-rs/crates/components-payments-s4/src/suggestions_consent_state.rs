// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/data_models/suggestions_consent_state.h`.

use components_optimization_guide_s1::feature_keys::prefs::FeatureOptInState;

/// `multistep_filter::AccountState`: whether the user is signed in and eligible
/// for model execution features.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccountState {
    pub is_signed_in: bool,
    pub can_use_model_execution_features: bool,
}

impl AccountState {
    /// `AccountState::IsEligible`: the user's account is eligible for multistep filter.
    pub fn is_eligible(&self) -> bool {
        self.is_signed_in && self.can_use_model_execution_features
    }
}

/// `multistep_filter::ConsentState`: the consent to MSBB and history sync.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConsentState {
    pub is_msbb_enabled: bool,
    pub is_history_sync_enabled: bool,
}

impl ConsentState {
    /// `ConsentState::IsFullyConsented`: the user consented to both MSBB and history sync.
    pub fn is_fully_consented(&self) -> bool {
        self.is_msbb_enabled && self.is_history_sync_enabled
    }
}

/// `multistep_filter::SuggestionsPolicyState`. The values are the settings values of
/// `contextual_cueing::ChromeSuggestionsSettingsValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionsPolicyState {
    Enabled = 0,
    Disabled = 1,
}

/// `multistep_filter::SettingsState`: the smart suggestions setting and its
/// enterprise policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsState {
    pub opt_in_state: FeatureOptInState,
    pub policy_state: SuggestionsPolicyState,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            opt_in_state: FeatureOptInState::NotInitialized,
            policy_state: SuggestionsPolicyState::Enabled,
        }
    }
}

impl SettingsState {
    /// `SettingsState::IsSmartSuggestionsEnabled`: the user has not disabled the
    /// setting, and the enterprise policy does not disable it.
    pub fn is_smart_suggestions_enabled(&self) -> bool {
        if self.opt_in_state == FeatureOptInState::Disabled {
            return false;
        }
        if self.policy_state == SuggestionsPolicyState::Disabled {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_state_is_eligible_only_when_signed_in_and_enabled() {
        let state = AccountState {
            is_signed_in: true,
            can_use_model_execution_features: true,
        };
        assert!(state.is_eligible());
        assert!(!AccountState::default().is_eligible());
        let not_signed_in = AccountState {
            is_signed_in: false,
            ..state
        };
        assert!(!not_signed_in.is_eligible());
    }

    #[test]
    fn consent_state_is_fully_consented_needs_both() {
        assert!(ConsentState {
            is_msbb_enabled: true,
            is_history_sync_enabled: true,
        }
        .is_fully_consented());
        assert!(!ConsentState {
            is_msbb_enabled: true,
            is_history_sync_enabled: false,
        }
        .is_fully_consented());
        assert!(!ConsentState::default().is_fully_consented());
    }

    #[test]
    fn settings_state_smart_suggestions() {
        assert!(SettingsState::default().is_smart_suggestions_enabled());
        let opted_out = SettingsState {
            opt_in_state: FeatureOptInState::Disabled,
            ..Default::default()
        };
        assert!(!opted_out.is_smart_suggestions_enabled());
        let opted_in = SettingsState {
            opt_in_state: FeatureOptInState::Enabled,
            ..Default::default()
        };
        assert!(opted_in.is_smart_suggestions_enabled());
        let policy_disabled = SettingsState {
            opt_in_state: FeatureOptInState::Enabled,
            policy_state: SuggestionsPolicyState::Disabled,
        };
        assert!(!policy_disabled.is_smart_suggestions_enabled());
    }
}
