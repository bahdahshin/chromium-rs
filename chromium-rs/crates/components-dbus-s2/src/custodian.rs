// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/custodian.h` and `.cc`.
//!
//! The C++ constructor without a GAIA ID uses an empty one, as
//! [`Custodian::new`] does.

use google_apis_gaia_s1::gaia_id::GaiaId;

/// A custodian of a supervised user: a parent or a guardian.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Custodian {
    name: String,
    email_address: String,
    obfuscated_gaia_id: GaiaId,
    profile_image_url: String,
}

impl Custodian {
    /// Creates a custodian without a GAIA ID, whose ID is empty.
    pub fn new(name: &str, email_address: &str, profile_image_url: &str) -> Self {
        Self::with_gaia_id(name, email_address, GaiaId::default(), profile_image_url)
    }

    /// Creates a custodian with a GAIA ID.
    pub fn with_gaia_id(
        name: &str,
        email_address: &str,
        obfuscated_gaia_id: GaiaId,
        profile_image_url: &str,
    ) -> Self {
        Self {
            name: name.to_string(),
            email_address: email_address.to_string(),
            obfuscated_gaia_id,
            profile_image_url: profile_image_url.to_string(),
        }
    }

    /// Returns the name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the email address.
    pub fn email_address(&self) -> &str {
        &self.email_address
    }

    /// Returns the obfuscated GAIA ID.
    pub fn obfuscated_gaia_id(&self) -> &GaiaId {
        &self.obfuscated_gaia_id
    }

    /// Returns the URL of the profile image.
    pub fn profile_image_url(&self) -> &str {
        &self.profile_image_url
    }
}
