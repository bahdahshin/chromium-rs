// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/filters/hints_component_info.h`.

use std::path::PathBuf;

use components_update_client_s1::version::Version;

/// `HintsComponentInfo`: the version and the file of a hints component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HintsComponentInfo {
    /// The version of the hints content.
    pub version: Version,
    /// The path to the file containing the hints protobuf file.
    pub path: PathBuf,
}

impl HintsComponentInfo {
    /// `HintsComponentInfo(version, path)`.
    pub fn new(version: Version, path: PathBuf) -> Self {
        Self { version, path }
    }
}
