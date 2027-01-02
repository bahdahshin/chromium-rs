// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/memory_coordinator/mojom/memory_consumer_traits_mojom_traits.h`.
//!
//! The header converts `base::MemoryConsumerTraits` to and from the mojom
//! struct `content.mojom.MemoryConsumerTraits`. Neither type has a crate in this
//! tree. So this module has the 15 enums of `base::MemoryConsumerTraits` (from
//! `base/memory_coordinator/traits.h`, with the values of that file), the struct
//! itself, and the mojom struct as plain `u8` fields. The generated mojom
//! `DataView` is replaced by a struct with the same 15 fields.
//!
//! The Android-only `kJavaHeap` of `MemoryType` is left out, as are the
//! `#if BUILDFLAG(IS_ANDROID)` branches.

/// `base::MemoryConsumerTraits::ConsumerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsumerType {
    Active = 0,
    Passive = 1,
}

/// `base::MemoryConsumerTraits::EstimatedMemoryUsage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstimatedMemoryUsage {
    Small = 0,
    Medium = 1,
    Large = 2,
    NA = 3,
}

/// `base::MemoryConsumerTraits::ReleaseMemoryDataAccess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseMemoryDataAccess {
    None = 0,
    Reads = 1,
    ReadsAndWritesToDisk = 2,
    NA = 3,
}

/// `base::MemoryConsumerTraits::InformationRetention`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InformationRetention {
    Lossy = 0,
    Lossless = 1,
    NA = 2,
}

/// `base::MemoryConsumerTraits::ExecutionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionType {
    Synchronous = 0,
    Asynchronous = 1,
}

/// `base::MemoryConsumerTraits::SupportsMemoryLimit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportsMemoryLimit {
    Yes = 0,
    No = 1,
}

/// `base::MemoryConsumerTraits::InProcess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InProcess {
    Yes = 0,
    No = 1,
    NA = 2,
}

/// `base::MemoryConsumerTraits::RecreateMemoryCost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecreateMemoryCost {
    NA = 0,
    Cheap = 1,
    Expensive = 2,
}

/// `base::MemoryConsumerTraits::MemoryType`, without `kJavaHeap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryType {
    NativeHeap = 0,
    V8Heap = 1,
    Unmanaged = 2,
}

/// `base::MemoryConsumerTraits::GarbageCollectsV8Heap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarbageCollectsV8Heap {
    Yes = 0,
    No = 1,
}

/// `base::MemoryConsumerTraits::IsStateful`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsStateful {
    Yes = 0,
    No = 1,
}

/// `base::MemoryConsumerTraits::RecoveryBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryBehavior {
    None = 0,
    Immediate = 1,
    NA = 2,
}

/// `base::MemoryConsumerTraits::ReleaseMemoryCpuCost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseMemoryCpuCost {
    Cheap = 0,
    Expensive = 1,
    NA = 2,
}

/// `base::MemoryConsumerTraits::AffectedByBackgrounding`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AffectedByBackgrounding {
    No = 0,
    AfterShortDelay = 1,
    AfterMediumDelay = 2,
    AfterLongDelay = 3,
}

/// `base::MemoryConsumerTraits::AffectedByMemoryPressure`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AffectedByMemoryPressure {
    Yes = 0,
    No = 1,
}

/// `base::MemoryConsumerTraits`: the traits of one memory consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryConsumerTraits {
    pub consumer_type: ConsumerType,
    pub estimated_memory_usage: EstimatedMemoryUsage,
    pub release_memory_data_access: ReleaseMemoryDataAccess,
    pub information_retention: InformationRetention,
    pub execution_type: ExecutionType,
    pub supports_memory_limit: SupportsMemoryLimit,
    pub in_process: InProcess,
    pub recreate_memory_cost: RecreateMemoryCost,
    pub memory_type: MemoryType,
    pub garbage_collects_v8_heap: GarbageCollectsV8Heap,
    pub is_stateful: IsStateful,
    pub recovery_behavior: RecoveryBehavior,
    pub release_memory_cpu_cost: ReleaseMemoryCpuCost,
    pub affected_by_backgrounding: AffectedByBackgrounding,
    pub affected_by_memory_pressure: AffectedByMemoryPressure,
}

