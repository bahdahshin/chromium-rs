// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/image_fetcher/core/cache/image_store_types.h`.
//!
//! The C++ metadata callback carries `CachedImageMetadataProto`, which no crate
//! of the tree provides yet, so the metadata type is a parameter. Image bytes
//! and keys are `Vec<u8>`, since the C++ strings hold arbitrary bytes.

use chromium_base::time::TimeDelta;

/// `image_fetcher::InitializationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitializationStatus {
    Uninitialized,
    Initialized,
    InitFailure,
}

/// `image_fetcher::CacheOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CacheOption {
    BestEffort = 0,
    HoldUntilExpired = 1,
}

/// `ImageDataCallback`: whether the image needs transcoding, and its bytes.
pub type ImageDataCallback = Box<dyn FnOnce(bool, Vec<u8>)>;

/// `ImageStoreOperationCallback`.
pub type ImageStoreOperationCallback = Box<dyn FnOnce(bool)>;

/// `ImageMetadataCallback`, for the metadata type `M`.
pub type ImageMetadataCallback<M> = Box<dyn FnOnce(Option<M>)>;

/// `KeysCallback`.
pub type KeysCallback = Box<dyn FnOnce(Vec<Vec<u8>>)>;

/// `StoreKeysCallback`.
pub type StoreKeysCallback = Box<dyn FnOnce(Option<Vec<Vec<u8>>>)>;

/// `ExpirationInterval`: no interval when `None`.
pub type ExpirationInterval = Option<TimeDelta>;
