// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `SyncSchedulerImpl`, from `sync_scheduler_impl_unittest.cc`.
//!
//! Each C++ `TEST_F` is one `#[test]` here, with the same name in snake case,
//! in the same order as the C++ file.

mod access_token;
mod backoff;
mod config;
mod connection;
mod fixture;
mod nudges;
mod polling;
mod throttling;