/// `content::mojom::MemoryType`. The Android `kJavaHeap` is left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojomMemoryType {
    NativeHeap,
    V8Heap,
}

/// `content::mojom::MemoryConsumerTraits`, as the `DataView` of the generated
/// code gives it: each enum as its `uint8_t` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryConsumerTraitsMojom {
    pub consumer_type: u8,
    pub estimated_memory_usage: u8,
    pub release_memory_data_access: u8,
    pub information_retention: u8,
    pub execution_type: u8,
    pub supports_memory_limit: u8,
    pub in_process: u8,
    pub recreate_memory_cost: u8,
    pub memory_type: u8,
    pub garbage_collects_v8_heap: u8,
    pub is_stateful: u8,
    pub recovery_behavior: u8,
    pub release_memory_cpu_cost: u8,
    pub affected_by_backgrounding: u8,
    pub affected_by_memory_pressure: u8,
}

/// `EnumTraits<content::mojom::MemoryType, base::MemoryConsumerTraits::MemoryType>::ToMojom`.
///
/// # Panics
///
/// Panics for `MemoryType::Unmanaged`, which the mojom enum does not have.
/// That is `NOTREACHED()` in the C++.
pub fn memory_type_to_mojom(input: MemoryType) -> MojomMemoryType {
    match input {
        MemoryType::NativeHeap => MojomMemoryType::NativeHeap,
        MemoryType::V8Heap => MojomMemoryType::V8Heap,
        MemoryType::Unmanaged => unreachable!("NOTREACHED"),
    }
}

/// `EnumTraits<...>::FromMojom`.
pub fn memory_type_from_mojom(input: MojomMemoryType) -> MemoryType {
    match input {
        MojomMemoryType::NativeHeap => MemoryType::NativeHeap,
        MojomMemoryType::V8Heap => MemoryType::V8Heap,
    }
}

/// `StructTraits<...>::ConvertToEnum`: the value must be at most the largest
/// enum value (`kMaxValue`). `input < 0` cannot happen for `uint8_t`.
fn convert_to_enum<E>(input: u8, max_value: u8, from_value: fn(u8) -> E) -> Option<E> {
    if input > max_value {
        return None;
    }
    Some(from_value(input))
}

/// The `uint8_t` value of each field, as `StructTraits` gives it.
pub fn memory_consumer_traits_to_mojom(input: &MemoryConsumerTraits) -> MemoryConsumerTraitsMojom {
    MemoryConsumerTraitsMojom {
        consumer_type: input.consumer_type as u8,
        estimated_memory_usage: input.estimated_memory_usage as u8,
        release_memory_data_access: input.release_memory_data_access as u8,
        information_retention: input.information_retention as u8,
        execution_type: input.execution_type as u8,
        supports_memory_limit: input.supports_memory_limit as u8,
        in_process: input.in_process as u8,
        recreate_memory_cost: input.recreate_memory_cost as u8,
        memory_type: input.memory_type as u8,
        garbage_collects_v8_heap: input.garbage_collects_v8_heap as u8,
        is_stateful: input.is_stateful as u8,
        recovery_behavior: input.recovery_behavior as u8,
        release_memory_cpu_cost: input.release_memory_cpu_cost as u8,
        affected_by_backgrounding: input.affected_by_backgrounding as u8,
        affected_by_memory_pressure: input.affected_by_memory_pressure as u8,
    }
}

