// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/messaging/task_attribution_id_mojom_traits.cc`
//! and its header. The traits convert a [`TaskAttributionId`] to and from the
//! `blink.mojom.TaskAttributionId` struct, which has one `uint64` field.
//!
//! There is no Mojo wire codec in this crate. [`MojomTaskAttributionId`] is the
//! mirror of the struct, and the tests round-trip through it.

use crate::task_attribution_id::TaskAttributionId;

/// `blink.mojom.TaskAttributionId`: the struct with the field `value`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MojomTaskAttributionId {
    pub value: u64,
}

/// `StructTraits::value`: the value that is sent.
pub fn to_mojom(input: TaskAttributionId) -> MojomTaskAttributionId {
    MojomTaskAttributionId {
        value: input.value(),
    }
}

/// `StructTraits::Read`: the ID, or `None` if the value is not valid. The C++
/// code then fails the message.
pub fn from_mojom(data: MojomTaskAttributionId) -> Option<TaskAttributionId> {
    if !TaskAttributionId::is_valid_value(data.value) {
        return None;
    }
    Some(TaskAttributionId::new(data.value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(input: TaskAttributionId) -> Option<TaskAttributionId> {
        from_mojom(to_mojom(input))
    }

    #[test]
    fn valid_ids_round_trip() {
        let values = [
            1,
            TaskAttributionId::next_id().value(),
            u64::from(u32::MAX) + 1,
            TaskAttributionId::MAX_VALID_ID,
        ];
        for value in values {
            let input = TaskAttributionId::new(value);
            assert_eq!(round_trip(input), Some(input), "value {value}");
        }
    }

    #[test]
    fn invalid_ids_rejected() {
        let values = [0, TaskAttributionId::MAX_VALID_ID + 1, u64::MAX];
        for value in values {
            let input = TaskAttributionId::new(value);
            assert_eq!(round_trip(input), None, "value {value}");
        }
    }
}
