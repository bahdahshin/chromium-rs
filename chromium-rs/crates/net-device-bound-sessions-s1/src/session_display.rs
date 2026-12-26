// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_display.h` and
//! `session_display.cc`.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

use crate::cookie_craving_display::CookieCravingDisplay;
use crate::session_inclusion_rules_display::SessionInclusionRulesDisplay;
use crate::session_key::SessionKey;

/// `SessionDisplay`: a display-friendly version of a DBSC session, used for
/// DevTools.
/// The C++ header declares `operator==` as `= default`, so this derives
/// `PartialEq` over the same fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionDisplay {
    pub key: SessionKey,
    pub refresh_url: GURL,
    pub inclusion_rules: SessionInclusionRulesDisplay,
    pub cookie_cravings: Vec<CookieCravingDisplay>,
    pub expiry_date: Time,
    pub cached_challenge: Option<String>,
    pub allowed_refresh_initiators: Vec<String>,
}

impl SessionDisplay {
    /// `SessionDisplay(key, refresh_url, inclusion_rules, cookie_cravings,
    /// expiry_date, cached_challenge, allowed_refresh_initiators)`.
    pub fn new(
        key: SessionKey,
        refresh_url: GURL,
        inclusion_rules: SessionInclusionRulesDisplay,
        cookie_cravings: Vec<CookieCravingDisplay>,
        expiry_date: Time,
        cached_challenge: Option<String>,
        allowed_refresh_initiators: Vec<String>,
    ) -> Self {
        Self {
            key,
            refresh_url,
            inclusion_rules,
            cookie_cravings,
            expiry_date,
            cached_challenge,
            allowed_refresh_initiators,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    /// The key is passed in, because the default key has an opaque origin with
    /// a fresh nonce, so two defaults are not equal.
    fn display(key: SessionKey, expiry_date: Time) -> SessionDisplay {
        SessionDisplay::new(
            key,
            gurl("https://example.com/refresh"),
            SessionInclusionRulesDisplay::default(),
            Vec::new(),
            expiry_date,
            Some("challenge".to_string()),
            vec!["https://example.com".to_string()],
        )
    }

    #[test]
    fn equal_fields_compare_equal() {
        let key = SessionKey::default();
        let t = Time::from_time_t(1_000);
        assert_eq!(display(key.clone(), t), display(key, t));
    }

    #[test]
    fn one_different_field_compares_unequal() {
        let key = SessionKey::default();
        let a = display(key.clone(), Time::from_time_t(1_000));
        let b = display(key, Time::from_time_t(2_000));
        assert_ne!(a, b);
    }
}
