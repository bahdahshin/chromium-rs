// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/auth_hub_common.h`.
//!
//! `AuthEnginesMap` holds the engines without owning them, as the C++
//! `raw_ptr` does, so it borrows them for `'a`.

use std::collections::BTreeMap;

use chromeos_ash_s10::common_types::AshAuthFactor;
use chromeos_ash_s13::auth_factor_engine::AuthFactorEngine;

/// `ash::AuthEnginesMap`: the engine of each factor. The engines are not owned.
pub type AuthEnginesMap<'a> = BTreeMap<AshAuthFactor, &'a mut dyn AuthFactorEngine>;

/// `ash::AuthHubConnector`. The C++ class is abstract with one pure virtual
/// method, so it is a trait.
pub trait AuthHubConnector {
    /// `GetEngine`: the engine for `factor`, or `None` where the C++ returns
    /// a null pointer.
    fn get_engine(&mut self, factor: AshAuthFactor) -> Option<&mut dyn AuthFactorEngine>;
}
