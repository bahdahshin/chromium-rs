// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/`: the event and client types, the
//! feature parameters, and the enums.
//!
//! The C++ `COMPONENT_EXPORT` macros and the codegen'd builder classes are not
//! ported: builders are generated from XML, which this crate does not have.

pub mod enums;
pub mod event;
pub mod structured_metrics_client;
pub mod structured_metrics_features;
