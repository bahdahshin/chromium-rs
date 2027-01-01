// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/cross_origin_storage/`: the profile cache of Cross-Origin
//! Storage, and the file writer that fills it.

pub mod file_writer_impl;
pub mod registry;

#[cfg(test)]
mod registry_tests;
