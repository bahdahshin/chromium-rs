// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/auth_factor_engine_factory.h`.
//!
//! The C++ class is an interface with two pure virtual methods, so it is a
//! trait. `AuthFactorEngine` is declared in another header that is in no crate,
//! so the trait names it as the associated type `Engine`.

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthHubMode};

/// `ash::AuthFactorEngineFactory`.
pub trait AuthFactorEngineFactory {
    /// The engine type, `AuthFactorEngine` in C++.
    type Engine: ?Sized;

    /// `GetFactor()`: the factor type that the created engine supports.
    fn get_factor(&self) -> AshAuthFactor;

    /// `CreateEngine(mode)`: an engine configured for `mode`, or `None` when the
    /// factor is not supported in `mode`. Callers must not pass `AuthHubMode::None`.
    fn create_engine(&self, mode: AuthHubMode) -> Option<Box<Self::Engine>>;
}
