// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `mojo/public/cpp/base/shared_memory_version.{h,cc}`: a version
//! number that the controller changes and that clients read without an IPC.
//!
//! The C++ version lives in a shared memory region that is mapped in two
//! processes. Here a region is a value that holds a reference to the same
//! state, so a holder of [`ReadOnlyVersionRegion`] reads the version that the
//! controller writes. The region has no write method, like the read-only
//! mapping of the C++ client.
//!
//! ## Differences from the C++
//!
//! - The state is always allocated. The C++ falls back to IPC when the
//!   allocation fails, and then returns `kInvalidVersion`; that case does not
//!   happen here.
//! - The state is shared with `Rc` and `Cell`, so the controller and its
//!   regions are used on one thread only.
//! - The `UMA` histogram `Mojo.SharedMemoryVersion.SharedMemoryAllocationSucceeded`
//!   is not recorded.

use chromium_mojom::bindings::Handle;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// `mojo::VersionType`.
pub type VersionType = u64;
/// `mojo::CountType`.
pub type CountType = u64;

/// `mojo::shared_memory_version::kInvalidVersion`. Clients use it for "no
/// version known", which always makes the comparisons answer true.
pub const INVALID_VERSION: VersionType = 0;
/// `mojo::shared_memory_version::kInitialVersion`.
pub const INITIAL_VERSION: VersionType = 1;

/// `mojo::VersionState`: the version and the count of committed writes.
#[derive(Debug)]
struct VersionState {
    version: Cell<VersionType>,
    committed_writes_count: Cell<CountType>,
}

/// `mojo::SharedMemoryVersionController`: changes the version and gives out
/// read-only regions of it.
#[derive(Debug)]
pub struct SharedMemoryVersionController {
    state: Rc<VersionState>,
}

impl Default for SharedMemoryVersionController {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedMemoryVersionController {
    /// The constructor. The version starts at [`INITIAL_VERSION`], so that
    /// clients never see [`INVALID_VERSION`] from a live controller.
    pub fn new() -> Self {
        Self {
            state: Rc::new(VersionState {
                version: Cell::new(INITIAL_VERSION),
                committed_writes_count: Cell::new(0),
            }),
        }
    }

    /// `GetSharedMemoryRegion()`: a read-only region of the version state. The
    /// region stays valid after the controller is dropped.
    pub fn get_shared_memory_region(&self) -> ReadOnlyVersionRegion {
        ReadOnlyVersionRegion {
            state: Rc::clone(&self.state),
        }
    }

    /// `GetSharedVersion()`.
    pub fn get_shared_version(&self) -> VersionType {
        self.state.version.get()
    }

    /// `Increment()`. The C++ code checks that the value does not wrap, which
    /// it never does in practice; the value wraps here.
    pub fn increment(&self) {
        self.state
            .version
            .set(self.state.version.get().wrapping_add(1));
    }

    /// `CommitWrite()`: counts one committed write.
    pub fn commit_write(&self) {
        self.state
            .committed_writes_count
            .set(self.state.committed_writes_count.get().wrapping_add(1));
    }

    /// `SetVersion(version)`: sets the version directly.
    ///
    /// # Panics
    ///
    /// Panics when `version` is not smaller than the maximum value of
    /// [`VersionType`], or when it is smaller than the current version. These
    /// are the C++ `CHECK`s.
    pub fn set_version(&self, version: VersionType) {
        assert!(
            version < VersionType::MAX,
            "the version must not be the maximum value"
        );
        assert!(
            version >= self.get_shared_version(),
            "the version must not decrease"
        );
        self.state.version.set(version);
    }
}

/// `base::ReadOnlySharedMemoryRegion` of the version state: a handle that a
/// client maps. It has no write method.
#[derive(Clone, Debug)]
pub struct ReadOnlyVersionRegion {
    state: Rc<VersionState>,
}

/// `mojo::SharedMemoryVersionClient`: reads the version of a region and
/// compares it with a locally known version.
#[derive(Debug)]
pub struct SharedMemoryVersionClient {
    mapping: ReadOnlyVersionRegion,
}

impl SharedMemoryVersionClient {
    /// The constructor, which maps the region.
    pub fn new(shared_region: ReadOnlyVersionRegion) -> Self {
        Self {
            mapping: shared_region,
        }
    }

    /// `GetSharedVersion()`: the current value in shared memory.
    fn get_shared_version(&self) -> VersionType {
        self.mapping.state.version.get()
    }

    /// `SharedVersionIsLessThan(version)`. An invalid version compares as
    /// "less", so that an IPC is made.
    pub fn shared_version_is_less_than(&self, version: VersionType) -> bool {
        if version == INVALID_VERSION {
            return true;
        }
        self.get_shared_version() < version
    }

    /// `SharedVersionIsGreaterThan(version)`. An invalid version compares as
    /// "greater", so that an IPC is made.
    pub fn shared_version_is_greater_than(&self, version: VersionType) -> bool {
        if version == INVALID_VERSION {
            return true;
        }
        self.get_shared_version() > version
    }

