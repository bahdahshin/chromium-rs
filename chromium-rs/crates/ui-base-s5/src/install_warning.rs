// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions::InstallWarning`: a warning about an extension's manifest.

/// A warning found while installing an extension.
#[derive(Clone, Debug, Default)]
pub struct InstallWarning {
    /// The human-friendly message.
    pub message: String,
    /// Optional: the incorrect key in the manifest, such as "permissions".
    pub key: String,
    /// Optional: the incorrect part of a key, such as an unknown permission.
    pub specific: String,
}

impl InstallWarning {
    pub fn new(message: &str) -> Self {
        Self {
            message: message.to_string(),
            ..Self::default()
        }
    }

    pub fn with_key(message: &str, key: &str) -> Self {
        Self {
            message: message.to_string(),
            key: key.to_string(),
            ..Self::default()
        }
    }

    pub fn with_key_and_specific(message: &str, key: &str, specific: &str) -> Self {
        Self {
            message: message.to_string(),
            key: key.to_string(),
            specific: specific.to_string(),
        }
    }
}

impl PartialEq for InstallWarning {
    /// Only the message is compared. The key and the specific part appear in it.
    fn eq(&self, other: &Self) -> bool {
        self.message == other.message
    }
}

/// `PrintTo`: the text that test failures show for a warning.
pub fn print_to(warning: &InstallWarning) -> String {
    format!("InstallWarning(\"{}\")", warning.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_string_views() {
        let mut values = String::from("messagekeyspecific");
        let warning = InstallWarning::with_key_and_specific(
            values.get(0..7).unwrap_or(""),
            values.get(7..10).unwrap_or(""),
            values.get(10..).unwrap_or(""),
        );
        values = "x".repeat(values.len());
        assert_eq!(values.len(), 18);
        assert_eq!("message", warning.message);
        assert_eq!("key", warning.key);
        assert_eq!("specific", warning.specific);
    }

    #[test]
    fn equality_uses_only_the_message() {
        let a = InstallWarning::with_key("m", "k1");
        let b = InstallWarning::with_key_and_specific("m", "k2", "s");
        assert_eq!(a, b);
        assert_ne!(a, InstallWarning::new("other"));
    }

    #[test]
    fn print_to_shows_message() {
        assert_eq!(
            "InstallWarning(\"hello\")",
            print_to(&InstallWarning::new("hello"))
        );
    }
}
