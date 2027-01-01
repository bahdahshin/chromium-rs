// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/profile_metrics/browser_profile_type.{h,cc}`.

use std::any::{Any, TypeId};

/// Stands in for `base::SupportsUserData`: an object that holds data by key.
/// The key of the profile type is the [`TypeId`] of the private data type.
pub trait SupportsUserData {
    /// `SetUserData`: stores `data` under `key`, replacing any data there.
    fn set_user_data(&mut self, key: TypeId, data: Box<dyn Any>);

    /// `GetUserData`: the data stored under `key`, if any.
    fn get_user_data(&self, key: TypeId) -> Option<&dyn Any>;
}

/// `BrowserProfileType`: the type of a browser context, as recorded in metrics.
///
/// The value 5 was `kDeprecatedEphemeralGuest` in C++ and has no enumerator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrowserProfileType {
    Regular = 0,
    Incognito = 1,
    Guest = 2,
    System = 3,
    OtherOffTheRecordProfile = 4,
    EnterpriseIsolated = 6,
    TopChromeWebUIProfile = 7,
}

impl BrowserProfileType {
    /// C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TopChromeWebUIProfile;
}

/// The data that stores the profile type of a browser context.
#[derive(Clone, Copy, Debug)]
struct ProfileTypeUserData {
    browser_context_type: BrowserProfileType,
}

/// `SetBrowserProfileType`: stores the profile type of a browser context.
pub fn set_browser_profile_type(
    browser_context: &mut dyn SupportsUserData,
    type_: BrowserProfileType,
) {
    browser_context.set_user_data(
        TypeId::of::<ProfileTypeUserData>(),
        Box::new(ProfileTypeUserData {
            browser_context_type: type_,
        }),
    );
}

/// `GetBrowserProfileType`: the profile type of a browser context.
///
/// # Panics
///
/// Panics if no type was set. The C++ code does not handle the missing data
/// either, because every browser context gets a type when it is created
/// (`CHECK`).
pub fn get_browser_profile_type(browser_context: &dyn SupportsUserData) -> BrowserProfileType {
    let data = browser_context
        .get_user_data(TypeId::of::<ProfileTypeUserData>())
        .and_then(|data| data.downcast_ref::<ProfileTypeUserData>());
    match data {
        Some(data) => data.browser_context_type,
        None => panic!("every browser context must have a profile type"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// Stores its user data in a map, as `base::SupportsUserData` does.
    #[derive(Default)]
    struct FakeBrowserContext {
        user_data: HashMap<TypeId, Box<dyn Any>>,
    }

    impl SupportsUserData for FakeBrowserContext {
        fn set_user_data(&mut self, key: TypeId, data: Box<dyn Any>) {
            self.user_data.insert(key, data);
        }

        fn get_user_data(&self, key: TypeId) -> Option<&dyn Any> {
            self.user_data.get(&key).map(Box::as_ref)
        }
    }

    #[test]
    fn assignment_and_retrieval() {
        // Every enumerator round-trips. The C++ test also round-trips the value
        // 5, which has no enumerator here.
        for profile_type in [
            BrowserProfileType::Regular,
            BrowserProfileType::Incognito,
            BrowserProfileType::Guest,
            BrowserProfileType::System,
            BrowserProfileType::OtherOffTheRecordProfile,
            BrowserProfileType::EnterpriseIsolated,
            BrowserProfileType::TopChromeWebUIProfile,
        ] {
            let mut browser_context = FakeBrowserContext::default();
            set_browser_profile_type(&mut browser_context, profile_type);
            assert_eq!(profile_type, get_browser_profile_type(&browser_context));
        }
        assert_eq!(
            BrowserProfileType::MAX_VALUE,
            BrowserProfileType::TopChromeWebUIProfile
        );
    }

    #[test]
    #[should_panic(expected = "every browser context must have a profile type")]
    fn missing_type_panics() {
        let browser_context = FakeBrowserContext::default();
        let _ = get_browser_profile_type(&browser_context);
    }
}
