// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `media/formats/hls/types.h` that the variable dictionary uses:
//! [`VariableName`]. The other types of `types.h` are not ported here.

use media_base_s4::status::TypedStatus;

use crate::hls_parse_status::{ParseStatus, ParseStatusCode, ParseStatusTraits};
use crate::hls_source_string::SourceString;

/// `types::VariableName`: the name of a variable, made of ASCII letters, digits,
/// `_` and `-`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariableName {
    /// `name_`.
    name: Vec<u8>,
}

impl VariableName {
    /// `VariableName::Parse(SourceString)`: the whole string must match
    /// `[a-zA-Z0-9_-]+`.
    pub fn parse(source: SourceString<'_>) -> Result<Self, ParseStatus> {
        let text = source.str();
        let valid = !text.is_empty()
            && text
                .iter()
                .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
        if !valid {
            return Err(TypedStatus::<ParseStatusTraits>::from_code(
                ParseStatusCode::MalformedVariableName,
            ));
        }
        Ok(Self {
            name: text.to_vec(),
        })
    }

    /// `VariableName::GetName`.
    pub fn name(&self) -> &[u8] {
        &self.name
    }
}
