// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/hls/parse_status.h`.
//!
//! The codes and the traits are those of `sql-s2`, which has the complete
//! port of this header (`sql_s2::hls_parse_status`), because the HLS
//! variable dictionary there needs them. This module gives them the names of
//! this header.

use media_base_s4::status::{StatusGroupType, TypedStatusTraits};

pub use sql_s2::hls_parse_status::{ParseStatusCode, ParseStatusTraits};

/// `hls::ParseStatus`: `TypedStatus<ParseStatusTraits>`.
pub type ParseStatus = media_base_s4::status::TypedStatus<ParseStatusTraits>;

/// `ParseStatusTraits::Group()`: the group name of the status codes.
pub fn group() -> StatusGroupType {
    <ParseStatusTraits as TypedStatusTraits>::group()
}

/// `ParseStatusTraits::ReadableCodeName(code)`: the name of the code, as
/// written in the C++ enum. `None` is not returned for any code of
/// `ParseStatusCode`.
pub fn readable_code_name(code: ParseStatusCode) -> Option<&'static str> {
    <ParseStatusTraits as TypedStatusTraits>::readable_code_name(code)
}
