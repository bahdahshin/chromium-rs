// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/auth_factors_configuration.{h,cc}`.
//!
//! Differences from the C++:
//! - `cryptohome::AuthFactorsSet` is a `base::EnumSet`. Here it is a `BTreeSet`.
//! - The C++ sorts with `std::sort`, which is not stable. This port sorts with a
//!   stable sort, so factors with the same label keep their input order. The C++
//!   order for such ties is not specified.

use std::collections::BTreeSet;

use chromeos_ash_s2::auth_factor::{AuthFactor, AuthFactorType};

/// `ash::AuthFactorsConfiguration`.
#[derive(Clone, Debug, Default)]
pub struct AuthFactorsConfiguration {
    configured_factors: Vec<AuthFactor>,
    supported_factors: BTreeSet<AuthFactorType>,
}

impl AuthFactorsConfiguration {
    /// `AuthFactorsConfiguration(configured_factors, supported_factors)`. The
    /// configured factors are sorted by their label.
    pub fn new(
        mut configured_factors: Vec<AuthFactor>,
        supported_factors: BTreeSet<AuthFactorType>,
    ) -> Self {
        configured_factors
            .sort_by(|lhs, rhs| lhs.r#ref().label().value().cmp(rhs.r#ref().label().value()));
        Self {
            configured_factors,
            supported_factors,
        }
    }

    /// `GetConfiguredFactors()`.
    pub fn get_configured_factors(&self) -> &[AuthFactor] {
        &self.configured_factors
    }

    /// `get_supported_factors()`.
    pub fn get_supported_factors(&self) -> BTreeSet<AuthFactorType> {
        self.supported_factors.clone()
    }

    /// `HasConfiguredFactor(type)`: true when at least one factor of `type` is
    /// configured.
    pub fn has_configured_factor(&self, factor_type: AuthFactorType) -> bool {
        self.find_factor_by_type(factor_type).is_some()
    }

    /// `FindFactorByType(type)`: the first configured factor of `type`, in the
    /// sorted order.
    pub fn find_factor_by_type(&self, factor_type: AuthFactorType) -> Option<&AuthFactor> {
        self.configured_factors
            .iter()
            .find(|factor| factor.r#ref().r#type() == factor_type)
    }
}
