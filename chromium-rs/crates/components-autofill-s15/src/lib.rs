// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium files in `components/autofill/core/browser`.
//!
//! The files covered are:
//!
//! - `crowdsourcing/randomized_encoder.{h,cc}`, in [`randomized_encoder`].
//! - `foundations/form_forest.{h,cc}`, in [`form_forest`].
//! - `foundations/autofill_driver_router.{h,cc}`, in [`autofill_driver_router`].
//! - `metrics/payments/payments_window_metrics.{h,cc}`, in
//!   [`payments_window_metrics`].
//! - `payments/bnpl_strategy.{h,cc}`, in [`bnpl_strategy`].
//! - `components/commerce/core/commerce_utils.{h,cc}`, in [`commerce_utils`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function of the covered files is ported. The following items are not
//! ported as code:
//!
//! - `FormForest` does not record the timer histograms
//!   (`Autofill.FormForest.UpdateTreeOfRendererForm.Duration`, and the timers of
//!   `GetBrowserForm()` and `GetRendererFormsOfBrowserFields()`). The port has
//!   no timer that writes a histogram. The visit count histogram
//!   `Autofill.FormForest.UpdateTreeOfRendererForm.Visits` is recorded.
//! - `FrameData::CompareByFrameToken` is not ported as a type. The map of frame
//!   nodes is a `BTreeMap` ordered by `LocalFrameToken`, which has the same
//!   order.
//!
//! ## Tests not ported
//!
//! - `RandomizedDecoderTest.Decode` of `randomized_encoder_unittest.cc` is not
//!   ported. The test seeds the encoder with `net::HexDump()` of the 16 bytes
//!   of a value, and the `QUICHE` text utilities that define that format are
//!   not in the source tree. The statistical bounds of the test depend on the
//!   exact seed text.
//!
//! All other unit tests of the covered files are ported: four tests of
//! `randomized_encoder_unittest.cc`, 25 tests of `form_forest_unittest.cc`
//! (parameterized tests run over the same parameter sets inside one test), and
//! four tests of `autofill_driver_router_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `FormForest` and `AutofillDriverRouter` do not hold raw driver pointers.
//!   The methods that need drivers take a [`form_forest::DriverSet`], which
//!   looks up the driver of a `LocalFrameToken`. A `FrameData` records whether
//!   its frame has a driver, in place of the `driver` pointer.
//! - `AutofillDriverRouter` takes the `source` frame of a call as a
//!   `LocalFrameToken` in place of an `AutofillDriver&`. Asynchronous renderer
//!   form handlers receive the router and the driver set as arguments.
//!   Browser form handlers receive the frame token, and an empty token means
//!   that no driver was found (the C++ `nullptr` driver).
//! - `CHECK_DEREF(target)` in the router is not a panic. When no driver exists
//!   for the target frame, the router skips the call.
//! - `GetBrowserForm()` returns an `Option`, because the C++ function returns a
//!   null form when the form is unknown.
//! - When a predecessor of a child frame is below -1, the port reads the range
//!   as empty. The C++ converts the value with `checked_cast`.
//! - `FormForest::update_tree_of_renderer_form()` skips the write of the root
//!   fields when the root form is not in the forest.
//! - `apply_form_action()` skips a field whose type is missing from the field
//!   type map, instead of reading the map without a check.
//! - `send_type_predictions_to_renderer()` gives each renderer field a copy of
//!   the prediction of that field in the browser form. A field that the browser
//!   form lists twice gets the first of its predictions. The C++ moves the
//!   prediction out of its map, so a second renderer occurrence of such a field
//!   gets the moved-from value, which the port does not reproduce.
//! - Unused source parameters of the router methods are dropped where the C++
//!   never reads them.
//! - `RandomizedEncoder::create()` takes a `&dyn Random` for the seed, in place
//!   of `base::UnguessableToken::Create()`.
//! - `RandomizedEncoder` keeps the seed as bytes (`Vec<u8>`), since the seed is
//!   binary data.
//! - The `FrameDataComparator` test of `form_forest_unittest.cc` is ported for
//!   the order of the frame tokens only. The C++ comparator also orders a null
//!   pointer first, which a Rust map does not have.
//! - `BnplStrategy` is a trait. The C++ pure virtual method
//!   `ShouldRemoveExistingUiOnServerReturn()` is a required method. The other
//!   C++ methods, whose `.cc` bodies are `NOTREACHED()`, are default methods
//!   that call `unreachable!`.
//! - `commerce_utils::opt_guide_result_to_product_info()` returns `None` when
//!   the `Any` value does not parse.
//! - The test fixtures in `test_support.rs` replace the C++ `TestAutofillDriver`
//!   and `CreateTestCreditCardFormData()`. The fake driver's parent is a copy
//!   made when the child is created, so a later change to the parent's
//!   `is_sub_root` flag is not seen through `get_parent()`. The form signatures
//!   of the fixture are an FNV-1a hash of the form name, because the obsolete
//!   hashes are not available outside their own crate. The tests do not assert
//!   signature values.

pub mod autofill_driver_router;
pub mod bnpl_strategy;
pub mod commerce_utils;
pub mod form_forest;
pub mod payments_window_metrics;
pub mod randomized_encoder;

#[cfg(test)]
mod test_support;
