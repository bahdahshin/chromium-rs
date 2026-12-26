// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/regulatory_extension_type.h`.

/// `RegulatoryExtensionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RegulatoryExtensionType {
    Default = 0,
    AndroidEea = 1,
}

impl RegulatoryExtensionType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AndroidEea;
}
