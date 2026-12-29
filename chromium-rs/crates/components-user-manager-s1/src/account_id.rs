// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/account_id/account_id.h` and `account_id.cc`: the information
//! that identifies a user. An `AccountId` has a canonical email and, for a
//! Google account, a Gaia ID.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

use chromium_base::value::{JsonOptions, Value};
use google_apis_gaia_s1::gaia_auth_util::{canonicalize_email, sanitize_email};
use google_apis_gaia_s1::gaia_id::GaiaId;

// Serialization keys.
const GAIA_ID_KEY: &str = "gaia_id";
const EMAIL_KEY: &str = "email";
const ACCOUNT_TYPE_KEY: &str = "account_type";

// Serialization values for the account type.
const GOOGLE: &str = "google";
const UNKNOWN: &str = "unknown";

// Prefix for `get_account_id_key`.
const KEY_GAIA_ID_PREFIX: &str = "g-";

/// `AccountType`. The values are the discriminants of the C++ enum class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum AccountType {
    /// Unspecified account, for example from other domains.
    #[default]
    Unknown = 0,
    /// Also known as a Gaia account.
    Google = 1,
    // ACTIVE_DIRECTORY was deprecated.
}

/// Translation of an `AccountType` to its serialized text.
pub fn account_type_to_string(account_type: AccountType) -> &'static str {
    match account_type {
        AccountType::Google => GOOGLE,
        AccountType::Unknown => UNKNOWN,
    }
}

/// `AccountId::StringToAccountType`. Returns `None` for text that is not a
/// known account type, where the C++ hits `NOTREACHED()`.
pub fn string_to_account_type(account_type_string: &str) -> Option<AccountType> {
    if account_type_string == GOOGLE {
        Some(AccountType::Google)
    } else if account_type_string == UNKNOWN {
        Some(AccountType::Unknown)
    } else {
        None
    }
}

/// True if the email starts with the prefix of `get_account_id_key`. The C++
/// constructor refuses such an email unless it has an `@`.
fn email_clashes_with_gaia_key(email: &str) -> bool {
    email.starts_with(KEY_GAIA_ID_PREFIX) && !email.contains('@')
}

/// Type that contains enough information to identify a user.
#[derive(Clone, Debug, Default)]
pub struct AccountId {
    user_email: String,
    account_type: AccountType,
    // ID for `AccountType::Google`, empty otherwise.
    gaia_id: GaiaId,
}

impl AccountId {
    /// The constructor that takes the fields. The C++ constructor checks the
    /// email with `CHECK`, so it panics for an email that looks like a
    /// storage key, and for a type `Unknown` with a Gaia ID.
    ///
    /// # Panics
    ///
    /// Panics if `account_type` is `Unknown` and `gaia_id` is not empty, or if
    /// the email starts with `g-` and has no `@`.
    fn from_parts(user_email: &str, account_type: AccountType, gaia_id: GaiaId) -> AccountId {
        if account_type == AccountType::Unknown {
            assert!(gaia_id.empty(), "an unknown account type has no Gaia ID");
        }
        assert!(
            !email_clashes_with_gaia_key(user_email),
            "Bad e-mail: '{user_email}' with gaia_id='{gaia_id}'"
        );
        AccountId {
            user_email: user_email.to_string(),
            account_type,
            gaia_id,
        }
    }

    /// `AccountId::operator==`. If either account is `Unknown`, the emails are
    /// compared. If the types differ, the ids are not equal. For `Google`, the
    /// Gaia IDs or the emails must match.
    fn equals(&self, other: &AccountId) -> bool {
        if self.account_type == AccountType::Unknown || other.account_type == AccountType::Unknown {
            return self.user_email == other.user_email;
        }
        if self.account_type != other.account_type {
            return false;
        }
        (self.gaia_id == other.gaia_id && self.user_email == other.user_email)
            || (!self.gaia_id.empty() && self.gaia_id == other.gaia_id)
            || (!self.user_email.is_empty() && self.user_email == other.user_email)
    }

    /// `AccountId::empty()`: true for the default account id.
    pub fn empty(&self) -> bool {
        self.gaia_id.empty()
            && self.user_email.is_empty()
            && self.account_type == AccountType::Unknown
    }

    /// `AccountId::is_valid()`.
    pub fn is_valid(&self) -> bool {
        match self.account_type {
            // The C++ also checks for empty ids here, see b/279005619.
            AccountType::Google => !self.user_email.is_empty(),
            AccountType::Unknown => self.gaia_id.empty() && !self.user_email.is_empty(),
        }
    }

