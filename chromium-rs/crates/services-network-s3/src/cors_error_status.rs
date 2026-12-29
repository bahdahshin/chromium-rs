// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/cors/cors_error_status.h` and `.cc`.

use std::fmt;

use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::services::network::public::mojom::cors::CorsError;
use chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace;

/// `network::CorsErrorStatus`, type-mapped to `network::mojom::CorsErrorStatus`.
///
/// The fields are as in the C++ struct. Copying and moving are as in C++.
/// Equality ignores `issue_id`, as in C++.
#[derive(Clone, Debug)]
pub struct CorsErrorStatus {
    pub cors_error: CorsError,
    pub failed_parameter: String,
    pub resource_address_space: IPAddressSpace,
    pub inconsistent_address_space: IPAddressSpace,
    pub has_authorization_covered_by_wildcard_on_preflight: bool,
    pub issue_id: UnguessableToken,
}

impl CorsErrorStatus {
    /// `CorsErrorStatus(CorsError)`.
    pub fn new(cors_error: CorsError) -> Self {
        Self {
            cors_error,
            ..Self::for_deserialization()
        }
    }

    /// `CorsErrorStatus(CorsError, const std::string& failed_parameter)`.
    pub fn with_failed_parameter(cors_error: CorsError, failed_parameter: &str) -> Self {
        Self {
            cors_error,
            failed_parameter: failed_parameter.to_string(),
            ..Self::for_deserialization()
        }
    }

    /// `CorsErrorStatus(CorsError, IPAddressSpace resource_address_space)`, for
    /// Local Network Access errors.
    pub fn with_resource_address_space(
        cors_error: CorsError,
        resource_address_space: IPAddressSpace,
    ) -> Self {
        Self {
            cors_error,
            resource_address_space,
            ..Self::for_deserialization()
        }
    }

    /// `CorsErrorStatus(CorsError, IPAddressSpace, IPAddressSpace)`, for Local
    /// Network Access errors.
    pub fn with_inconsistent_address_space(
        cors_error: CorsError,
        resource_address_space: IPAddressSpace,
        inconsistent_address_space: IPAddressSpace,
    ) -> Self {
        Self {
            cors_error,
            resource_address_space,
            inconsistent_address_space,
            ..Self::for_deserialization()
        }
    }

    /// `CorsErrorStatus(mojo::DefaultConstruct::Tag)`. The C++ value is
    /// meaningless and is overridden at once by the caller: `cors_error` is
    /// `kMaxValue`. The `issue_id` is random, as in C++.
    pub fn for_deserialization() -> Self {
        Self {
            cors_error: CorsError::kMaxValue,
            failed_parameter: String::new(),
            resource_address_space: IPAddressSpace::kUnknown,
            inconsistent_address_space: IPAddressSpace::kUnknown,
            has_authorization_covered_by_wildcard_on_preflight: false,
            issue_id: UnguessableToken::create(&SystemRandom),
        }
    }
}

impl PartialEq for CorsErrorStatus {
    /// `CorsErrorStatus::operator==`. The `issue_id` is not relevant for equality.
    fn eq(&self, rhs: &Self) -> bool {
        self.cors_error == rhs.cors_error
            && self.failed_parameter == rhs.failed_parameter
            && self.resource_address_space == rhs.resource_address_space
            && self.inconsistent_address_space == rhs.inconsistent_address_space
    }
}

/// `operator<<(std::ostream&, const CorsErrorStatus&)`. The enums print with
/// their Rust names, such as `kDisallowedByMode`. The C++ prints the names that
/// the mojom generator gives its enums, which are not in the Rust bindings.
impl fmt::Display for CorsErrorStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "CorsErrorStatus{{ cors_error = {:?}, failed_parameter = {}, resource_address_space = {:?}, inconsistent_address_space = {:?}, issue_id = {} }}",
            self.cors_error,
            self.failed_parameter,
            self.resource_address_space,
            self.inconsistent_address_space,
            self.issue_id
        )
    }
}