    /// `CommittedWritesIsLessThan(count)`.
    pub fn committed_writes_is_less_than(&self, count: CountType) -> bool {
        self.mapping.state.committed_writes_count.get() < count
    }
}

/// The handles of the version regions, as the mojo layer hands out handle
/// numbers for the shared memory it carries.
#[derive(Default)]
struct RegionTable {
    last: u64,
    regions: BTreeMap<u64, ReadOnlyVersionRegion>,
}

thread_local! {
    static REGION_TABLE: RefCell<RegionTable> = RefCell::new(RegionTable::default());
}

/// Puts `region` in the handle table and returns its handle. Each call makes a
/// new handle, as a mojo handle is a new one for each transfer.
pub fn region_into_handle(region: ReadOnlyVersionRegion) -> Handle {
    REGION_TABLE.with(|table| {
        let mut table = table.borrow_mut();
        table.last += 1;
        let id = table.last;
        table.regions.insert(id, region);
        Handle(id)
    })
}

/// Takes the region of `handle` out of the table, as the receiver of a mojo
/// handle becomes its owner. `None` for a handle that the table does not hold,
/// or whose region was taken already.
pub fn region_from_handle(handle: &Handle) -> Option<ReadOnlyVersionRegion> {
    REGION_TABLE.with(|table| table.borrow_mut().regions.remove(&handle.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_setup_allows_version_sharing() {
        let controller = SharedMemoryVersionController::new();
        assert_eq!(controller.get_shared_version(), INITIAL_VERSION);

        let client = SharedMemoryVersionClient::new(controller.get_shared_memory_region());

        // Shared version is equal to `kInitialVersion`.
        assert!(!client.shared_version_is_greater_than(INITIAL_VERSION));
        assert!(!client.shared_version_is_less_than(INITIAL_VERSION));

        // Comparing to `kInvalidVersion` always defaults to true.
        assert!(client.shared_version_is_greater_than(INVALID_VERSION));
        assert!(client.shared_version_is_less_than(INVALID_VERSION));

        assert!(!client.committed_writes_is_less_than(0));
        assert!(client.committed_writes_is_less_than(1));
    }

    #[test]
    fn version_increments_are_reflected_in_client() {
        let controller = SharedMemoryVersionController::new();
        let client = SharedMemoryVersionClient::new(controller.get_shared_memory_region());
        let mut local_version = INITIAL_VERSION;

        // Remote version initially smaller then incremented.
        assert!(!client.shared_version_is_greater_than(local_version));
        controller.increment();
        assert!(client.shared_version_is_greater_than(local_version));

        // Local version catches up.
        local_version += 1;
        assert!(!client.shared_version_is_greater_than(local_version));
        assert!(!client.shared_version_is_less_than(local_version));

        // Local version overtakes remote version.
        local_version += 1;
        assert!(client.shared_version_is_less_than(local_version));
    }

    #[test]
    fn committed_writes_are_reflected_in_client() {
        let controller = SharedMemoryVersionController::new();
        let client = SharedMemoryVersionClient::new(controller.get_shared_memory_region());
        let mut required_committed_writes: CountType = 0;

        // Remote count up to date.
        assert!(!client.committed_writes_is_less_than(required_committed_writes));

        // Local count increases.
        required_committed_writes += 1;
        assert!(client.committed_writes_is_less_than(required_committed_writes));

        // Remote count catches up.
        controller.commit_write();
        assert!(!client.committed_writes_is_less_than(required_committed_writes));

        // More remote updates still satisfy the requirement.
        controller.commit_write();
        assert!(!client.committed_writes_is_less_than(required_committed_writes));
    }

    #[test]
    fn client_remains_valid_through_controller_destruction() {
        let controller = SharedMemoryVersionController::new();
        controller.increment();
        controller.commit_write();
        let client = SharedMemoryVersionClient::new(controller.get_shared_memory_region());
        drop(controller);

        // Client is still valid past the lifetime of the controller.
        assert!(client.shared_version_is_greater_than(INITIAL_VERSION));
        assert!(!client.shared_version_is_less_than(INITIAL_VERSION));
        assert!(!client.committed_writes_is_less_than(1));
        assert!(client.committed_writes_is_less_than(2));
    }

    #[test]
    fn set_version_moves_the_version_up() {
        let controller = SharedMemoryVersionController::new();
        let client = SharedMemoryVersionClient::new(controller.get_shared_memory_region());
        controller.set_version(5);
        assert_eq!(controller.get_shared_version(), 5);
        assert!(client.shared_version_is_greater_than(4));
        assert!(!client.shared_version_is_greater_than(5));
    }

    #[test]
    #[should_panic(expected = "must not decrease")]
    fn set_version_rejects_a_decrease() {
        let controller = SharedMemoryVersionController::new();
        controller.set_version(5);
        controller.set_version(4);
    }

    #[test]
    fn region_is_taken_from_its_handle_once() {
        let controller = SharedMemoryVersionController::new();
        let first = region_into_handle(controller.get_shared_memory_region());
        let second = region_into_handle(controller.get_shared_memory_region());
        assert_ne!(first.0, second.0);
        assert!(region_from_handle(&first).is_some());
        assert!(region_from_handle(&first).is_none());
        assert!(region_from_handle(&second).is_some());
    }
}
