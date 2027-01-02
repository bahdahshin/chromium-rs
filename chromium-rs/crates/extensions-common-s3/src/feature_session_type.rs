// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/features/feature_session_type.{h,cc}`, and the
//! `extensions::mojom::FeatureSessionType` enum of `feature_session_type.mojom`,
//! which no crate has, so it is written here.
//!
//! The current session type is kept per thread, as the C++ keeps it in a global.
//! [`ScopedCurrentFeatureSessionType`] stands for the `base::AutoReset` that the
//! C++ returns in a `std::unique_ptr`.

use std::cell::Cell;

/// `extensions::mojom::FeatureSessionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FeatureSessionType {
    /// Initial session state, before a user logs in.
    Initial = 0,
    /// A session type that cannot be used with a feature's session types.
    Unknown = 1,
    /// A regular user session.
    Regular = 2,
    /// A kiosk app session.
    Kiosk = 3,
    /// A kiosk app session that was launched from the login screen.
    AutolaunchedKiosk = 4,
}

/// `kDefaultSessionType`.
const DEFAULT_SESSION_TYPE: FeatureSessionType = FeatureSessionType::Initial;

thread_local! {
    static CURRENT_SESSION_TYPE: Cell<FeatureSessionType> = const { Cell::new(DEFAULT_SESSION_TYPE) };
}

/// `GetCurrentFeatureSessionType()`.
pub fn get_current_feature_session_type() -> FeatureSessionType {
    CURRENT_SESSION_TYPE.with(Cell::get)
}

/// `SetCurrentFeatureSessionType(session_type)`.
///
/// # Panics
///
/// Panics if the session type was already set to another value, as the C++
/// `CHECK` does.
pub fn set_current_feature_session_type(session_type: FeatureSessionType) {
    CURRENT_SESSION_TYPE.with(|current| {
        let value = current.get();
        assert!(
            value == DEFAULT_SESSION_TYPE || session_type == value,
            "{value:?} to {session_type:?}"
        );
        // Write only a new value, as the C++ does.
        if session_type != value {
            current.set(session_type);
        }
    });
}

/// `ScopedCurrentFeatureSessionType(session_type)`: sets the session type
/// until the guard is dropped, then puts back the default.
#[derive(Debug)]
pub struct ScopedCurrentFeatureSessionType {
    previous: FeatureSessionType,
}

impl ScopedCurrentFeatureSessionType {
    /// # Panics
    ///
    /// Panics if the session type is not the default, as the C++ `CHECK_EQ`
    /// does.
    pub fn new(session_type: FeatureSessionType) -> Self {
        CURRENT_SESSION_TYPE.with(|current| {
            let previous = current.get();
            assert_eq!(
                previous, DEFAULT_SESSION_TYPE,
                "the session type must be the default"
            );
            current.set(session_type);
            Self { previous }
        })
    }
}

impl Drop for ScopedCurrentFeatureSessionType {
    /// `base::AutoReset` restores the value it saved.
    fn drop(&mut self) {
        CURRENT_SESSION_TYPE.with(|current| current.set(self.previous));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_session_type_is_initial() {
        assert_eq!(
            FeatureSessionType::Initial,
            get_current_feature_session_type()
        );
    }

    #[test]
    fn mojom_values_are_in_order() {
        assert_eq!(0, FeatureSessionType::Initial as i32);
        assert_eq!(1, FeatureSessionType::Unknown as i32);
        assert_eq!(2, FeatureSessionType::Regular as i32);
        assert_eq!(3, FeatureSessionType::Kiosk as i32);
        assert_eq!(4, FeatureSessionType::AutolaunchedKiosk as i32);
    }

    #[test]
    fn set_once_then_same_value_is_allowed() {
        set_current_feature_session_type(FeatureSessionType::Regular);
        assert_eq!(
            FeatureSessionType::Regular,
            get_current_feature_session_type()
        );
        set_current_feature_session_type(FeatureSessionType::Regular);
        assert_eq!(
            FeatureSessionType::Regular,
            get_current_feature_session_type()
        );
    }

    #[test]
    #[should_panic(expected = "to")]
    fn set_to_another_value_panics() {
        set_current_feature_session_type(FeatureSessionType::Kiosk);
        set_current_feature_session_type(FeatureSessionType::Regular);
    }

    #[test]
    fn scoped_session_type_restores_the_default() {
        {
            let _scoped = ScopedCurrentFeatureSessionType::new(FeatureSessionType::Kiosk);
            assert_eq!(
                FeatureSessionType::Kiosk,
                get_current_feature_session_type()
            );
        }
        assert_eq!(
            FeatureSessionType::Initial,
            get_current_feature_session_type()
        );
    }
}
