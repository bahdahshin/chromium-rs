// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/pre_prefetch_handle.h`.

/// `content::PrePrefetchHandle`. The class has no members: it is held for its
/// lifetime, and dropping it ends that. It cannot be copied.
pub trait PrePrefetchHandle {}
