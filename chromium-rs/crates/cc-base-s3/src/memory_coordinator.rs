// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `base/memory_coordinator` that the files of this crate use.
//!
//! `base::MemoryConsumer` and `base::MemoryConsumerRegistration` register
//! with a process-wide registry. Here the registry is a trait, so the caller
//! passes the one it uses. The tests of this crate use a fake registry that
//! sends the notifications of `base::TestMemoryConsumerRegistry`.
//!
//! [`MemoryLimit`] holds the percentages of `base::MemoryLimit` and the
//! threshold helpers of it. [`MemoryConsumerTraits`] keeps the values of
//! `base::MemoryConsumerTraits` that a consumer sets. A trait that is not set
//! is `None`, as the C++ default is not stated here.

use std::rc::Weak;

/// `base::MemoryLimit`: a limit as a percentage of the baseline capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemoryLimit {
    percent: i32,
}

impl MemoryLimit {
    /// `MemoryLimit::Default()`: the baseline, 100 percent.
    pub const fn default_limit() -> Self {
        Self::from_percent(100)
    }

    /// `MemoryLimit::NoPressureThreshold()`, which is 100 percent.
    pub const fn no_pressure_threshold() -> Self {
        Self::from_percent(100)
    }

    /// `MemoryLimit::ModeratePressureThreshold()`: 50 percent.
    pub const fn moderate_pressure_threshold() -> Self {
        Self::from_percent(50)
    }

    /// `MemoryLimit::CriticalPressureThreshold()`: 0 percent.
    pub const fn critical_pressure_threshold() -> Self {
        Self::from_percent(0)
    }

    /// `MemoryLimit::FromPercent(int)`. A negative percentage is rejected, as
    /// the C++ `CHECK` rejects it, with a panic.
    pub const fn from_percent(percent: i32) -> Self {
        assert!(percent >= 0, "memory limits cannot be negative");
        Self { percent }
    }

    /// `percent()`.
    pub const fn percent(self) -> i32 {
        self.percent
    }

    /// `ratio()`: the percentage divided by 100.
    pub fn ratio(self) -> f64 {
        f64::from(self.percent) / 100.0
    }
}

impl Default for MemoryLimit {
    fn default() -> Self {
        Self::default_limit()
    }
}

/// `base::MemoryConsumerTraits::ConsumerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsumerType {
    Active,
    Passive,
}

/// `base::MemoryConsumerTraits::EstimatedMemoryUsage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstimatedMemoryUsage {
    Small,
    Medium,
    Large,
    NotApplicable,
}

/// `base::MemoryConsumerTraits::ReleaseMemoryDataAccess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseMemoryDataAccess {
    None,
    Reads,
    ReadsAndWritesToDisk,
    NotApplicable,
}

/// `base::MemoryConsumerTraits::InformationRetention`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InformationRetention {
    Lossy,
    Lossless,
    NotApplicable,
}

/// `base::MemoryConsumerTraits::ExecutionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionType {
    Synchronous,
    Asynchronous,
}

/// `base::MemoryConsumerTraits::SupportsMemoryLimit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportsMemoryLimit {
    Yes,
    No,
}

/// `base::MemoryConsumerTraits::InProcess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InProcess {
    Yes,
    No,
    NotApplicable,
}

/// `base::MemoryConsumerTraits::RecreateMemoryCost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecreateMemoryCost {
    NotApplicable,
    Cheap,
    Expensive,
}

/// The traits of a memory consumer, as `base::MemoryConsumerTraits` holds
/// them. A trait that the consumer does not set is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryConsumerTraits {
    pub consumer_type: ConsumerType,
    pub estimated_memory_usage: Option<EstimatedMemoryUsage>,
    pub release_memory_data_access: Option<ReleaseMemoryDataAccess>,
    pub information_retention: Option<InformationRetention>,
    pub execution_type: Option<ExecutionType>,
    pub supports_memory_limit: Option<SupportsMemoryLimit>,
    pub in_process: Option<InProcess>,
    pub recreate_memory_cost: Option<RecreateMemoryCost>,
}

impl MemoryConsumerTraits {
    /// The traits of `MemoryConsumerTraits(kPassive, kNo, kNo)`, which the
    /// prerenderer uses without an evict limit: it reads the limit on demand.
    pub const PASSIVE: Self = Self {
        consumer_type: ConsumerType::Passive,
        estimated_memory_usage: None,
        release_memory_data_access: None,
        information_retention: None,
        execution_type: None,
        supports_memory_limit: Some(SupportsMemoryLimit::No),
        in_process: Some(InProcess::No),
        recreate_memory_cost: None,
    };

    /// The traits of an active consumer that drops its data under pressure and
    /// loses nothing that the user sees, and that costs much to recreate.
    pub const EVICTING: Self = Self {
        consumer_type: ConsumerType::Active,
        estimated_memory_usage: Some(EstimatedMemoryUsage::Medium),
        release_memory_data_access: Some(ReleaseMemoryDataAccess::Reads),
        information_retention: Some(InformationRetention::Lossless),
        execution_type: Some(ExecutionType::Synchronous),
        supports_memory_limit: Some(SupportsMemoryLimit::No),
        in_process: Some(InProcess::No),
        recreate_memory_cost: Some(RecreateMemoryCost::Expensive),
    };
}

