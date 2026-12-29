// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/trusted_vault_synthetic_field_trial.h` and `.cc`.
//!
//! The C++ `NOTREACHED()` for an unknown group type returns an invalid group
//! here. The group type comes from the server, so it is treated as data.

use std::fmt;

use chromium_proto::components::sync::protocol::nigori_specifics::{
    TrustedVaultAutoUpgradeExperimentGroup, TrustedVaultAutoUpgradeExperimentGroup_Type,
};

/// `kTrustedVaultAutoUpgradeSyntheticFieldTrialName`.
pub const TRUSTED_VAULT_AUTO_UPGRADE_SYNTHETIC_FIELD_TRIAL_NAME: &str =
    "SyncTrustedVaultAutoUpgradeSyntheticTrial";

const MAX_COHORT_ID: i32 = 100;
const MAX_GROUP_TYPE_INDEX: i32 = 50;

/// `GetGroupTypeName`. An empty name is an unknown or unspecified type.
fn get_group_type_name(group_type: TrustedVaultAutoUpgradeExperimentGroup_Type) -> &'static str {
    match group_type {
        TrustedVaultAutoUpgradeExperimentGroup_Type::TYPE_UNSPECIFIED => "",
        TrustedVaultAutoUpgradeExperimentGroup_Type::TREATMENT => "Treatment",
        TrustedVaultAutoUpgradeExperimentGroup_Type::CONTROL => "Control",
        TrustedVaultAutoUpgradeExperimentGroup_Type::VALIDATION => "Validation",
        _ => "",
    }
}

/// `GetGroupName`. The name is empty if the cohort, the type or the type index
/// is not valid.
fn get_group_name(
    cohort: i32,
    group_type: TrustedVaultAutoUpgradeExperimentGroup_Type,
    type_index: i32,
) -> String {
    if !(1..=MAX_COHORT_ID).contains(&cohort) {
        return String::new();
    }
    if !(0..=MAX_GROUP_TYPE_INDEX).contains(&type_index) {
        return String::new();
    }
    let type_str = get_group_type_name(group_type);
    if type_str.is_empty() {
        return String::new();
    }
    let type_index_str = if type_index > 0 {
        type_index.to_string()
    } else {
        String::new()
    };
    format!("Cohort{cohort}_{type_str}{type_index_str}")
}

/// `TrustedVaultAutoUpgradeSyntheticFieldTrialGroup`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedVaultAutoUpgradeSyntheticFieldTrialGroup {
    /// Empty if the group is invalid.
    name: String,
}

impl TrustedVaultAutoUpgradeSyntheticFieldTrialGroup {
    /// `GetMultiProfileConflictGroupName`: the group name for the case where
    /// several profiles make several group names active.
    pub fn get_multi_profile_conflict_group_name() -> String {
        "MultiProfileConflict".to_owned()
    }

    /// `FromProto`. The result is invalid if the proto is not valid, which
    /// [`Self::is_valid`] shows.
    pub fn from_proto(proto: &TrustedVaultAutoUpgradeExperimentGroup) -> Self {
        Self {
            name: get_group_name(proto.cohort(), proto.r#type(), proto.type_index()),
        }
    }

    /// `is_valid`.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty()
    }

    /// `name`. Empty if the group is invalid.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// `PrintTo`: the name, or `<invalid-group>`.
impl fmt::Display for TrustedVaultAutoUpgradeSyntheticFieldTrialGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_valid() {
            f.write_str(self.name())
        } else {
            f.write_str("<invalid-group>")
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup_Type as Type;

    use super::*;

    fn build_test_proto(
        cohort: i32,
        group_type: Type,
        type_index: i32,
    ) -> TrustedVaultAutoUpgradeExperimentGroup {
        TrustedVaultAutoUpgradeExperimentGroup {
            cohort: Some(cohort),
            r#type: Some(group_type),
            type_index: Some(type_index),
            ..Default::default()
        }
    }

    fn from_proto(
        proto: TrustedVaultAutoUpgradeExperimentGroup,
    ) -> TrustedVaultAutoUpgradeSyntheticFieldTrialGroup {
        TrustedVaultAutoUpgradeSyntheticFieldTrialGroup::from_proto(&proto)
    }

    #[test]
    fn should_build_invalid_group() {
        assert!(!from_proto(build_test_proto(1, Type::TYPE_UNSPECIFIED, 0)).is_valid());
        assert!(!from_proto(build_test_proto(0, Type::CONTROL, 0)).is_valid());
        assert!(!from_proto(build_test_proto(-1, Type::CONTROL, 0)).is_valid());
        assert!(!from_proto(build_test_proto(101, Type::CONTROL, 0)).is_valid());
        assert!(!from_proto(build_test_proto(6, Type::CONTROL, -1)).is_valid());
        assert!(!from_proto(build_test_proto(6, Type::CONTROL, 51)).is_valid());
    }

    #[test]
    fn should_build_invalid_group_from_proto_defaults() {
        assert!(!from_proto(TrustedVaultAutoUpgradeExperimentGroup::default()).is_valid());
    }

    #[test]
    fn should_get_valid_group_name() {
        let treatment = from_proto(build_test_proto(5, Type::TREATMENT, 0));
        assert!(treatment.is_valid());
        assert_eq!(treatment.name(), "Cohort5_Treatment");
        let control = from_proto(build_test_proto(6, Type::CONTROL, 0));
        assert!(control.is_valid());
        assert_eq!(control.name(), "Cohort6_Control");
        let validation = from_proto(build_test_proto(7, Type::VALIDATION, 0));
        assert!(validation.is_valid());
        assert_eq!(validation.name(), "Cohort7_Validation");
    }

    #[test]
    fn should_get_valid_group_name_with_type_index() {
        let treatment = from_proto(build_test_proto(5, Type::TREATMENT, 1));
        assert!(treatment.is_valid());
        assert_eq!(treatment.name(), "Cohort5_Treatment1");
        let control = from_proto(build_test_proto(6, Type::CONTROL, 2));
        assert!(control.is_valid());
        assert_eq!(control.name(), "Cohort6_Control2");
        let validation = from_proto(build_test_proto(7, Type::VALIDATION, 3));
        assert!(validation.is_valid());
        assert_eq!(validation.name(), "Cohort7_Validation3");
        let max_index = from_proto(build_test_proto(8, Type::VALIDATION, 50));
        assert!(max_index.is_valid());
        assert_eq!(max_index.name(), "Cohort8_Validation50");
    }
}
