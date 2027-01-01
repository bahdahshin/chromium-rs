// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/web_app_filter.{h,cc}`.
//!
//! A [`WebAppFilter`] describes the capabilities that web apps can have. It is
//! a tree: leaves test one condition, and binary nodes combine two filters with
//! "and", "or" or "except". The C++ `WebAppRegistrar` evaluates the tree; that
//! class is not in this crate, so the tree is public through
//! [`WebAppFilter::data`].

use std::collections::BTreeSet;
use std::ops::{BitAnd, BitOr, Not};

use crate::web_app_management_type::{WebAppManagementType, WebAppManagementTypes};

/// `proto::InstallState` from `web_app_install_state.proto`. No crate has the
/// generated type, so it is written here from the `.proto` file, with the same
/// numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstallState {
    /// Formerly "not locally installed": installed on another device only.
    SuggestedFromAnotherDevice = 0,
    /// Fully installed with OS integration (for example a desktop shortcut).
    InstalledWithOsIntegration = 1,
    /// Installed on this device, without OS integration.
    InstalledWithoutOsIntegration = 2,
    /// Not fully installed yet, and waiting for the app migration process.
    SuggestedFromMigration = 3,
}

/// `WebAppFilter::SimpleCondition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimpleCondition {
    IsDiy,
    WasInstalledByUser,
    InstalledByTrustedSource,
    IsolatedApp,
    IsolatedAppDevMode,
    IsolatedSubApp,
    IsolatedSubAppDevMode,
    OpensInDedicatedWindow,
    IsPlaceholder,
}

/// `WebAppFilter::ManagementRequirement::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManagementRequirementType {
    /// `kHasAny`: at least one of the sources.
    HasAny,
    /// `kHasAll`: every one of the sources.
    HasAll,
}

/// `WebAppFilter::ManagementRequirement`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagementRequirement {
    pub requirement: ManagementRequirementType,
    pub sources: WebAppManagementTypes,
}

/// `WebAppFilter::LeafFilter`: the `std::variant` of the three leaf kinds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeafFilter {
    Management(ManagementRequirement),
    /// `InstallStateSet`: the install state is one of these.
    InstallStates(BTreeSet<InstallState>),
    Simple(SimpleCondition),
}

/// `WebAppFilter::BinaryOp::Op`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOpKind {
    And,
    Or,
    /// Matches `left`, excluding matches for `right`.
    Exclude,
}

/// `WebAppFilter::BinaryOp`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinaryOp {
    pub left: Box<WebAppFilter>,
    pub right: Box<WebAppFilter>,
    pub op: BinaryOpKind,
}

/// The `std::variant<LeafFilter, BinaryOp>` that holds a filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterData {
    Leaf(LeafFilter),
    Binary(BinaryOp),
}

/// `WebAppFilter`: describes capabilities that web apps can have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebAppFilter {
    data: FilterData,
}

impl WebAppFilter {
    /// The tree of this filter, for the registrar that evaluates it.
    pub fn data(&self) -> &FilterData {
        &self.data
    }

    /// Only consider web apps whose effective display mode is a browser tab, or
    /// it is undefined.
    pub fn opens_in_browser_tab() -> Self {
        !Self::opens_in_dedicated_window()
    }

    /// Only consider web apps whose effective display mode is a dedicated window
    /// (any display mode other than a browser tab).
    pub fn opens_in_dedicated_window() -> Self {
        Self::is_true(SimpleCondition::OpensInDedicatedWindow)
    }

    /// Only consider web apps that were installed by the user.
    pub fn installed_by_user() -> Self {
        Self::is_true(SimpleCondition::WasInstalledByUser)
    }

    /// Only consider web apps that were preinstalled by the device.
    pub fn installed_by_default_management() -> Self {
        Self::has_source(WebAppManagementType::Default)
    }

    /// Only consider isolated web apps, that are not scheduled for
    /// uninstallation, like stub ones.
    pub fn is_isolated_app() -> Self {
        Self::is_true(SimpleCondition::IsolatedApp)
    }

    /// Only consider sub apps of isolated web apps (connected via
    /// `parent_app_id`).
    pub fn is_isolated_sub_app() -> Self {
        Self::is_true(SimpleCondition::IsolatedSubApp)
    }

