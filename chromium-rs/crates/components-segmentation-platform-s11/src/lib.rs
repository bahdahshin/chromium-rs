// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the segmentation platform default models and helpers that the
//! Chromium C++ builds in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//! - `chrome/services/readaloud/audio_renderer/word_boundary_queue.h` and `.cc`,
//!   with all 28 of its unit tests.
//! - `components/segmentation_platform/internal/local_state_helper_impl.h` and
//!   `.cc`. The C++ has no unit test file for it; the tests of
//!   `local_state_helper_impl` in this crate are written from the C++ code.
//! - `chrome/services/sharing/nearby/platform/bluetooth_classic_medium.h` and
//!   `.cc`, with all 23 tests of `bluetooth_classic_medium_unittest.cc`.
//! - `components/segmentation_platform/embedder/home_modules/tab_group_sync_promo.h`
//!   and `.cc`, with all tests of `tab_group_sync_promo_unittest.cc`.
//! - `components/segmentation_platform/embedder/home_modules/default_browser_promo_ephemeral_module.h`
//!   and `.cc`, with all tests of its unit test file.
//! - `components/segmentation_platform/embedder/home_modules/fusebox_promo.h`
//!   and `.cc`, with all tests of `fusebox_promo_unittest.cc`.
//! - `components/segmentation_platform/embedder/default_model/intentional_user_model.h`
//!   and `.cc`, with all tests of `intentional_user_model_unittest.cc`.
//! - `components/segmentation_platform/internal/database/cached_result_writer.h`
//!   and `.cc`, with all tests of `cached_result_writer_unittest.cc`.
//! - `components/omnibox/browser/fusebox_action_mojo_utils.h` and `.cc`, with
//!   the tests of `fusebox_action_mojo_utils_unittest.cc`. The debug printer of
//!   `fusebox_action_mojo_test_utils.cc` is ported with `DebugPrintFuseboxAction`.
//! - `components/omnibox/browser/enterprise_search_aggregator_suggestions_service.h`
//!   and `.cc`, with all three `TEST_F` of
//!   `enterprise_search_aggregator_suggestions_service_unittest.cc`.
//! - `chrome/installer/util/duplicate_tree_detector.h` and `.cc`. Both are for
//!   Windows only: they call `::GetLastError` and the Windows error codes, so the
//!   file is marked `other-system Windows`. In `chrome/installer/util/BUILD.gn`
//!   both sources and the unit test file are inside `if (is_win)`. The C++ unit
//!   test file is not ported.
//!
//! ## Not ported
//! - Nothing in the C++ files listed above is left out, except the Windows-only
//!   `duplicate_tree_detector.cc`.
//!
//! ## Tests not ported
//! - `chrome/installer/util/duplicate_tree_detector_unittest.cc`: the C++ file
//!   is Windows-only, and the test is not ported with it.
//!
//! ## Differences from the C++
//! - `WordBoundaryQueue` owns a `VecDeque` in place of `base::circular_deque`.
//!   `TimeDelta` divided by a `double` truncates the quotient to microseconds,
//!   as the C++ `operator/` does.
//! - `WordBoundaryQueue::empty()` is `is_empty()`.
//! - The logging of the average highlight delay in the queue is not
//!   ported.
//! - `LocalStateHelper::GetInstance()` is a thread-local instance, reached
//!   through `LocalStateHelperImpl::instance`. The C++ instance is process-wide.
//! - Bluetooth: observers are delivered synchronously, where the C++ uses a Mojo
//!   pipe. The thread-based tests run on one thread, with the same interleaving.
//!   `create_pairing` returns `None`, since there is no pairing type. The
//!   disconnect handler is stored but never called, as the C++ fake never drops
//!   its session. `DeviceCallback` and `DiscoveryCallback` are `Rc<dyn Fn>`.
//! - Home modules: the C++ reads the global feature list; these ports take the
//!   `FeatureList` as an argument (`new` or `is_enabled`). `FuseboxPromo` checks
//!   the guided tour flag in `compute_card_result`, as the C++ does.
//! - The forced ephemeral card is placed on top, as the non-Android branch of
//!   `get_forced_ephemeral_module_show_result` does. The C++ test
//!   `ForceShowOverridesChecks` expects `kLast`, which only Android gives; the
//!   Rust test asserts `Top`.
//! - `CachedResultWriter` reads the wall clock for the timestamps (`std::time`),
//!   as `base::Time::Now()` does; the expiration checks read the injected clock.
//! - `fusebox_action::sync_fusebox_action_proto_to_mojo` returns the Mojo struct
//!   by value, not a pointer. An unknown proto value is left unset where the C++
//!   assigns it (`preferred_inventory`), or where the C++ asserts. The query action
//!   override starts at `kPaste`, as the C++ Mojo default does.
//! - The enterprise search aggregator service is generic over the identity
//!   manager, which implements `IdentityManagerForPrimaryFetcher`. The C++
//!   identity manager pointer is owned through `Rc`. The variations header
//!   calls (`AppendVariationsHeader` and `RemoveVariationsHeaderIfNeeded`) are
//!   the trait `VariationsHeaderEnv`, because the `VariationsEnv` of
//!   `components-safe-browsing-s4` needs a Google URL environment that the
//!   service does not hold. The network is the `URLLoaderFactory` of
//!   `SimpleURLLoader`, and the service's `KeyedService` base is not modeled.
//! - The query is `&[u16]`, and the request body is `String` (JSON text), with
//!   unpaired UTF-16 units replaced, as `base::WriteJson` does. The response
//!   body is `Option<Vec<u8>>`.
//! - The clock is passed to the constructor. The C++ fetcher reads the real
//!   clock.
//! - The token fetcher is stored before it starts. In the C++ it is stored
//!   after its constructor, which starts it.
//! - The C++ `DCHECK`s are `debug_assert!`, and `CHECK_EQ` is an `assert_eq!`.
//! - The test fakes in `test_fakes.rs` mirror the C++ `TestURLLoaderFactory` and
//!   `IdentityTestEnvironment`. The fake factory records each loader's request
//!   and can send a redirect, and its fake environment converts the request to
//!   mojom. The fake variations env appends the header to the
//!   `discoveryengine.googleapis.com` host only, which is the one host the
//!   tests use.
//! - `test_support` is a copy of the helpers of `components-segmentation-platform-s10`,
//!   because those are private to that crate.

pub mod chrome;
pub mod components;

#[cfg(test)]
mod test_support;
