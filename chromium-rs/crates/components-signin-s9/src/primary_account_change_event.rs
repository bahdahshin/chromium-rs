// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/primary_account_change_event.{h,cc}`.
//!
//! The `operator<<` overloads are [`fmt::Display`] impls. The Android conversion
//! `ConvertToJavaPrimaryAccountChangeEvent` is compiled only for Android and is
//! not ported.

use std::fmt;

use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s2::signin_metrics::{AccessPoint, ProfileSignout};
use components_signin_s5::account_info::CoreAccountInfo;

/// `PrimaryAccountChangeEvent::Type`: what changed for one consent level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Type {
    /// No change.
    None = 0,
    /// Primary account set.
    Set = 1,
    /// Primary account cleared.
    Cleared = 2,
}

/// `PrimaryAccountChangeEvent::State`: the primary account and the consent level.
#[derive(Clone, Debug)]
pub struct State {
    /// The primary account. It is empty when there is none.
    pub primary_account: CoreAccountInfo,
    /// The consent level of the primary account.
    pub consent_level: ConsentLevel,
}

impl Default for State {
    fn default() -> Self {
        State {
            primary_account: CoreAccountInfo::default(),
            consent_level: ConsentLevel::Signin,
        }
    }
}

impl State {
    /// `State(CoreAccountInfo account_info, ConsentLevel consent_level)`.
    pub fn new(account_info: CoreAccountInfo, consent_level: ConsentLevel) -> Self {
        State {
            primary_account: account_info,
            consent_level,
        }
    }
}

impl PartialEq for State {
    /// The defaulted `operator==` of `State`.
    fn eq(&self, other: &Self) -> bool {
        self.primary_account == other.primary_account && self.consent_level == other.consent_level
    }
}

/// `std::variant<signin_metrics::AccessPoint, signin_metrics::ProfileSignout>`:
/// the source of a primary account change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventSource {
    /// The primary account was set from this access point.
    AccessPoint(AccessPoint),
    /// The primary account was cleared for this reason.
    ProfileSignout(ProfileSignout),
}

/// `signin::PrimaryAccountChangeEvent`.
#[derive(Clone, Debug, PartialEq)]
pub struct PrimaryAccountChangeEvent {
    previous_state: State,
    current_state: State,
    event_source: EventSource,
}

impl Default for PrimaryAccountChangeEvent {
    /// The C++ default constructor: default states, and the value-initialized
    /// first alternative of the variant, `AccessPoint` value 0.
    fn default() -> Self {
        PrimaryAccountChangeEvent {
            previous_state: State::default(),
            current_state: State::default(),
            event_source: EventSource::AccessPoint(AccessPoint::StartPage),
        }
    }
}

impl PrimaryAccountChangeEvent {
    /// `PrimaryAccountChangeEvent(State previous_state, State current_state,
    /// variant event_source)`.
    ///
    /// # Panics
    ///
    /// Panics when [`Self::states_and_event_source_are_valid`] is false, as the
    /// C++ `CHECK` does.
    pub fn new(previous_state: State, current_state: State, event_source: EventSource) -> Self {
        assert!(
            Self::states_and_event_source_are_valid(&previous_state, &current_state, event_source),
            "invalid PrimaryAccountChangeEvent"
        );
        PrimaryAccountChangeEvent {
            previous_state,
            current_state,
            event_source,
        }
    }