    /// Only consider isolated web apps installed in developer mode, that are not
    /// scheduled for uninstallation.
    pub fn is_dev_mode_isolated_app() -> Self {
        Self::is_true(SimpleCondition::IsolatedAppDevMode)
    }

    /// Only consider sub apps of isolated web apps installed in developer mode.
    pub fn is_dev_mode_isolated_sub_app() -> Self {
        Self::is_true(SimpleCondition::IsolatedSubAppDevMode)
    }

    /// Only consider force-installed Isolated Web Apps.
    pub fn policy_installed_isolated_web_app() -> Self {
        Self::is_isolated_app() & Self::has_source(WebAppManagementType::IwaPolicy)
    }

    /// Only consider user installed Isolated Web Apps.
    pub fn user_installed_isolated_web_app() -> Self {
        Self::is_isolated_app() & Self::has_source(WebAppManagementType::IwaUserInstalled)
    }

    /// Only consider user installed Isolated Web Apps without any external
    /// management (policy, kiosk or shimless).
    pub fn is_isolated_web_app_with_only_user_management() -> Self {
        Self::is_isolated_app()
            & !Self::has_any_source(
                [
                    WebAppManagementType::Kiosk,
                    WebAppManagementType::IwaShimlessRma,
                    WebAppManagementType::IwaPolicy,
                ]
                .into_iter()
                .collect(),
            )
    }

    /// Only consider crafted web apps (not DIY apps).
    pub fn is_crafted_app() -> Self {
        !Self::is_true(SimpleCondition::IsDiy)
    }

    /// Only consider apps that are not installed on this device, but are
    /// suggested from other devices.
    pub fn is_suggested_app() -> Self {
        Self::install_state_is(InstallState::SuggestedFromAnotherDevice)
    }

    /// Only consider web apps that support app badging via the OS.
    pub fn displays_badge_on_os() -> Self {
        Self::install_state_is(InstallState::InstalledWithOsIntegration)
    }

    /// Only consider web apps that support OS notifications.
    pub fn supports_os_notifications() -> Self {
        Self::install_state_is(InstallState::InstalledWithOsIntegration)
    }

    /// Only consider web apps that have been installed in Chrome.
    ///
    /// This can tell which installed app best fits the scope, but it must not be
    /// used to infer the capabilities of a web app.
    pub fn installed_in_chrome() -> Self {
        Self::install_state_is_any_of(
            [
                InstallState::InstalledWithOsIntegration,
                InstallState::InstalledWithoutOsIntegration,
            ]
            .into_iter()
            .collect(),
        )
    }

    /// Only consider web apps that have been installed in Chrome and have been
    /// integrated into the OS. Only for tests.
    ///
    /// # Panics
    ///
    /// Panics if `is_test` is false, like `CHECK_IS_TEST()` in C++.
    pub fn installed_in_operating_system_for_testing(is_test: bool) -> Self {
        assert!(
            is_test,
            "installed_in_operating_system_for_testing is only for tests"
        );
        Self::install_state_is(InstallState::InstalledWithOsIntegration)
    }

    /// Only consider web apps that are DIY apps with OS shortcuts.
    pub fn is_diy_with_os_shortcut() -> Self {
        Self::install_state_is(InstallState::InstalledWithOsIntegration)
            & Self::is_true(SimpleCondition::IsDiy)
    }

    /// Only consider web apps that open in a dedicated window, or were installed
    /// by the user. Used by the Web Install API.
    pub fn launchable_from_install_api() -> Self {
        Self::installed_by_user() | Self::opens_in_dedicated_window()
    }

    /// Only consider web apps that have been installed in Chrome by trusted
    /// sources, like admin or preinstalled apps.
    pub fn is_trusted() -> Self {
        Self::is_true(SimpleCondition::InstalledByTrustedSource) | Self::is_isolated_sub_app()
    }

    /// Only consider web apps that are in the middle of an app migration.
    pub fn is_app_suggested_for_migration() -> Self {
        Self::install_state_is(InstallState::SuggestedFromMigration)
    }

    /// Only consider web apps that can be surfaced to the user.
    pub fn is_app_surfaceable_to_user() -> Self {
        !Self::install_state_is(InstallState::SuggestedFromMigration)
    }

    /// Only consider web apps that can store pending migration metadata.
    pub fn can_app_install_target_migration_app() -> Self {
        Self::install_state_is(InstallState::InstalledWithOsIntegration) & !Self::is_isolated_app()
    }

