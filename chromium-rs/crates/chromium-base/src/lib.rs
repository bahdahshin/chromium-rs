// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Shared stand-ins for the parts of Chromium's `base` that the ports need.
//!
//! These are small safe Rust types with the behaviour the ports rely on. They
//! are not ports of `base`, and do not count towards the converted lines.
//!
//! | C++ | Here |
//! |---|---|
//! | `base::TimeDelta`, `base::Time`, `base::TimeTicks` | [`time`] |
//! | `base::Clock`, `base::SimpleTestClock` | [`time::Clock`], [`time::TestClock`] |
//! | `SequencedTaskRunner`, `OneShotTimer`, `TaskEnvironment::MOCK_TIME` | [`task::TaskQueue`] |
//! | `base::Feature`, `ScopedFeatureList` | [`feature`] |
//! | `UmaHistogram*`, `HistogramTester` | [`metrics::Histograms`] |
//! | `base::Value`, `JSONReader`, `JSONWriter` | [`value::Value`] |
//! | `StringToInt`, `HexEncode`, `Base64Encode`, trimming | [`strings`] |
//! | `SpanReader`, `SpanWriter` | [`bytes`] |

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod bytes;
pub mod feature;
pub mod metrics;
pub mod strings;
pub mod task;
pub mod time;
pub mod value;