/// `StructTraits<content::mojom::MemoryConsumerTraitsDataView, ...>::Read`.
///
/// Returns `None` when a value is out of range, or when the consumer is
/// affected by neither memory pressure nor backgrounding. The C++ then rejects
/// the message. The constructors of `MemoryConsumerTraits` CHECK the second
/// condition.
pub fn memory_consumer_traits_read(
    input: &MemoryConsumerTraitsMojom,
) -> Option<MemoryConsumerTraits> {
    let consumer_type = convert_to_enum(input.consumer_type, 1, |v| match v {
        0 => ConsumerType::Active,
        _ => ConsumerType::Passive,
    })?;
    let estimated_memory_usage = convert_to_enum(input.estimated_memory_usage, 3, |v| match v {
        0 => EstimatedMemoryUsage::Small,
        1 => EstimatedMemoryUsage::Medium,
        2 => EstimatedMemoryUsage::Large,
        _ => EstimatedMemoryUsage::NA,
    })?;
    let release_memory_data_access =
        convert_to_enum(input.release_memory_data_access, 3, |v| match v {
            0 => ReleaseMemoryDataAccess::None,
            1 => ReleaseMemoryDataAccess::Reads,
            2 => ReleaseMemoryDataAccess::ReadsAndWritesToDisk,
            _ => ReleaseMemoryDataAccess::NA,
        })?;
    let information_retention = convert_to_enum(input.information_retention, 2, |v| match v {
        0 => InformationRetention::Lossy,
        1 => InformationRetention::Lossless,
        _ => InformationRetention::NA,
    })?;
    let execution_type = convert_to_enum(input.execution_type, 1, |v| match v {
        0 => ExecutionType::Synchronous,
        _ => ExecutionType::Asynchronous,
    })?;
    let supports_memory_limit = convert_to_enum(input.supports_memory_limit, 1, |v| match v {
        0 => SupportsMemoryLimit::Yes,
        _ => SupportsMemoryLimit::No,
    })?;
    let in_process = convert_to_enum(input.in_process, 2, |v| match v {
        0 => InProcess::Yes,
        1 => InProcess::No,
        _ => InProcess::NA,
    })?;
    let recreate_memory_cost = convert_to_enum(input.recreate_memory_cost, 2, |v| match v {
        0 => RecreateMemoryCost::NA,
        1 => RecreateMemoryCost::Cheap,
        _ => RecreateMemoryCost::Expensive,
    })?;
    let memory_type = convert_to_enum(input.memory_type, 2, |v| match v {
        0 => MemoryType::NativeHeap,
        1 => MemoryType::V8Heap,
        _ => MemoryType::Unmanaged,
    })?;
    let garbage_collects_v8_heap =
        convert_to_enum(input.garbage_collects_v8_heap, 1, |v| match v {
            0 => GarbageCollectsV8Heap::Yes,
            _ => GarbageCollectsV8Heap::No,
        })?;
    let is_stateful = convert_to_enum(input.is_stateful, 1, |v| match v {
        0 => IsStateful::Yes,
        _ => IsStateful::No,
    })?;
    let recovery_behavior = convert_to_enum(input.recovery_behavior, 2, |v| match v {
        0 => RecoveryBehavior::None,
        1 => RecoveryBehavior::Immediate,
        _ => RecoveryBehavior::NA,
    })?;
    let release_memory_cpu_cost = convert_to_enum(input.release_memory_cpu_cost, 2, |v| match v {
        0 => ReleaseMemoryCpuCost::Cheap,
        1 => ReleaseMemoryCpuCost::Expensive,
        _ => ReleaseMemoryCpuCost::NA,
    })?;
    let affected_by_backgrounding =
        convert_to_enum(input.affected_by_backgrounding, 3, |v| match v {
            0 => AffectedByBackgrounding::No,
            1 => AffectedByBackgrounding::AfterShortDelay,
            2 => AffectedByBackgrounding::AfterMediumDelay,
            _ => AffectedByBackgrounding::AfterLongDelay,
        })?;
    let affected_by_memory_pressure =
        convert_to_enum(input.affected_by_memory_pressure, 1, |v| match v {
            0 => AffectedByMemoryPressure::Yes,
            _ => AffectedByMemoryPressure::No,
        })?;

    // Reject consumers affected by neither memory pressure nor backgrounding.
    if affected_by_backgrounding == AffectedByBackgrounding::No
        && affected_by_memory_pressure == AffectedByMemoryPressure::No
    {
        return None;
    }

    Some(MemoryConsumerTraits {
        consumer_type,
        estimated_memory_usage,
        release_memory_data_access,
        information_retention,
        execution_type,
        supports_memory_limit,
        in_process,
        recreate_memory_cost,
        memory_type,
        garbage_collects_v8_heap,
        is_stateful,
        recovery_behavior,
        release_memory_cpu_cost,
        affected_by_backgrounding,
        affected_by_memory_pressure,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_traits() -> MemoryConsumerTraits {
        MemoryConsumerTraits {
            consumer_type: ConsumerType::Passive,
            estimated_memory_usage: EstimatedMemoryUsage::Large,
            release_memory_data_access: ReleaseMemoryDataAccess::ReadsAndWritesToDisk,
            information_retention: InformationRetention::Lossless,
            execution_type: ExecutionType::Asynchronous,
            supports_memory_limit: SupportsMemoryLimit::No,
            in_process: InProcess::NA,
            recreate_memory_cost: RecreateMemoryCost::Expensive,
            memory_type: MemoryType::V8Heap,
            garbage_collects_v8_heap: GarbageCollectsV8Heap::Yes,
            is_stateful: IsStateful::No,
            recovery_behavior: RecoveryBehavior::Immediate,
            release_memory_cpu_cost: ReleaseMemoryCpuCost::Cheap,
            affected_by_backgrounding: AffectedByBackgrounding::AfterLongDelay,
            affected_by_memory_pressure: AffectedByMemoryPressure::No,
        }
    }

    #[test]
    fn round_trips_valid_traits() {
        let traits = valid_traits();
        let mojom = memory_consumer_traits_to_mojom(&traits);
        assert_eq!(mojom.consumer_type, 1);
        assert_eq!(mojom.affected_by_backgrounding, 3);
        assert_eq!(memory_consumer_traits_read(&mojom), Some(traits));
    }

    #[test]
    fn rejects_values_above_the_maximum() {
        let mut mojom = memory_consumer_traits_to_mojom(&valid_traits());
        mojom.memory_type = 3;
        assert_eq!(memory_consumer_traits_read(&mojom), None);
        // Each enum has its own maximum: the largest valid value is accepted.
        mojom.memory_type = 2;
        assert!(memory_consumer_traits_read(&mojom).is_some());
        mojom.affected_by_backgrounding = 4;
        assert_eq!(memory_consumer_traits_read(&mojom), None);
        mojom.affected_by_backgrounding = 3;
        mojom.consumer_type = 2;
        assert_eq!(memory_consumer_traits_read(&mojom), None);
    }

    #[test]
    fn rejects_consumers_affected_by_nothing() {
        let mut mojom = memory_consumer_traits_to_mojom(&valid_traits());
        mojom.affected_by_backgrounding = 0;
        mojom.affected_by_memory_pressure = 1;
        assert_eq!(memory_consumer_traits_read(&mojom), None);
        mojom.affected_by_memory_pressure = 0;
        assert!(memory_consumer_traits_read(&mojom).is_some());
    }

    #[test]
    fn maps_memory_type_to_mojom() {
        assert_eq!(
            memory_type_to_mojom(MemoryType::NativeHeap),
            MojomMemoryType::NativeHeap
        );
        assert_eq!(
            memory_type_to_mojom(MemoryType::V8Heap),
            MojomMemoryType::V8Heap
        );
        assert_eq!(
            memory_type_from_mojom(MojomMemoryType::V8Heap),
            MemoryType::V8Heap
        );
    }
}
