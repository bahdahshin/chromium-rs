// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/base/protected_sequence_synchronizer.h`: wrappers for data that an owner
//! thread and a protected sequence on another thread both use.
//!
//! The C++ wrappers are templates that differ for `std::unique_ptr<T>`. Rust has
//! no such specialization, so the owned-pointer forms are the `...Unique`
//! types, which return `Option<&T>` instead of `&T`.

/// Tells whether the calling thread is the owner, and coordinates with the
/// protected sequence that runs on another thread.
pub trait ProtectedSequenceSynchronizer {
    /// Returns true if the current thread is the owner and producer of these data.
    fn is_owner_thread(&self) -> bool;

    /// Returns true if a non-owner thread is currently running a protected
    /// sequence. The owner thread must be responsible for transitioning the
    /// return value from false to true, and the non-owner thread must be
    /// responsible for transitioning from true to false.
    fn in_protected_sequence(&self) -> bool;

    /// Blocks execution of the owner thread until a non-owner thread finishes
    /// executing a protected sequence. It is an error for this to be called on
    /// a non-owner thread.
    fn wait_for_protected_sequence_completion(&self);
}

/// `ProtectedSequenceForbidden<T>`: the owner thread may read and write.
#[derive(Debug, Default)]
pub struct ProtectedSequenceForbidden<T> {
    value: T,
}

impl<T> ProtectedSequenceForbidden<T> {
    /// Stores `value`, as the C++ variadic constructor forwards its arguments.
    pub fn new(value: T) -> Self {
        Self { value }
    }

    /// Reads the value on the owner thread.
    pub fn read(&self, synchronizer: &impl ProtectedSequenceSynchronizer) -> &T {
        debug_assert!(synchronizer.is_owner_thread());
        &self.value
    }

    /// Writes the value on the owner thread.
    pub fn write(&mut self, synchronizer: &impl ProtectedSequenceSynchronizer) -> &mut T {
        debug_assert!(synchronizer.is_owner_thread());
        &mut self.value
    }
}

/// `ProtectedSequenceReadable<T>`: the protected sequence may read while the
/// owner waits before it writes.
#[derive(Debug, Default)]
pub struct ProtectedSequenceReadable<T> {
    value: T,
}

impl<T> ProtectedSequenceReadable<T> {
    /// Stores `value`.
    pub fn new(value: T) -> Self {
        Self { value }
    }

    /// Reads the value on the owner thread or in the protected sequence.
    pub fn read(&self, synchronizer: &impl ProtectedSequenceSynchronizer) -> &T {
        debug_assert!(synchronizer.is_owner_thread() || synchronizer.in_protected_sequence());
        &self.value
    }

    /// Writes the value on the owner thread, after the protected sequence ends.
    pub fn write(&mut self, synchronizer: &impl ProtectedSequenceSynchronizer) -> &mut T {
        debug_assert!(synchronizer.is_owner_thread());
        synchronizer.wait_for_protected_sequence_completion();
        &mut self.value
    }
}

/// `ProtectedSequenceWritable<T>`: the protected sequence may write, and the
/// owner waits for it before it reads or writes.
#[derive(Debug, Default)]
pub struct ProtectedSequenceWritable<T> {
    value: T,
}

impl<T> ProtectedSequenceWritable<T> {
    /// Stores `value`.
    pub fn new(value: T) -> Self {
        Self { value }
    }

    /// Reads the value. On the owner thread this first waits for the protected
    /// sequence to complete.
    pub fn read(&self, synchronizer: &impl ProtectedSequenceSynchronizer) -> &T {
        debug_assert!(synchronizer.is_owner_thread() || synchronizer.in_protected_sequence());
        if synchronizer.is_owner_thread() {
            synchronizer.wait_for_protected_sequence_completion();
        }
        &self.value
    }

