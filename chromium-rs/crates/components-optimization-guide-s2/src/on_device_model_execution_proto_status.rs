// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/optimization_guide/core/model_execution/on_device_model_execution_proto_status.h`.

/// The result of an operation on a proto field of an on-device model
/// execution message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProtoStatus {
    Ok = 0,
    Error = 1,
}
