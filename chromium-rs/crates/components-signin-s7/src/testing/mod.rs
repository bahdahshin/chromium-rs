// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only fakes. `fake` is the fake internal services of an identity
//! manager, `env` is the fixture on it, and `regex` is a backtracking regular
//! expression engine that stands in for ICU in the tests of the username
//! patterns.

pub mod env;
pub mod fake;
pub mod prefs;
pub mod preview;
pub mod regex;
