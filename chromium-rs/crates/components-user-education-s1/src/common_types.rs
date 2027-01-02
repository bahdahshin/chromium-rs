// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_signals/core/common/common_types.{h,cc}`.

use std::path::PathBuf;

use chromium_base::value::{Dict, Value};
use components_speech_s1::certificate_principal_pattern::CertificatePrincipalPattern;

use crate::signals_constants::names;

/// `PresenceValue`: whether a given signal was found, or why it was not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresenceValue {
    #[default]
    Unspecified,
    AccessDenied,
    NotFound,
    Found,
}

/// `SettingValue`. A Java counterpart is generated for this enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingValue {
    #[default]
    Unknown,
    Disabled,
    Enabled,
}

/// `Agents`: third-party agents whose signals can be collected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agents {
    CrowdStrikeFalcon = 0,
}

impl Agents {
    /// `Agents::kMaxValue`.
    pub const MAX_VALUE: Self = Self::CrowdStrikeFalcon;
}

/// `ExecutableMetadata`: properties of an executable file.
#[derive(Clone, Debug, Default)]
pub struct ExecutableMetadata {
    /// Whether a currently running process was spawned from this file.
    pub is_running: bool,
    /// The SHA-256 hashes of the DER-encoded SPKI structures of the
    /// certificates that signed the executable. These are binary.
    pub public_keys_hashes: Option<Vec<Vec<u8>>>,
    /// Product name of this executable.
    pub product_name: Option<String>,
    /// Version of this executable.
    pub version: Option<String>,
    /// Whether the OS has verified the signing certificate.
    pub is_os_verified: bool,
    /// The subject name of the signing certificate.
    pub subject_name: Option<String>,
}

impl PartialEq for ExecutableMetadata {
    /// `ExecutableMetadata::operator==`. It compares `is_running`,
    /// `public_keys_hashes`, `product_name` and `version` only.
    fn eq(&self, other: &Self) -> bool {
        self.is_running == other.is_running
            && self.public_keys_hashes == other.public_keys_hashes
            && self.product_name == other.product_name
            && self.version == other.version
    }
}

/// `FileSystemItem`: signals collected for one file system object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileSystemItem {
    /// Path to the file system object the signals were collected for.
    pub file_path: PathBuf,
    /// Whether the resource could be found or not.
    pub presence: PresenceValue,
    /// The SHA-256 hash of the file's bytes. Ignored for a directory. Binary.
    pub sha256_hash: Option<Vec<u8>>,
    /// Properties of an executable file, if they were collected.
    pub executable_metadata: Option<ExecutableMetadata>,
}

/// `GetFileSystemInfoOptions`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetFileSystemInfoOptions {
    pub file_path: PathBuf,
    pub compute_sha256: bool,
    pub compute_executable_metadata: bool,
}

/// `CrowdStrikeSignals`: the CrowdStrike agent that is installed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrowdStrikeSignals {
    pub customer_id: String,
    pub agent_id: String,
}

impl CrowdStrikeSignals {
    /// `CrowdStrikeSignals::IsEmpty()`: true when both properties are empty.
    pub fn is_empty(&self) -> bool {
        self.customer_id.is_empty() && self.agent_id.is_empty()
    }

    /// `CrowdStrikeSignals::ToValue()`: a dictionary of the non-empty values,
    /// or `None` when both are empty.
    pub fn to_value(&self) -> Option<Value> {
        if self.is_empty() {
            return None;
        }
        let mut dict = Dict::new();
        if !self.customer_id.is_empty() {
            dict.insert(
                names::CUSTOMER_ID.to_string(),
                Value::String(self.customer_id.clone()),
            );
        }
        if !self.agent_id.is_empty() {
            dict.insert(
                names::AGENT_ID.to_string(),
                Value::String(self.agent_id.clone()),
            );
        }
        Some(Value::Dict(dict))
    }
}

/// `GetCertificateOptions`: the certificate to look for, with a challenge from
/// the server.
#[derive(Clone, Debug, Default)]
pub struct GetCertificateOptions {
    pub issuer_pattern: CertificatePrincipalPattern,
    pub subject_pattern: CertificatePrincipalPattern,
    /// A challenge value from the server to prevent replay attacks. It is
    /// kept as bytes.
    pub challenge: Vec<u8>,
}

