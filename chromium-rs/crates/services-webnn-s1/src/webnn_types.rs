// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/webnn_types.h`.

/// Index into `GraphInfo.operands`. C++ `base::StrongAlias<uint32_t>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperandId(pub u32);

/// Index into `GraphInfo.operations`.
pub type OperationId = usize;
