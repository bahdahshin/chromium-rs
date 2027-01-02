// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/isolated_web_apps/types/iwa_version.h` and `.cc`.
//!
//! The dotted version is held in the `base::Version` stand-in of
//! `components-update-client-s1`.

use std::cmp::Ordering;
use std::fmt;

use components_update_client_s1::version::Version;

/// `web_app::IwaVersion::IwaVersionParseError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IwaVersionParseError {
    NoComponents,
    EmptyComponent,
    LeadingZero,
    NonDigit,
    CannotConvertToNumber,
    TooManyComponents,
}

/// `IwaVersion::kMaxNumberOfComponents`.
pub const MAX_NUMBER_OF_COMPONENTS: usize = 4;

/// `web_app::IwaVersion`: a version of an isolated web app, with at most
/// `MAX_NUMBER_OF_COMPONENTS` numbers.
#[derive(Clone, Debug)]
pub struct IwaVersion {
    version: Version,
}

impl IwaVersion {
    /// `IwaVersion::Create(std::string_view)`.
    pub fn create_from_string(version_string: &str) -> Result<IwaVersion, IwaVersionParseError> {
        parse_iwa_version_string(version_string).map(|version| IwaVersion { version })
    }

    /// `IwaVersion::Create(std::vector<uint32_t>)`.
    pub fn create_from_components(
        components: Vec<u32>,
    ) -> Result<IwaVersion, IwaVersionParseError> {
        if components.is_empty() {
            return Err(IwaVersionParseError::NoComponents);
        }
        if components.len() > MAX_NUMBER_OF_COMPONENTS {
            return Err(IwaVersionParseError::TooManyComponents);
        }
        Ok(IwaVersion {
            version: Version::from_components(components),
        })
    }

    /// `GetErrorString`.
    pub fn get_error_string(error: IwaVersionParseError) -> String {
        match error {
            IwaVersionParseError::NoComponents => {
                "A version must consist of at least one number".to_owned()
            }
            IwaVersionParseError::EmptyComponent => {
                "A version component may not be empty".to_owned()
            }
            IwaVersionParseError::NonDigit => {
                "A version component may only contain digits".to_owned()
            }
            IwaVersionParseError::LeadingZero => {
                "A version component may not have leading zeros".to_owned()
            }
            IwaVersionParseError::CannotConvertToNumber => {
                "A version component could not be converted into a number".to_owned()
            }
            IwaVersionParseError::TooManyComponents => {
                format!("A version may not contain more than {MAX_NUMBER_OF_COMPONENTS} components")
            }
        }
    }

    /// `GetString()`.
    pub fn get_string(&self) -> String {
        self.version.get_string()
    }

    /// `version()`: the underlying version.
    pub fn version(&self) -> &Version {
        &self.version
    }
}

/// `ParseIwaVersion(std::string_view)`. An empty string has no components, as
/// `SplitStringPiece` of an empty string gives no pieces.
fn parse_iwa_version_string(version_string: &str) -> Result<Version, IwaVersionParseError> {
    let component_strings: Vec<&str> = if version_string.is_empty() {
        Vec::new()
    } else {
        version_string.split('.').collect()
    };
    if component_strings.is_empty() {
        return Err(IwaVersionParseError::NoComponents);
    }
    if component_strings.len() > MAX_NUMBER_OF_COMPONENTS {
        return Err(IwaVersionParseError::TooManyComponents);
    }
    let mut components: Vec<u32> = Vec::with_capacity(component_strings.len());
    for component in component_strings {
        if component.is_empty() {
            return Err(IwaVersionParseError::EmptyComponent);
        }
        if component.len() > 1 && component.starts_with('0') {
            return Err(IwaVersionParseError::LeadingZero);
        }
        if !component.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(IwaVersionParseError::NonDigit);
        }
        let number: u32 = component
            .parse()
            .map_err(|_| IwaVersionParseError::CannotConvertToNumber)?;
        components.push(number);
    }
    Ok(Version::from_components(components))
}

impl PartialEq for IwaVersion {
    /// Versions are equal when they compare equal, so "1.2" equals "1.2.0".
    fn eq(&self, other: &Self) -> bool {
        self.version.compare(&other.version) == Ordering::Equal
    }
}

impl Eq for IwaVersion {}

impl PartialOrd for IwaVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for IwaVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.version.compare(&other.version)
    }
}

impl fmt::Display for IwaVersion {
    /// `operator<<(std::ostream&, const IwaVersion&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.get_string())
    }
}