    /// `PrimaryAccountChangeEvent::GetEventTypeFor`: the change for one consent
    /// level.
    pub fn get_event_type_for(&self, consent_level: ConsentLevel) -> Type {
        if self.previous_state == self.current_state {
            return Type::None;
        }

        // Cannot change the consent level for the empty account.
        debug_assert!(
            self.previous_state.primary_account != self.current_state.primary_account
                || !self.previous_state.primary_account.is_empty()
        );

        match consent_level {
            ConsentLevel::Signin => {
                if self.previous_state.primary_account != self.current_state.primary_account {
                    if self.current_state.primary_account.is_empty() {
                        Type::Cleared
                    } else {
                        Type::Set
                    }
                } else {
                    Type::None
                }
            }
            ConsentLevel::Sync => {
                // This branch is to be removed together with ConsentLevel::kSync.
                // See the ConsentLevel::kSync documentation for details.
                if self.previous_state.consent_level != self.current_state.consent_level {
                    if self.current_state.consent_level == ConsentLevel::Sync {
                        Type::Set
                    } else {
                        Type::Cleared
                    }
                } else {
                    Type::None
                }
            }
        }
    }

    /// `GetCurrentState`.
    pub fn get_current_state(&self) -> &State {
        &self.current_state
    }

    /// `GetPreviousState`.
    pub fn get_previous_state(&self) -> &State {
        &self.previous_state
    }

    /// `GetSetPrimaryAccountAccessPoint`: the access point when the source is
    /// an access point.
    pub fn get_set_primary_account_access_point(&self) -> Option<AccessPoint> {
        match self.event_source {
            EventSource::AccessPoint(access_point) => Some(access_point),
            EventSource::ProfileSignout(_) => None,
        }
    }

    /// `GetClearPrimaryAccountSource`: the sign-out reason when the source is a
    /// profile sign-out.
    pub fn get_clear_primary_account_source(&self) -> Option<ProfileSignout> {
        match self.event_source {
            EventSource::ProfileSignout(signout) => Some(signout),
            EventSource::AccessPoint(_) => None,
        }
    }

    /// `StatesAndEventSourceAreValid`: checks the two states and the source.
    pub fn states_and_event_source_are_valid(
        previous_state: &State,
        current_state: &State,
        event_source: EventSource,
    ) -> bool {
        // The states cannot have an empty primary account and the consent level
        // kSync.
        if previous_state.primary_account.is_empty()
            && previous_state.consent_level == ConsentLevel::Sync
        {
            return false;
        }
        if current_state.primary_account.is_empty()
            && current_state.consent_level == ConsentLevel::Sync
        {
            return false;
        }

        let is_access_point = matches!(event_source, EventSource::AccessPoint(_));
        let is_profile_signout = matches!(event_source, EventSource::ProfileSignout(_));

        // If the previous state's primary account is empty and the current
        // state's is not, the event source should be an access point.
        if previous_state.primary_account.is_empty()
            && !current_state.primary_account.is_empty()
            && !is_access_point
        {
            return false;
        }

        // If the previous state's primary account is not empty and the current
        // state's is empty, the event source should be a profile sign out.
        if !previous_state.primary_account.is_empty()
            && current_state.primary_account.is_empty()
            && !is_profile_signout
        {
            return false;
        }

        // If the previous state's consent level is kSignin and the current
        // state's is kSync, the event source should be an access point.
        if previous_state.consent_level == ConsentLevel::Signin
            && current_state.consent_level == ConsentLevel::Sync
            && !is_access_point
        {
            return false;
        }

        // If the previous state's consent level is kSync and the current
        // state's is kSignin, the event source should be a profile sign out.
        if previous_state.consent_level == ConsentLevel::Sync
            && current_state.consent_level == ConsentLevel::Signin
            && !is_profile_signout
        {
            return false;
        }

        // Cannot change the primary account without clearing it first.
        if !previous_state.primary_account.is_empty()
            && !current_state.primary_account.is_empty()
            && previous_state.primary_account != current_state.primary_account
        {
            return false;
        }

        true
    }
}

impl fmt::Display for State {
    /// `operator<<(std::ostream&, const State&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let consent = if self.primary_account.is_empty() {
            ""
        } else if self.consent_level == ConsentLevel::Signin {
            " Signin"
        } else {
            " Sync"
        };
        write!(
            f,
            "{{ primary_account: {}, consent_level:{} }}",
            self.primary_account.account_id.as_str(),
            consent
        )
    }
}

