// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/credential_manager_types.h`
//! and `.cc`.

use std::fmt;

use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// `kMaxFederations`.
pub const MAX_FEDERATIONS: usize = 50;

/// `CredentialType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CredentialType {
    #[default]
    Empty,
    Password,
    Federated,
}

impl CredentialType {
    /// `CREDENTIAL_TYPE_LAST`.
    pub const LAST: Self = Self::Federated;
}

/// `CredentialManagerError`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CredentialManagerError {
    #[default]
    Success,
    PendingRequest,
    PasswordStoreUnavailable,
    Unknown,
}

/// `CredentialMediationRequirement`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CredentialMediationRequirement {
    #[default]
    Optional,
    Silent,
    Required,
    Conditional,
}

impl CredentialMediationRequirement {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Conditional;
}

/// `CredentialTypeToString`: the name of the value, as C++ prints it.
pub fn credential_type_to_string(value: CredentialType) -> String {
    match value {
        CredentialType::Empty => "CredentialType::CREDENTIAL_TYPE_EMPTY",
        CredentialType::Password => "CredentialType::CREDENTIAL_TYPE_PASSWORD",
        CredentialType::Federated => "CredentialType::CREDENTIAL_TYPE_FEDERATED",
    }
    .to_owned()
}

impl fmt::Display for CredentialType {
    /// `operator<<(std::ostream&, CredentialType)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&credential_type_to_string(*self))
    }
}

/// `CredentialInfo`: a credential that the Credential Management API returns.
#[derive(Clone, Debug, Default)]
pub struct CredentialInfo {
    pub credential_type: CredentialType,
    /// An identifier (username, email address, etc). Corresponds to
    /// WebCredential's id property. UTF-16.
    pub id: Option<Vec<u16>>,
    /// A user-friendly name ("Jane Doe"). Corresponds to WebCredential's name
    /// property. UTF-16.
    pub name: Option<Vec<u16>>,
    /// The address of this credential's icon (e.g. the user's avatar).
    /// Corresponds to WebCredential's icon property.
    pub icon: GURL,
    /// Corresponds to WebPasswordCredential's password property. UTF-16.
    pub password: Option<Vec<u16>>,
    /// Corresponds to WebFederatedCredential's provider property.
    pub federation: SchemeHostPort,
}

impl CredentialInfo {
    /// The constructor with all fields. The C++ then clears `password` and
    /// `federation` for some types, by assigning to its parameters after they
    /// have been moved into the members. That has no effect on the object, so
    /// this port does not repeat it: the fields are stored as given.
    pub fn new(
        credential_type: CredentialType,
        id: Option<Vec<u16>>,
        name: Option<Vec<u16>>,
        icon: GURL,
        password: Option<Vec<u16>>,
        federation: SchemeHostPort,
    ) -> Self {
        Self {
            credential_type,
            id,
            name,
            icon,
            password,
            federation,
        }
    }
}

impl PartialEq for CredentialInfo {
    /// `CredentialInfo::operator==`. The federations are compared by their
    /// serialized form.
    fn eq(&self, rhs: &Self) -> bool {
        self.credential_type == rhs.credential_type
            && self.id == rhs.id
            && self.name == rhs.name
            && self.icon == rhs.icon
            && self.password == rhs.password
            && self.federation.serialize() == rhs.federation.serialize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_type_names() {
        assert_eq!(
            credential_type_to_string(CredentialType::Password),
            "CredentialType::CREDENTIAL_TYPE_PASSWORD"
        );
        assert_eq!(
            CredentialType::Federated.to_string(),
            "CredentialType::CREDENTIAL_TYPE_FEDERATED"
        );
    }

    #[test]
    fn default_credential_info_is_empty() {
        let info = CredentialInfo::default();
        assert_eq!(info.credential_type, CredentialType::Empty);
        assert_eq!(info.id, None);
        assert_eq!(info.password, None);
        assert_eq!(info, CredentialInfo::default());
    }

    #[test]
    fn new_keeps_the_fields() {
        let info = CredentialInfo::new(
            CredentialType::Password,
            Some(vec![0x61]),
            None,
            GURL::default(),
            Some(vec![0x62]),
            SchemeHostPort::default(),
        );
        assert_eq!(info.password, Some(vec![0x62]));
        assert_ne!(info, CredentialInfo::default());
    }
}