    /// Writes the value. On the owner thread this first waits for the protected
    /// sequence to complete.
    pub fn write(&mut self, synchronizer: &impl ProtectedSequenceSynchronizer) -> &mut T {
        debug_assert!(synchronizer.is_owner_thread() || synchronizer.in_protected_sequence());
        if synchronizer.is_owner_thread() {
            synchronizer.wait_for_protected_sequence_completion();
        }
        &mut self.value
    }
}

/// `ProtectedSequenceForbidden<std::unique_ptr<T>>`.
#[derive(Debug, Default)]
pub struct ProtectedSequenceForbiddenUnique<T> {
    value: Option<Box<T>>,
}

impl<T> ProtectedSequenceForbiddenUnique<T> {
    /// Stores `value`, which may be null, as an empty `Option`.
    pub fn new(value: Option<Box<T>>) -> Self {
        Self { value }
    }

    /// Reads the pointer on the owner thread. Returns None for a null pointer.
    pub fn read(&self, synchronizer: &impl ProtectedSequenceSynchronizer) -> Option<&T> {
        debug_assert!(synchronizer.is_owner_thread());
        self.value.as_deref()
    }

    /// Gives the owned pointer, which the owner thread may replace.
    pub fn write(
        &mut self,
        synchronizer: &impl ProtectedSequenceSynchronizer,
    ) -> &mut Option<Box<T>> {
        debug_assert!(synchronizer.is_owner_thread());
        &mut self.value
    }
}

/// `ProtectedSequenceReadable<std::unique_ptr<T>>`.
#[derive(Debug, Default)]
pub struct ProtectedSequenceReadableUnique<T> {
    value: Option<Box<T>>,
}

impl<T> ProtectedSequenceReadableUnique<T> {
    /// Stores `value`.
    pub fn new(value: Option<Box<T>>) -> Self {
        Self { value }
    }

    /// Reads the pointer. Returns None for a null pointer.
    pub fn read(&self, _synchronizer: &impl ProtectedSequenceSynchronizer) -> Option<&T> {
        self.value.as_deref()
    }

    /// Gives the owned pointer, after the protected sequence ends.
    pub fn write(
        &mut self,
        synchronizer: &impl ProtectedSequenceSynchronizer,
    ) -> &mut Option<Box<T>> {
        debug_assert!(synchronizer.is_owner_thread());
        synchronizer.wait_for_protected_sequence_completion();
        &mut self.value
    }
}

/// `ProtectedSequenceWritable<std::unique_ptr<T>>`.
#[derive(Debug, Default)]
pub struct ProtectedSequenceWritableUnique<T> {
    value: Option<Box<T>>,
}

impl<T> ProtectedSequenceWritableUnique<T> {
    /// Stores `value`.
    pub fn new(value: Option<Box<T>>) -> Self {
        Self { value }
    }

    /// Reads the pointer. On the owner thread this first waits for the
    /// protected sequence to complete.
    pub fn read(&self, synchronizer: &impl ProtectedSequenceSynchronizer) -> Option<&T> {
        debug_assert!(synchronizer.is_owner_thread() || synchronizer.in_protected_sequence());
        if synchronizer.is_owner_thread() {
            synchronizer.wait_for_protected_sequence_completion();
        }
        self.value.as_deref()
    }

