// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Strings that are kept in memory in a form that other code in the process
//! cannot read directly, and that are zeroed when they are freed.
//!
//! On Linux the C++ code keeps the data as it is. The helpers below return the
//! same results as the Linux branch of the C++ code.

/// `crypto::internal::MaybeRoundUp`. On Linux the size is not changed.
pub fn maybe_round_up(size: usize) -> usize {
    size
}

/// `crypto::internal::MaybeEncryptBuffer`. On Linux nothing is encrypted, so
/// this returns false and leaves the buffer as it is.
pub fn maybe_encrypt_buffer<T>(_buffer: &mut [T]) -> bool {
    false
}

/// `crypto::internal::MaybeDecryptBuffer`. On Linux nothing is decrypted, so
/// this returns false and leaves the buffer as it is.
pub fn maybe_decrypt_buffer<T>(_buffer: &mut [T]) -> bool {
    false
}

/// Called with the zeroed contents of a secure buffer when it is freed.
pub trait DeallocateObserver<T>: Default {
    fn observe(&self, items: &[T]);
}

/// `crypto::internal::NoOpDeallocateObserver`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoOpDeallocateObserver;

impl<T> DeallocateObserver<T> for NoOpDeallocateObserver {
    fn observe(&self, _items: &[T]) {}
}

/// The storage of `SecureAllocator`. The items are zeroed when the buffer is
/// dropped, then `O` observes them.
#[derive(Clone, Debug)]
pub struct SecureBuffer<T: Copy + Default, O: DeallocateObserver<T> = NoOpDeallocateObserver> {
    items: Vec<T>,
    observer: std::marker::PhantomData<O>,
}

impl<T: Copy + Default, O: DeallocateObserver<T>> SecureBuffer<T, O> {
    /// Allocates an empty buffer with room for `capacity` items.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            items: Vec::with_capacity(capacity),
            observer: std::marker::PhantomData,
        }
    }

    /// Takes the items of `items`.
    pub fn from_vec(items: Vec<T>) -> Self {
        Self {
            items,
            observer: std::marker::PhantomData,
        }
    }

    /// Copies `items` into a new buffer.
    pub fn from_slice(items: &[T]) -> Self {
        Self::from_vec(items.to_vec())
    }

    pub fn as_slice(&self) -> &[T] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items, for writing.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.items
    }

    /// Appends `value` to the buffer.
    pub fn push(&mut self, value: T) {
        self.items.push(value);
    }
}

impl<T: Copy + Default + PartialEq, O: DeallocateObserver<T>> PartialEq for SecureBuffer<T, O> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<T: Copy + Default + Eq, O: DeallocateObserver<T>> Eq for SecureBuffer<T, O> {}

impl<T: Copy + Default, O: DeallocateObserver<T>> Drop for SecureBuffer<T, O> {
    fn drop(&mut self) {
        // The C++ allocator zeroes the whole allocation, not only the items that
        // are in use: items removed by a truncation are still in memory. Clearing
        // and then resizing writes a default value to every slot of the capacity.
        let capacity = self.items.capacity();
        self.items.clear();
        self.items.resize(capacity, T::default());
        std::hint::black_box(&self.items);
        O::default().observe(&self.items);
    }
}

/// `crypto::ProcessBound`: a string that is kept in a form that is only
/// decrypted when it is read.
#[derive(Clone, Debug, Default)]
pub struct ProcessBound<T: Copy + Default + PartialEq> {
    maybe_encrypted_data: Vec<T>,
    original_size: usize,
    encrypted: bool,
}

impl<T: Copy + Default + PartialEq> ProcessBound<T> {
    /// Stores `value`. If `encrypted` is true, the data is padded to the size
    /// that `maybe_round_up` returns, and encryption is tried.
    pub fn new(value: &[T], encrypted: bool) -> Self {
        let original_size = value.len();
        let target_size = if encrypted {
            maybe_round_up(value.len())
        } else {
            value.len()
        };
        let mut data = Vec::with_capacity(target_size);
        data.extend_from_slice(value);
        let encrypted = if encrypted {
            data.resize(target_size, T::default());
            maybe_encrypt_buffer(&mut data)
        } else {
            false
        };
        Self {
            maybe_encrypted_data: data,
            original_size,
            encrypted,
        }
    }

    /// Returns the string, decrypted if it was encrypted.
    ///
    /// # Panics
    ///
    /// Panics if the data is encrypted and cannot be decrypted.
    pub fn value(&self) -> Vec<T> {
        self.decrypt_data()
    }

    /// Returns the string in a buffer that is zeroed when it is dropped.
    ///
    /// # Panics
    ///
    /// As [`ProcessBound::value`].
    pub fn secure_value(&self) -> SecureBuffer<T, NoOpDeallocateObserver> {
        SecureBuffer::from_vec(self.decrypt_data())
    }

    pub fn size(&self) -> usize {
        self.original_size
    }

    pub fn empty(&self) -> bool {
        self.size() == 0
    }

    pub fn is_encrypted(&self) -> bool {
        self.encrypted
    }

    /// `ProcessBound::DecryptData`.
    ///
    /// # Panics
    ///
    /// Panics if the data is encrypted and cannot be decrypted.
    fn decrypt_data(&self) -> Vec<T> {
        if !self.encrypted || self.original_size == 0 {
            return self
                .maybe_encrypted_data
                .get(..self.original_size)
                .map(<[T]>::to_vec)
                .unwrap_or_default();
        }
        let mut decrypted = self.maybe_encrypted_data.clone();
        assert!(
            maybe_decrypt_buffer(&mut decrypted),
            "MaybeDecryptBuffer failed"
        );
        decrypted.truncate(self.original_size);
        decrypted
    }
}

impl<T: Copy + Default + PartialEq> Drop for ProcessBound<T> {
    fn drop(&mut self) {
        self.maybe_encrypted_data.fill(T::default());
        std::hint::black_box(&self.maybe_encrypted_data);
    }
}

/// `crypto::ProcessBoundString`.
pub type ProcessBoundString = ProcessBound<u8>;
/// `crypto::ProcessBoundWString`. `wchar_t` is 32 bits on Linux.
pub type ProcessBoundWString = ProcessBound<u32>;
/// `crypto::ProcessBoundU16String`.
pub type ProcessBoundU16String = ProcessBound<u16>;
/// `crypto::SecureString`.
pub type SecureString = SecureBuffer<u8>;
/// `crypto::SecureWString`.
pub type SecureWString = SecureBuffer<u32>;
/// `crypto::SecureU16String`.
pub type SecureU16String = SecureBuffer<u16>;
