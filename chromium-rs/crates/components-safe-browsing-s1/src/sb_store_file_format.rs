// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Access to the Safe Browsing store file formats.
//!
//! Port of `components/safe_browsing/core/browser/db/sb_store_file_format.h`.

use chromium_proto::components::safe_browsing::core::browser::db::v4_store::V4StoreFileFormat;
use chromium_proto::components::safe_browsing::core::common::proto::v5_store::V5StoreFileFormat;

/// Holds a borrowed V4 or V5 store file format.
///
/// The C++ class holds two raw pointers, and each can be null. Each accessor
/// checks its own pointer, as the C++ `CHECK` does.
#[derive(Debug)]
pub struct SbStoreFileFormat<'a> {
    v4_file_format: Option<&'a mut V4StoreFileFormat>,
    v5_file_format: Option<&'a mut V5StoreFileFormat>,
}

impl<'a> SbStoreFileFormat<'a> {
    /// Wraps a V4 file format.
    pub fn from_v4(v4_file_format: &'a mut V4StoreFileFormat) -> Self {
        Self {
            v4_file_format: Some(v4_file_format),
            v5_file_format: None,
        }
    }

    /// Wraps a V5 file format.
    pub fn from_v5(v5_file_format: &'a mut V5StoreFileFormat) -> Self {
        Self {
            v4_file_format: None,
            v5_file_format: Some(v5_file_format),
        }
    }

    /// Returns the V4 file format.
    ///
    /// # Panics
    ///
    /// Panics if this holds no V4 file format (the C++ `CHECK`).
    pub fn v4_file_format(&self) -> &V4StoreFileFormat {
        self.v4_file_format
            .as_deref()
            .expect("SbStoreFileFormat holds no V4 file format")
    }

    /// Returns the V4 file format for writing.
    ///
    /// # Panics
    ///
    /// Panics if this holds no V4 file format (the C++ `CHECK`).
    pub fn v4_file_format_mutable(&mut self) -> &mut V4StoreFileFormat {
        self.v4_file_format
            .as_deref_mut()
            .expect("SbStoreFileFormat holds no V4 file format")
    }

    /// Returns the V5 file format.
    ///
    /// # Panics
    ///
    /// Panics if this holds no V5 file format (the C++ `CHECK`).
    pub fn v5_file_format(&self) -> &V5StoreFileFormat {
        self.v5_file_format
            .as_deref()
            .expect("SbStoreFileFormat holds no V5 file format")
    }

    /// Returns the V5 file format for writing.
    ///
    /// # Panics
    ///
    /// Panics if this holds no V5 file format (the C++ `CHECK`).
    pub fn v5_file_format_mutable(&mut self) -> &mut V5StoreFileFormat {
        self.v5_file_format
            .as_deref_mut()
            .expect("SbStoreFileFormat holds no V5 file format")
    }
}