    /// Only consider web apps that are valid sources to be migrated to a
    /// different app.
    pub fn is_app_valid_migration_source() -> Self {
        Self::install_state_is(InstallState::InstalledWithOsIntegration)
            & !Self::has_source(WebAppManagementType::Policy)
            & !Self::is_isolated_app()
    }

    /// Only consider web apps that are eligible for manifest updates.
    pub fn is_app_eligible_for_manifest_update() -> Self {
        Self::is_in_registrar() & !Self::is_isolated_app()
    }

    /// Only consider web apps that are eligible for exposing window capture
    /// handle. This includes IWAs and standalone PWAs.
    pub fn is_window_capture_handle_allowed() -> Self {
        !Self::has_source(WebAppManagementType::System)
            & !Self::is_true(SimpleCondition::IsPlaceholder)
            & !Self::is_true(SimpleCondition::IsDiy)
    }

    fn has_source(source: WebAppManagementType) -> Self {
        Self::leaf(LeafFilter::Management(ManagementRequirement {
            requirement: ManagementRequirementType::HasAny,
            sources: [source].into_iter().collect(),
        }))
    }

    fn has_any_source(sources: WebAppManagementTypes) -> Self {
        Self::leaf(LeafFilter::Management(ManagementRequirement {
            requirement: ManagementRequirementType::HasAny,
            sources,
        }))
    }

    /// `HasAllSources`. The registrar (a friend in C++) evaluates the leaf.
    pub fn has_all_sources(sources: WebAppManagementTypes) -> Self {
        Self::leaf(LeafFilter::Management(ManagementRequirement {
            requirement: ManagementRequirementType::HasAll,
            sources,
        }))
    }

    fn install_state_is(state: InstallState) -> Self {
        Self::leaf(LeafFilter::InstallStates([state].into_iter().collect()))
    }

    fn install_state_is_any_of(states: BTreeSet<InstallState>) -> Self {
        Self::leaf(LeafFilter::InstallStates(states))
    }

    fn is_in_registrar() -> Self {
        Self::install_state_is_any_of(
            [
                InstallState::InstalledWithOsIntegration,
                InstallState::InstalledWithoutOsIntegration,
                InstallState::SuggestedFromAnotherDevice,
                InstallState::SuggestedFromMigration,
            ]
            .into_iter()
            .collect(),
        )
    }

    fn is_true(condition: SimpleCondition) -> Self {
        Self::leaf(LeafFilter::Simple(condition))
    }

    fn leaf(leaf: LeafFilter) -> Self {
        Self {
            data: FilterData::Leaf(leaf),
        }
    }

    fn binary(left: Self, right: Self, op: BinaryOpKind) -> Self {
        Self {
            data: FilterData::Binary(BinaryOp {
                left: Box::new(left),
                right: Box::new(right),
                op,
            }),
        }
    }
}

impl BitAnd for WebAppFilter {
    type Output = Self;
    /// `operator&`.
    fn bitand(self, rhs: Self) -> Self {
        Self::binary(self, rhs, BinaryOpKind::And)
    }
}

impl BitOr for WebAppFilter {
    type Output = Self;
    /// `operator|`.
    fn bitor(self, rhs: Self) -> Self {
        Self::binary(self, rhs, BinaryOpKind::Or)
    }
}

impl Not for WebAppFilter {
    type Output = Self;
    /// `operator!`: matches all apps in the registrar, except for those that
    /// match this filter.
    fn not(self) -> Self {
        Self::binary(Self::is_in_registrar(), self, BinaryOpKind::Exclude)
    }
}