/// `IsMatchingCert`: whether two patterns have the same common name, locality,
/// organization and organization unit.
fn is_matching_cert(
    cert: &CertificatePrincipalPattern,
    other_cert: &CertificatePrincipalPattern,
) -> bool {
    cert.common_name() == other_cert.common_name()
        && cert.locality() == other_cert.locality()
        && cert.organization() == other_cert.organization()
        && cert.organization_unit() == other_cert.organization_unit()
}

impl PartialEq for GetCertificateOptions {
    /// `GetCertificateOptions::operator==`.
    fn eq(&self, other: &Self) -> bool {
        is_matching_cert(&self.issuer_pattern, &other.issuer_pattern)
            && is_matching_cert(&self.subject_pattern, &other.subject_pattern)
            && self.challenge == other.challenge
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(common_name: &str) -> CertificatePrincipalPattern {
        CertificatePrincipalPattern::with_fields(
            common_name.to_string(),
            String::new(),
            "Org".to_string(),
            String::new(),
        )
    }

    #[test]
    fn presence_and_setting_defaults() {
        assert_eq!(PresenceValue::default(), PresenceValue::Unspecified);
        assert_eq!(SettingValue::default(), SettingValue::Unknown);
        assert_eq!(Agents::MAX_VALUE, Agents::CrowdStrikeFalcon);
        assert_eq!(Agents::CrowdStrikeFalcon as i32, 0);
    }

    #[test]
    fn file_system_item_defaults() {
        let item = FileSystemItem::default();
        assert_eq!(item.presence, PresenceValue::Unspecified);
        assert!(item.file_path.as_os_str().is_empty());
        assert!(item.sha256_hash.is_none());
        assert!(item.executable_metadata.is_none());
    }

    #[test]
    fn executable_metadata_equality_ignores_os_verified_and_subject() {
        let mut a = ExecutableMetadata {
            version: Some("1.0".to_string()),
            ..Default::default()
        };
        let mut b = a.clone();
        b.is_os_verified = true;
        b.subject_name = Some("Someone".to_string());
        assert_eq!(a, b);
        a.is_running = true;
        assert_ne!(a, b);
    }

    #[test]
    fn executable_metadata_compares_binary_hashes() {
        let a = ExecutableMetadata {
            public_keys_hashes: Some(vec![vec![0xff, 0x00, 0x80]]),
            ..Default::default()
        };
        let b = ExecutableMetadata {
            public_keys_hashes: Some(vec![vec![0xff, 0x00, 0x81]]),
            ..Default::default()
        };
        assert_ne!(a, b);
    }

    #[test]
    fn crowd_strike_is_empty_and_to_value() {
        let empty = CrowdStrikeSignals::default();
        assert!(empty.is_empty());
        assert_eq!(empty.to_value(), None);

        let only_agent = CrowdStrikeSignals {
            customer_id: String::new(),
            agent_id: "agent-1".to_string(),
        };
        assert!(!only_agent.is_empty());
        let value = only_agent.to_value();
        let expected = {
            let mut dict = Dict::new();
            dict.insert("agentId".to_string(), Value::String("agent-1".to_string()));
            Value::Dict(dict)
        };
        assert_eq!(value, Some(expected));

        let both = CrowdStrikeSignals {
            customer_id: "cust".to_string(),
            agent_id: "agent-1".to_string(),
        };
        let Some(Value::Dict(dict)) = both.to_value() else {
            panic!("expected a dictionary");
        };
        assert_eq!(dict.len(), 2);
        assert_eq!(
            dict.get("customerId"),
            Some(&Value::String("cust".to_string()))
        );
    }

    #[test]
    fn certificate_options_compare_patterns_and_challenge() {
        let a = GetCertificateOptions {
            issuer_pattern: pattern("Issuer"),
            subject_pattern: pattern("Subject"),
            challenge: vec![1, 2, 3],
        };
        let mut b = a.clone();
        assert!(a == b);
        b.challenge = vec![1, 2, 4];
        assert!(a != b);
        b = a.clone();
        b.subject_pattern = pattern("Other");
        assert!(a != b);
    }

    #[test]
    fn file_system_info_options_equality() {
        let a = GetFileSystemInfoOptions {
            file_path: PathBuf::from("/tmp/x"),
            compute_sha256: true,
            compute_executable_metadata: false,
        };
        let mut b = a.clone();
        assert_eq!(a, b);
        b.compute_executable_metadata = true;
        assert_ne!(a, b);
    }
}
