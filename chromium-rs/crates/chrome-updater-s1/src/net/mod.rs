// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/net`.
//!
//! `chunk_queue.h` and `download_stream_writer.h` are Objective-C (`NSData`,
//! `NSURLSessionTask`) and only built on Apple systems, so they are not ported.

pub mod fallback_net_fetcher;
