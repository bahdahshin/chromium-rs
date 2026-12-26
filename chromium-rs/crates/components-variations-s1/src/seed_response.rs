// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/seed_response.{h,cc}`.

use chromium_base::time::Time;

/// Data received when downloading the seed: `data` is the response body, while
/// the other fields come from headers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeedResponse {
    pub data: Vec<u8>,
    pub signature: String,
    pub country: String,
    pub geo_level1: String,
    /// The variations-server-provided time when the response was sent, from the
    /// HTTP "Date" header.
    pub date: Time,
    pub is_gzip_compressed: bool,
}