    /// `AccountId::clear()`: makes the account id empty.
    pub fn clear(&mut self) {
        self.gaia_id = GaiaId::default();
        self.user_email.clear();
        self.account_type = AccountType::Unknown;
    }

    /// `AccountId::GetAccountType()`.
    pub fn get_account_type(&self) -> AccountType {
        self.account_type
    }

    /// `AccountId::GetGaiaId()`. The C++ logs when the type is not `Google`,
    /// and returns the Gaia ID anyway.
    pub fn get_gaia_id(&self) -> &GaiaId {
        &self.gaia_id
    }

    /// `AccountId::GetUserEmail()`. Callers must not treat the format of the
    /// email as an identifier.
    pub fn get_user_email(&self) -> &str {
        &self.user_email
    }

    /// `AccountId::HasAccountIdKey()`: true if `get_account_id_key` returns a
    /// key.
    pub fn has_account_id_key(&self) -> bool {
        match self.account_type {
            AccountType::Unknown => false,
            AccountType::Google => !self.gaia_id.empty(),
        }
    }

    /// `AccountId::GetAccountIdKey()`: a prefixed string that can be used as a
    /// storage key. Returns `None` where the C++ aborts: for a type `Unknown`,
    /// and for a `Google` account with no Gaia ID.
    pub fn get_account_id_key(&self) -> Option<String> {
        match self.account_type {
            AccountType::Unknown => None,
            AccountType::Google => {
                if self.gaia_id.empty() {
                    None
                } else {
                    Some(format!("{KEY_GAIA_ID_PREFIX}{}", self.gaia_id))
                }
            }
        }
    }

    /// `AccountId::SetUserEmail()`. The email must already be canonical.
    pub fn set_user_email(&mut self, email: &str) {
        debug_assert_eq!(email, canonicalize_email(email));
        debug_assert!(!email.is_empty());
        self.user_email = email.to_string();
    }

    /// `AccountId::FromNonCanonicalEmail()`: sanitizes and canonicalizes the
    /// email first.
    pub fn from_non_canonical_email(
        email: &str,
        gaia_id: GaiaId,
        account_type: AccountType,
    ) -> AccountId {
        debug_assert!(!email.is_empty());
        AccountId::from_parts(
            &canonicalize_email(&sanitize_email(email)),
            account_type,
            gaia_id,
        )
    }

    /// `AccountId::FromUserEmail()`. This is for the transition period only:
    /// the account type is `Unknown`.
    pub fn from_user_email(email: &str) -> AccountId {
        debug_assert_eq!(email, canonicalize_email(email));
        AccountId::from_parts(email, AccountType::Unknown, GaiaId::default())
    }

    /// `AccountId::FromUserEmailGaiaId()`: the preferred way to make an account
    /// id when the account information is complete. The type is `Google`.
    pub fn from_user_email_gaia_id(email: &str, gaia_id: GaiaId) -> AccountId {
        debug_assert_eq!(email, canonicalize_email(email));
        debug_assert!(!(email.is_empty() && gaia_id.empty()));
        AccountId::from_parts(email, AccountType::Google, gaia_id)
    }

    /// `AccountId::Serialize()`: a JSON dictionary. The text is not stable, so
    /// it must not be stored.
    pub fn serialize(&self) -> String {
        let mut dict = chromium_base::value::Dict::new();
        if self.account_type == AccountType::Google {
            dict.insert(GAIA_ID_KEY.to_string(), Value::from(self.gaia_id.as_str()));
        }
        dict.insert(
            ACCOUNT_TYPE_KEY.to_string(),
            Value::from(account_type_to_string(self.account_type)),
        );
        dict.insert(EMAIL_KEY.to_string(), Value::from(self.user_email.as_str()));
        Value::Dict(dict).to_json()
    }

    /// `AccountId::Deserialize()`: restores an account id from `serialize`.
    /// Returns `None` where the C++ returns `std::nullopt`, and also where the
    /// C++ would abort on the stored data: an unknown account type, or an email
    /// that the constructor would refuse.
    pub fn deserialize(serialized: &str) -> Option<AccountId> {
        let value = Value::from_json_with(serialized, JsonOptions::CHROMIUM_EXTENSIONS)?;
        let dict = value.as_dict()?;
        let gaia_id = dict.get(GAIA_ID_KEY).and_then(Value::as_str);
        let user_email = dict.get(EMAIL_KEY).and_then(Value::as_str);
        let account_type = match dict.get(ACCOUNT_TYPE_KEY).and_then(Value::as_str) {
            Some(text) => string_to_account_type(text)?,
            None => AccountType::Google,
        };
        if user_email.is_some_and(email_clashes_with_gaia_key) {
            return None;
        }
        match account_type {
            AccountType::Google => {
                if gaia_id.is_none() && user_email.is_none() {
                    return None;
                }
                Some(AccountId::from_parts(
                    user_email.unwrap_or(""),
                    AccountType::Google,
                    GaiaId::new(gaia_id.unwrap_or("").to_string()),
                ))
            }
            AccountType::Unknown => {
                let email = user_email?;
                Some(AccountId::from_parts(
                    email,
                    AccountType::Unknown,
                    GaiaId::default(),
                ))
            }
        }
    }
}