/// The tree that the registrar sees, for the tests of this module.
#[cfg(test)]
fn leaf_of(filter: &WebAppFilter) -> Option<&LeafFilter> {
    match &filter.data {
        FilterData::Leaf(leaf) => Some(leaf),
        FilterData::Binary(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binary_of(filter: &WebAppFilter) -> &BinaryOp {
        match filter.data() {
            FilterData::Binary(binary) => binary,
            FilterData::Leaf(_) => panic!("expected a binary filter"),
        }
    }

    #[test]
    fn opens_in_browser_tab_is_the_negation_of_dedicated_window() {
        assert_eq!(
            WebAppFilter::opens_in_browser_tab(),
            !WebAppFilter::opens_in_dedicated_window()
        );
    }

    #[test]
    fn not_excludes_from_the_registrar() {
        let filter = !WebAppFilter::is_crafted_app();
        let binary = binary_of(&filter);
        assert_eq!(binary.op, BinaryOpKind::Exclude);
        assert_eq!(*binary.left, WebAppFilter::is_in_registrar());
        assert_eq!(*binary.right, WebAppFilter::is_crafted_app());
    }

    #[test]
    fn and_or_keep_operand_order() {
        let filter = WebAppFilter::installed_by_user() & WebAppFilter::is_isolated_app();
        let binary = binary_of(&filter);
        assert_eq!(binary.op, BinaryOpKind::And);
        assert_eq!(*binary.left, WebAppFilter::installed_by_user());
        assert_eq!(*binary.right, WebAppFilter::is_isolated_app());

        let filter = WebAppFilter::installed_by_user() | WebAppFilter::is_isolated_app();
        assert_eq!(binary_of(&filter).op, BinaryOpKind::Or);
    }

    #[test]
    fn launchable_from_install_api_is_user_installed_or_dedicated() {
        assert_eq!(
            WebAppFilter::launchable_from_install_api(),
            WebAppFilter::installed_by_user() | WebAppFilter::opens_in_dedicated_window()
        );
    }

    #[test]
    fn install_state_leaves() {
        assert_eq!(
            leaf_of(&WebAppFilter::is_suggested_app()),
            Some(&LeafFilter::InstallStates(
                [InstallState::SuggestedFromAnotherDevice]
                    .into_iter()
                    .collect()
            ))
        );
        assert_eq!(
            leaf_of(&WebAppFilter::installed_in_chrome()),
            Some(&LeafFilter::InstallStates(
                [
                    InstallState::InstalledWithOsIntegration,
                    InstallState::InstalledWithoutOsIntegration
                ]
                .into_iter()
                .collect()
            ))
        );
        assert_eq!(
            WebAppFilter::is_app_surfaceable_to_user(),
            !WebAppFilter::install_state_is(InstallState::SuggestedFromMigration)
        );
    }

    #[test]
    fn management_leaves() {
        assert_eq!(
            leaf_of(&WebAppFilter::installed_by_default_management()),
            Some(&LeafFilter::Management(ManagementRequirement {
                requirement: ManagementRequirementType::HasAny,
                sources: [WebAppManagementType::Default].into_iter().collect(),
            }))
        );
        let filter =
            WebAppFilter::has_all_sources([WebAppManagementType::Sync].into_iter().collect());
        assert_eq!(
            leaf_of(&filter),
            Some(&LeafFilter::Management(ManagementRequirement {
                requirement: ManagementRequirementType::HasAll,
                sources: [WebAppManagementType::Sync].into_iter().collect(),
            }))
        );
    }

    #[test]
    fn isolated_web_app_with_only_user_management_excludes_external_sources() {
        let filter = WebAppFilter::is_isolated_web_app_with_only_user_management();
        let binary = binary_of(&filter);
        assert_eq!(binary.op, BinaryOpKind::And);
        assert_eq!(*binary.left, WebAppFilter::is_isolated_app());
        let excluded = binary_of(&binary.right);
        assert_eq!(excluded.op, BinaryOpKind::Exclude);
        assert_eq!(*excluded.left, WebAppFilter::is_in_registrar());
    }

    #[test]
    #[should_panic]
    fn installed_in_operating_system_for_testing_needs_a_test() {
        let _ = WebAppFilter::installed_in_operating_system_for_testing(false);
    }

    #[test]
    fn installed_in_operating_system_for_testing_in_a_test() {
        assert_eq!(
            WebAppFilter::installed_in_operating_system_for_testing(true),
            WebAppFilter::install_state_is(InstallState::InstalledWithOsIntegration)
        );
    }

    #[test]
    fn install_state_numbers_match_the_proto() {
        assert_eq!(InstallState::SuggestedFromAnotherDevice as i32, 0);
        assert_eq!(InstallState::InstalledWithOsIntegration as i32, 1);
        assert_eq!(InstallState::InstalledWithoutOsIntegration as i32, 2);
        assert_eq!(InstallState::SuggestedFromMigration as i32, 3);
    }
}
