// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/push_messaging/app_identifier.h` and `.cc`.
//!
//! The C++ `DCHECK`s of `DCheckValid` are `debug_assert!`s here. The random
//! GUID comes from [`SystemRandom`], as `base::Uuid::GenerateRandomV4` does in
//! the C++.

use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `kAppIdentifierPrefix`.
pub const APP_IDENTIFIER_PREFIX: &str = "wp:";

/// `kPrefixLength`: the length of [`APP_IDENTIFIER_PREFIX`].
pub const PREFIX_LENGTH: usize = 3;

/// `kGuidLength`: `"%08X-%04X-%04X-%04X-%012llX"`.
pub const GUID_LENGTH: usize = 36;

/// `kInstanceIDGuidSuffix`.
const INSTANCE_ID_GUID_SUFFIX: &str = "-V2";

/// `kGuidSuffixLength`.
const GUID_SUFFIX_LENGTH: usize = INSTANCE_ID_GUID_SUFFIX.len();

/// `kPrefValueSeparatorStr`.
const PREF_VALUE_SEPARATOR: &str = "#";

/// `AppIdentifier`: the identifier of one push subscription.
#[derive(Clone, Debug, PartialEq)]
pub struct AppIdentifier {
    app_id: String,
    origin: GURL,
    service_worker_registration_id: i64,
    expiration_time: Option<Time>,
    /// The C++ leaves this unset in the invalid identifier. Its accessor checks
    /// that the identifier is valid, so the value is never read from there.
    user_visible_only: bool,
}

/// `AppIdentifier::AppIdentifier()`: the null identifier, as `generate_invalid`.
impl Default for AppIdentifier {
    fn default() -> Self {
        Self::invalid()
    }
}

