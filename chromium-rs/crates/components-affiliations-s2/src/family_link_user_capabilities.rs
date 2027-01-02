// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/family_link_user_capabilities.{h,cc}`.
//!
//! The C++ observer registers itself with the `IdentityManager`. Here the
//! identity manager is a trait with the calls that the observer makes, and the
//! owner forwards the three identity manager events to the observer's methods
//! `on_primary_account_changed`, `on_extended_account_info_updated` and
//! `on_identity_manager_shutdown`. The two virtual methods of the C++ class are
//! the trait [`FamilyLinkCapabilityListener`].

use std::rc::Rc;

use components_signin_s1::account_capabilities_constants::{
    CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME, IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::tribool::Tribool;
use components_signin_s10::account_capabilities::AccountCapabilities;
use components_signin_s5::account_info::{AccountInfo, CoreAccountInfo};
use components_signin_s9::primary_account_change_event::{
    PrimaryAccountChangeEvent, Type as PrimaryAccountChangeEventType,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// `CapabilityUpdateState`: how a capability changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapabilityUpdateState {
    /// The capability is now true.
    SetToTrue,
    /// The capability is now false.
    SetToFalse,
    /// The capability is no longer known, as the primary account was cleared.
    Detached,
}

/// The calls of `signin::IdentityManager` that the observer and
/// [`is_primary_account_subject_to_parental_controls`] make.
pub trait IdentityManagerForFamilyLink {
    /// `GetPrimaryAccountInfo(consent_level)`.
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo;
    /// `GetPrimaryAccountId(consent_level)`.
    fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId;
    /// `FindExtendedAccountInfo(core_account_info)`.
    fn find_extended_account_info(
        &self,
        core_account_info: &CoreAccountInfo,
    ) -> AccountInfo<AccountCapabilities>;
}

/// The two virtual methods of `FamilyLinkUserCapabilitiesObserver`, which the
/// subclasses implement.
pub trait FamilyLinkCapabilityListener {
    /// `OnIsSubjectToParentalControlsCapabilityChanged`.
    fn on_is_subject_to_parental_controls_capability_changed(
        &self,
        capability_update_state: CapabilityUpdateState,
    );
    /// `OnCanFetchFamilyMemberInfoCapabilityChanged`.
    fn on_can_fetch_family_member_info_capability_changed(
        &self,
        capability_update_state: CapabilityUpdateState,
    );
}

/// `GetFamilyLinkUserCapabilityNames()`: the capabilities that this observer
/// monitors.
pub fn get_family_link_user_capability_names() -> &'static [&'static str] {
    &[
        IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME,
        CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
    ]
}

/// `IsPrimaryAccountSubjectToParentalControls`.
pub fn is_primary_account_subject_to_parental_controls(
    identity_manager: &dyn IdentityManagerForFamilyLink,
) -> Tribool {
    let core_account_info = identity_manager.get_primary_account_info(ConsentLevel::Signin);
    if core_account_info.is_empty() {
        // Signed-out users are not subject to parental controls.
        return Tribool::False;
    }
    let account_info = identity_manager.find_extended_account_info(&core_account_info);
    account_info
        .get_account_capabilities()
        .is_subject_to_parental_controls()
}

/// `FamilyLinkUserCapabilitiesObserver`: reports the changes of the family link
/// capabilities of the primary account to a listener.
pub struct FamilyLinkUserCapabilitiesObserver {
    /// `identity_manager_`. Cleared when the identity manager shuts down.
    identity_manager: Option<Rc<dyn IdentityManagerForFamilyLink>>,
    listener: Rc<dyn FamilyLinkCapabilityListener>,
}

impl FamilyLinkUserCapabilitiesObserver {
    /// `FamilyLinkUserCapabilitiesObserver(identity_manager)`.
    pub fn new(
        identity_manager: Rc<dyn IdentityManagerForFamilyLink>,
        listener: Rc<dyn FamilyLinkCapabilityListener>,
    ) -> Self {
        Self {
            identity_manager: Some(identity_manager),
            listener,
        }
    }

    /// `OnPrimaryAccountChanged`: a sign-out reports every capability as
    /// detached. A sign-in reports the capabilities of the new account.
    pub fn on_primary_account_changed(&self, event_details: &PrimaryAccountChangeEvent) {
        match event_details.get_event_type_for(ConsentLevel::Signin) {
            PrimaryAccountChangeEventType::Set => {
                let Some(identity_manager) = &self.identity_manager else {
                    return;
                };
                let primary_account_info = identity_manager
                    .find_extended_account_info(&event_details.get_current_state().primary_account);
                self.on_extended_account_info_updated(&primary_account_info);
            }
            PrimaryAccountChangeEventType::Cleared => {
                // Update and notify previously known capabilities.
                for name in get_family_link_user_capability_names() {
                    self.notify_capability_change(name, CapabilityUpdateState::Detached);
                }
            }
            PrimaryAccountChangeEventType::None => {}
        }
    }

    /// `OnExtendedAccountInfoUpdated`: reports the known family link
    /// capabilities of the primary account. Unknown values are not reported.
    pub fn on_extended_account_info_updated(&self, info: &AccountInfo<AccountCapabilities>) {
        let Some(identity_manager) = &self.identity_manager else {
            return;
        };
        // Only observe updates to capabilities of the primary account.
        if *info.get_account_id() != identity_manager.get_primary_account_id(ConsentLevel::Signin) {
            return;
        }
        for name in get_family_link_user_capability_names() {
            let new_capability_value = info.get_account_capabilities().get_capability_by_name(name);
            // Do not override known capability values with kUnknown.
            if new_capability_value == Tribool::Unknown {
                continue;
            }
            let capability_update_state = if new_capability_value == Tribool::True {
                CapabilityUpdateState::SetToTrue
            } else {
                CapabilityUpdateState::SetToFalse
            };
            self.notify_capability_change(name, capability_update_state);
        }
    }

    /// `OnIdentityManagerShutdown`: stops using the identity manager.
    pub fn on_identity_manager_shutdown(&mut self) {
        self.identity_manager = None;
    }

    /// `NotifyCapabilityChange`: calls the listener method of the capability.
    fn notify_capability_change(&self, name: &str, capability_update_state: CapabilityUpdateState) {
        if name == IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME {
            self.listener
                .on_is_subject_to_parental_controls_capability_changed(capability_update_state);
        } else if name == CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME {
            self.listener
                .on_can_fetch_family_member_info_capability_changed(capability_update_state);
        }
    }
}
