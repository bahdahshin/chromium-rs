// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_config.h` and `media/base/cdm_config.cc`.

use std::fmt;

/// `media::CdmConfig`: the settings of a CDM.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CdmConfig {
    /// The key system used for creating the CDM.
    pub key_system: String,
    /// Allows access to a distinctive identifier.
    pub allow_distinctive_identifier: bool,
    /// Allows access to persistent state.
    pub allow_persistent_state: bool,
    /// Uses hardware-secure codecs. Can only be set on platforms that support
    /// hardware secure decoding.
    pub use_hw_secure_codecs: bool,
}

/// `operator<<(std::ostream&, const CdmConfig&)`. The booleans are written as
/// `0` and `1`, as a C++ stream does without `boolalpha`.
impl fmt::Display for CdmConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{key_system={}, allow_distinctive_identifier={}, allow_persistent_state={}, use_hw_secure_codecs={}}}",
            self.key_system,
            u8::from(self.allow_distinctive_identifier),
            u8::from(self.allow_persistent_state),
            u8::from(self.use_hw_secure_codecs),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_writes_booleans_as_numbers() {
        let config = CdmConfig {
            key_system: "com.example".to_owned(),
            allow_persistent_state: true,
            ..CdmConfig::default()
        };
        assert_eq!(
            config.to_string(),
            "{key_system=com.example, allow_distinctive_identifier=0, allow_persistent_state=1, use_hw_secure_codecs=0}"
        );
    }
}
