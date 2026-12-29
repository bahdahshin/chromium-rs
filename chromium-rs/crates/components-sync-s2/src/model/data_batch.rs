// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_batch.h`.

/// `DataBatch`: the interface that the processor uses to read the data that it
/// requested from the service. The C++ `EntityData` is not in this slice, so
/// the entity type is an associated type.
pub trait DataBatch {
    /// `EntityData`.
    type Entity;

    /// Whether the batch has another pair.
    fn has_next(&self) -> bool;

    /// Returns a pair of storage key and owned entity data. This removes the pair
    /// from the batch, and must not be called when `has_next()` is false.
    fn next(&mut self) -> KeyAndData<Self::Entity>;
}

/// `KeyAndData`: a storage key and the owned entity data of it.
pub type KeyAndData<E> = (String, Box<E>);
