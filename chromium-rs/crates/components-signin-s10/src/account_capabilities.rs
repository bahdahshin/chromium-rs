// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `AccountCapabilities` that [`AccountInfo`] stores.
//!
//! The capabilities type is `components_url_formatter_s2::account_capabilities::AccountCapabilities`,
//! which holds the server values and the overrides. The trait
//! `AccountCapabilitiesApi` of `components-signin-s5` can only be implemented
//! by a type of this crate or of that crate, so this newtype carries the
//! implementation. It dereferences to the inner value, so every accessor of
//! the inner type is available.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use components_signin_s1::tribool::Tribool;
use components_signin_s5::account_info::AccountCapabilitiesApi;
use components_url_formatter_s2::account_capabilities as inner;

/// `AccountCapabilities`, with the trait that `AccountInfo` needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountCapabilities(pub inner::AccountCapabilities);

impl From<BTreeMap<String, bool>> for AccountCapabilities {
    /// `AccountCapabilities(base::flat_map<std::string, bool>)`.
    fn from(capabilities: BTreeMap<String, bool>) -> Self {
        Self(inner::AccountCapabilities::from(capabilities))
    }
}

impl Deref for AccountCapabilities {
    type Target = inner::AccountCapabilities;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for AccountCapabilities {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AccountCapabilitiesApi for AccountCapabilities {
    fn update_with(&mut self, other: &Self) -> bool {
        self.0.update_with(&other.0)
    }

    fn is_subject_to_enterprise_features(&self) -> Tribool {
        self.0.is_subject_to_enterprise_features()
    }

    fn can_use_edu_features(&self) -> Tribool {
        self.0.can_use_edu_features()
    }

    fn can_have_email_address_displayed(&self) -> Tribool {
        self.0.can_have_email_address_displayed()
    }
}
