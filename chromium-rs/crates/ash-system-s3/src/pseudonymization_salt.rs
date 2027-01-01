// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/pseudonymization_salt.{h,cc}`.
//!
//! The salt is process-wide, as in the C++. The shared memory part is written
//! for `USE_BLINK`, which is on for the desktop builds. A read-only region keeps
//! its bytes in an `Arc`, so that duplicates share them. Passing the region to a
//! child process is done by the caller, which also gives
//! [`maybe_initialize_pseudonymization_salt_from_shared_memory`] the function
//! that turns a command line handle into a region.

use chromium_base::command_line::CommandLine;
use content_public_s6::content_switches::PSEUDONYMIZATION_SALT_HANDLE;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

static SALT: AtomicU32 = AtomicU32::new(0);

/// Returns the salt, which is the same in all processes once it is set.
///
/// The salt must be set first.
pub fn get_pseudonymization_salt() -> u32 {
    let salt = SALT.load(Ordering::SeqCst);
    debug_assert!(salt != 0, "the salt must be initialized first");
    salt
}

/// Sets the salt. In the browser process this is called at startup, and in the
/// other processes it is called with the value that the browser sends.
pub fn set_pseudonymization_salt(salt: u32) {
    debug_assert!(salt != 0);
    let old_salt = SALT.load(Ordering::Acquire);
    // The same salt may be set more than once, because in single process tests
    // the child process runs in the browser's memory.
    debug_assert!(old_salt == 0 || old_salt == salt);
    SALT.store(salt, Ordering::SeqCst);
}

/// Resets the salt to zero, so that tests in one process can each set it.
pub fn reset_salt_for_testing() {
    SALT.store(0, Ordering::SeqCst);
}

/// Whether the salt has been set.
pub fn is_salt_initialized() -> bool {
    SALT.load(Ordering::Acquire) != 0
}

/// A read-only shared memory region. Duplicates share the same bytes. An
/// invalid region is the default one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadOnlySharedMemoryRegion(Option<Arc<Vec<u8>>>);

impl ReadOnlySharedMemoryRegion {
    /// Creates a region that holds `contents`.
    pub fn create(contents: &[u8]) -> Self {
        Self(Some(Arc::new(contents.to_vec())))
    }

    pub fn is_valid(&self) -> bool {
        self.0.is_some()
    }

    pub fn duplicate(&self) -> Self {
        self.clone()
    }

    /// The bytes of the region, or `None` if it is not valid.
    pub fn map(&self) -> Option<&[u8]> {
        self.0.as_deref().map(Vec::as_slice)
    }
}

static SALT_SHARED_MEMORY_REGION: OnceLock<ReadOnlySharedMemoryRegion> = OnceLock::new();

/// Returns the region that holds the salt for the child processes. It is
/// created on the first call, and kept for the later calls.
///
/// # Panics
///
/// Panics if the salt is not set when the region is first created.
pub fn get_pseudonymization_salt_shared_memory_region() -> &'static ReadOnlySharedMemoryRegion {
    SALT_SHARED_MEMORY_REGION.get_or_init(create_salt_shared_memory_region)
}

fn create_salt_shared_memory_region() -> ReadOnlySharedMemoryRegion {
    // The salt is set before the child processes are launched.
    assert!(is_salt_initialized());
    let salt = get_pseudonymization_salt();
    ReadOnlySharedMemoryRegion::create(&salt.to_ne_bytes())
}

/// Attempts to set the salt from the region named on the command line. Does
/// nothing if the switch is not present.
///
/// `region_from_handle` turns the handle of the switch into a region. It returns
/// `None` if that fails.
pub fn maybe_initialize_pseudonymization_salt_from_shared_memory(
    command_line: &CommandLine,
    region_from_handle: impl FnOnce(&str) -> Option<ReadOnlySharedMemoryRegion>,
) {
    if !command_line.has_switch(PSEUDONYMIZATION_SALT_HANDLE) {
        return;
    }
    let handle = command_line
        .switch_value(PSEUDONYMIZATION_SALT_HANDLE)
        .to_string();
    if let Some(region) = region_from_handle(&handle) {
        internal::initialize_salt_from_shared_memory(region);
    }
}