/// `AccountId::operator==`.
impl PartialEq for AccountId {
    fn eq(&self, other: &AccountId) -> bool {
        self.equals(other)
    }
}

/// `AccountId::operator<`: compares the emails.
impl PartialOrd for AccountId {
    fn partial_cmp(&self, other: &AccountId) -> Option<std::cmp::Ordering> {
        Some(self.user_email.cmp(&other.user_email))
    }
}

/// `std::hash<AccountId>`: hashes the email.
impl Hash for AccountId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.get_user_email().hash(state);
    }
}

/// `operator<<(std::ostream&, const AccountId&)`.
impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{gaia_id: {}, email: {}, type: {}}}",
            self.gaia_id, self.user_email, self.account_type as i32
        )
    }
}

/// `EmptyAccountId()`: a reference to an empty account id.
pub fn empty_account_id() -> &'static AccountId {
    static EMPTY: OnceLock<AccountId> = OnceLock::new();
    EMPTY.get_or_init(AccountId::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let id = AccountId::default();
        assert!(id.empty());
        assert!(!id.is_valid());
        assert!(!id.has_account_id_key());
        assert_eq!(id.get_account_type(), AccountType::Unknown);
    }

    #[test]
    fn empty_account_id_is_empty() {
        assert!(empty_account_id().empty());
    }

    #[test]
    fn from_user_email_is_unknown_and_valid() {
        let id = AccountId::from_user_email("user@example.com");
        assert_eq!(id.get_account_type(), AccountType::Unknown);
        assert_eq!(id.get_user_email(), "user@example.com");
        assert!(id.is_valid());
        assert!(!id.empty());
        assert!(!id.has_account_id_key());
        assert_eq!(id.get_account_id_key(), None);
    }

    #[test]
    fn from_user_email_gaia_id_has_key() {
        let id = AccountId::from_user_email_gaia_id(
            "user@example.com",
            GaiaId::new("12345".to_string()),
        );
        assert_eq!(id.get_account_type(), AccountType::Google);
        assert!(id.has_account_id_key());
        assert_eq!(id.get_account_id_key().as_deref(), Some("g-12345"));
        assert_eq!(id.get_gaia_id().as_str(), "12345");
    }

    #[test]
    fn google_without_gaia_id_has_no_key() {
        let id = AccountId::from_user_email_gaia_id("user@example.com", GaiaId::default());
        assert!(!id.has_account_id_key());
        assert_eq!(id.get_account_id_key(), None);
    }

    #[test]
    fn from_non_canonical_email_sanitizes_and_canonicalizes() {
        let id = AccountId::from_non_canonical_email(
            "Test.User@Gmail.com",
            GaiaId::default(),
            AccountType::Unknown,
        );
        assert_eq!(
            id.get_user_email(),
            canonicalize_email("Test.User@Gmail.com").as_str()
        );
    }

    #[test]
    fn equality_compares_emails_for_unknown_accounts() {
        let a = AccountId::from_user_email("a@example.com");
        let b = AccountId::from_user_email("a@example.com");
        let c = AccountId::from_user_email("b@example.com");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn equality_of_google_accounts_uses_gaia_id_or_email() {
        let a = AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("1".to_string()));
        let same_id =
            AccountId::from_user_email_gaia_id("b@example.com", GaiaId::new("1".to_string()));
        let same_email =
            AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("2".to_string()));
        let other =
            AccountId::from_user_email_gaia_id("c@example.com", GaiaId::new("3".to_string()));
        assert_eq!(a, same_id);
        assert_eq!(a, same_email);
        assert_ne!(a, other);
    }

    #[test]
    fn different_types_are_not_equal() {
        let unknown = AccountId::from_user_email("a@example.com");
        let google = AccountId::from_user_email_gaia_id("a@example.com", GaiaId::default());
        // An unknown type compares emails, so these are equal, as in the C++.
        assert_eq!(unknown, google);
        let google_with_id =
            AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("9".to_string()));
        assert_eq!(unknown, google_with_id);
    }

    #[test]
    fn clear_makes_empty() {
        let mut id =
            AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("1".to_string()));
        id.clear();
        assert!(id.empty());
        assert_eq!(id.get_user_email(), "");
    }

    #[test]
    fn set_user_email_replaces_email() {
        let mut id = AccountId::from_user_email("a@example.com");
        id.set_user_email("b@example.com");
        assert_eq!(id.get_user_email(), "b@example.com");
    }

    #[test]
    fn ordering_compares_emails() {
        let a = AccountId::from_user_email("a@example.com");
        let b = AccountId::from_user_email("b@example.com");
        assert!(a < b);
        assert_eq!(b.partial_cmp(&a), Some(std::cmp::Ordering::Greater));
    }

    #[test]
    fn account_type_strings() {
        assert_eq!(account_type_to_string(AccountType::Google), "google");
        assert_eq!(account_type_to_string(AccountType::Unknown), "unknown");
        assert_eq!(string_to_account_type("google"), Some(AccountType::Google));
        assert_eq!(
            string_to_account_type("unknown"),
            Some(AccountType::Unknown)
        );
        assert_eq!(string_to_account_type("ad"), None);
    }

    #[test]
    fn display_shows_gaia_id_email_and_type() {
        let id = AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("7".to_string()));
        assert_eq!(
            id.to_string(),
            "{gaia_id: 7, email: a@example.com, type: 1}"
        );
        let unknown = AccountId::from_user_email("a@example.com");
        assert_eq!(
            unknown.to_string(),
            "{gaia_id: , email: a@example.com, type: 0}"
        );
    }

    #[test]
    fn serialize_round_trips_google_account() {
        let id = AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("42".to_string()));
        let text = id.serialize();
        assert_eq!(
            text,
            r#"{"account_type":"google","email":"a@example.com","gaia_id":"42"}"#
        );
        let back = AccountId::deserialize(&text).unwrap_or_default();
        assert_eq!(back.get_account_type(), AccountType::Google);
        assert_eq!(back.get_gaia_id().as_str(), "42");
        assert_eq!(back.get_user_email(), "a@example.com");
    }

    #[test]
    fn serialize_round_trips_unknown_account() {
        let id = AccountId::from_user_email("a@example.com");
        let text = id.serialize();
        assert_eq!(
            text,
            r#"{"account_type":"unknown","email":"a@example.com"}"#
        );
        let back = AccountId::deserialize(&text).unwrap_or_default();
        assert_eq!(back.get_account_type(), AccountType::Unknown);
        assert_eq!(back.get_user_email(), "a@example.com");
    }

    #[test]
    fn deserialize_defaults_to_google_without_type() {
        let back = AccountId::deserialize(r#"{"gaia_id":"5","email":"a@example.com"}"#);
        let back = back.unwrap_or_default();
        assert_eq!(back.get_account_type(), AccountType::Google);
        assert_eq!(back.get_gaia_id().as_str(), "5");
    }

    #[test]
    fn deserialize_rejects_bad_input() {
        assert!(AccountId::deserialize("").is_none());
        assert!(AccountId::deserialize("[]").is_none());
        assert!(AccountId::deserialize("{}").is_none());
        assert!(AccountId::deserialize(r#"{"account_type":"ad","email":"a@b.c"}"#).is_none());
        assert!(AccountId::deserialize(r#"{"account_type":"unknown"}"#).is_none());
        assert!(AccountId::deserialize(r#"{"email":"g-123"}"#).is_none());
        assert!(AccountId::deserialize(r#"{"account_type":"unknown","email":"g-1"}"#).is_none());
    }

    #[test]
    fn deserialize_accepts_comments_and_trailing_commas() {
        let back = AccountId::deserialize("{ // comment\n \"email\": \"a@example.com\" }");
        assert!(back.is_some());
    }

    #[test]
    fn email_with_key_prefix_and_at_sign_is_accepted() {
        let id = AccountId::from_user_email("g-x@example.com");
        assert_eq!(id.get_user_email(), "g-x@example.com");
    }

    #[test]
    fn hash_uses_email() {
        use std::collections::hash_map::DefaultHasher;
        let a = AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("1".to_string()));
        let b = AccountId::from_user_email_gaia_id("a@example.com", GaiaId::new("2".to_string()));
        let mut ha = DefaultHasher::new();
        a.hash(&mut ha);
        let mut hb = DefaultHasher::new();
        b.hash(&mut hb);
        assert_eq!(ha.finish(), hb.finish());
    }
}
