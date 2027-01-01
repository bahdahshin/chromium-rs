// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/installability_error.h` and `.cc`.

use std::fmt;

/// `content::InstallabilityErrorArgument`: a name and value of an error
/// argument.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstallabilityErrorArgument {
    /// The name of the argument.
    pub name: String,
    /// The value of the argument.
    pub value: String,
}

impl InstallabilityErrorArgument {
    /// `InstallabilityErrorArgument::InstallabilityErrorArgument`.
    pub fn new(name: String, value: String) -> Self {
        InstallabilityErrorArgument { name, value }
    }
}

/// `content::InstallabilityError`: an error found when checking whether a page
/// is installable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstallabilityError {
    /// The ID of the error.
    pub error_id: String,
    /// The arguments of the error.
    pub installability_error_arguments: Vec<InstallabilityErrorArgument>,
}

impl InstallabilityError {
    /// `InstallabilityError::InstallabilityError(std::string error_id)`.
    pub fn new(error_id: String) -> Self {
        InstallabilityError {
            error_id,
            installability_error_arguments: Vec::new(),
        }
    }
}

/// `operator<<(std::ostream&, const InstallabilityError&)`: `[id, name=value...]`.
impl fmt::Display for InstallabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}", self.error_id)?;
        for arg in &self.installability_error_arguments {
            write!(f, ", {}={}", arg.name, arg.value)?;
        }
        write!(f, "]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_the_id_and_the_arguments() {
        let mut error = InstallabilityError::new("manifest-missing".to_string());
        assert_eq!(error.to_string(), "[manifest-missing]");
        error
            .installability_error_arguments
            .push(InstallabilityErrorArgument::new(
                "name".to_string(),
                "app".to_string(),
            ));
        error
            .installability_error_arguments
            .push(InstallabilityErrorArgument::new(
                "size".to_string(),
                "64".to_string(),
            ));
        assert_eq!(error.to_string(), "[manifest-missing, name=app, size=64]");
    }

    #[test]
    fn equality_compares_the_arguments() {
        let first = InstallabilityError::new("id".to_string());
        let mut second = InstallabilityError::new("id".to_string());
        assert_eq!(first, second);
        second
            .installability_error_arguments
            .push(InstallabilityErrorArgument::default());
        assert_ne!(first, second);
    }
}