pub mod internal {
    use super::*;

    /// Sets the salt from a region passed at launch. Returns true on success.
    pub fn initialize_salt_from_shared_memory(region: ReadOnlySharedMemoryRegion) -> bool {
        if !region.is_valid() {
            return false;
        }
        let Some(mapping) = region.map() else {
            return false;
        };
        let Some(bytes) = mapping
            .get(..std::mem::size_of::<u32>())
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        else {
            return false;
        };
        let salt = u32::from_ne_bytes(bytes);
        if salt == 0 {
            return false;
        }
        set_pseudonymization_salt(salt);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// The salt is process-wide, so the tests take turns.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn lock_and_reset() -> MutexGuard<'static, ()> {
        let guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        reset_salt_for_testing();
        guard
    }

    #[test]
    fn set_and_get_salt() {
        let _guard = lock_and_reset();
        set_pseudonymization_salt(0xDEAD_BEEF);
        assert_eq!(get_pseudonymization_salt(), 0xDEAD_BEEF);
    }

    // The salt must be set before it is read.
    #[test]
    #[should_panic]
    fn get_empty_salt() {
        let _guard = lock_and_reset();
        let _ = get_pseudonymization_salt();
    }

    #[test]
    #[should_panic]
    fn set_two_different_salts() {
        let _guard = lock_and_reset();
        set_pseudonymization_salt(0xDEAD_BEEF);
        set_pseudonymization_salt(0xBEEF_DEAD);
    }

    #[test]
    #[should_panic]
    fn set_zero_salt() {
        let _guard = lock_and_reset();
        set_pseudonymization_salt(0);
    }

    #[test]
    fn set_two_salts_allowed() {
        let _guard = lock_and_reset();
        set_pseudonymization_salt(0xDEAD_BEEF);
        set_pseudonymization_salt(0xDEAD_BEEF);
        assert_eq!(get_pseudonymization_salt(), 0xDEAD_BEEF);
    }

    #[test]
    fn is_salt_initialized_after_set() {
        let _guard = lock_and_reset();
        assert!(!is_salt_initialized());
        set_pseudonymization_salt(0xDEAD_BEEF);
        assert!(is_salt_initialized());
    }

    // Verifies the shared memory round trip used to pass the salt to child
    // processes.
    #[test]
    fn shared_memory_round_trip() {
        let _guard = lock_and_reset();
        set_pseudonymization_salt(0xDEAD_BEEF);
        let region = get_pseudonymization_salt_shared_memory_region();
        assert!(region.is_valid());

        // Duplicate the region, as if it were passed to a child process.
        let region_copy = region.duplicate();
        assert!(region_copy.is_valid());

        // The child process resets the salt and initializes it from the region.
        reset_salt_for_testing();
        assert!(!is_salt_initialized());
        assert!(internal::initialize_salt_from_shared_memory(region_copy));
        assert!(is_salt_initialized());
        assert_eq!(get_pseudonymization_salt(), 0xDEAD_BEEF);
    }

    #[test]
    fn shared_memory_invalid_region() {
        let _guard = lock_and_reset();
        let invalid_region = ReadOnlySharedMemoryRegion::default();
        assert!(!internal::initialize_salt_from_shared_memory(
            invalid_region
        ));
        assert!(!is_salt_initialized());
    }

    #[test]
    fn shared_memory_region_with_short_or_zero_contents_is_refused() {
        let _guard = lock_and_reset();
        let short = ReadOnlySharedMemoryRegion::create(&[1, 2, 3]);
        assert!(!internal::initialize_salt_from_shared_memory(short));
        let zero = ReadOnlySharedMemoryRegion::create(&0u32.to_ne_bytes());
        assert!(!internal::initialize_salt_from_shared_memory(zero));
        assert!(!is_salt_initialized());
    }
}