/// The spec of a valid URL is ASCII.
fn spec_text(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `GURL(text)`.
fn gurl(text: &str) -> GURL {
    url_parse_s1::gurl(text)
}

/// `origin.DeprecatedGetOriginAsURL()`.
fn origin_as_url(url: &GURL) -> GURL {
    url.deprecated_get_origin_as_url(&Url::default())
}

/// `FromTimeToString`. The time must not be null, as the C++ checks.
fn from_time_to_string(time: Time) -> String {
    debug_assert!(!time.is_null());
    time.since_origin().in_millis().to_string()
}

/// `FromStringToTime`: a positive number of milliseconds since the Windows epoch.
fn from_string_to_time(time_string: &str) -> Option<Time> {
    debug_assert!(!time_string.is_empty());
    let milliseconds = string_to_int::<i64>(time_string).filter(|ms| *ms > 0)?;
    Some(Time::from_origin(TimeDelta::from_millis(milliseconds)))
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
fn random_uuid_v4_lowercase() -> String {
    let random = SystemRandom;
    let high = random.next_u64().to_be_bytes();
    let low = random.next_u64().to_be_bytes();
    let mut bytes = [0u8; 16];
    for (slot, byte) in bytes.iter_mut().zip(high.into_iter().chain(low)) {
        *slot = byte;
    }
    if let Some(byte) = bytes.get_mut(6) {
        *byte = (*byte & 0x0f) | 0x40;
    }
    if let Some(byte) = bytes.get_mut(8) {
        *byte = (*byte & 0x3f) | 0x80;
    }
    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// Whether the text is a GUID in the canonical 8-4-4-4-12 form, in either case.
fn is_valid_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == GUID_LENGTH
        && bytes.iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

impl AppIdentifier {
    /// The invalid identifier: `AppIdentifier()`.
    fn invalid() -> Self {
        Self {
            app_id: String::new(),
            origin: GURL::default(),
            service_worker_registration_id: -1,
            expiration_time: None,
            user_visible_only: false,
        }
    }

    /// The valid identifier with the given fields: `AppIdentifier(app_id, origin,
    /// service_worker_registration_id, expiration_time, user_visible_only)`.
    fn valid(
        app_id: String,
        origin: GURL,
        service_worker_registration_id: i64,
        expiration_time: Option<Time>,
        user_visible_only: bool,
    ) -> Self {
        Self {
            app_id,
            origin,
            service_worker_registration_id,
            expiration_time,
            user_visible_only,
        }
    }

    /// `UseInstanceID`: whether the modern InstanceID API should be used with
    /// this app_id, rather than legacy GCM registration.
    pub fn use_instance_id(app_id: &str) -> bool {
        app_id.ends_with(INSTANCE_ID_GUID_SUFFIX)
    }

    /// `Generate`: a new app identifier, with a partially random app_id.
    pub fn generate(
        origin: &GURL,
        service_worker_registration_id: i64,
        expiration_time: Option<Time>,
        user_visible_only: bool,
    ) -> Self {
        // All new push subscriptions use Instance ID tokens.
        Self::generate_internal(
            origin,
            service_worker_registration_id,
            true,
            expiration_time,
            user_visible_only,
        )
    }

    /// `GenerateInvalid`: an identifier that `is_null` and fails `dcheck_valid`.
    pub fn generate_invalid() -> Self {
        Self::invalid()
    }

    /// `GenerateInternal`.
    pub fn generate_internal(
        origin: &GURL,
        service_worker_registration_id: i64,
        use_instance_id: bool,
        expiration_time: Option<Time>,
        user_visible_only: bool,
    ) -> Self {
        // Use uppercase GUID for consistency with GUIDs Push has already sent to
        // GCM. Also allows detecting case mangling; see code commented
        // "crbug.com/461867".
        let mut guid = random_uuid_v4_lowercase().to_ascii_uppercase();
        if use_instance_id {
            let keep = guid.len() - GUID_SUFFIX_LENGTH;
            guid.truncate(keep);
            guid.push_str(INSTANCE_ID_GUID_SUFFIX);
        }
        assert!(!guid.is_empty());
        let app_id = format!(
            "{APP_IDENTIFIER_PREFIX}{}{PREF_VALUE_SEPARATOR}{guid}",
            spec_text(origin)
        );
        let app_identifier = Self::valid(
            app_id,
            origin.clone(),
            service_worker_registration_id,
            expiration_time,
            user_visible_only,
        );
        app_identifier.dcheck_valid();
        app_identifier
    }

    /// `is_null()`: true if this does not represent an app, as returned by a
    /// failed lookup.
    pub fn is_null(&self) -> bool {
        self.service_worker_registration_id < 0
    }

    /// `app_id()`. The identifier must not be null.
    ///
    /// The string that should be passed to push services like GCM to identify a
    /// particular Service Worker. Example:
    /// `wp:https://foo.example.com:8443/#9CC55CCE-B8F9-4092-A364-3B0F73A3AB5F`.
    /// Legacy app_ids have no origin, e.g. `wp:9CC55CCE-B8F9-4092-A364-3B0F73A3AB5F`.
    pub fn app_id(&self) -> &str {
        debug_assert!(!self.is_null());
        &self.app_id
    }

    /// `origin()`. The identifier must not be null.
    pub fn origin(&self) -> &GURL {
        debug_assert!(!self.is_null());
        &self.origin
    }

    /// `service_worker_registration_id()`. The identifier must not be null.
    pub fn service_worker_registration_id(&self) -> i64 {
        debug_assert!(!self.is_null());
        self.service_worker_registration_id
    }

    /// `expiration_time()`. The identifier must not be null.
    pub fn expiration_time(&self) -> Option<Time> {
        debug_assert!(!self.is_null());
        self.expiration_time
    }

    /// `user_visible_only()`. The identifier must not be null.
    pub fn user_visible_only(&self) -> bool {
        debug_assert!(!self.is_null());
        self.user_visible_only
    }

    /// `DCheckValid`: checks that all the fields hold valid values. These are
    /// debug checks, as the C++ `DCHECK`s are.
    pub fn dcheck_valid(&self) {
        debug_assert!(self.service_worker_registration_id >= 0);
        debug_assert!(self.origin.is_valid());
        debug_assert!(self.origin == origin_as_url(&self.origin));
        // "wp:"
        debug_assert!(self.app_id.starts_with(APP_IDENTIFIER_PREFIX));
        // Optional (origin.spec() + '#')
        if self.app_id.len() != PREFIX_LENGTH + GUID_LENGTH {
            let suffix_length = 1 /* kPrefValueSeparator */ + GUID_LENGTH;
            debug_assert!(self.app_id.len() > PREFIX_LENGTH + suffix_length);
            let origin_text = self
                .app_id
                .get(PREFIX_LENGTH..self.app_id.len() - suffix_length)
                .unwrap_or("");
            debug_assert!(self.origin == gurl(origin_text));
            let separator = self
                .app_id
                .get(self.app_id.len() - suffix_length..self.app_id.len() - GUID_LENGTH);
            debug_assert!(separator == Some(PREF_VALUE_SEPARATOR));
        }
        // GUID. In order to distinguish them, an app_id created for an
        // InstanceID based subscription has the last few characters of the GUID
        // overwritten with kInstanceIDGuidSuffix (which contains non-hex
        // characters invalid in GUIDs).
        let mut guid = self
            .app_id
            .get(self.app_id.len().saturating_sub(GUID_LENGTH)..)
            .unwrap_or("")
            .to_owned();
        if Self::use_instance_id(&self.app_id) {
            debug_assert!(!is_valid_uuid(&guid));
            // Replace suffix with valid hex so we can validate the rest of the
            // string.
            let keep = guid.len().saturating_sub(GUID_SUFFIX_LENGTH);
            guid.truncate(keep);
            guid.push_str(&"C".repeat(GUID_SUFFIX_LENGTH));
        }
        debug_assert!(is_valid_uuid(&guid));
    }

    /// `ToPrefValue`: a string from which an identical identifier can be made
    /// with `from_pref_value`. The identifier must be valid.
    pub fn to_pref_value(&self) -> String {
        let expiration_str = self
            .expiration_time()
            .map(from_time_to_string)
            .unwrap_or_default();
        format!(
            "{}{PREF_VALUE_SEPARATOR}{}{PREF_VALUE_SEPARATOR}{expiration_str}{PREF_VALUE_SEPARATOR}{}",
            spec_text(self.origin()),
            self.service_worker_registration_id(),
            if self.user_visible_only() { "1" } else { "0" }
        )
    }

    /// `FromPrefValue`: an identifier from the pref value, or `None` if it cannot
    /// be read. The `app_id` is used as it is, instead of a new GUID.
    pub fn from_pref_value(app_id: &str, pref_value: &str) -> Option<Self> {
        let parts: Vec<&str> = pref_value
            .split(PREF_VALUE_SEPARATOR)
            .map(chromium_base::strings::trim_ascii_whitespace)
            .collect();
        // All formats must have at least valid origin and valid service worker
        // registration ID. After these checks, we have at least formats 1, 2, 3,
        // or 4.
        if parts.len() < 2 {
            return None;
        }
        let service_worker_registration_id = string_to_int::<i64>(parts.get(1)?)?;
        let origin = gurl(parts.first()?);
        if !origin.is_valid() {
            return None;
        }
        // Now we check for expiration time (formats 2, 3, or 4).
        let expiration_time = match parts.get(2) {
            Some(text) if !text.is_empty() => Some(from_string_to_time(text)?),
            _ => None,
        };
        // Now we check for "user_visible_only" (formats 3 or 4). The default is
        // true.
        let mut user_visible_only = true;
        if let Some(flag) = parts.get(3) {
            if *flag != "0" && *flag != "1" {
                return None;
            }
            user_visible_only = *flag == "1";
        }
        let result = Self::valid(
            app_id.to_owned(),
            origin,
            service_worker_registration_id,
            expiration_time,
            user_visible_only,
        );
        result.dcheck_valid();
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `AppIdentifierTestSupport::GenerateId`: the private constructor is used,
    /// so an origin that the `Generate` check would reject is kept.
    fn generate_id(origin: &str, service_worker_registration_id: i64) -> AppIdentifier {
        let app_id = AppIdentifier::generate(&gurl("https://www.example.com/"), 1, None, true)
            .app_id()
            .to_owned();
        AppIdentifier::valid(
            app_id,
            gurl(origin),
            service_worker_registration_id,
            None,
            true,
        )
    }

    /// `AppIdentifierTestSupport::ExpectAppIdentifiersEqual`.
    fn expect_app_identifiers_equal(a: &AppIdentifier, b: &AppIdentifier) {
        assert_eq!(a.app_id(), b.app_id());
        assert_eq!(a.origin(), b.origin());
        assert_eq!(
            a.service_worker_registration_id(),
            b.service_worker_registration_id()
        );
        assert_eq!(a.expiration_time(), b.expiration_time());
    }

    /// `AppIdentifierTestSupport::ReplaceAppId`.
    fn replace_app_id(origin: &AppIdentifier, app_id: &str) -> AppIdentifier {
        let mut copy = origin.clone();
        copy.app_id = app_id.to_owned();
        copy
    }

    #[test]
    fn constants_match_cpp() {
        assert_eq!(APP_IDENTIFIER_PREFIX, "wp:");
        assert_eq!(PREFIX_LENGTH, 3);
        assert_eq!(GUID_LENGTH, 36);
        assert_eq!(INSTANCE_ID_GUID_SUFFIX, "-V2");
    }

    #[test]
    fn constructor_validity() {
        // The following two are valid:
        assert!(!generate_id("https://www.example.com/", 1).is_null());
        assert!(!generate_id("https://www.example.com", 1).is_null());
        // The following four are invalid and will DCHECK in Generate:
        assert!(!generate_id("", 1).is_null());
        assert!(!generate_id("foo", 1).is_null());
        assert!(!generate_id("https://www.example.com/foo", 1).is_null());
        assert!(!generate_id("https://www.example.com/#foo", 1).is_null());
        // The following one is invalid and will DCHECK in Generate and be null:
        assert!(generate_id("https://www.example.com/", -1).is_null());
    }

    #[test]
    fn unique_guids() {
        assert_ne!(
            AppIdentifier::generate(&gurl("https://www.example.com/"), 1, None, true).app_id(),
            AppIdentifier::generate(&gurl("https://www.example.com/"), 1, None, true).app_id()
        );
    }

    #[test]
    fn generated_app_id_uses_instance_id_suffix() {
        let id = AppIdentifier::generate(&gurl("https://www.example.com/"), 1, None, true);
        assert!(AppIdentifier::use_instance_id(id.app_id()));
        assert!(id.app_id().starts_with("wp:https://www.example.com/#"));
        assert_eq!(
            id.app_id().len(),
            "wp:https://www.example.com/#".len() + GUID_LENGTH
        );
    }

    #[test]
    fn from_pref_value() {
        let first = AppIdentifier::generate(&gurl("https://www.example.com"), 1, None, true);
        let second = AppIdentifier::from_pref_value(first.app_id(), &first.to_pref_value());
        let second = second.unwrap();
        expect_app_identifiers_equal(&first, &second);
    }

    #[test]
    fn from_pref_value_with_expiration() {
        let first = AppIdentifier::generate(
            &gurl("https://www.example.com"),
            1,
            Some(Time::UNIX_EPOCH + TimeDelta::from_secs(100)),
            true,
        );
        let second = AppIdentifier::from_pref_value(first.app_id(), &first.to_pref_value());
        let second = second.unwrap();
        expect_app_identifiers_equal(&first, &second);
    }

    #[test]
    fn from_pref_value_different_app_id() {
        let first = AppIdentifier::generate(&gurl("https://www.example.com"), 1, None, true);
        let second = AppIdentifier::from_pref_value(
            generate_id("https://www.not-example.com", 2).app_id(),
            &first.to_pref_value(),
        );
        let second = second.unwrap();
        // Except for the app_id, other fields should be identical.
        expect_app_identifiers_equal(&first, &replace_app_id(&second, first.app_id()));
    }

    #[test]
    fn from_pref_value_returns_empty() {
        assert!(AppIdentifier::from_pref_value(
            generate_id("http://www.example.com", 1).app_id(),
            "hey, yo!"
        )
        .is_none());
    }

    #[test]
    fn pref_value_format() {
        let id = AppIdentifier::valid(
            "wp:https://www.example.com/#X".to_owned(),
            gurl("https://www.example.com"),
            7,
            None,
            false,
        );
        assert_eq!(id.to_pref_value(), "https://www.example.com/#7##0");
    }

    #[test]
    fn pref_value_rejects_bad_flags_and_ids() {
        let app_id = "wp:https://www.example.com/#X";
        assert!(AppIdentifier::from_pref_value(app_id, "https://www.example.com/#1##2").is_none());
        assert!(AppIdentifier::from_pref_value(app_id, "https://www.example.com/#x").is_none());
        assert!(AppIdentifier::from_pref_value(app_id, "https://www.example.com/#1#0").is_none());
        assert!(AppIdentifier::from_pref_value(app_id, "#1").is_none());
    }

    #[test]
    fn from_string_to_time_needs_a_positive_number() {
        assert_eq!(from_string_to_time("0"), None);
        assert_eq!(from_string_to_time("-5"), None);
        assert_eq!(from_string_to_time("x"), None);
        assert_eq!(
            from_string_to_time("1000"),
            Some(Time::from_origin(TimeDelta::from_millis(1000)))
        );
    }

    #[test]
    fn uuid_check_accepts_canonical_form_only() {
        assert!(is_valid_uuid("9CC55CCE-B8F9-4092-A364-3B0F73A3AB5F"));
        assert!(!is_valid_uuid("9CC55CCE-B8F9-4092-A364-3B0F73A3AB5FX"));
        assert!(!is_valid_uuid("9CC55CCEB8F9-4092-A364-3B0F73A3AB5F0"));
    }
}
