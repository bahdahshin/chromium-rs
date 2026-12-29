// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/ref_counted.h`: the thread-safe reference count
//! of the GPU client.
//!
//! The header makes `gpu::RefCountedThreadSafe` another name for
//! `base::RefCountedThreadSafe`, a base class for classes that are counted.
//! In Rust, the count is the one of [`std::sync::Arc`], which wraps a value
//! rather than being its base class, so the header has no code here.
