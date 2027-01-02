// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/session/arc_instance_mode.{h,cc}`.

use std::fmt;

/// `arc::ArcInstanceMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArcInstanceMode {
    /// Instance running starting on login screen. We're planning to expand its
    /// usage. cf) b/62701318.
    MiniInstance,
    /// Fully set up instance. Specifically, it should support Mojo connection.
    FullInstance,
}

impl ArcInstanceMode {
    /// The name of the C++ enumerator, as `ArcInstanceModeToString` returns it.
    pub fn name(self) -> &'static str {
        match self {
            Self::MiniInstance => "MINI_INSTANCE",
            Self::FullInstance => "FULL_INSTANCE",
        }
    }
}

impl fmt::Display for ArcInstanceMode {
    /// `operator<<(std::ostream&, ArcInstanceMode)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `operator<<(std::ostream&, std::optional<ArcInstanceMode>)`: the name of
/// the mode, or `(nullopt)`.
pub fn optional_mode_to_string(mode: Option<ArcInstanceMode>) -> String {
    match mode {
        Some(mode) => mode.name().to_owned(),
        None => "(nullopt)".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test that ArcInstanceMode can be logged.
    #[test]
    fn test_logging() {
        let mini = ArcInstanceMode::MiniInstance.to_string();
        assert!(!mini.is_empty());
        let full = ArcInstanceMode::FullInstance.to_string();
        assert!(!full.is_empty());
        assert_ne!(mini, full);
        // The C++ test also streams `static_cast<ArcInstanceMode>(-1)`, which
        // logs an empty string. Safe Rust has no value outside the two
        // enumerators, so that case cannot be built.
    }

    // Test that std::optional<ArcInstanceMode> can be logged too.
    #[test]
    fn test_logging_with_optional() {
        let nullopt = optional_mode_to_string(None);
        assert!(!nullopt.is_empty());
        let non_nullopt = optional_mode_to_string(Some(ArcInstanceMode::MiniInstance));
        assert!(!non_nullopt.is_empty());
        assert_ne!(nullopt, non_nullopt);
        let value = ArcInstanceMode::MiniInstance.to_string();
        assert!(!value.is_empty());
        assert_eq!(non_nullopt, value);
    }
}
