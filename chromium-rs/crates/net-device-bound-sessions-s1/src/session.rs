// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the accessors in `net/device_bound_sessions/session.h`.
//!
//! The class is defined here with its fields. Its methods are defined in
//! `session.cc`, which is not in this crate, so only the accessors and setters
//! are here, together with `from_fields`, which stands in for the private
//! constructor.

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::{
    UnexportableAttestationKeyId, UnexportableSigningKeyId,
};
use components_prefs_s1::service_error::{ServiceError, ServiceErrorOr};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::cookie_craving::CookieCraving;
use crate::session_inclusion_rules::SessionInclusionRules;
use crate::session_key::Id;

/// `Session::KeyIdOrError`.
pub type KeyIdOrError = ServiceErrorOr<UnexportableSigningKeyId>;

/// `Session::MaybeAttestationKeyIdOrError`.
pub type MaybeAttestationKeyIdOrError = ServiceErrorOr<Option<UnexportableAttestationKeyId>>;

/// `net::device_bound_sessions::Session`: a DBSC session.
#[derive(Debug)]
pub struct Session {
    /// The unique server-issued identifier of the session.
    id: Id,
    /// The URL to use for refresh requests made on behalf of this session.
    refresh_url: GURL,
    /// Which requests are potentially subject to deferral on behalf of this
    /// session.
    inclusion_rules: SessionInclusionRules,
    /// The credentials that this session requires.
    cookie_cravings: Vec<CookieCraving>,
    /// Whether this session defers requests when cookies are not present.
    should_defer_when_expired: bool,
    creation_date: Time,
    expiry_date: Time,
    /// The unexportable session binding key. It may not be available for some
    /// time after a restart. It starts as `KeyNotReady`.
    key_id_or_error: KeyIdOrError,
    /// The unexportable attestation key. It is only set for sessions where
    /// attestation is required.
    maybe_attestation_key_id_or_error: MaybeAttestationKeyIdOrError,
    /// A precached challenge, if any. It is not persisted.
    cached_challenge: Option<String>,
    /// Host patterns for initiators that may trigger a refresh.
    allowed_refresh_initiators: Vec<String>,
    /// Used for histogram logging of the value of proactive refresh.
    last_proactive_refresh_opportunity: Option<Time>,
    last_proactive_refresh_opportunity_minimum_cookie_lifetime: Option<TimeDelta>,
    attempted_proactive_refresh_since_last_success: bool,
}

impl Session {
    /// Makes a session from its fields. The C++ private constructors, which
    /// set the defaults and check the inputs, are in `session.cc`, which is not in
    /// this crate. `should_defer_when_expired` defaults to true in C++.
    #[allow(clippy::too_many_arguments)]
    pub fn from_fields(
        id: Id,
        refresh_url: GURL,
        inclusion_rules: SessionInclusionRules,
        cookie_cravings: Vec<CookieCraving>,
        should_defer_when_expired: bool,
        creation_date: Time,
        expiry_date: Time,
        allowed_refresh_initiators: Vec<String>,
    ) -> Self {
        Self {
            id,
            refresh_url,
            inclusion_rules,
            cookie_cravings,
            should_defer_when_expired,
            creation_date,
            expiry_date,
            key_id_or_error: Err(ServiceError::kKeyNotReady),
            maybe_attestation_key_id_or_error: Err(ServiceError::kKeyNotReady),
            cached_challenge: None,
            allowed_refresh_initiators,
            last_proactive_refresh_opportunity: None,
            last_proactive_refresh_opportunity_minimum_cookie_lifetime: None,
            attempted_proactive_refresh_since_last_success: false,
        }
    }

    /// `set_unexportable_key_id`.
    pub fn set_unexportable_key_id(&mut self, key_id_or_error: KeyIdOrError) {
        self.key_id_or_error = key_id_or_error;
    }

    /// `unexportable_key_id()`.
    pub fn unexportable_key_id(&self) -> &KeyIdOrError {
        &self.key_id_or_error
    }

    /// `set_unexportable_attestation_key_id`.
    pub fn set_unexportable_attestation_key_id(
        &mut self,
        maybe_attestation_key_id_or_error: MaybeAttestationKeyIdOrError,
    ) {
        self.maybe_attestation_key_id_or_error = maybe_attestation_key_id_or_error;
    }

    /// `maybe_unexportable_attestation_key_id()`.
    pub fn maybe_unexportable_attestation_key_id(&self) -> &MaybeAttestationKeyIdOrError {
        &self.maybe_attestation_key_id_or_error
    }

    /// `id()`.
    pub fn id(&self) -> &Id {
        &self.id
    }

    /// `refresh_url()`.
    pub fn refresh_url(&self) -> &GURL {
        &self.refresh_url
    }

    /// `cached_challenge()`.
    pub fn cached_challenge(&self) -> &Option<String> {
        &self.cached_challenge
    }

    /// `creation_date()`.
    pub fn creation_date(&self) -> Time {
        self.creation_date
    }

    /// `expiry_date()`.
    pub fn expiry_date(&self) -> Time {
        self.expiry_date
    }

    /// `should_defer_when_expired()`.
    pub fn should_defer_when_expired(&self) -> bool {
        self.should_defer_when_expired
    }

    /// `cookies()`: the cravings of this session.
    pub fn cookies(&self) -> &[CookieCraving] {
        &self.cookie_cravings
    }

    /// `attempted_proactive_refresh_since_last_success()`.
    pub fn attempted_proactive_refresh_since_last_success(&self) -> bool {
        self.attempted_proactive_refresh_since_last_success
    }

    /// `set_cached_challenge`.
    pub fn set_cached_challenge(&mut self, challenge: String) {
        self.cached_challenge = Some(challenge);
    }

    /// `set_creation_date`.
    pub fn set_creation_date(&mut self, creation_date: Time) {
        self.creation_date = creation_date;
    }

    /// `set_expiry_date`.
    pub fn set_expiry_date(&mut self, expiry_date: Time) {
        self.expiry_date = expiry_date;
    }

    /// `origin()`: the origin of the inclusion rules.
    pub fn origin(&self) -> &Origin {
        self.inclusion_rules.origin()
    }

    /// `includes_site()`.
    pub fn includes_site(&self) -> bool {
        self.inclusion_rules.includes_site()
    }

    /// `allowed_refresh_initiators()`.
    pub fn allowed_refresh_initiators(&self) -> &[String] {
        &self.allowed_refresh_initiators
    }

    /// `set_allowed_refresh_initiators`.
    pub fn set_allowed_refresh_initiators(&mut self, allowed_refresh_initiators: Vec<String>) {
        self.allowed_refresh_initiators = allowed_refresh_initiators;
    }

    /// The `last_proactive_refresh_opportunity_` field, for the methods in
    /// `session.cc`.
    pub fn last_proactive_refresh_opportunity(&self) -> Option<Time> {
        self.last_proactive_refresh_opportunity
    }

    /// The `last_proactive_refresh_opportunity_minimum_cookie_lifetime_` field.
    pub fn last_proactive_refresh_opportunity_minimum_cookie_lifetime(&self) -> Option<TimeDelta> {
        self.last_proactive_refresh_opportunity_minimum_cookie_lifetime
    }
}
