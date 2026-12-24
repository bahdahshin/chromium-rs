// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The services that every component here needs: the task queue with its
//! clock, and the histogram sink. Clones share the same queue and samples.

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;

/// Stands in for the sequence the C++ code runs on. It provides the posted
/// and delayed tasks and the time (`base::Time::Now()`, `TimeTicks::Now()`).
/// Tests move time with `fast_forward_by`.
#[derive(Clone, Default)]
pub struct Env {
    pub tasks: TaskQueue,
    pub histograms: Histograms,
}
