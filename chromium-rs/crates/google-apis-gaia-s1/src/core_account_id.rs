// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/core_account_id.h` and `google_apis/gaia/core_account_id.cc`:
//! the identifier of an account for interaction with Gaia.
//!
//! Do not store a [`CoreAccountId`] as a persistent identifier. The string
//! form of an account ID can change on start-up.

use std::fmt;

use crate::gaia_id::GaiaId;

/// The identifier of an account for interaction with Gaia. An empty value
/// means no account.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CoreAccountId {
    id: String,
}

/// Returns whether the string looks like an email. The test is crude: it only
/// checks whether the string includes an `@`.
fn is_email_string(string: &str) -> bool {
    string.contains('@')
}

impl CoreAccountId {
    /// Create a CoreAccountId from a Gaia ID. Returns an empty CoreAccountId if
    /// `gaia_id` is empty.
    pub fn from_gaia_id(gaia_id: &GaiaId) -> CoreAccountId {
        if gaia_id.empty() {
            return CoreAccountId::default();
        }
        CoreAccountId::from_string(gaia_id.as_str())
    }

    /// Create a CoreAccountId object from an email of a robot account. Returns
    /// an empty CoreAccountId if `robot_email` is empty.
    pub fn from_robot_email(robot_email: &str) -> CoreAccountId {
        if robot_email.is_empty() {
            return CoreAccountId::default();
        }
        CoreAccountId::from_string(robot_email)
    }

    /// Create a CoreAccountId object from an email. Returns an empty
    /// CoreAccountId if `email` is empty. Only on ChromeOS.
    pub fn from_email(email: &str) -> CoreAccountId {
        if email.is_empty() {
            return CoreAccountId::default();
        }
        CoreAccountId::from_string(email)
    }

    /// Create a CoreAccountId object from a string that was serialized via
    /// [`CoreAccountId::as_str`]. The C++ `FromString()`.
    pub fn from_string(value: &str) -> CoreAccountId {
        CoreAccountId {
            id: value.to_string(),
        }
    }

    /// Checks if the account is valid or not. The C++ `empty()`.
    pub fn empty(&self) -> bool {
        self.id.is_empty()
    }

    /// Returns true if this CoreAccountId was created from an email. Returns
    /// false if it is empty. The C++ `IsEmail()`.
    pub fn is_email(&self) -> bool {
        is_email_string(&self.id)
    }

    /// Returns the string representation of a CoreAccountId. The C++
    /// `ToString()`.
    pub fn as_str(&self) -> &str {
        &self.id
    }
}

impl fmt::Display for CoreAccountId {
    /// The C++ `operator<<`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id)
    }
}

/// Returns the values of the account IDs in a vector. Useful especially for
/// logs. The C++ `ToStringList()`.
pub fn to_string_list(account_ids: &[CoreAccountId]) -> Vec<String> {
    account_ids
        .iter()
        .map(|account_id| account_id.as_str().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let id = CoreAccountId::default();
        assert!(id.empty());
        assert!(!id.is_email());
        assert_eq!(id.as_str(), "");
    }

    #[test]
    fn from_gaia_id_keeps_the_text() {
        let id = CoreAccountId::from_gaia_id(&GaiaId::new("1234".to_string()));
        assert!(!id.empty());
        assert!(!id.is_email());
        assert_eq!(id.as_str(), "1234");
    }

    #[test]
    fn from_gaia_id_of_empty_is_empty() {
        assert!(CoreAccountId::from_gaia_id(&GaiaId::default()).empty());
    }

    #[test]
    fn from_email_and_robot_email_are_emails() {
        let email = CoreAccountId::from_email("user@example.com");
        assert!(email.is_email());
        assert_eq!(email.as_str(), "user@example.com");
        let robot = CoreAccountId::from_robot_email("robot@example.gserviceaccount.com");
        assert!(robot.is_email());
    }

    #[test]
    fn from_empty_text_is_empty() {
        assert!(CoreAccountId::from_email("").empty());
        assert!(CoreAccountId::from_robot_email("").empty());
        assert!(CoreAccountId::from_string("").empty());
    }

    #[test]
    fn string_list_keeps_order() {
        let ids = vec![
            CoreAccountId::from_string("a@b"),
            CoreAccountId::from_string("123"),
        ];
        assert_eq!(
            to_string_list(&ids),
            vec!["a@b".to_string(), "123".to_string()]
        );
        assert_eq!(to_string_list(&[]), Vec::<String>::new());
    }
}
