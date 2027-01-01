// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `ui/base/identifier`, `ui/base/interaction`,
//! `ui/base/unowned_user_data`, `ui/base/data_transfer_policy` and
//! `ui/touch_selection/touch_selection_menu_runner`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The framework classes that may make a context from their own address (the
//!   `base::PassKey` list of `ElementContext`). None of them is in this crate, so
//!   [`element_identifier::ContextAuthority`] is a marker trait that the framework
//!   crates implement. `ElementContext::from_authority` takes the authority as an
//!   argument in place of `base::PassKey`. Tests use
//!   [`element_identifier::ElementContext::create_fake_context_for_testing`].
//! - `ClassPropertyCaster<ElementIdentifier>` and `ElementIdentifierPropertyCasterHelper`.
//!   There is no class-property system in this crate. `ElementIdentifier::to_int64` and
//!   `from_int64` are provided as inherent methods.
//! - `AssertSingleUnownedUserDataInHierarchy` and the `static_assert`s of
//!   `unowned_user_data_unittest.cc` that use `SingleUnownedUserDataInHierarchy`.
//!   They are compile-time checks of C++ inheritance, which Rust does not have.
//!   In Rust a subclass is a value of its base type, so there is no second
//!   declaration to check.
//! - `ui/base/clipboard/file_info.h` is outside this slice. Only the `FileInfo` data
//!   type is ported, in `data_transfer_policy_controller`.
//! - `content::RenderFrameHost` has no trait in any crate, so the paste call takes
//!   `Option<&dyn Any>`.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` and `TEST_F` of the unit tests of this slice is ported with
//! the same assertions:
//! `unique_identifier_unittest.cc`, `safe_castable_unittest.cc`,
//! `user_data_factory_unittest.cc`, `element_tracker_unittest.cc`,
//! `data_transfer_endpoint_unittest.cc` and `unowned_user_data_unittest.cc`.
//! The subclasses of `unowned_user_data_unittest.cc` are values of their base
//! type in Rust, so the derived-class test uses the base constructor.
//! `element_tracker_unittest.cc` uses `test::TestElement` from `element_test_util`,
//! which is outside this slice. Its fixtures are reproduced in
//! `element_tracker/tests.rs`. Each `ElementTrackerIdentifierTest` `SetUp` becomes
//! a call to `UniqueIdentifier::clear_known_identifiers_for_testing` in the test.
//!
//! ## Differences from the C++
//!
//! - Process-wide singletons are thread-local: the element tracker, the controller
//!   stack of data transfer policy and the touch selection runner.
//! - Raw pointers to elements, controllers and user data become `Weak` or `Rc`
//!   references. Holders of the strong reference keep the object alive.
//! - Element callbacks run with no `RefCell` borrow held, so a callback may add or
//!   remove callbacks. A callback that is removed during a notification is skipped.
//!   A callback that runs after its element was hidden receives `None`, which the
//!   C++ passes as `nullptr`.
//! - `CHECK` becomes `assert!`, `DCHECK` becomes `debug_assert!`, and
//!   `CHECK(..., NotFatalUntil::M163)` becomes `assert!`.
//! - Inheritance uses `SafeCastable` base views, which the macros
//!   `safe_castable_class!` and `safe_castable_subclass!` generate. Test classes with
//!   subclasses become constructor functions that return the base type.
//! - `CallbackList` is a local type with a removal callback and a per-call argument.
//!   The chromium-base `CallbackList` has neither.
//! - `UniqueIdentifier` is an `Option<&'static UniqueIdentifierProvider>`, compared by
//!   address. Its name is a string literal passed to `unique_identifier_value!`.
//! - `ScopedUnownedUserData` holds an `Rc` of its host, so the host outlives the
//!   registration.
//! - `EndpointType` keeps the ChromeOS values, which the C++ enum has only on ChromeOS.
//!   Its first three values are the same numbers.
//! - `DataTransferPolicyController::DeleteInstance` removes the base controller from
//!   the stack, but does not delete the object. Its owner drops it.
//! - The check that an element's identifier and context are set runs when the element
//!   is shown, not when the element is made, since a trait has no constructor.

#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

pub mod callback_list;
pub mod data_transfer_endpoint;
pub mod data_transfer_policy_controller;
pub mod element_identifier;
pub mod element_tracker;
pub mod safe_castable;
pub mod scoped_unowned_user_data;
pub mod touch_selection_menu_runner;
pub mod typed_identifier;
pub mod unique_identifier;
pub mod unowned_user_data_host;
pub mod user_data_factory;
