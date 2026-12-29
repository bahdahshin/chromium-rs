// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/ml_tensor_usage.h`.

use std::collections::BTreeSet;

/// `webnn::MLTensorUsageFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MLTensorUsageFlags {
    /// This tensor may be imported or rented to WebGPU.
    WebGpuInterop,
    /// This tensor can be used with readTensor().
    Read,
    /// This tensor can be used with writeTensor().
    Write,
}

impl MLTensorUsageFlags {
    pub const MIN_VALUE: Self = Self::WebGpuInterop;
    pub const MAX_VALUE: Self = Self::Write;
}

/// `webnn::MLTensorUsage`: a set of flags. The C++ is a `base::EnumSet`. This is
/// the same set, in a `BTreeSet`.
pub type MLTensorUsage = BTreeSet<MLTensorUsageFlags>;
