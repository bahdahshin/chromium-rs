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
//! | `base::RunLoop` | [`task::RunLoop`] |
//! | `PostTask` from another thread | [`task::RemotePoster`] |
//! | `base::ObserverList`, `base::RepeatingCallbackList` | [`observers`] |
//! | `base::Token`, `base::UnguessableToken`, `base::RandInt`, `base::RandDouble` | [`token`] |
//! | `base::CommandLine` | [`command_line`] |
//! | `base::Feature`, `ScopedFeatureList` | [`feature`] |
//! | `UmaHistogram*`, `HistogramTester` | [`metrics::Histograms`] |
//! | `HashMetricName`, `HashFieldTrialName` | [`metrics_hashes`] |
//! | `base::FeatureParam` | [`feature::FeatureParam`], [`feature::EnumFeatureParam`] |
//! | `base::TimeDeltaFromString` | [`time::time_delta_from_string`] |
//! | `base::Pickle`, `base::PickleIterator` | [`pickle`] |
//! | `base::EscapePath`, `base::UnescapeURLComponent` and similar | [`escape`] |
//! | `base::HashInts` | [`hash`] |
//! | `base::UnsafeSharedMemoryRegion`, without mapping | [`shared_memory`] |
//! | `base::Value`, `JSONReader`, `JSONWriter` | [`value::Value`] |
//! | `StringToInt`, `HexEncode`, `Base64Encode`, `Base64UrlEncode`, trimming | [`strings`] |
//! | `SpanReader`, `SpanWriter` | [`bytes`] |
//!
//! Use the standard library for the rest:
//!
//! | C++ | Rust |
//! |---|---|
//! | `scoped_refptr`, `WeakPtr` | `Rc`, `Weak` |
//! | `OnceCallback`, `RepeatingCallback` | `Box<dyn FnOnce()>`, `Rc<dyn Fn()>` |
//! | `EnumSet`, `flat_set`, `flat_map`, `FixedFlatMap` | `BTreeSet`, `BTreeMap`, or a `match` |
//! | `CheckedNumeric`, `ClampedNumeric`, `saturated_cast` | `checked_`, `saturating_` methods, `as` from floats |
//! | `base::expected` | `Result` |
//! | `CHECK` on data from outside | `Option` or `Result`, and say so in the documentation |
//! | `DCHECK` | `debug_assert!` |
//! | `LOG`, tracing, crash keys, sequence checkers | leave out |

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod bytes;
pub mod command_line;
pub mod escape;
pub mod feature;
pub mod hash;
pub mod metrics;
pub mod metrics_hashes;
pub mod observers;
pub mod pickle;
pub mod shared_memory;
pub mod strings;
pub mod task;
pub mod time;
pub mod token;
pub mod value;
