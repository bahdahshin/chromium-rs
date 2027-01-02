// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `family_link_user_capabilities.rs`, ported from
//! `family_link_user_capabilities_unittest.cc`. The C++ test uses the
//! `IdentityTestEnvironment`, which is not ported. These tests use a fake
//! identity manager, and forward its events to the observer themselves.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_signin_s1::account_capabilities_constants::{
    CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME, IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::tribool::Tribool;
use components_signin_s10::account_capabilities::AccountCapabilities;
use components_signin_s2::signin_metrics::{AccessPoint, ProfileSignout};
use components_signin_s5::account_info::{AccountInfo, AccountInfoBuilder, CoreAccountInfo};
use components_signin_s9::primary_account_change_event::{
    EventSource, PrimaryAccountChangeEvent, State,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::family_link_user_capabilities::{
    is_primary_account_subject_to_parental_controls, CapabilityUpdateState,
    FamilyLinkCapabilityListener, FamilyLinkUserCapabilitiesObserver, IdentityManagerForFamilyLink,
};

const EMAIL: &str = "name@gmail.com";

/// A listener that records every change it is told about.
#[derive(Default)]
struct RecordingListener {
    subject_to_parental_controls: RefCell<Vec<CapabilityUpdateState>>,
    can_fetch_family_member_info: RefCell<Vec<CapabilityUpdateState>>,
}

impl FamilyLinkCapabilityListener for RecordingListener {
    fn on_is_subject_to_parental_controls_capability_changed(
        &self,
        capability_update_state: CapabilityUpdateState,
    ) {
        self.subject_to_parental_controls
            .borrow_mut()
            .push(capability_update_state);
    }

    fn on_can_fetch_family_member_info_capability_changed(
        &self,
        capability_update_state: CapabilityUpdateState,
    ) {
        self.can_fetch_family_member_info
            .borrow_mut()
            .push(capability_update_state);
    }
}

/// A fake identity manager with one primary account.
#[derive(Default)]
struct FakeIdentityManager {
    primary: RefCell<Option<CoreAccountInfo>>,
    accounts: RefCell<Vec<AccountInfo<AccountCapabilities>>>,
}

impl FakeIdentityManager {
    /// `MakePrimaryAccountAvailable`: the account has no capabilities known yet.
    fn make_primary_account_available(&self, email: &str) -> AccountInfo<AccountCapabilities> {
        let gaia = GaiaId::new(format!("gaia-{email}"));
        let account = AccountInfoBuilder::<AccountCapabilities>::new(&gaia, email)
            .set_account_id(&CoreAccountId::from_email(email))
            .build(&FeatureList::default());
        *self.primary.borrow_mut() = Some(account.get_core_account_info().clone());
        self.accounts.borrow_mut().push(account.clone());
        account
    }

    /// `UpdateAccountInfoForAccount`: stores the account with its capabilities.
    fn update_account_info(&self, account: &AccountInfo<AccountCapabilities>) {
        let mut accounts = self.accounts.borrow_mut();
        accounts.retain(|stored| stored.get_account_id() != account.get_account_id());
        accounts.push(account.clone());
    }

    /// `ClearPrimaryAccount`: returns the account that was the primary one.
    fn clear_primary_account(&self) -> CoreAccountInfo {
        self.primary.borrow_mut().take().unwrap_or_default()
    }
}

impl IdentityManagerForFamilyLink for FakeIdentityManager {
    fn get_primary_account_info(&self, _consent_level: ConsentLevel) -> CoreAccountInfo {
        self.primary.borrow().clone().unwrap_or_default()
    }

    fn get_primary_account_id(&self, _consent_level: ConsentLevel) -> CoreAccountId {
        self.primary
            .borrow()
            .as_ref()
            .map(|account| account.account_id.clone())
            .unwrap_or_default()
    }

    fn find_extended_account_info(
        &self,
        core_account_info: &CoreAccountInfo,
    ) -> AccountInfo<AccountCapabilities> {
        self.accounts
            .borrow()
            .iter()
            .find(|account| account.get_account_id() == &core_account_info.account_id)
            .cloned()
            .unwrap_or_else(|| {
                AccountInfoBuilder::<AccountCapabilities>::new(&GaiaId::new("unknown".into()), "x")
                    .build(&FeatureList::default())
            })
    }
}

/// `AccountCapabilitiesTestMutator`: returns the account with the given fetched
/// capability values.
fn with_capabilities(
    account: &AccountInfo<AccountCapabilities>,
    values: &[(&str, bool)],
) -> AccountInfo<AccountCapabilities> {
    let capabilities: BTreeMap<String, bool> = values
        .iter()
        .map(|(name, value)| (name.to_string(), *value))
        .collect();
    AccountInfoBuilder::from_account_info(account)
        .set_account_capabilities(&AccountCapabilities::from(capabilities))
        .build(&FeatureList::default())
}

/// A `PrimaryAccountChangeEvent` that sets the primary account.
fn set_event(account: &CoreAccountInfo) -> PrimaryAccountChangeEvent {
    PrimaryAccountChangeEvent::new(
        State::new(CoreAccountInfo::default(), ConsentLevel::Signin),
        State::new(account.clone(), ConsentLevel::Signin),
        EventSource::AccessPoint(AccessPoint::Settings),
    )
}

/// A `PrimaryAccountChangeEvent` that clears the primary account.
fn cleared_event(previous: &CoreAccountInfo) -> PrimaryAccountChangeEvent {
    PrimaryAccountChangeEvent::new(
        State::new(previous.clone(), ConsentLevel::Signin),
        State::new(CoreAccountInfo::default(), ConsentLevel::Signin),
        EventSource::ProfileSignout(ProfileSignout::UserClickedSignoutSettings),
    )
}

/// The fixture: the fake identity manager, a listener and an observer on them.
struct Fixture {
    identity_manager: Rc<FakeIdentityManager>,
    listener: Rc<RecordingListener>,
    observer: FamilyLinkUserCapabilitiesObserver,
}

impl Fixture {
    fn new() -> Self {
        let identity_manager = Rc::new(FakeIdentityManager::default());
        let listener = Rc::new(RecordingListener::default());
        let manager: Rc<dyn IdentityManagerForFamilyLink> = identity_manager.clone();
        let observer = FamilyLinkUserCapabilitiesObserver::new(manager, listener.clone());
        Self {
            identity_manager,
            listener,
            observer,
        }
    }

    fn is_subject_to_parental_controls(&self) -> Tribool {
        is_primary_account_subject_to_parental_controls(&*self.identity_manager)
    }

    fn assert_nothing_notified(&self) {
        assert!(self
            .listener
            .subject_to_parental_controls
            .borrow()
            .is_empty());
        assert!(self
            .listener
            .can_fetch_family_member_info
            .borrow()
            .is_empty());
    }
}

#[test]
fn signed_out_user_not_subject_to_parental_controls() {
    // Expect no change to account capabilities state.
    let fixture = Fixture::new();
    assert_eq!(fixture.is_subject_to_parental_controls(), Tribool::False);
    fixture.assert_nothing_notified();
}

#[test]
fn signed_in_adult_not_subject_to_parental_controls() {
    // Expect account capabilities to notify of parental controls change.
    let fixture = Fixture::new();
    let account = fixture
        .identity_manager
        .make_primary_account_available(EMAIL);
    fixture
        .observer
        .on_primary_account_changed(&set_event(account.get_core_account_info()));
    fixture.assert_nothing_notified();

    let account = with_capabilities(
        &account,
        &[(IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME, false)],
    );
    fixture.identity_manager.update_account_info(&account);
    fixture.observer.on_extended_account_info_updated(&account);

    assert_eq!(
        *fixture.listener.subject_to_parental_controls.borrow(),
        vec![CapabilityUpdateState::SetToFalse]
    );
    assert!(fixture
        .listener
        .can_fetch_family_member_info
        .borrow()
        .is_empty());
    assert_eq!(fixture.is_subject_to_parental_controls(), Tribool::False);
}

#[test]
fn signed_in_child_subject_to_parental_controls() {
    // Expect account capabilities to notify of parental controls change.
    let fixture = Fixture::new();
    let account = fixture
        .identity_manager
        .make_primary_account_available(EMAIL);
    fixture
        .observer
        .on_primary_account_changed(&set_event(account.get_core_account_info()));

    let account = with_capabilities(
        &account,
        &[(IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME, true)],
    );
    fixture.identity_manager.update_account_info(&account);
    fixture.observer.on_extended_account_info_updated(&account);

    assert_eq!(
        *fixture.listener.subject_to_parental_controls.borrow(),
        vec![CapabilityUpdateState::SetToTrue]
    );
    assert_eq!(fixture.is_subject_to_parental_controls(), Tribool::True);
}

#[test]
fn signed_in_unknown_capabilities() {
    // Expect no change to account capabilities state.
    let fixture = Fixture::new();
    let account = fixture
        .identity_manager
        .make_primary_account_available(EMAIL);
    fixture
        .observer
        .on_primary_account_changed(&set_event(account.get_core_account_info()));
    fixture.assert_nothing_notified();
    assert_eq!(fixture.is_subject_to_parental_controls(), Tribool::Unknown);
}

#[test]
fn signed_in_can_fetch_family_member_info() {
    // Expect account capabilities to notify of can fetch family member info
    // change.
    let fixture = Fixture::new();
    let account = fixture
        .identity_manager
        .make_primary_account_available(EMAIL);
    let account = with_capabilities(
        &account,
        &[(CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME, false)],
    );
    fixture.identity_manager.update_account_info(&account);
    fixture.observer.on_extended_account_info_updated(&account);

    assert_eq!(
        *fixture.listener.can_fetch_family_member_info.borrow(),
        vec![CapabilityUpdateState::SetToFalse]
    );
    assert!(fixture
        .listener
        .subject_to_parental_controls
        .borrow()
        .is_empty());
}

/// Not compiled on ChromeOS in C++. This port targets Linux.
#[test]
fn sign_out_triggers_capabilities_update() {
    let fixture = Fixture::new();
    let account = fixture
        .identity_manager
        .make_primary_account_available(EMAIL);
    // Expect detached account capabilities update.
    let previous = fixture.identity_manager.clear_primary_account();
    assert_eq!(previous, *account.get_core_account_info());
    fixture
        .observer
        .on_primary_account_changed(&cleared_event(&previous));

    assert_eq!(
        *fixture.listener.subject_to_parental_controls.borrow(),
        vec![CapabilityUpdateState::Detached]
    );
    assert_eq!(
        *fixture.listener.can_fetch_family_member_info.borrow(),
        vec![CapabilityUpdateState::Detached]
    );
}
