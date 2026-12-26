// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/gaia_id.h` and `google_apis/gaia/gaia_id.cc`: the
//! identifier of a Google account, which is a string of digits.

use std::fmt;

/// The Gaia ID of an account. An empty value means no account.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GaiaId {
    id: String,
}

impl GaiaId {
    /// Creates a Gaia ID from its text. The text is not checked.
    pub fn new(value: String) -> GaiaId {
        GaiaId { id: value }
    }

    /// Returns true if the ID is empty. The C++ `empty()`.
    pub fn empty(&self) -> bool {
        self.id.is_empty()
    }

    /// Returns the text of the ID. The C++ `ToString()`.
    pub fn as_str(&self) -> &str {
        &self.id
    }

    /// The bytes that the text has allocated, for estimates of memory use.
    pub fn text_capacity(&self) -> usize {
        self.id.capacity()
    }
}

impl fmt::Display for GaiaId {
    /// The C++ `operator<<`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let id = GaiaId::default();
        assert!(id.empty());
        assert_eq!(id.as_str(), "");
    }

    #[test]
    fn new_keeps_text() {
        let id = GaiaId::new("1234567890".to_string());
        assert!(!id.empty());
        assert_eq!(id.as_str(), "1234567890");
        assert_eq!(id.to_string(), "1234567890");
    }

    #[test]
    fn ordering_and_equality_follow_the_text() {
        let a = GaiaId::new("1".to_string());
        let b = GaiaId::new("2".to_string());
        assert!(a < b);
        assert_eq!(a, GaiaId::new("1".to_string()));
        assert_ne!(a, b);
    }
}
