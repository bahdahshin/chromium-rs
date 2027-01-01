// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/graph/node_inline_data_impl.h`.
//!
//! C++ stores a non-sparse element inline and a sparse one in a `unique_ptr`.
//! Here both are an `Option`, and the sparse one also boxes its value. The
//! choice changes the memory layout only.

/// `OptionalStorage<T>`: the element is stored as an `Option<T>`.
#[derive(Debug)]
pub struct OptionalStorage<T>(Option<T>);

impl<T> Default for OptionalStorage<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> OptionalStorage<T> {
    /// `Exists()`.
    pub fn exists(&self) -> bool {
        self.0.is_some()
    }

    /// `Create(args...)`. Panics if the element already exists.
    pub fn create(&mut self, value: T) -> &mut T {
        assert!(self.0.is_none(), "NodeInlineData already exists");
        self.0.insert(value)
    }

    /// `Destroy()`. Panics if the element does not exist.
    pub fn destroy(&mut self) {
        assert!(self.0.is_some(), "NodeInlineData does not exist");
        self.0 = None;
    }

    /// `Get()`. Panics if the element does not exist.
    pub fn get(&self) -> &T {
        let Some(value) = self.0.as_ref() else {
            panic!("NodeInlineData does not exist");
        };
        value
    }

    /// `Get()` for a mutable reference. Panics if the element does not exist.
    pub fn get_mut(&mut self) -> &mut T {
        let Some(value) = self.0.as_mut() else {
            panic!("NodeInlineData does not exist");
        };
        value
    }
}

/// `SparseStorage<T>`: the element is stored boxed, as a `unique_ptr`.
#[derive(Debug)]
pub struct SparseStorage<T>(Option<Box<T>>);

impl<T> Default for SparseStorage<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> SparseStorage<T> {
    /// `Exists()`.
    pub fn exists(&self) -> bool {
        self.0.is_some()
    }

    /// `Create(args...)`. Panics if the element already exists.
    pub fn create(&mut self, value: T) -> &mut T {
        assert!(self.0.is_none(), "NodeInlineData already exists");
        self.0.insert(Box::new(value))
    }

    /// `Destroy()`. Panics if the element does not exist.
    pub fn destroy(&mut self) {
        assert!(self.0.is_some(), "NodeInlineData does not exist");
        self.0 = None;
    }

    /// `Get()`. Panics if the element does not exist.
    pub fn get(&self) -> &T {
        let Some(value) = self.0.as_ref() else {
            panic!("NodeInlineData does not exist");
        };
        value
    }

    /// `Get()` for a mutable reference. Panics if the element does not exist.
    pub fn get_mut(&mut self) -> &mut T {
        let Some(value) = self.0.as_mut() else {
            panic!("NodeInlineData does not exist");
        };
        value
    }
}

/// `internal::Storage<T>`: the storage of one type, chosen by
/// `NodeInlineData::SPARSE`.
#[derive(Debug)]
pub enum Storage<T> {
    Optional(OptionalStorage<T>),
    Sparse(SparseStorage<T>),
}

impl<T> Storage<T> {
    /// An empty storage of the kind that `sparse` selects.
    pub fn new(sparse: bool) -> Self {
        if sparse {
            Self::Sparse(SparseStorage::default())
        } else {
            Self::Optional(OptionalStorage::default())
        }
    }

    pub fn exists(&self) -> bool {
        match self {
            Self::Optional(storage) => storage.exists(),
            Self::Sparse(storage) => storage.exists(),
        }
    }

    pub fn create(&mut self, value: T) -> &mut T {
        match self {
            Self::Optional(storage) => storage.create(value),
            Self::Sparse(storage) => storage.create(value),
        }
    }

    pub fn destroy(&mut self) {
        match self {
            Self::Optional(storage) => storage.destroy(),
            Self::Sparse(storage) => storage.destroy(),
        }
    }

    pub fn get(&self) -> &T {
        match self {
            Self::Optional(storage) => storage.get(),
            Self::Sparse(storage) => storage.get(),
        }
    }

    pub fn get_mut(&mut self) -> &mut T {
        match self {
            Self::Optional(storage) => storage.get_mut(),
            Self::Sparse(storage) => storage.get_mut(),
        }
    }
}
