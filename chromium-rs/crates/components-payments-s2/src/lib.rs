// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of slice `components-payments-s2`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/payments/core/error_logger.h`, `error_logger.cc`:
//!   [`error_logger`].
//! - `components/payments/content/developer_console_logger.h`,
//!   `developer_console_logger.cc`: [`developer_console_logger`].
//! - `components/payments/core/payment_currency_amount.h`,
//!   `payment_currency_amount.cc`: [`payment_currency_amount`].
//! - `components/payments/core/payment_item.h`, `payment_item.cc`:
//!   [`payment_item`].
//! - `components/payments/core/payment_method_data.h`,
//!   `payment_method_data.cc`: [`payment_method_data`].
//! - `components/payments/core/payment_details_modifier.h`,
//!   `payment_details_modifier.cc`: [`payment_details_modifier`].
//! - `components/payments/core/payment_shipping_option.h`,
//!   `payment_shipping_option.cc`: [`payment_shipping_option`].
//! - `components/payments/core/payment_details.h`, `payment_details.cc`:
//!   [`payment_details`].
//! - `components/payments/content/payment_request_converter.h`,
//!   `payment_request_converter.cc`: [`payment_request_converter`].
//! - `components/chromeos_camera/dmabuf_utils.h`, `dmabuf_utils.cc`:
//!   [`dmabuf_utils`].
//! - `components/gwp_asan/client/lightweight_detector/shared_state.h`:
//!   [`shared_state`].
//! - `components/gwp_asan/common/pack_stack_trace.h`,
//!   `pack_stack_trace.cc`: [`pack_stack_trace`].
//! - `components/link_header_util/link_header_util.h`,
//!   `link_header_util.cc`: [`link_header_util`].
//! - `components/tracing/common/tracing_scenarios_config.h`,
//!   `tracing_scenarios_config.cc`: [`tracing_scenarios_config`], with the
//!   preset config in [`preset_tracing_config`].
//! - `components/remote_cocoa/browser/scoped_cg_window_id.h`,
//!   `scoped_cg_window_id.cc`: [`scoped_cg_window_id`].
//! - `components/remote_cocoa/common/file_path_with_access_grant.h`:
//!   [`file_path_with_access_grant`].
//! - `components/keyed_service/core/dependency_graph.h`,
//!   `dependency_graph.cc`: [`dependency_graph`].
//!
//! ## Not ported
//!
//! - `kMacAppShimFileAccessGrants` in `file_path_with_access_grant.h`: its
//!   default is set in a `.mm` file that is not in this slice. The grant
//!   creation and acquisition are the trait `FileAccessGrants`, and the
//!   caller passes the state of the feature.
//! - `FilePathWithAccessGrant::SetAcquireAccessCallbackForTesting` is defined
//!   in `file_path_with_access_grant.mm`, which is not in the source tree. Its
//!   test callback is not ported.
//! - The Mojo `StructTraits` of `file_path_with_access_grant.h`, and the
//!   `.mojom` file, are not in this slice.
//! - The protocol buffers and snappy of `tracing_scenarios_config.cc`: they
//!   are the trait `ScenarioConfigDecoder`.
//! - `DependencyNode` of `dependency_graph.h`: nodes are any `Copy + Ord +
//!   Hash` value.
//! - The `DLOG`, `PLOG` and `LOG` lines of `dmabuf_utils.cc` are not written.
//!   `error_logger` writes its messages to stderr.
//! - The blink PaymentRequest Mojo types used by `payment_request_converter`
//!   are in its `mojom` module: `chromium-mojom` does not generate
//!   `third_party/blink/public/mojom/payments/payment_request.mojom` yet.
//! - `dmabuf_utils.cc` reads a Mojo handle through the trait
//!   `PlatformHandleSource`, since a Mojo handle is a number here.
//!
//! ## Tests not ported
//!
//! Every `TEST`, `TEST_F` and `TEST_P` of the unit tests of this slice is
//! ported. `FUZZ_TEST(PaymentCurrencyAmountFuzzTest, FromValueDictDoesNotCrash)`
//! runs random input in the C++; here it runs a few fixed inputs. The
//! `DumpAsGraphviz_Escaping` test used RE2 to match the names. Here small
//! matchers in the test code do the same matches.
//!
//! ## Differences from the C++
//!
//! - Null pointers of the C++ `mojom::...Ptr` and `std::unique_ptr` types are
//!   `Option`. A `PaymentItem` or `PaymentShippingOption` starts with an empty
//!   amount, as the C++ constructors do. A null amount is written as no
//!   `amount` key by `to_value_dict`.
//! - `PaymentDetailsModifier::total` and the optional fields are `Option`,
//!   and the C++ `std::vector` fields are `Vec`.
//! - `pack`, `unpack`: the C++ length arguments are the lengths of the slices.
//!   A length larger than the slice is cut to the slice.
//! - `link_header_util` works on bytes. A value of the split header is a
//!   range of byte offsets, and parameters are `Vec<u8>`, since the C++ values
//!   are `std::string`.
//! - `SharedState::get` returns `None` before `init`, and an `Arc`, instead of
//!   a pointer. The registry is behind a mutex.
//! - `ScopedCGWindowID` is an `Rc`. Its observers are weak pointers, and the
//!   map is thread local.
//! - `IsBackgroundTracingEnabledFromCommandLine` takes the command line as an
//!   argument, where the C++ reads the command line of the process.
//! - `DependencyGraph` returns `Option` where the C++ returns a bool and an
//!   output argument.

pub mod dependency_graph;
pub mod developer_console_logger;
pub mod dmabuf_utils;
pub mod error_logger;
pub mod file_path_with_access_grant;
pub mod link_header_util;
pub mod pack_stack_trace;
pub mod payment_currency_amount;
pub mod payment_details;
pub mod payment_details_modifier;
pub mod payment_item;
pub mod payment_method_data;
pub mod payment_request_converter;
pub mod payment_shipping_option;
pub mod preset_tracing_config;
pub mod scoped_cg_window_id;
pub mod shared_state;
pub mod tracing_scenarios_config;