/// `base::MemoryConsumer`: the calls that the registry makes to a consumer.
pub trait MemoryConsumer {
    /// `IsPassive()`.
    fn is_passive(&self) -> bool;
    /// `OnReleaseMemory()`: the registry asks for memory under pressure.
    fn on_release_memory(&self);
    /// `OnUpdateMemoryLimit()`: the limit of the registry has changed.
    fn on_update_memory_limit(&self);
}

/// The calls that a consumer makes to the registry of the process.
pub trait MemoryConsumerRegistry {
    /// `MemoryConsumer::memory_limit()`: the limit that the registry has now.
    fn memory_limit(&self) -> MemoryLimit;

    /// Registers `consumer` under `name`, and returns the id that
    /// [`MemoryConsumerRegistry::unregister`] takes.
    fn register(
        &self,
        name: &str,
        traits: MemoryConsumerTraits,
        consumer: Weak<dyn MemoryConsumer>,
    ) -> u64;

    /// Removes the consumer that `register` gave `id` for.
    fn unregister(&self, id: u64);
}

/// `base::MemoryConsumerRegistration`, with `CheckUnregister::kDisabled`: it
/// unregisters when it is dropped, and does not check that it was.
pub struct MemoryConsumerRegistration {
    registry: std::rc::Rc<dyn MemoryConsumerRegistry>,
    id: u64,
}

impl MemoryConsumerRegistration {
    /// Registers `consumer` with `registry`, as the C++ constructor does.
    pub fn new(
        registry: std::rc::Rc<dyn MemoryConsumerRegistry>,
        name: &str,
        traits: MemoryConsumerTraits,
        consumer: Weak<dyn MemoryConsumer>,
    ) -> Self {
        let id = registry.register(name, traits, consumer);
        Self { registry, id }
    }
}

impl Drop for MemoryConsumerRegistration {
    fn drop(&mut self) {
        self.registry.unregister(self.id);
    }
}

/// A registered consumer: its name, its traits and the consumer itself.
#[cfg(test)]
type ConsumerEntry = (String, MemoryConsumerTraits, Weak<dyn MemoryConsumer>);

#[cfg(test)]
pub(crate) mod testing {
    //! A registry that sends the notifications of
    //! `base::TestMemoryConsumerRegistry` to the consumers that registered.

    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    pub(crate) struct TestMemoryConsumerRegistry {
        limit: Cell<MemoryLimit>,
        next_id: Cell<u64>,
        consumers: RefCell<BTreeMap<u64, ConsumerEntry>>,
    }

    impl TestMemoryConsumerRegistry {
        pub(crate) fn new() -> Rc<Self> {
            Rc::new(Self {
                limit: Cell::new(MemoryLimit::default_limit()),
                next_id: Cell::new(1),
                consumers: RefCell::new(BTreeMap::new()),
            })
        }

        /// `NotifyUpdateMemoryLimit(limit)`: sets the limit, then tells each
        /// consumer.
        pub(crate) fn notify_update_memory_limit(&self, limit: MemoryLimit) {
            self.limit.set(limit);
            for consumer in self.live_consumers() {
                consumer.on_update_memory_limit();
            }
        }

        /// `NotifyReleaseMemory()`: asks each consumer to release memory.
        pub(crate) fn notify_release_memory(&self) {
            for consumer in self.live_consumers() {
                consumer.on_release_memory();
            }
        }

        /// The consumers that are still alive, in the order they registered.
        /// The list is copied out, so that a consumer may register or
        /// unregister while it is notified.
        fn live_consumers(&self) -> Vec<Rc<dyn MemoryConsumer>> {
            self.consumers
                .borrow()
                .values()
                .filter_map(|(_, _, consumer)| consumer.upgrade())
                .collect()
        }
    }

    impl MemoryConsumerRegistry for TestMemoryConsumerRegistry {
        fn memory_limit(&self) -> MemoryLimit {
            self.limit.get()
        }

        fn register(
            &self,
            name: &str,
            traits: MemoryConsumerTraits,
            consumer: Weak<dyn MemoryConsumer>,
        ) -> u64 {
            // The registry CHECKs that consumers of one name have the same traits.
            let mut consumers = self.consumers.borrow_mut();
            for (registered, registered_traits, _) in consumers.values() {
                if registered == name {
                    assert_eq!(*registered_traits, traits, "traits of {name} differ");
                }
            }
            let id = self.next_id.get();
            self.next_id.set(id + 1);
            consumers.insert(id, (name.to_string(), traits, consumer));
            id
        }

        fn unregister(&self, id: u64) {
            // Dropped after the borrow ends, as the consumer may be the last owner.
            let removed = self.consumers.borrow_mut().remove(&id);
            drop(removed);
        }
    }
}
