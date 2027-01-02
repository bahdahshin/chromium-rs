// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`crate::throttling_url_loader`], ported from
//! `third_party/blink/common/loader/throttling_url_loader_unittest.cc`. The
//! fixture and its fakes are in [`fixture`].

mod fixture;
mod tests_basic;
mod tests_redirect;
mod tests_response;
mod tests_restart;
