// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/public/cpp/buckets/constants.{h,cc}`.

/// Name of the default storage bucket. Leading underscores are not allowed in
/// user-specified bucket names, so this name cannot clash with one.
pub const DEFAULT_BUCKET_NAME: &[u8] = b"_default";