    /// Gives the owned pointer. On the owner thread this first waits for the
    /// protected sequence to complete.
    pub fn write(
        &mut self,
        synchronizer: &impl ProtectedSequenceSynchronizer,
    ) -> &mut Option<Box<T>> {
        debug_assert!(synchronizer.is_owner_thread() || synchronizer.in_protected_sequence());
        if synchronizer.is_owner_thread() {
            synchronizer.wait_for_protected_sequence_completion();
        }
        &mut self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A synchronizer whose answers are set by the test. It counts the waits.
    struct FakeSynchronizer {
        owner: bool,
        in_sequence: bool,
        waits: Cell<u32>,
    }

    impl FakeSynchronizer {
        fn owner() -> Self {
            Self {
                owner: true,
                in_sequence: false,
                waits: Cell::new(0),
            }
        }
        fn protected_sequence() -> Self {
            Self {
                owner: false,
                in_sequence: true,
                waits: Cell::new(0),
            }
        }
    }

    impl ProtectedSequenceSynchronizer for FakeSynchronizer {
        fn is_owner_thread(&self) -> bool {
            self.owner
        }
        fn in_protected_sequence(&self) -> bool {
            self.in_sequence
        }
        fn wait_for_protected_sequence_completion(&self) {
            self.waits.set(self.waits.get() + 1);
        }
    }

    #[test]
    fn forbidden_reads_and_writes_on_the_owner_thread() {
        let owner = FakeSynchronizer::owner();
        let mut value = ProtectedSequenceForbidden::new(3);
        assert_eq!(3, *value.read(&owner));
        *value.write(&owner) = 4;
        assert_eq!(4, *value.read(&owner));
        assert_eq!(0, owner.waits.get());
    }

    #[test]
    fn readable_waits_before_a_write_on_the_owner_thread() {
        let owner = FakeSynchronizer::owner();
        let mut value = ProtectedSequenceReadable::new(String::from("a"));
        assert_eq!("a", value.read(&owner));
        assert_eq!(0, owner.waits.get());
        value.write(&owner).push('b');
        assert_eq!(1, owner.waits.get());
        assert_eq!("ab", value.read(&owner));
    }

    #[test]
    fn readable_read_does_not_wait_in_the_protected_sequence() {
        let sequence = FakeSynchronizer::protected_sequence();
        let value = ProtectedSequenceReadable::new(7);
        assert_eq!(7, *value.read(&sequence));
        assert_eq!(0, sequence.waits.get());
    }

    #[test]
    fn writable_read_waits_on_the_owner_thread_only() {
        let owner = FakeSynchronizer::owner();
        let sequence = FakeSynchronizer::protected_sequence();
        let mut value = ProtectedSequenceWritable::new(1);
        assert_eq!(1, *value.read(&owner));
        assert_eq!(1, owner.waits.get());
        assert_eq!(1, *value.read(&sequence));
        assert_eq!(0, sequence.waits.get());
        *value.write(&sequence) = 2;
        assert_eq!(2, *value.read(&sequence));
        assert_eq!(0, sequence.waits.get());
        *value.write(&owner) = 3;
        assert_eq!(2, owner.waits.get());
        assert_eq!(3, *value.read(&owner));
        assert_eq!(3, owner.waits.get());
    }

    #[test]
    fn unique_forbidden_reads_none_for_a_null_pointer() {
        let owner = FakeSynchronizer::owner();
        let mut value: ProtectedSequenceForbiddenUnique<u32> =
            ProtectedSequenceForbiddenUnique::new(None);
        assert!(value.read(&owner).is_none());
        *value.write(&owner) = Some(Box::new(9));
        assert_eq!(Some(&9), value.read(&owner));
    }

    #[test]
    fn unique_readable_waits_only_for_a_write() {
        let owner = FakeSynchronizer::owner();
        let mut value = ProtectedSequenceReadableUnique::new(Some(Box::new(5)));
        assert_eq!(Some(&5), value.read(&owner));
        assert_eq!(0, owner.waits.get());
        *value.write(&owner) = None;
        assert_eq!(1, owner.waits.get());
        assert!(value.read(&owner).is_none());
    }

    #[test]
    fn unique_writable_waits_on_owner_read_and_write() {
        let owner = FakeSynchronizer::owner();
        let sequence = FakeSynchronizer::protected_sequence();
        let mut value = ProtectedSequenceWritableUnique::new(Some(Box::new(1)));
        assert_eq!(Some(&1), value.read(&owner));
        assert_eq!(1, owner.waits.get());
        assert_eq!(Some(&1), value.read(&sequence));
        assert_eq!(0, sequence.waits.get());
        *value.write(&sequence) = Some(Box::new(2));
        assert_eq!(0, sequence.waits.get());
        assert_eq!(Some(&2), value.read(&owner));
        assert_eq!(2, owner.waits.get());
    }
}