impl fmt::Display for PrimaryAccountChangeEvent {
    /// `operator<<(std::ostream&, const PrimaryAccountChangeEvent&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{ previous_state: {}, current_state: {} }}",
            self.previous_state, self.current_state
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    fn core_account_info_from(gaia_id: &str) -> CoreAccountInfo {
        let gaia = GaiaId::new(gaia_id.to_string());
        CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(&gaia),
            gaia,
            email: format!("{gaia_id}@gmail.com"),
            is_under_advanced_protection: false,
        }
    }

    struct Fixture {
        empty_sync: State,
        empty_signin: State,
        account1_signin: State,
        account2_signin: State,
        account1_sync: State,
        account2_sync: State,
        access_point: EventSource,
        profile_signout: EventSource,
    }

    fn fixture() -> Fixture {
        let account_info1 = core_account_info_from("account1");
        let account_info2 = core_account_info_from("account2");
        Fixture {
            empty_sync: State::new(CoreAccountInfo::default(), ConsentLevel::Sync),
            empty_signin: State::new(CoreAccountInfo::default(), ConsentLevel::Signin),
            account1_signin: State::new(account_info1.clone(), ConsentLevel::Signin),
            account2_signin: State::new(account_info2.clone(), ConsentLevel::Signin),
            account1_sync: State::new(account_info1, ConsentLevel::Sync),
            account2_sync: State::new(account_info2, ConsentLevel::Sync),
            access_point: EventSource::AccessPoint(AccessPoint::StartPage),
            profile_signout: EventSource::ProfileSignout(ProfileSignout::TEST),
        }
    }

    #[test]
    fn no_state_change() {
        let f = fixture();
        let event = PrimaryAccountChangeEvent::new(
            f.empty_signin.clone(),
            f.empty_signin.clone(),
            f.access_point,
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Signin), Type::None);
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::None);

        let event = PrimaryAccountChangeEvent::new(
            f.account1_signin.clone(),
            f.account1_signin.clone(),
            f.access_point,
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Signin), Type::None);
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::None);

        let event = PrimaryAccountChangeEvent::new(
            f.account1_sync.clone(),
            f.account1_sync.clone(),
            f.access_point,
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Signin), Type::None);
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::None);
    }

    #[test]
    fn consent_level_change_from_not_required_to_not_required() {
        let f = fixture();
        let event = PrimaryAccountChangeEvent::new(
            f.empty_signin.clone(),
            f.account1_signin.clone(),
            f.access_point,
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Signin), Type::Set);
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::None);

        let event = PrimaryAccountChangeEvent::new(
            f.account1_signin.clone(),
            f.empty_signin.clone(),
            f.profile_signout,
        );
        assert_eq!(
            event.get_event_type_for(ConsentLevel::Signin),
            Type::Cleared
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::None);
    }

    #[test]
    fn consent_level_change_from_not_required_to_sync() {
        let f = fixture();
        let event = PrimaryAccountChangeEvent::new(
            f.empty_signin.clone(),
            f.account1_sync.clone(),
            f.access_point,
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Signin), Type::Set);
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::Set);

        let event = PrimaryAccountChangeEvent::new(
            f.account1_signin.clone(),
            f.account1_sync.clone(),
            f.access_point,
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Signin), Type::None);
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::Set);
    }

    #[test]
    fn consent_level_change_from_sync_to_not_required() {
        let f = fixture();
        let event = PrimaryAccountChangeEvent::new(
            f.account1_sync.clone(),
            f.account1_signin.clone(),
            f.profile_signout,
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Signin), Type::None);
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::Cleared);

        let event = PrimaryAccountChangeEvent::new(
            f.account1_sync.clone(),
            f.empty_signin.clone(),
            f.profile_signout,
        );
        assert_eq!(
            event.get_event_type_for(ConsentLevel::Signin),
            Type::Cleared
        );
        assert_eq!(event.get_event_type_for(ConsentLevel::Sync), Type::Cleared);
    }

    #[test]
    fn states_and_event_source_are_valid() {
        let f = fixture();
        let valid = PrimaryAccountChangeEvent::states_and_event_source_are_valid;

        // The states cannot have an empty primary account and the consent level kSync.
        assert!(!valid(&f.empty_sync, &f.account1_signin, f.access_point));
        assert!(!valid(&f.account1_signin, &f.empty_sync, f.profile_signout));
        assert!(!valid(&f.empty_sync, &f.account1_sync, f.access_point));
        assert!(!valid(&f.account1_sync, &f.empty_sync, f.profile_signout));

        // Empty -> non-empty needs an access point.
        assert!(valid(&f.empty_signin, &f.account1_signin, f.access_point));
        assert!(!valid(
            &f.empty_signin,
            &f.account1_signin,
            f.profile_signout
        ));

        // Non-empty -> empty needs a profile sign out.
        assert!(valid(
            &f.account1_signin,
            &f.empty_signin,
            f.profile_signout
        ));
        assert!(!valid(&f.account1_signin, &f.empty_signin, f.access_point));

        // kSignin -> kSync needs an access point.
        assert!(valid(&f.account1_signin, &f.account1_sync, f.access_point));
        assert!(!valid(
            &f.account1_signin,
            &f.account1_sync,
            f.profile_signout
        ));

        // kSync -> kSignin needs a profile sign out.
        assert!(valid(
            &f.account1_sync,
            &f.account1_signin,
            f.profile_signout
        ));
        assert!(!valid(&f.account1_sync, &f.account1_signin, f.access_point));

        // Switching directly between accounts without clearing is not allowed.
        assert!(!valid(&f.account1_sync, &f.account2_sync, f.access_point));
        assert!(!valid(
            &f.account1_sync,
            &f.account2_sync,
            f.profile_signout
        ));
        assert!(!valid(
            &f.account1_signin,
            &f.account2_signin,
            f.access_point
        ));
        assert!(!valid(
            &f.account1_signin,
            &f.account2_signin,
            f.profile_signout
        ));
        assert!(!valid(&f.account1_signin, &f.account2_sync, f.access_point));
        assert!(!valid(
            &f.account1_sync,
            &f.account2_signin,
            f.profile_signout
        ));

        // The same account_id with differing CoreAccountInfo fields is rejected.
        let mut updated_email = f.account1_signin.primary_account.clone();
        updated_email.email = "account1-renamed@gmail.com".to_string();
        let updated_email_signin = State::new(updated_email, ConsentLevel::Signin);
        assert!(!valid(
            &f.account1_signin,
            &updated_email_signin,
            f.access_point
        ));
        assert!(!valid(
            &f.account1_signin,
            &updated_email_signin,
            f.profile_signout
        ));

        let mut updated_app = f.account1_signin.primary_account.clone();
        updated_app.is_under_advanced_protection = true;
        let updated_app_sync = State::new(updated_app, ConsentLevel::Sync);
        assert!(!valid(
            &f.account1_signin,
            &updated_app_sync,
            f.access_point
        ));
    }

    #[test]
    fn to_string_supported() {
        let f = fixture();
        let event = PrimaryAccountChangeEvent::new(
            f.empty_signin.clone(),
            f.account1_signin.clone(),
            f.access_point,
        );
        assert_eq!(
            event.to_string(),
            "{ previous_state: { primary_account: , consent_level: }, \
             current_state: { primary_account: account1, consent_level: Signin } }"
        );
    }

    #[test]
    #[should_panic]
    fn new_panics_on_invalid_states() {
        let f = fixture();
        let _ = PrimaryAccountChangeEvent::new(
            f.account1_signin.clone(),
            f.account2_signin.clone(),
            f.access_point,
        );
    }
}
