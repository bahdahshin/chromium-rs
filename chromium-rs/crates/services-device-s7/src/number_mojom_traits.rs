// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/number_mojom_traits.h`.
//!
//! `UnionTraits<webnn::mojom::NumberDataView, webnn::MLNumber>`. The C++ header
//! is header-only, so the traits are plain functions.

use chromium_mojom::services::webnn::public::mojom::webnn_graph::Number;

use crate::ml_number::MLNumber;

/// `UnionTraits<mojom::NumberDataView, MLNumber>`.
pub struct NumberTraits;

impl NumberTraits {
    /// `UnionTraits::GetTag`, with the value of the variant for the tag.
    pub fn to_mojom(number: &MLNumber) -> Number {
        match number.base_type() {
            crate::ml_number::BaseType::FloatingPoint => Number::FloatingPoint(number.as_float64()),
            crate::ml_number::BaseType::SignedInteger => Number::SignedInteger(number.as_int64()),
            crate::ml_number::BaseType::UnsignedInteger => {
                Number::UnsignedInteger(number.as_uint64())
            }
        }
    }

    /// `UnionTraits::Read`. Every tag is valid, so this always succeeds.
    pub fn from_mojom(data: &Number) -> MLNumber {
        match *data {
            Number::FloatingPoint(d) => MLNumber::from_float64(d),
            Number::SignedInteger(i) => MLNumber::from_int64(i),
            Number::UnsignedInteger(u) => MLNumber::from_uint64(u),
        }
    }
}
