// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/primary_account_change_event.{h,cc}`.
//!
//! The class has no crate of its own, and the identity manager observers get it
//! through [`crate::identity_manager::PrimaryAccountChangeEvent`]. The `operator<<`
//! overloads and the Android conversion are not ported: the first is a debug
//! print of the states, and the second is compiled only for Android.

use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s2::signin_metrics::{AccessPoint, ProfileSignout};
use components_signin_s5::account_info::CoreAccountInfo;

/// `PrimaryAccountChangeEvent::Type`: what changed for one consent level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// Nothing changed.
    None,
    /// The primary account was set.
    Set,
    /// The primary account was cleared.
    Cleared,
}

/// `PrimaryAccountChangeEvent::State`: the primary account and the consent level.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// The primary account, which is empty when there is none.
    pub primary_account: CoreAccountInfo,
    /// The consent level of the primary account.
    pub consent_level: ConsentLevel,
}

impl Default for State {
    /// `State()`: an empty account, with the first consent level, `kSignin`.
    fn default() -> Self {
        State {
            primary_account: CoreAccountInfo::default(),
            consent_level: ConsentLevel::Signin,
        }
    }
}

impl State {
    /// `State(CoreAccountInfo account_info, ConsentLevel consent_level)`.
    pub fn new(primary_account: CoreAccountInfo, consent_level: ConsentLevel) -> State {
        State {
            primary_account,
            consent_level,
        }
    }
}

/// `std::variant<signin_metrics::AccessPoint, signin_metrics::ProfileSignout>`:
/// what caused the event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventSource {
    /// The primary account was set from this access point.
    AccessPoint(AccessPoint),
    /// The primary account was cleared for this reason.
    ProfileSignout(ProfileSignout),
}

/// `PrimaryAccountChangeEvent`: the states before and after a change of the
/// primary account, and what caused it.
#[derive(Clone, Debug, PartialEq)]
pub struct PrimaryAccountChangeEvent {
    previous_state: State,
    current_state: State,
    event_source: EventSource,
}

impl Default for PrimaryAccountChangeEvent {
    /// `PrimaryAccountChangeEvent()`: both states are empty, and the source is
    /// the first alternative of the variant, a default access point.
    fn default() -> Self {
        Self {
            previous_state: State::default(),
            current_state: State::default(),
            event_source: EventSource::AccessPoint(AccessPoint::StartPage),
        }
    }
}

impl PrimaryAccountChangeEvent {
    /// `PrimaryAccountChangeEvent(previous_state, current_state, event_source)`.
    ///
    /// # Panics
    ///
    /// Panics when the states and the source do not fit together, as the C++
    /// `CHECK` does.
    pub fn new(previous_state: State, current_state: State, event_source: EventSource) -> Self {
        assert!(
            Self::states_and_event_source_are_valid(&previous_state, &current_state, event_source),
            "the states and the event source of a primary account change do not match"
        );
        Self {
            previous_state,
            current_state,
            event_source,
        }
    }

    /// `GetEventTypeFor`: what changed for `consent_level`.
    pub fn get_event_type_for(&self, consent_level: ConsentLevel) -> Type {
        if self.previous_state == self.current_state {
            return Type::None;
        }
        // The consent level of the empty account cannot change.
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
                // `ConsentLevel::kSync` is deprecated, and so is this branch.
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

    /// `GetSetPrimaryAccountAccessPoint`: the access point, if the event
    /// comes from setting the primary account.
    pub fn get_set_primary_account_access_point(&self) -> Option<AccessPoint> {
        match self.event_source {
            EventSource::AccessPoint(access_point) => Some(access_point),
            EventSource::ProfileSignout(_) => None,
        }
    }

    /// `GetClearPrimaryAccountSource`: the reason, if the event comes from
    /// clearing the primary account.
    pub fn get_clear_primary_account_source(&self) -> Option<ProfileSignout> {
        match self.event_source {
            EventSource::ProfileSignout(source) => Some(source),
            EventSource::AccessPoint(_) => None,
        }
    }

    /// `StatesAndEventSourceAreValid`.
    pub fn states_and_event_source_are_valid(
        previous_state: &State,
        current_state: &State,
        event_source: EventSource,
    ) -> bool {
        let is_access_point = matches!(event_source, EventSource::AccessPoint(_));
        let is_profile_signout = matches!(event_source, EventSource::ProfileSignout(_));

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
        // If the previous primary account is empty and the current one is not,
        // the event source is an access point.
        if previous_state.primary_account.is_empty()
            && !current_state.primary_account.is_empty()
            && !is_access_point
        {
            return false;
        }
        // If the previous primary account is not empty and the current one is,
        // the event source is a profile sign out.
        if !previous_state.primary_account.is_empty()
            && current_state.primary_account.is_empty()
            && !is_profile_signout
        {
            return false;
        }
        // From kSignin to kSync, the event source is an access point.
        if previous_state.consent_level == ConsentLevel::Signin
            && current_state.consent_level == ConsentLevel::Sync
            && !is_access_point
        {
            return false;
        }
        // From kSync to kSignin, the event source is a profile sign out.
        if previous_state.consent_level == ConsentLevel::Sync
            && current_state.consent_level == ConsentLevel::Signin
            && !is_profile_signout
        {
            return false;
        }
        // The primary account cannot change without being cleared first.
        if !previous_state.primary_account.is_empty()
            && !current_state.primary_account.is_empty()
            && previous_state.primary_account != current_state.primary_account
        {
            return false;
        }
        true
    }
}
