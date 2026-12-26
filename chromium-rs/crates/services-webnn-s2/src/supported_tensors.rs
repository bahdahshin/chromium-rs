// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/supported_tensors.h`.

use crate::operand_descriptor::OperandDescriptor;
use crate::supported_data_types::SupportedDataTypes;

/// `webnn::SupportedRanks`: the inclusive range of ranks that an operator takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportedRanks {
    pub min: u32,
    pub max: u32,
}

impl SupportedRanks {
    /// `Exactly(rank)`.
    pub const fn exactly(rank: u32) -> Self {
        Self {
            min: rank,
            max: rank,
        }
    }

    /// `UpTo(max)`: a scalar up to `max`.
    pub const fn up_to(max: u32) -> Self {
        Self { min: 0, max }
    }

    /// `NonScalarUpTo(max)`: at least rank one, up to `max`.
    pub const fn non_scalar_up_to(max: u32) -> Self {
        Self { min: 1, max }
    }

    /// `IntersectWith(other)`. When the two ranges do not overlap, the result
    /// is `{0, 0}`. That is a scalar, but with no data types it is still an
    /// operator that is not supported at all.
    pub fn intersect_with(&mut self, other: &SupportedRanks) {
        self.min = self.min.max(other.min);
        self.max = self.max.min(other.max);
        if self.min > self.max {
            self.min = 0;
            self.max = 0;
        }
    }

    /// `Supports(rank)`.
    pub const fn supports(&self, rank: u32) -> bool {
        self.min <= rank && rank <= self.max
    }
}

/// `webnn::SupportedTensors`: the data types and ranks of an operand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportedTensors {
    pub data_types: SupportedDataTypes,
    pub ranks: SupportedRanks,
}

impl SupportedTensors {
    /// `IntersectWith(other)`.
    pub fn intersect_with(&mut self, other: &SupportedTensors) {
        self.data_types.retain_all(other.data_types);
        self.ranks.intersect_with(&other.ranks);
    }

    /// `Supports(operand_descriptor)`.
    pub fn supports(&self, operand_descriptor: &OperandDescriptor) -> bool {
        let rank = operand_descriptor.rank();
        self.data_types.has(operand_descriptor.data_type()) && self.ranks.supports(rank)
    }

    /// `SupportsAll(operand_descriptors)`: true if every descriptor is supported.
    pub fn supports_all(&self, operand_descriptors: &[OperandDescriptor]) -> bool {
        operand_descriptors
            .iter()
            .all(|operand_descriptor| self.supports(operand_descriptor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operand_descriptor::OperandDataType;
    use crate::supported_data_types::data_type_constraint::K_FLOAT16_TO_32;

    #[test]
    fn rank_helpers() {
        assert_eq!(
            SupportedRanks::exactly(2),
            SupportedRanks { min: 2, max: 2 }
        );
        assert_eq!(SupportedRanks::up_to(4), SupportedRanks { min: 0, max: 4 });
        assert_eq!(
            SupportedRanks::non_scalar_up_to(4),
            SupportedRanks { min: 1, max: 4 }
        );
        assert!(SupportedRanks::up_to(0).supports(0));
        assert!(!SupportedRanks::non_scalar_up_to(4).supports(0));
    }

    #[test]
    fn rank_intersection_overlap_and_no_overlap() {
        let mut ranks = SupportedRanks::up_to(4);
        ranks.intersect_with(&SupportedRanks::non_scalar_up_to(2));
        assert_eq!(ranks, SupportedRanks { min: 1, max: 2 });

        let mut ranks = SupportedRanks::exactly(3);
        ranks.intersect_with(&SupportedRanks::exactly(1));
        assert_eq!(ranks, SupportedRanks { min: 0, max: 0 });
    }

    #[test]
    fn tensors_intersect_and_support() {
        let mut tensors = SupportedTensors {
            data_types: K_FLOAT16_TO_32,
            ranks: SupportedRanks::up_to(4),
        };
        tensors.intersect_with(&SupportedTensors {
            data_types: SupportedDataTypes::from_types(&[OperandDataType::Float32]),
            ranks: SupportedRanks::exactly(2),
        });
        let rank_two =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float32, &[2, 2], &[]);
        let rank_three =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float32, &[2, 2, 2], &[]);
        let half =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float16, &[2, 2], &[]);
        assert!(tensors.supports(&rank_two));
        assert!(!tensors.supports(&rank_three));
        assert!(!tensors.supports(&half));
        assert!(tensors.supports_all(std::slice::from_ref(&rank_two)));
        assert!(!tensors.supports_all(&[rank_two, rank_three]));
    }
}
