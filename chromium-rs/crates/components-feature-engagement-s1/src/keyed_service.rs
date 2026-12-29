// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interface for keyed services, from `components/keyed_service/core/keyed_service.h`.
//!
//! The C++ class has a virtual destructor that deletes the service in its second
//! shutdown pass. In Rust the value is dropped, so no code is needed for that.

/// `KeyedService`: a service that can drop its references in a first shutdown
/// pass, before it is dropped.
pub trait KeyedService {
    /// `KeyedService::Shutdown`. The default does nothing.
    fn shutdown(&mut self) {}
}
