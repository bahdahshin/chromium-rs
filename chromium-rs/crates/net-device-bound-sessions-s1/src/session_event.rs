// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_event.h` and `session_event.cc`.

use chromium_base::token::{SystemRandom, UnguessableToken};
use net_base_s1::schemeful_site::SchemefulSite;

use crate::challenge_result::ChallengeResult;
use crate::deletion_reason::DeletionReason;
use crate::failed_request::FailedRequest;
use crate::refresh_result::RefreshResult;
use crate::session_display::SessionDisplay;
use crate::session_error::{ErrorType, SessionError};

/// `CreationEventDetails`.
#[derive(Clone, Debug, Default)]
pub struct CreationEventDetails {
    pub fetch_error: ErrorType,
    pub new_session_display: Option<SessionDisplay>,
    pub failed_request: Option<FailedRequest>,
}

/// `RefreshEventDetails`.
#[derive(Clone, Debug, Default)]
pub struct RefreshEventDetails {
    pub refresh_result: RefreshResult,
    /// Proactive refresh refers to refreshes triggered before cookie expiry. A
    /// fully proactive refresh means the refresh completed before any requests
    /// had to be deferred.
    pub was_fully_proactive_refresh: bool,
    pub fetch_error: Option<ErrorType>,
    pub new_session_display: Option<SessionDisplay>,
    pub failed_request: Option<FailedRequest>,
}

/// `ChallengeEventDetails`.
#[derive(Clone, Debug, Default)]
pub struct ChallengeEventDetails {
    pub challenge_result: ChallengeResult,
    pub challenge: String,
}

impl ChallengeEventDetails {
    /// `ChallengeEventDetails(challenge_result, challenge)`.
    pub fn new(challenge_result: ChallengeResult, challenge: String) -> Self {
        Self {
            challenge_result,
            challenge,
        }
    }
}

/// `TerminationEventDetails`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerminationEventDetails {
    pub deletion_reason: DeletionReason,
}

impl TerminationEventDetails {
    /// `explicit TerminationEventDetails(DeletionReason)`.
    pub fn new(deletion_reason: DeletionReason) -> Self {
        Self { deletion_reason }
    }
}

/// `SessionEventTypeDetails`: the variant of `std::variant`. The default is
/// the first alternative, as in C++.
#[derive(Clone, Debug)]
pub enum SessionEventTypeDetails {
    Creation(CreationEventDetails),
    Refresh(RefreshEventDetails),
    Termination(TerminationEventDetails),
    Challenge(ChallengeEventDetails),
}

impl Default for SessionEventTypeDetails {
    fn default() -> Self {
        SessionEventTypeDetails::Creation(CreationEventDetails::default())
    }
}

/// `SessionEvent`: an event on a session, for DevTools and tests.
#[derive(Clone, Debug)]
pub struct SessionEvent {
    pub event_id: UnguessableToken,
    pub site: SchemefulSite,
    pub session_id: Option<String>,
    pub succeeded: bool,
    pub event_type_details: SessionEventTypeDetails,
}

impl SessionEvent {
    fn with_site(site: SchemefulSite, session_id: Option<String>, succeeded: bool) -> Self {
        Self {
            event_id: UnguessableToken::create(&SystemRandom),
            site,
            session_id,
            succeeded,
            event_type_details: SessionEventTypeDetails::default(),
        }
    }

    /// `MakeCreationEvent`.
    pub fn make_creation_event(
        site: SchemefulSite,
        session_id: Option<String>,
        succeeded: bool,
        fetch_error: SessionError,
        new_session_display: Option<SessionDisplay>,
    ) -> Self {
        let mut event = Self::with_site(site, session_id, succeeded);
        event.event_type_details = SessionEventTypeDetails::Creation(CreationEventDetails {
            fetch_error: fetch_error.error_type,
            new_session_display,
            failed_request: fetch_error.failed_request,
        });
        event
    }

    /// `MakeRefreshEvent`. The fetch error is only set when there is one.
    pub fn make_refresh_event(
        site: SchemefulSite,
        session_id: &str,
        succeeded: bool,
        refresh_result: RefreshResult,
        fetch_error: Option<SessionError>,
        new_session_display: Option<SessionDisplay>,
        was_fully_proactive_refresh: bool,
    ) -> Self {
        let mut event = Self::with_site(site, Some(session_id.to_owned()), succeeded);
        let mut details = RefreshEventDetails {
            refresh_result,
            was_fully_proactive_refresh,
            fetch_error: None,
            new_session_display,
            failed_request: None,
        };
        if let Some(fetch_error) = fetch_error {
            details.fetch_error = Some(fetch_error.error_type);
            details.failed_request = fetch_error.failed_request;
        }
        event.event_type_details = SessionEventTypeDetails::Refresh(details);
        event
    }

    /// `MakeChallengeEvent`.
    pub fn make_challenge_event(
        site: SchemefulSite,
        session_id: Option<String>,
        succeeded: bool,
        challenge_result: ChallengeResult,
        challenge: &str,
    ) -> Self {
        let mut event = Self::with_site(site, session_id, succeeded);
        event.event_type_details = SessionEventTypeDetails::Challenge(ChallengeEventDetails::new(
            challenge_result,
            challenge.to_owned(),
        ));
        event
    }

    /// `MakeTerminationEvent`.
    pub fn make_termination_event(
        site: SchemefulSite,
        session_id: &str,
        succeeded: bool,
        deletion_reason: DeletionReason,
    ) -> Self {
        let mut event = Self::with_site(site, Some(session_id.to_owned()), succeeded);
        event.event_type_details =
            SessionEventTypeDetails::Termination(TerminationEventDetails::new(deletion_reason));
        event
    }
}

impl Default for SessionEvent {
    /// The C++ default constructor, which also creates a random `event_id`.
    fn default() -> Self {
        Self::with_site(SchemefulSite::default(), None, false)
    }
}
